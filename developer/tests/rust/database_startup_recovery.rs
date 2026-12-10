use super::*;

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
            "unsupported backup database schema 2; this build reads schema {}",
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
