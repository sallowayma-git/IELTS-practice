use std::collections::HashSet;

use ielts_domain::srs::{Grade, Memory};
use rusqlite::{params, Connection, TransactionBehavior};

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
        schema: concat!(
            include_str!("../../migrations/0002_checklist.sql"),
            include_str!("../../migrations/0002_memory.sql")
        ),
        carry: carry_version_9,
        tables: &["checklist_lists", "checklist_tasks", "vocabulary_memory", "practice_review_ratings"],
    },
    Step {
        version: 11,
        name: "device_sync",
        schema: concat!(
            include_str!("../../migrations/0003_device_sync.sql"),
            include_str!("../../migrations/0003_sync_revisions.sql")
        ),
        carry: crate::device_sync::install_watchers,
        tables: &["sync_revisions", "sync_schedules", "sync_focus"],
    },
];

fn carry_version_9(conn: &Connection) -> DbResult<()> {
    conn.execute_batch(include_str!("../../migrations/0002_checklist_carry.sql"))?;
    crate::checklist::restore_daily_receipts(conn)?;
    carry_vocabulary_memory(conn)
}

/// Version 9 kept one SM-2 schedule per word and list. A word's memory is its
/// latest review in any list. The due date is kept; a reviewed word without one
/// is due at once.
fn carry_vocabulary_memory(conn: &Connection) -> DbResult<()> {
    let mut latest = conn.prepare(
        "SELECT item_id, COALESCE(ease_factor, 2.5), interval_days, repetitions, correct_count, most_lapses,
                COALESCE(due_at, last_reviewed_at), last_reviewed_at
           FROM (SELECT *, MAX(lapses) OVER (PARTITION BY item_id) AS most_lapses,
                        ROW_NUMBER() OVER (
                          PARTITION BY item_id ORDER BY julianday(last_reviewed_at) DESC, list_id DESC
                        ) AS place
                   FROM vocabulary_review_state WHERE julianday(last_reviewed_at) IS NOT NULL)
          WHERE place = 1",
    )?;
    let mut insert = conn.prepare(
        "INSERT INTO vocabulary_memory (item_id, stability, difficulty, interval_days, due_at, last_reviewed_at,
                                        last_grade, correct_count, lapses)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    let mut rows = latest.query([])?;
    while let Some(row) = rows.next()? {
        let interval: f64 = row.get(2)?;
        let memory = Memory::from_sm2(row.get(1)?, interval);
        // SM-2 did not store the grade; only a failed review leaves no repetitions.
        let grade = if row.get::<_, u32>(3)? == 0 { Grade::Forgot } else { Grade::Good };
        insert.execute(params![
            row.get::<_, String>(0)?,
            memory.stability,
            memory.difficulty,
            interval.round().max(1.0) as i64,
            row.get::<_, String>(6)?,
            row.get::<_, String>(7)?,
            u8::from(grade),
            row.get::<_, u32>(4)?,
            row.get::<_, u32>(5)?,
        ])?;
    }
    Ok(())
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

// The branch's early schema 11 had just the two local sync tables. Only
// recognize that exact layout. A partially missing release is still an error.
pub(crate) fn early_sync_preview(conn: &Connection) -> DbResult<bool> {
    Ok(conn.query_row(
        "SELECT count(*)=2 AND sum(name IN ('sync_binding','sync_changes'))=2
         FROM sqlite_schema WHERE type='table' AND name GLOB 'sync_*'",
        [], |row| row.get(0),
    )?)
}

/// Classify the schema marker without writing, even when the file is old.
pub fn schema_state(conn: &Connection) -> DbResult<SchemaState> {
    let version = current_version(conn)?;
    if is_supported_version(version) {
        if version == 11 && early_sync_preview(conn)? {
            check_tables(conn, 10)?;
            return Ok(SchemaState::Upgradable(11));
        }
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
    let local = ["sync_binding", "sync_changes", "sync_origins", "sync_grants"];
    let missing = required.find(|name| !names.contains(*name)).or_else(|| {
        local.into_iter().find(|name| version >= 11 && !names.contains(*name))
    });
    if let Some(missing) = missing {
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
    if version == 11 && early_sync_preview(&tx)? {
        tx.execute_batch(include_str!("../../migrations/0003_sync_revisions.sql"))?;
        crate::device_sync::install_watchers(&tx)?;
    }
    for step in STEPS.iter().filter(|step| step.version > version) {
        tx.execute_batch(step.schema)?;
        (step.carry)(&tx)?;
        tx.execute(
            "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![step.version, step.name, chrono::Utc::now().to_rfc3339()],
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
