use ielts_db::migrate::{
    current_version, has_pending_migrations, latest_version, migrate, open_and_migrate,
    verify_idempotent,
};
use ielts_db::sqlite::{checkpoint_wal, open_connection, DbOpenOptions};
use tempfile::tempdir;

#[test]
fn migration_applies_and_is_idempotent() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("v2.db");
    let mut conn = open_and_migrate(&db_path).expect("migrate");
    verify_idempotent(&mut conn).expect("idempotent");
    checkpoint_wal(&conn).expect("checkpoint");
    assert_eq!(current_version(&conn).unwrap(), latest_version());
    assert!(!has_pending_migrations(&conn).unwrap());
}

#[test]
fn a_fresh_database_applies_every_version_once() {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("m.db"))).unwrap();
    let applied = migrate(&mut conn).unwrap();
    assert_eq!(applied, (1..=latest_version()).collect::<Vec<_>>());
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
