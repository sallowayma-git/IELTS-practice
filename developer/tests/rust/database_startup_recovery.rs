use super::*;
use ielts_db::create_backup_package;

fn source_database(dir: &Path) -> (PathBuf, rusqlite::Connection) {
    let path = dir.join("source.db");
    let mut conn = open_connection(&DbOpenOptions::create(path.clone())).unwrap();
    initialize_schema(&mut conn).unwrap();
    conn.execute(
        "INSERT INTO settings(namespace, key, value_json, updated_at)
         VALUES ('app', 'recovery-fixture', 'true', '2026-12-10')",
        [],
    )
    .unwrap();
    (path, conn)
}

fn json_backup(dir: &Path) -> PathBuf {
    let (_, conn) = source_database(dir);
    let package = create_backup_package(&conn, "recovery-test").unwrap();
    let path = dir.join("restore.json");
    ielts_db::write_backup_file(&package, &path).unwrap();
    path
}

#[test]
fn verified_json_restore_selects_a_different_database_and_preserves_original_files() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    let source = json_backup(dir.path());
    let original = paths.v2_db_path();
    let original_wal = original.with_extension("db-wal");
    fs::write(&original, b"unreadable original").unwrap();
    fs::write(&original_wal, b"original wal").unwrap();

    let staged = stage_backup(&paths, &source).unwrap();
    assert!(!paths.database_locator().exists());
    assert_eq!(fs::read(&original).unwrap(), b"unreadable original");
    fs::write(&source, b"corrupted after selection").unwrap();

    let mut pending = Some(staged);
    assert!(take_verified(&mut pending, "anything else").is_err());
    let token = pending.as_ref().unwrap().preview.token.clone();
    let candidate = take_verified(&mut pending, &token).unwrap();
    let expected = paths.restored_database_path(candidate.id);
    activate_backup(&paths, candidate).unwrap();
    assert!(take_verified(&mut pending, &token).is_err());

    let db = AppDb::open(&paths).unwrap();
    assert!(db.writable());
    assert_eq!(db.path, expected);
    assert_eq!(fs::read(&original).unwrap(), b"unreadable original");
    assert_eq!(fs::read(&original_wal).unwrap(), b"original wal");
    let value = db
        .with_conn(|conn| ielts_db::get_setting(conn, "app", "recovery-fixture"))
        .unwrap();
    assert_eq!(value.unwrap().value, serde_json::json!(true));
}

#[test]
fn a_current_sqlite_snapshot_is_accepted_and_a_failed_switch_leaves_the_original_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    let (_, conn) = source_database(dir.path());
    let source = ielts_db::snapshot_before(&conn, &paths.backups, "restore-fixture").unwrap();
    let original = paths.v2_db_path();
    fs::write(&original, b"original").unwrap();

    fs::create_dir(paths.database_locator()).unwrap();
    let staged = stage_backup(&paths, &source).unwrap();
    assert!(activate_backup(&paths, staged).is_err());
    assert!(paths.database_locator().is_dir());
    assert_eq!(fs::read(&original).unwrap(), b"original");
}

#[test]
fn selecting_an_unsupported_sqlite_schema_reports_the_version_before_staging() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    let source = dir.path().join("old.db");
    let conn = rusqlite::Connection::open(&source).unwrap();
    conn.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY);
         INSERT INTO schema_migrations VALUES (2);",
    )
    .unwrap();
    drop(conn);
    let original = fs::read(&source).unwrap();

    let error = stage_backup(&paths, &source).err().unwrap();
    assert!(
        error.to_string().contains(&format!(
            "unsupported backup database schema 2; this build reads schema {} to {}",
            ielts_db::oldest_supported_version(),
            ielts_db::latest_version()
        )),
        "{error}"
    );
    assert_eq!(fs::read(&source).unwrap(), original);
    assert!(!paths.db_dir.exists());
}

#[test]
fn invalid_backup_and_missing_active_database_never_initialize_a_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    let invalid = dir.path().join("invalid.json");
    fs::write(&invalid, "{}").unwrap();
    assert!(stage_backup(&paths, &invalid).is_err());
    assert!(!paths.database_locator().exists());
    assert!(!paths.v2_db_path().exists());

    let missing = Uuid::new_v4();
    fs::write(paths.database_locator(), missing.to_string()).unwrap();
    assert!(AppDb::open(&paths).is_err());
    assert!(!paths.restored_database_path(missing).exists());
    assert!(!paths.v2_db_path().exists());
}

