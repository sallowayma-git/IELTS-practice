use super::{AppDb, AppPaths, ErrorEnvelope, FileImportReport, ImportBackupReport};
use std::path::{Path, PathBuf};

#[test]
fn oversized_exports_and_snapshots_are_visible_without_issuing_grants() {
    use super::{selected_import, MAX_BACKUP_BYTES};
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    let grants = BackupImportGrants::default();
    let file = folder.join("old.json");
    let handle = fs::File::create(&file).unwrap();
    for bytes in [MAX_BACKUP_BYTES - 1, MAX_BACKUP_BYTES] {
        handle.set_len(bytes).unwrap();
        assert!(grants.issue(&file).is_ok());
    }
    handle.set_len(MAX_BACKUP_BYTES + 1).unwrap();
    drop(handle);
    let snapshot = folder.join("pre-daily-123.db");
    for path in [&file, &snapshot] {
        if path == &snapshot {
            fs::rename(&file, path).unwrap();
        }
        assert_eq!(grants.issue(path).unwrap_err().code, "backup.too_large");
        let entries = backup_entries(&folder, &grants).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].size_bytes, MAX_BACKUP_BYTES + 1);
        assert!(entries[0].exceeds_restore_limit && entries[0].grant_id.is_empty());
        assert!(selected_import(path).is_err());
        assert!(path.exists());
    }
}

