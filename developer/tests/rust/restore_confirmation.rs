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

fn install_reading_pack(db: &AppDb, directory: &Path, pack_id: &str, answer: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let file = directory.join("passage.json");
    let raw = serde_json::to_vec(&serde_json::json!({
        "examId":"passage", "answerKey":{"q1":answer}, "questionOrder":["q1"]
    })).unwrap();
    let sha256 = format!("{:x}", Sha256::digest(&raw));
    fs::write(&file, raw).unwrap();
    fs::write(directory.join("manifest.json"), serde_json::json!({
        "schemaVersion":1, "packId":pack_id, "assetCount":1,
        "entries":[{"examId":"passage", "title":"Reading", "file":"passage.json", "sha256":sha256}]
    }).to_string()).unwrap();
    db.with_conn(|c| ielts_db::seed_builtin_reading_pack(c, directory)).unwrap();
    file
}

#[test]
fn restore_only_binds_a_verified_local_copy_and_keeps_the_submitted_revision() {
    let origin = tempfile::tempdir().unwrap();
    let source = test_db(origin.path());
    let foreign_file = install_reading_pack(&source, origin.path(), "pack", "A");
    let package = source.with_conn(|c| {
        c.execute_batch(
            "INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,
                    created_at,updated_at,submitted_asset_fingerprint)
             SELECT 'record','reading',id,'single','completed','now','now',1,'now','now',fingerprint
             FROM practice_assets WHERE id='passage';
             INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct)
             VALUES ('record','q1','\"A\"',1);"
        )?;
        ielts_db::create_backup_package(c, "test")
    }).unwrap();
    let path = origin.path().join("export.json");
    ielts_db::write_backup_file(&package, &path).unwrap();
    let fingerprint = source.with_conn(|c| ielts_db::get_practice_asset(c, "passage")).unwrap().fingerprint;
    // Keep the source file readable: a foreign path must never win simply
    // because it still happens to exist.
    for scenario in ["same", "different", "other-source", "damaged", "missing"] {
        let destination = tempfile::tempdir().unwrap();
        let paths = test_paths(destination.path());
        let db = test_db(destination.path());
        let grants = BackupImportGrants::default();
        let file = destination.path().join("passage.json");
        if scenario != "missing" {
            let pack = if scenario == "other-source" { "other" } else { "pack" };
            let answer = if scenario == "different" { "B" } else { "A" };
            install_reading_pack(&db, destination.path(), pack, answer);
        }
        if scenario == "damaged" { fs::write(&file, "{}").unwrap(); }
        let grant = grants.issue(&path).unwrap().grant_id;
        let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
        assert!(preview.ok, "{:?}", preview.errors);
        assert_eq!(preview.unavailable_reading_assets.is_empty(), scenario == "same");
        assert!(db.with_conn(|c| ielts_db::get_history_detail(c, "record")).is_err());
        let restored = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap();
        assert!(restored.ok, "{:?}", restored.errors);
        assert_eq!(preview.unavailable_reading_assets, restored.unavailable_reading_assets);
        let asset = db.with_conn(|c| ielts_db::get_practice_asset(c, "passage")).unwrap();
        assert_eq!(asset.fingerprint, fingerprint);
        let opened = db.with_conn(|c| ielts_db::load_practice_asset_payload_for_view(c, "passage"));
        if scenario == "same" {
            assert_eq!(asset.content_ref.as_deref(), file.to_str());
            assert_eq!(opened.unwrap().payload["answerKey"]["q1"], "A");
        } else {
            assert_eq!(restored.unavailable_reading_assets, ["passage"]);
            assert!(asset.content_ref.is_none());
            assert!(opened.is_err());
        }
        if scenario == "different" || scenario == "other-source" {
            db.with_conn(|c| ielts_db::seed_builtin_reading_pack(c, destination.path())).unwrap();
            let current = db.with_conn(|c| ielts_db::get_practice_asset(c, "passage")).unwrap();
            assert_eq!(current.fingerprint != fingerprint, scenario == "different");
            let expected_key = if scenario == "other-source" { "other:passage" } else { "pack:passage" };
            assert_eq!(current.source_key.as_deref(), Some(expected_key));
            let grant = grants.issue(&path).unwrap().grant_id;
            let (again, _) = preview_restore(&db, &paths, &grants, &grant);
            assert_eq!(again.unavailable_reading_assets, ["passage"]);
        }
        let detail = db.with_conn(|c| ielts_db::get_history_detail(c, "record")).unwrap();
        assert_eq!(detail.submitted_asset_fingerprint.as_deref(), Some(fingerprint.as_str()));
        assert_eq!(detail.attempt.answers[0].answer, "A");
        assert_eq!(detail.attempt.answers[0].is_correct, Some(true));
        assert!(foreign_file.exists());
    }
}

