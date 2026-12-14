use ielts_db::migrate::{
    current_version, latest_version, migrate, open_and_migrate, schema_state, SchemaState,
};
use ielts_db::sqlite::{checkpoint_wal, open_connection, DbOpenOptions};
use tempfile::tempdir;

/// Databases in the wild were created from this text; a change here would give
/// new and upgraded installs different schemas. Add a step instead.
#[test]
fn the_shipped_baseline_is_frozen() {
    use sha2::{Digest, Sha256};
    let baseline = include_str!("../migrations/0001_baseline.sql").replace("\r\n", "\n");
    assert_eq!(
        hex::encode(Sha256::digest(baseline.as_bytes())),
        "5b4d43188da5f60a6f158553a96bdc175a22d847bea43e949dd593164b22e250"
    );
}

#[test]
fn migration_applies_and_is_idempotent() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("v2.db");
    let mut conn = open_and_migrate(&db_path).expect("migrate");
    assert!(migrate(&mut conn).unwrap().is_empty());
    checkpoint_wal(&conn).expect("checkpoint");
    assert_eq!(current_version(&conn).unwrap(), latest_version());
    assert_eq!(schema_state(&conn).unwrap(), SchemaState::Current);
}

#[test]
fn a_fresh_database_applies_the_initial_schema_once() {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("m.db"))).unwrap();
    assert_eq!(schema_state(&conn).unwrap(), SchemaState::Empty);
    let applied = migrate(&mut conn).unwrap();
    assert_eq!(applied, [9, 10, 11]);
    assert!(migrate(&mut conn).unwrap().is_empty());
}

#[test]
fn a_database_from_a_newer_build_is_refused() {
    let dir = tempdir().unwrap();
    let mut conn = open_and_migrate(&dir.path().join("future.db")).unwrap();
    conn.execute(
        "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, 'future', 'now')",
        [latest_version() + 1],
    )
    .unwrap();
    let error = migrate(&mut conn).unwrap_err().to_string();
    assert!(error.contains("newer than this build"), "{error}");
}

#[test]
fn a_pre_baseline_database_is_refused_without_changing_it() {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("old.db"))).unwrap();
    assert_eq!(current_version(&conn).unwrap(), 0);
    conn.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER, name TEXT, applied_at TEXT);
         INSERT INTO schema_migrations VALUES (2, 'old-development-schema', 'now');
         CREATE TABLE writing_prompts (body TEXT);
         INSERT INTO writing_prompts VALUES ('Old development fixture');",
    )
    .unwrap();

    let error = migrate(&mut conn).unwrap_err().to_string();
    assert!(error.contains("predates the initial schema"), "{error}");
    assert!(schema_state(&conn).is_err());
    assert_eq!(current_version(&conn).unwrap(), 2);
    let body: String = conn
        .query_row("SELECT body FROM writing_prompts", [], |row| row.get(0))
        .unwrap();
    assert_eq!(body, "Old development fixture");
}

#[test]
fn a_nonempty_database_without_a_schema_marker_is_not_initialized() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE other_data (body TEXT);")
        .unwrap();
    assert!(migrate(&mut conn).is_err());
    assert_eq!(current_version(&conn).unwrap(), 0);
    let marker_count: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(marker_count, 0);
}

#[test]
fn a_current_version_number_does_not_hide_missing_tables() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    conn.execute("DROP TABLE skill_catalog", []).unwrap();
    let error = migrate(&mut conn).unwrap_err().to_string();
    assert!(error.contains("missing table skill_catalog"), "{error}");
}

#[test]
fn memory_tables_start_empty_and_refuse_deletes_outside_the_gate() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    conn.execute_batch(
        "INSERT INTO vocabulary_items (id, term, normalized_term, created_at, updated_at) VALUES ('w', 'w', 'w', 'now', 'now');
         INSERT INTO practice_assets (id, activity, source_kind, title, schema_version, fingerprint, created_at, updated_at)
           VALUES ('a', 'reading', 'builtin', 'A', 1, 'fp', 'now', 'now');",
    )
    .unwrap();
    for table in ["vocabulary_memory", "practice_review_ratings"] {
        let rows: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap();
        assert_eq!(rows, 0, "{table}");
    }
    conn.execute_batch(
        "INSERT INTO vocabulary_memory (item_id, stability, difficulty, interval_days, due_at, last_reviewed_at, last_grade)
           VALUES ('w', 2.0, 5.0, 2, '2026-12-03T00:00:00Z', '2026-12-01T00:00:00Z', 2);
         INSERT INTO practice_review_ratings (asset_id, rated_day, grade, rated_at) VALUES ('a', '2026-12-01', 2, '2026-12-01T00:00:00Z');",
    )
    .unwrap();
    for delete in ["DELETE FROM vocabulary_memory", "DELETE FROM practice_review_ratings"] {
        let error = conn.execute(delete, []).unwrap_err().to_string();
        assert!(error.contains("delete_gate"), "{error}");
    }
}
