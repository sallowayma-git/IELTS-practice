use std::collections::HashSet;

use rusqlite::{Connection, TransactionBehavior};

use crate::sqlite::{DbError, DbResult};

/// One schema version. Shipped steps are frozen: a schema change is a new step.
struct Step {
    version: i64,
    name: &'static str,
    schema: &'static str,
    /// Fills this step's tables from the rows of the version before it. Also run
    /// when a backup of that version is restored, so both paths agree.
    carry: fn(&Connection) -> DbResult<()>,
    /// Backed-up tables that first exist in this version.
    tables: &'static [&'static str],
}

/// Ascending. A new database runs every step; a shipped one runs what it lacks.
const STEPS: &[Step] = &[
    Step {
        version: 9,
        name: "baseline",
        schema: include_str!("../../migrations/0001_baseline.sql"),
        carry: |_| Ok(()),
        tables: &[],
    },
    Step {
        version: 10,
        name: "checklist",
        schema: include_str!("../../migrations/0002_checklist.sql"),
        carry: carry_daily_plans,
        tables: &["checklist_lists", "checklist_tasks"],
    },
];

fn carry_daily_plans(conn: &Connection) -> DbResult<()> {
    conn.execute_batch(include_str!("../../migrations/0002_checklist_carry.sql"))?;
    crate::checklist::restore_daily_receipts(conn)
}

/// What opening a database would have to do to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaState {
    Empty,
    /// A shipped version that [`initialize_schema`] upgrades in place.
    Upgradable(i64),
    Current,
}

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
    STEPS[STEPS.len() - 1].version
}

/// The first schema version that reached users.
pub fn oldest_supported_version() -> i64 {
    STEPS[0].version
}

pub(crate) fn is_supported_version(version: i64) -> bool {
    STEPS.iter().any(|step| step.version == version)
}

/// Backed-up tables that exist in a database of `version`, parents first.
pub(crate) fn canonical_tables(version: i64) -> impl Iterator<Item = &'static str> {
    crate::backup::CANONICAL_TABLES
        .iter()
        .copied()
        .filter(move |table| {
            !STEPS
                .iter()
                .any(|step| step.version > version && step.tables.contains(table))
        })
}

/// Fill the tables newer than `version` from rows of that version.
pub(crate) fn carry_rows_from(conn: &Connection, version: i64) -> DbResult<()> {
    for step in STEPS.iter().filter(|step| step.version > version) {
        (step.carry)(conn)?;
    }
    Ok(())
}

/// Classify the schema marker without writing, even when the file is old.
pub fn schema_state(conn: &Connection) -> DbResult<SchemaState> {
    let version = current_version(conn)?;
    if is_supported_version(version) {
        check_tables(conn, version)?;
        return Ok(if version == latest_version() {
            SchemaState::Current
        } else {
            SchemaState::Upgradable(version)
        });
    }
    if version > latest_version() {
        return Err(DbError::Migration(format!(
            "database schema version {version} is newer than this build ({})",
            latest_version()
        )));
    }
    if version != 0 {
        return Err(DbError::Migration(format!(
            "database schema version {version} predates the initial schema ({})",
            oldest_supported_version()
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
    Ok(SchemaState::Empty)
}

fn check_tables(conn: &Connection, version: i64) -> DbResult<()> {
    let mut query = conn.prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")?;
    let names = query
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<HashSet<_>, _>>()?;
    let mut required = canonical_tables(version).chain([
        "delete_gate",
        "skill_catalog",
        "learning_ledger_epoch",
        "recall_fts",
    ]);
    if let Some(missing) = required.find(|name| !names.contains(*name)) {
        return Err(DbError::Validation(format!(
            "current database schema is missing table {missing}"
        )));
    }
    Ok(())
}

/// Bring a database to the latest schema and return the versions applied. All
/// missing steps share one transaction: the file is either fully upgraded or
/// exactly what it was. The caller snapshots an existing database first.
pub fn initialize_schema(conn: &mut Connection) -> DbResult<Vec<i64>> {
    if schema_state(conn)? == SchemaState::Current {
        return Ok(Vec::new());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Re-read under the write lock: another process may have finished the work.
    let version = match schema_state(&tx)? {
        SchemaState::Current => return Ok(Vec::new()),
        SchemaState::Upgradable(version) => version,
        SchemaState::Empty => 0,
    };
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;
    let mut applied = Vec::new();
    for step in STEPS.iter().filter(|step| step.version > version) {
        tx.execute_batch(step.schema)?;
        (step.carry)(&tx)?;
        tx.execute(
            "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![step.version, step.name, chrono::Utc::now().to_rfc3339()],
        )?;
        applied.push(step.version);
    }
    tx.commit()?;
    Ok(applied)
}

pub use initialize_schema as migrate;

pub fn open_and_migrate(path: impl AsRef<std::path::Path>) -> DbResult<Connection> {
    let mut conn = crate::sqlite::open_connection(&crate::sqlite::DbOpenOptions::create(
        path.as_ref().to_path_buf(),
    ))?;
    initialize_schema(&mut conn)?;
    Ok(conn)
}
