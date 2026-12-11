use std::collections::HashSet;

use rusqlite::{Connection, TransactionBehavior};

use crate::sqlite::{DbError, DbResult};

const BASELINE_VERSION: i64 = 9;
const BASELINE_SQL: &str = include_str!("../../migrations/0001_baseline.sql");

pub fn current_version(conn: &Connection) -> DbResult<i64> {
    let has_version_table: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'schema_migrations')",
        [],
        |row| row.get(0),
    )?;
    if !has_version_table {
        return Ok(0);
    }
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?)
}

pub fn latest_version() -> i64 {
    BASELINE_VERSION
}

/// Validate the schema marker without writing, even when the file is old.
pub fn needs_initial_schema(conn: &Connection) -> DbResult<bool> {
    let version = current_version(conn)?;
    if version == BASELINE_VERSION {
        check_current_tables(conn)?;
        return Ok(false);
    }
    if version > BASELINE_VERSION {
        return Err(DbError::Migration(format!(
            "database schema version {version} is newer than this build ({BASELINE_VERSION})"
        )));
    }
    if version != 0 {
        return Err(DbError::Migration(format!(
            "database schema version {version} predates the initial schema ({BASELINE_VERSION})"
        )));
    }
    let has_objects: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name <> 'schema_migrations' AND name NOT GLOB 'sqlite_*')",
        [],
        |row| row.get(0),
    )?;
    if has_objects {
        return Err(DbError::Migration(
            "database contains data but has no supported schema marker".into(),
        ));
    }
    Ok(true)
}

fn check_current_tables(conn: &Connection) -> DbResult<()> {
    let mut query = conn.prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")?;
    let names = query
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<HashSet<_>, _>>()?;
    let required = crate::backup::CANONICAL_TABLES.iter().copied().chain([
        "delete_gate",
        "skill_catalog",
        "learning_ledger_epoch",
        "recall_fts",
    ]);
    if let Some(missing) = required.into_iter().find(|name| !names.contains(*name)) {
        return Err(DbError::Validation(format!(
            "current database schema is missing table {missing}"
        )));
    }
    Ok(())
}

/// Initialize an empty SQLite database in a single transaction.
pub fn initialize_schema(conn: &mut Connection) -> DbResult<Vec<i64>> {
    if !needs_initial_schema(conn)? {
        return Ok(Vec::new());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !needs_initial_schema(&tx)? {
        return Ok(Vec::new());
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;
    tx.execute_batch(BASELINE_SQL)?;
    tx.execute(
        "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, 'baseline', ?2)",
        rusqlite::params![BASELINE_VERSION, chrono::Utc::now().to_rfc3339()],
    )?;
    tx.commit()?;
    Ok(vec![BASELINE_VERSION])
}

pub use initialize_schema as migrate;

pub fn open_and_migrate(path: impl AsRef<std::path::Path>) -> DbResult<Connection> {
    let mut conn = crate::sqlite::open_connection(&crate::sqlite::DbOpenOptions::create(
        path.as_ref().to_path_buf(),
    ))?;
    initialize_schema(&mut conn)?;
    Ok(conn)
}
