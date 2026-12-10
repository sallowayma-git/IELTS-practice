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
    let package = ielts_db::create_backup_package(&conn, "recovery-test").unwrap();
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
fn explicitly_restoring_a_schema_two_sqlite_file_preserves_both_active_writing_prompts() {
    use ielts_domain::{WRITING_TASK1_SCORING, WRITING_TASK2_SCORING};

    let dir = tempfile::tempdir().unwrap();
    let paths = crate::app::state::test_support::test_paths(dir.path());
    paths.ensure_layout().unwrap();
    let original = paths.v2_db_path();
    let mut conn = open_connection(&DbOpenOptions::create(&original)).unwrap();
    initialize_schema(&mut conn).unwrap();
    // The tables shared with schema 2 have the same columns. Restore the old
    // prompt table and remove later additions to construct the source fixture.
    conn.execute_batch(
        "DROP TRIGGER trg_writing_simulation_protect_open_attempt;
         DROP TRIGGER trg_mistake_entries_delete_attempt;
         DROP TRIGGER trg_mistake_entries_delete_remote_part;
         DROP INDEX idx_mistake_entries_attempt;
         DROP TABLE prompt_profile_items;
         DROP TABLE prompt_profiles;
         DROP TABLE vocabulary_answer_log;
         DROP TABLE writing_feedback_entries;
         DROP TABLE writing_simulations;
         CREATE TABLE writing_prompts (
             id TEXT PRIMARY KEY NOT NULL,
             task_type TEXT NOT NULL CHECK (task_type IN ('task1', 'task2')),
             version TEXT NOT NULL,
             body TEXT NOT NULL,
             is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE UNIQUE INDEX idx_writing_prompts_one_active_per_task
             ON writing_prompts(task_type) WHERE is_active = 1;
         DELETE FROM schema_migrations;
         INSERT INTO schema_migrations VALUES (1, 'baseline', '2026-12-01'),
             (2, 'writing_chart_snapshots', '2026-12-02');
         INSERT INTO attempts (id, activity, mode, status, started_at, content_text,
             schema_version, created_at, updated_at, task_type)
             VALUES ('legacy-essay', 'writing', 'freeform', 'completed', '2026-12-01',
                 'Original essay.', 2, '2026-12-01', '2026-12-02', 'task2');",
    )
    .unwrap();
    // The most recent prompt writes are deliberately left in the WAL. Keeping
    // the source open lets us compare its original WAL bytes after recovery.
    ielts_db::checkpoint_wal(&conn).unwrap();
    let task2_body = "保留作文指导\r\nKeep the original lines.";
    conn.execute(
        "INSERT INTO writing_prompts VALUES
           ('task1', 'task1', 'v1', 'Check chart details.', 1, '2026-12-01', '2026-12-02'),
           ('task2', 'task2', 'v2', ?1, 1, '2026-12-01', '2026-12-02'),
           ('archived', 'task2', 'v1', 'Old Task 2 guidance.', 0, '2026-12-01', '2026-12-01')",
        [task2_body],
    )
    .unwrap();
    let original_bytes = fs::read(&original).unwrap();
    let original_wal = original.with_extension("db-wal");
    let original_wal_bytes = fs::read(&original_wal).unwrap();
    assert!(!original_wal_bytes.is_empty());
    assert!(AppDb::open(&paths).is_err());
    let staged = stage_backup(&paths, &original).unwrap();
    assert_eq!(staged.preview.attempts, 1);
    assert!(!paths.database_locator().exists());
    assert_eq!(fs::read(&original).unwrap(), original_bytes);
    assert_eq!(fs::read(&original_wal).unwrap(), original_wal_bytes);

    let expected = paths.restored_database_path(staged.id);
    activate_backup(&paths, staged).unwrap();
    let db = AppDb::open(&paths).unwrap();
    assert!(db.writable());
    assert_eq!(db.path, expected);
    assert_eq!(fs::read(&original).unwrap(), original_bytes);
    assert_eq!(fs::read(&original_wal).unwrap(), original_wal_bytes);
    assert_eq!(
        db.with_conn(ielts_db::migrate::current_version).unwrap(),
        ielts_db::migrate::latest_version()
    );
    assert_eq!(
        db.with_conn(|conn| ielts_db::prompt_profile_item_get(conn, WRITING_TASK1_SCORING))
            .unwrap(),
        "Check chart details."
    );
    assert_eq!(
        db.with_conn(|conn| ielts_db::prompt_profile_item_get(conn, WRITING_TASK2_SCORING))
            .unwrap(),
        task2_body
    );
    let archived = db
        .with_conn(|conn| {
            Ok(conn.query_row(
                "SELECT body FROM prompt_profile_items JOIN prompt_profiles ON id = profile_id
                 WHERE is_active = 0",
                [],
                |row| row.get::<_, String>(0),
            )?)
        })
        .unwrap();
    assert_eq!(archived, "Old Task 2 guidance.");
    drop(conn);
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
