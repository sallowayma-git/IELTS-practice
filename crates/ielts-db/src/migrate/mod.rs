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
            include_str!("../../migrations/0003_sync_revisions.sql"),
            include_str!("../../migrations/0003_sync_layout.sql"),
            include_str!("../../migrations/0003_sync_triggers.sql"),
            include_str!("../../migrations/0003_storage.sql")
        ),
        carry: |_| Ok(()),
        tables: &["sync_revisions", "sync_schedules", "sync_focus", "receipt_pools", "chart_files"],
    },
    Step {
        version: 12,
        name: "practice_sets",
        schema: include_str!("../../migrations/0004_practice_sets.sql"),
        carry: |_| Ok(()),
        tables: &[
            "authored_exams",
            "authored_versions",
            "practice_sets",
            "practice_set_items",
            "practice_set_sessions",
            "practice_set_session_items",
        ],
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

/// Development builds left three earlier structures at version 11: the two
/// below and layout 2, which lacks only the storage tables. Opening such a
/// database brings it to the final one.
const LAYOUT_PREVIEW: i64 = 0; // just the two local sync tables
const LAYOUT_LOCAL_IDS: i64 = 1; // all sync tables, words named by local id, no marker
const LAYOUT_FINAL: i64 = 3;
/// Created by schema 11, absent from every other layout.
pub(crate) const STORAGE_TABLES: &[&str] = &["receipt_pools", "chart_files"];

/// The sync layout changed during development of schema 11.
fn layout_of(conn: &Connection, version: i64) -> DbResult<i64> {
    if version != 11 {
        return Ok(LAYOUT_FINAL);
    }
    if early_sync_preview(conn)? {
        return Ok(LAYOUT_PREVIEW);
    }
    if !has_layout(conn)? {
        return Ok(LAYOUT_LOCAL_IDS);
    }
    Ok(conn.query_row("SELECT layout FROM sync_layout", [], |row| row.get(0))?)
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

fn has_layout(conn: &Connection) -> DbResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='sync_layout')",
        [],
        |row| row.get(0),
    )?)
}

// The first development build of schema 12 called the end time completed_at
// and did not yet enforce a single owner per attempt. Never treat a missing
// column in an unrelated layout as this preview.
fn practice_set_preview(conn: &Connection) -> DbResult<bool> {
    Ok(conn.query_row(
        "SELECT group_concat(name, ',') = 'id,set_id,title,status,started_at,completed_at'
         FROM (SELECT name FROM pragma_table_info('practice_set_sessions') ORDER BY cid)",
        [],
        |row| row.get(0),
    )?)
}

/// Classify the schema marker without writing, even when the file is old.
pub fn schema_state(conn: &Connection) -> DbResult<SchemaState> {
    let version = current_version(conn)?;
    if version > latest_version() {
        return Err(newer(version));
    }
    if is_supported_version(version) {
        let layout = layout_of(conn, version)?;
        if layout > LAYOUT_FINAL {
            return Err(newer(version));
        }
        check_tables(conn, version, layout)?;
        let current = version == latest_version() && layout == LAYOUT_FINAL
            && !(version == 12 && practice_set_preview(conn)?);
        return Ok(if current { SchemaState::Current } else { SchemaState::Upgradable(version) });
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

fn newer(version: i64) -> DbError {
    DbError::Migration(format!(
        "database schema version {version} is newer than this build ({})",
        latest_version()
    ))
}

fn check_tables(conn: &Connection, version: i64, layout: i64) -> DbResult<()> {
    let mut query = conn.prepare("SELECT name FROM sqlite_schema WHERE type = 'table'")?;
    let names = query
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<HashSet<_>, _>>()?;
    let mut required = canonical_tables(if layout == LAYOUT_PREVIEW { 10 } else { version })
        .filter(|table| layout == LAYOUT_FINAL || !STORAGE_TABLES.contains(table))
        .chain([
        "delete_gate",
        "skill_catalog",
        "learning_ledger_epoch",
        "recall_fts",
    ]);
    let local = ["sync_binding", "sync_changes", "sync_origins", "sync_grants"];
    let missing = required.find(|name| !names.contains(*name)).or_else(|| {
        local.into_iter().find(|name| layout != LAYOUT_PREVIEW && version >= 11 && !names.contains(*name))
    });
    if let Some(missing) = missing {
        return Err(DbError::Validation(format!(
            "current database schema is missing table {missing}"
        )));
    }
    Ok(())
}

/// Bring a development build of schema 11 to the final structure without
/// touching a learning row. Only a database that named words by local id
/// pairs again: what it agreed with other devices means nothing now.
fn upgrade_development_layout(tx: &Connection) -> DbResult<()> {
    match layout_of(tx, 11)? {
        LAYOUT_PREVIEW => add_sync_tables(tx)?,
        LAYOUT_LOCAL_IDS => rekey_words(tx)?,
        _ => {
            // Layout 2: only the marker and the storage tables are missing.
            tx.execute("UPDATE sync_layout SET layout=?1", [LAYOUT_FINAL])?;
        }
    }
    tx.execute_batch(include_str!("../../migrations/0003_storage.sql"))?;
    Ok(())
}

fn add_sync_tables(tx: &Connection) -> DbResult<()> {
    tx.execute_batch(concat!(
        include_str!("../../migrations/0003_sync_revisions.sql"),
        include_str!("../../migrations/0003_sync_layout.sql"),
        include_str!("../../migrations/0003_sync_triggers.sql")
    ))?;
    Ok(())
}

fn rekey_words(tx: &Connection) -> DbResult<()> {
    crate::device_sync::drop_triggers(tx)?;
    tx.execute_batch(
        "DROP INDEX IF EXISTS sync_one_head; DROP INDEX IF EXISTS sync_review_queue;
         ALTER TABLE sync_revisions RENAME TO sync_revisions_old;",
    )?;
    tx.execute_batch(include_str!("../../migrations/0003_sync_layout.sql"))?;
    // Copies, forget markers, removal requests and read-only AI archives stay.
    // Copies of words and vocabulary settings name words by local id, which
    // means nothing now; the pre-migrate backup still has them.
    tx.execute_batch(
        "INSERT INTO sync_revisions SELECT * FROM sync_revisions_old
           WHERE (state IN ('kept','forget','request','archive') OR (state='head' AND object_key LIKE 'v:ai%'))
             AND NOT (state='kept' AND (object_key LIKE 'v:word%' OR object_key LIKE 'v:schedule:%' OR object_key LIKE 'v:note:%vocabulary%'));
         DROP TABLE sync_revisions_old;
         DELETE FROM sync_binding; DELETE FROM sync_changes; DELETE FROM sync_grants; DELETE FROM sync_origins;",
    )?;
    tx.execute_batch(include_str!("../../migrations/0003_sync_triggers.sql"))?;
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
    if version == 11 && layout_of(&tx, 11)? != LAYOUT_FINAL {
        upgrade_development_layout(&tx)?;
    }
    if version == 12 && practice_set_preview(&tx)? {
        tx.execute_batch(
            "ALTER TABLE practice_set_sessions RENAME COLUMN completed_at TO ended_at;
             CREATE UNIQUE INDEX idx_practice_set_session_items_attempt
               ON practice_set_session_items(attempt_id) WHERE attempt_id IS NOT NULL;",
        )?;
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