#[test]
fn pretty_printed_evo_packages_with_a_bom_are_not_treated_as_atlas_history() {
    use super::{selected_import, SelectedImport};
    let dir = tempfile::tempdir().unwrap();
    let path = shipped_backup(dir.path(), "theme", "json");
    let package = ielts_db::read_backup_file(&path).unwrap();
    fs::write(&path, format!("\u{feff}{}", serde_json::to_string_pretty(&package).unwrap())).unwrap();
    let SelectedImport::Restore(parsed) = selected_import(&path).unwrap() else { panic!() };
    assert_eq!(parsed, package);
    fs::write(&path, br#"{"manifest":{},"data":{"practice_records":[]}}"#).unwrap();
    assert!(selected_import(&path).is_err());
}

fn preview_restore(
    db: &AppDb,
    paths: &AppPaths,
    grants: &BackupImportGrants,
    grant: &str,
) -> (ImportBackupReport, Option<String>) {
    let result = import_selected(db, paths, grants, grant, true, None, None).unwrap();
    let wire = serde_json::to_value(&result).unwrap();
    let FileImportReport::Restore { report, restore_plan_id } = result else {
        panic!("expected a restore preview");
    };
    assert_eq!(wire["ok"], report.ok);
    assert_eq!(wire["dryRun"], true);
    assert_eq!(wire["restorePlanId"].as_str(), restore_plan_id.as_deref());
    assert_eq!(restore_plan_id.is_some(), report.ok);
    (report, restore_plan_id)
}

fn commit_restore(
    db: &AppDb,
    paths: &AppPaths,
    grants: &BackupImportGrants,
    grant: &str,
    plan: Option<&str>,
) -> Result<ImportBackupReport, ErrorEnvelope> {
    match import_selected(db, paths, grants, grant, false, None, plan)? {
        FileImportReport::Restore { report, restore_plan_id: None } => Ok(report),
        _ => panic!("a restore commit cannot append or issue a new plan"),
    }
}

fn shipped_backup(folder: &Path, theme: &str, format: &str) -> PathBuf {
    let source = folder.join(format!("{theme}.db"));
    let conn = rusqlite::Connection::open(&source).unwrap();
    conn.execute_batch(include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql")).unwrap();
    conn.execute_batch(
        "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY, name TEXT, applied_at TEXT);
         INSERT INTO schema_migrations VALUES(9,'baseline','2026-12-12')",
    ).unwrap();
    ielts_db::upsert_setting(&conn, "ui", "theme", &serde_json::json!(theme)).unwrap();
    if format == "db" {
        return source;
    }
    let file = source.with_extension("json");
    let package = ielts_db::create_backup_package(&conn, "0.1.2").unwrap();
    assert_eq!(package.manifest.schema_version, 29);
    ielts_db::write_backup_file(&package, &file).unwrap();
    file
}

fn current_theme(db: &AppDb) -> serde_json::Value {
    db.with_conn(|conn| ielts_db::get_setting(conn, "ui", "theme")).unwrap().unwrap().value
}

#[test]
fn same_path_same_counts_different_content_needs_a_fresh_preview_for_both_shipped_formats() {
    for format in ["json", "db"] {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let db = test_db(dir.path());
        db.with_conn(|c| ielts_db::upsert_setting(c, "ui", "theme", &serde_json::json!("dark"))).unwrap();
        let grants = BackupImportGrants::default();
        let file = shipped_backup(dir.path(), "light", format);
        let replacement = shipped_backup(dir.path(), "sepia", format);
        let grant = grants.issue(&file).unwrap().grant_id;
        let (before, plan) = preview_restore(&db, &paths, &grants, &grant);
        assert!(before.ok);
        fs::copy(replacement, &file).unwrap();
        let failure = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap_err();
        assert_eq!(failure.code, "backup.preview_changed");
        assert!(commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).is_err());
        assert_eq!(current_theme(&db), "dark");
        assert!(!paths.backups.exists());

        let grant = grants.issue(&file).unwrap().grant_id;
        let (after, plan) = preview_restore(&db, &paths, &grants, &grant);
        assert_eq!(before.delta, after.delta);
        assert_eq!(before.rows_imported, after.rows_imported);
        assert_eq!(before.settings_imported, after.settings_imported);
        // An independent preview rolls back and must not invalidate this plan.
        let other = grants.issue(&file).unwrap().grant_id;
        assert!(preview_restore(&db, &paths, &grants, &other).0.ok);
        let result = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap();
        assert!(result.ok && !result.dry_run);
        assert_eq!(current_theme(&db), "sepia");
        assert_eq!(fs::read_dir(&paths.backups).unwrap().count(), 1);
    }
}

#[test]
fn a_restore_requires_the_latest_preview_and_an_unchanged_target() {
    let dir = tempfile::tempdir().unwrap();
    let paths = test_paths(dir.path());
    let db = test_db(dir.path());
    let grants = BackupImportGrants::default();
    let file = shipped_backup(dir.path(), "light", "json");
    let issue = || grants.issue(&file).unwrap().grant_id;
    let preview = |grant: &str| preview_restore(&db, &paths, &grants, grant).1.unwrap();
    let reject = |grant: &str, plan: Option<&str>| {
        let error = commit_restore(&db, &paths, &grants, grant, plan).unwrap_err();
        assert_eq!(error.code, "backup.preview_changed");
        assert!(!paths.backups.exists());
    };
    reject(&issue(), None);
    let grant = issue();
    let first = preview(&grant);
    assert_ne!(first, preview(&grant));
    reject(&grant, Some(&first));
    let grant = issue();
    let _ = preview(&grant);
    reject(&grant, Some("forged"));
    let grant = issue();
    db.with_conn(|c| ielts_db::upsert_setting(c, "ui", "theme", &serde_json::json!("dark"))).unwrap();
    let plan = preview(&grant);
    db.with_conn(|c| ielts_db::upsert_setting(c, "ui", "theme", &serde_json::json!("newer"))).unwrap();
    reject(&grant, Some(&plan));
    assert_eq!(current_theme(&db), "newer");
}

#[test]
fn swapping_atlas_and_evo_files_cannot_switch_the_confirmed_operation() {
    let dir = tempfile::tempdir().unwrap();
    let paths = test_paths(dir.path());
    let db = test_db(dir.path());
    let grants = BackupImportGrants::default();
    let file = shipped_backup(dir.path(), "light", "json");
    let evo = fs::read(&file).unwrap();
    let atlas = include_str!("../e2e/fixtures/data-integrity-import-sample.json");
    let grant = grants.issue(&file).unwrap().grant_id;
    let (_, plan) = preview_restore(&db, &paths, &grants, &grant);
    fs::write(&file, atlas).unwrap();
    assert!(commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).is_err());
    let preview = || {
        let grant = grants.issue(&file).unwrap().grant_id;
        let result = import_selected(&db, &paths, &grants, &grant, true, None, None).unwrap();
        let FileImportReport::Preview { atlas_plan_id, .. } = result else { panic!() };
        (grant, atlas_plan_id)
    };
    let (grant, plan) = preview();
    fs::write(&file, evo).unwrap();
    assert!(import_selected(&db, &paths, &grants, &grant, false, Some(&plan), None).is_err());
    assert!(!paths.backups.exists());
    fs::write(&file, atlas).unwrap();
    let (grant, plan) = preview();
    let result = import_selected(&db, &paths, &grants, &grant, false, Some(&plan), None).unwrap();
    assert!(matches!(result, FileImportReport::Appended { appended } if appended.imported == 1));
}