#[test]
fn a_pre_restore_snapshot_recovers_the_installed_passage_without_restarting() {
    let dir = tempfile::tempdir().unwrap();
    let db = test_db(dir.path());
    let paths = test_paths(dir.path());
    let grants = BackupImportGrants::default();
    let file = install_reading_pack(&db, dir.path(), "local", "A");
    let original = fs::read(&file).unwrap();
    let origin = tempfile::tempdir().unwrap();
    let foreign = test_db(origin.path());
    let foreign_file = install_reading_pack(&foreign, origin.path(), "foreign", "B");
    let package = foreign.with_conn(|c| ielts_db::create_backup_package(c, "test")).unwrap();
    let path = origin.path().join("foreign.json");
    ielts_db::write_backup_file(&package, &path).unwrap();

    let grant = grants.issue(&path).unwrap().grant_id;
    let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
    assert_eq!(preview.unavailable_reading_assets, ["passage"]);
    assert!(commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap().ok);
    let live = || db.with_conn(|c| ielts_db::get_practice_asset(c, "passage")).unwrap();
    assert!(live().content_ref.is_none());
    let backups = paths.backups.canonicalize().unwrap();
    let rollback = || backup_entries(&backups, &grants).unwrap().into_iter()
        .find(|point| point.source == "restore").unwrap().grant_id;
    let grant = rollback();
    let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
    assert!(preview.ok && preview.unavailable_reading_assets.is_empty());

    // The local file must still match when the user confirms the rollback.
    fs::copy(&foreign_file, &file).unwrap();
    let error = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap_err();
    assert_eq!(error.code, "backup.preview_changed");
    assert!(live().content_ref.is_none());
    assert_eq!(backup_entries(&backups, &grants).unwrap().len(), 1);
    fs::write(&file, original).unwrap();

    let grant = rollback();
    let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
    assert!(preview.ok && preview.unavailable_reading_assets.is_empty());
    // A different preview must neither replace the local index with the
    // foreign path nor invalidate the pending rollback.
    let other = grants.issue(&path).unwrap().grant_id;
    let (other, _) = preview_restore(&db, &paths, &grants, &other);
    assert_eq!(other.unavailable_reading_assets, ["passage"]);
    assert!(live().content_ref.is_none());
    let report = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap();
    assert!(report.ok && report.unavailable_reading_assets.is_empty());
    assert_eq!(live().content_ref.as_deref(), file.to_str());
    let loaded = db.with_conn(|c| ielts_db::load_practice_asset_payload(c, "passage")).unwrap();
    assert_eq!(loaded.payload["answerKey"]["q1"], "A");
}

#[test]
fn failed_restore_preserves_the_local_index_and_other_connections_cannot_borrow_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = test_db(dir.path());
    let file = install_reading_pack(&db, dir.path(), "local", "A");
    let package = db.with_conn(|c| ielts_db::create_backup_package(c, "test")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let empty = test_db(elsewhere.path());
    let report = empty.with_conn(|c| ielts_db::import_backup(c, &package, false)).unwrap();
    assert!(report.ok);
    assert_eq!(report.unavailable_reading_assets, ["passage"]);
    let missing = empty.with_conn(|c| ielts_db::get_practice_asset(c, "passage")).unwrap();
    assert!(missing.content_ref.is_none());

    db.with_conn(|c| {
        c.execute_batch(
            "CREATE TEMP TRIGGER fail_restore BEFORE UPDATE OF content_ref ON practice_assets
             BEGIN SELECT RAISE(ABORT, 'rollback'); END;"
        )?;
        let failed = ielts_db::import_backup(c, &package, false)?;
        assert!(!failed.ok && failed.errors.join(" ").contains("rollback"));
        c.execute_batch("DROP TRIGGER temp.fail_restore;")?;
        assert_eq!(ielts_db::get_practice_asset(c, "passage")?.content_ref.as_deref(), file.to_str());
        let retry = ielts_db::import_backup(c, &package, false)?;
        assert!(retry.ok && retry.unavailable_reading_assets.is_empty());
        Ok(())
    }).unwrap();
}

#[test]
fn a_reading_file_that_changes_after_preview_invalidates_the_restore() {
    let dir = tempfile::tempdir().unwrap();
    let paths = test_paths(dir.path());
    let db = test_db(dir.path());
    let file = install_reading_pack(&db, dir.path(), "pack", "A");
    let package = db.with_conn(|c| ielts_db::create_backup_package(c, "test")).unwrap();
    let path = dir.path().join("export.json");
    ielts_db::write_backup_file(&package, &path).unwrap();
    let grants = BackupImportGrants::default();
    let grant = grants.issue(&path).unwrap().grant_id;
    let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
    assert!(preview.ok && preview.unavailable_reading_assets.is_empty());
    fs::write(file, "{}").unwrap();
    let error = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap_err();
    assert_eq!(error.code, "backup.preview_changed");
    assert!(!paths.backups.exists());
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
