use super::*;
use crate::app::state::test_support::{test_db, test_paths};

#[test]
fn storage_summary_omits_paths_and_manual_exports() {
    let root = tempfile::tempdir().unwrap();
    let db = test_db(root.path());
    let paths = test_paths(root.path());
    paths.ensure_layout().unwrap();
    std::fs::write(paths.backups.join("pre-daily-123.db"), [1; 100]).unwrap();
    std::fs::write(paths.backups.join("manual.json"), [1; 100]).unwrap();
    std::fs::write(paths.backups.join("pre-sync-123.db"), [1; 20]).unwrap();
    std::fs::write(paths.backups.join("pre-sync-decision-456.db"), [1; 50]).unwrap();
    std::fs::write(paths.backups.join("pre-sync-789.db.tmp"), [1; 100]).unwrap();
    let usage = inspect(&db.path, &paths, None).unwrap();
    assert_eq!(usage.snapshots, 170);
    assert_eq!((usage.sync_backups.pairings, usage.sync_backups.decisions, usage.sync_backups.bytes), (1, 1, 70));
    assert_eq!(usage.attempts, 0);
    assert!(!usage.can_compact);
    assert!(usage.database > 0);
    assert!(!serde_json::to_string(&usage)
        .unwrap()
        .contains(root.path().file_name().unwrap().to_str().unwrap()));
}

#[test]
fn maintenance_requires_confirmation_and_a_healthy_database() {
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    assert!(clean(&db, &paths, Cleanup::Wal, false).is_err());
    for scope in [Cleanup::Wal, Cleanup::Attachments, Cleanup::Operational, Cleanup::Snapshots] {
        clean(&db, &paths, scope, true).unwrap();
    }
    ielts_db::check_integrity(&db.lock_conn().unwrap()).unwrap();
    drop(db);

    let broken = tempfile::tempdir().unwrap();
    let paths = test_paths(broken.path());
    paths.ensure_layout().unwrap();
    std::fs::write(paths.v2_db_path(), [0x42; 8192]).unwrap();
    let db = AppDb::open(&paths).unwrap();
    for scope in [Cleanup::Wal, Cleanup::Attachments, Cleanup::Operational, Cleanup::Snapshots] {
        assert!(clean(&db, &paths, scope, true).is_err());
    }
}

#[test]
fn manual_maintenance_only_removes_excess_daily_snapshots() {
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    let backups = &paths.backups;
    db.snapshot_before(&paths, "daily").unwrap();
    let (_, latest) = ielts_db::latest_snapshot(backups, "daily").unwrap().unwrap();
    let older = backups.join("pre-daily-1700000000000.db");
    let newer = backups.join("pre-daily-1700000000001.db");
    std::fs::copy(&latest, &older).unwrap();
    std::fs::copy(&latest, &newer).unwrap();
    let protected = ["pre-migrate-1.db", "pre-restore-1.db", "manual.json", "pre-daily-2.db.tmp"];
    for name in protected {
        std::fs::write(backups.join(name), b"protected").unwrap();
    }
    std::fs::write(&latest, b"broken").unwrap();
    assert!(clean(&db, &paths, Cleanup::Snapshots, true).is_err());
    assert!(older.exists());
    std::fs::copy(&newer, &latest).unwrap();
    clean(&db, &paths, Cleanup::Snapshots, true).unwrap();
    assert!(!older.exists());
    assert!(latest.exists() && newer.exists());
    for name in protected {
        assert_eq!(std::fs::read(backups.join(name)).unwrap(), b"protected");
    }
}