/// The database file releases 0.1.0 to 0.1.2 left behind.
fn shipped_database(path: &Path) {
    let conn = open_connection(&DbOpenOptions::create(path)).unwrap();
    conn.execute_batch(include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql"))
        .unwrap();
    conn.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, name TEXT NOT NULL, applied_at TEXT NOT NULL);
         INSERT INTO schema_migrations VALUES (9, 'baseline', '2026-12-12');
         INSERT INTO settings(namespace, key, value_json, updated_at) VALUES ('app', 'recovery-fixture', 'true', '2026-12-10');",
    )
    .unwrap();
}

fn migrate_snapshots(paths: &AppPaths) -> Vec<PathBuf> {
    fs::read_dir(&paths.backups)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap().to_string_lossy().starts_with("pre-migrate-"))
        .collect()
}

#[test]
fn a_shipped_database_upgrades_on_open_and_its_snapshot_stays_restorable() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    shipped_database(&paths.v2_db_path());

    for _ in 0..2 {
        let db = AppDb::open(&paths).unwrap();
        assert!(db.writable());
        assert_eq!(db.with_conn(ielts_db::current_version).unwrap(), ielts_db::latest_version());
        let kept = db.with_conn(|conn| ielts_db::get_setting(conn, "app", "recovery-fixture")).unwrap();
        assert_eq!(kept.unwrap().value, serde_json::json!(true));
        let memory_tables: i64 = db
            .with_conn(|conn| {
                Ok(conn.query_row(
                    "SELECT COUNT(*) FROM sqlite_schema WHERE name IN ('vocabulary_memory', 'practice_review_ratings')",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(memory_tables, 2);
    }
    let snapshots = migrate_snapshots(&paths);
    assert_eq!(snapshots.len(), 1, "only the upgrade itself takes a snapshot");
    let original = open_connection(&DbOpenOptions::read_only(&snapshots[0])).unwrap();
    assert_eq!(ielts_db::current_version(&original).unwrap(), 9);
    drop(original);

    let staged = stage_backup(&paths, &snapshots[0]).unwrap();
    activate_backup(&paths, staged).unwrap();
    assert!(AppDb::open(&paths).unwrap().writable());
}

#[test]
fn a_downgrade_does_not_switch_to_an_older_database_or_replace_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    shipped_database(&paths.v2_db_path());
    let staged = stage_backup(&paths, &json_backup(dir.path())).unwrap();
    let active = paths.restored_database_path(staged.id);
    activate_backup(&paths, staged).unwrap();
    let next = ielts_db::latest_version() + 1;
    let conn = open_connection(&DbOpenOptions::create(&active)).unwrap();
    conn.execute("INSERT INTO schema_migrations VALUES (?1,'future','2026-12-13')", [next]).unwrap();
    drop(conn);
    let locator = fs::read(paths.database_locator()).unwrap();
    assert!(matches!(AppDb::open(&paths), Err(DbError::Migration(_))));
    assert_eq!(fs::read(paths.database_locator()).unwrap(), locator);
    assert!(migrate_snapshots(&paths).is_empty());
    for (path, version) in [(active, next), (paths.v2_db_path(), 9)] {
        let conn = open_connection(&DbOpenOptions::read_only(path)).unwrap();
        assert_eq!(ielts_db::current_version(&conn).unwrap(), version);
        assert!(ielts_db::get_setting(&conn, "app", "recovery-fixture").unwrap().is_some());
    }
}

#[test]
fn without_a_snapshot_a_shipped_database_is_not_upgraded() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    shipped_database(&paths.v2_db_path());
    // An illegal snapshot directory: layout succeeds, the snapshot does not.
    let blocked = dir.path().join("blocked");
    fs::write(&blocked, b"a file").unwrap();
    paths.backups = blocked;
    assert!(AppDb::open(&paths).is_err());
    let conn = open_connection(&DbOpenOptions::read_only(paths.v2_db_path())).unwrap();
    assert_eq!(ielts_db::current_version(&conn).unwrap(), 9);
}