#[test]
fn clean_attachments_keeps_recent_referenced_and_unverified_files() {
    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    let store = paths.db_dir.join("chart-files");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join(".ielts-chart-store"), []).unwrap();
    let chart = |data: &[u8], days: u64| {
        let name = hex::encode(Sha256::digest(data));
        let mut file = std::fs::File::create(store.join(&name)).unwrap();
        std::io::Write::write_all(&mut file, data).unwrap();
        let age = std::time::Duration::from_secs(days * 86400u64);
        file.set_modified(std::time::SystemTime::now() - age).unwrap();
        name
    };
    let used = chart(b"used", 45);
    let recent = chart(b"new", 1);
    let orphan = chart(b"orphan", 31);
    let broken = chart(b"bad", 60);
    std::fs::File::options().write(true).open(store.join(&broken)).unwrap().set_len(0).unwrap();
    db.lock_conn().unwrap().execute(
        "INSERT INTO chart_files(digest, mime, byte_count) VALUES(?1, 'image/png', 4)",
        [&used],
    ).unwrap();
    clean(&db, &paths, Cleanup::Attachments, true).unwrap();
    assert!(!store.join(orphan).exists());
    for kept in [recent, used, broken] {
        assert!(store.join(kept).exists());
    }
}

#[test]
fn cleaning_logs_retains_recent_and_running_jobs() {
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    db.lock_conn().unwrap().execute_batch(
        "INSERT INTO agent_runs (id, provider_id, model, status, created_at, updated_at)
         VALUES ('old','test','test','completed','2000-01-01','2000-01-01'),
                ('running','test','test','running','2000-01-01','2000-01-01'),
                ('new','test','test','completed',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)"
    ).unwrap();
    clean(&db, &paths, Cleanup::Operational, true).unwrap();
    let remaining: String = db.lock_conn().unwrap().query_row(
        "SELECT group_concat(id) FROM (SELECT id FROM agent_runs ORDER BY id)", [], |r| r.get(0)
    ).unwrap();
    assert_eq!(remaining, "new,running");
}

#[test]
fn overview_and_clear_history_have_the_same_scope_without_issuing_tokens() {
    use ielts_domain::domain::Activity;
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    let c = db.lock_conn().unwrap();
    c.execute_batch("INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,created_at,updated_at)
        VALUES(1,'d','writing','freeform','draft','now','now','now'),
              (1,'w','writing','freeform','completed','now','now','now'),
              (1,'z','writing','freeform','cancelled','now','now','now')").unwrap();
    let usage = inspect(&db.path, &paths, None).unwrap();
    assert_eq!(usage.history["all"], 2);
    for (name, scope) in [("reading", Activity::Reading), ("writing", Activity::Writing),
        ("listening", Activity::Listening), ("vocabulary", Activity::Vocabulary)] {
        assert_eq!(usage.history[name], ielts_db::count_clearable_history(&c, Some(scope)).unwrap());
    }
    assert_eq!(usage.history["all"], ielts_db::count_clearable_history(&c, None).unwrap());
    assert_eq!(c.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, u32>(0)).unwrap(), 3);
}

#[test]
fn history_confirmation_catches_a_different_record_even_when_the_count_is_unchanged() {
    use ielts_db::history::clearable_scope;
    use ielts_domain::domain::Activity;
    let root = tempfile::tempdir().unwrap();
    let paths = test_paths(root.path());
    let db = AppDb::open(&paths).unwrap();
    let c = db.lock_conn().unwrap();
    c.execute_batch("INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,created_at,updated_at)
        VALUES(1,'old','writing','freeform','completed','now','now','now'),
              (1,'new','writing','freeform','draft','now','now','now')").unwrap();
    let scope = || clearable_scope(&c, Some(Activity::Writing), None).unwrap();
    let before = scope();
    let viewed = inspect(&db.path, &paths, None).unwrap();
    assert_eq!(viewed.history_versions["writing"], before.version());
    assert_eq!(before.count, 1);
    c.execute("UPDATE attempts SET updated_at='later' WHERE id='new'", []).unwrap();
    assert_eq!(before, scope(), "saving a draft must not invalidate the confirmation");
    c.execute_batch("UPDATE attempts SET status='draft' WHERE id='old';
                     UPDATE attempts SET status='completed' WHERE id='new'").unwrap();
    assert_eq!(before.count, scope().count);
    assert_ne!(before, scope());
    let changed = inspect(&db.path, &paths, None).unwrap();
    assert_eq!(viewed.history, changed.history);
    for key in ["writing", "all"] {
        assert_ne!(viewed.history_versions[key], changed.history_versions[key]);
    }
    assert_eq!(viewed.history_versions["reading"], changed.history_versions["reading"]);
}
