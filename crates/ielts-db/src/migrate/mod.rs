use rusqlite::Connection;

use crate::sqlite::{DbError, DbResult};

#[derive(Debug, Clone)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
    /// Set when the migration rebuilds a table that other tables reference
    /// (DROP + RENAME). SQLite's DROP TABLE performs an implicit DELETE while
    /// foreign keys are enforced, which would cascade into the children, so the
    /// runner switches enforcement off around such a migration (the pragma is a
    /// no-op inside a transaction) and runs `PRAGMA foreign_key_check` on the
    /// named table before committing. A rebuild must also recreate the table's
    /// triggers (delete gate, ledger epoch); see 0001_baseline.sql.
    pub rebuilds: Option<&'static str>,
}

/// Every schema version, in order. Append only: a released migration is never
/// edited. Version 1 is the baseline that replaced the pre-release history.
static MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "baseline",
        sql: include_str!("../../migrations/0001_baseline.sql"),
        rebuilds: None,
    },
    Migration {
        version: 2,
        name: "writing_chart_snapshots",
        sql: include_str!("../../migrations/0002_writing_chart_snapshots.sql"),
        rebuilds: None,
    },
    Migration {
        version: 3,
        name: "vocabulary_answer_log",
        sql: include_str!("../../migrations/0003_vocabulary_answer_log.sql"),
        rebuilds: None,
    },
    Migration {
        version: 4,
        name: "mistake_book_retention",
        sql: include_str!("../../migrations/0004_mistake_book_retention.sql"),
        rebuilds: None,
    },
    Migration {
        version: 5,
        name: "vocabulary_dictation_answers",
        sql: include_str!("../../migrations/0005_vocabulary_dictation_answers.sql"),
        rebuilds: None,
    },
    Migration {
        version: 6,
        name: "writing_feedback_entries",
        sql: include_str!("../../migrations/0006_writing_feedback_entries.sql"),
        rebuilds: None,
    },
    Migration {
        version: 7,
        name: "prompt_profiles",
        sql: include_str!("../../migrations/0007_prompt_profiles.sql"),
        rebuilds: None,
    },
    Migration {
        version: 8,
        name: "writing_simulations",
        sql: include_str!("../../migrations/0008_writing_simulations.sql"),
        rebuilds: None,
    },
];

pub fn current_version(conn: &Connection) -> DbResult<i64> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;
    let version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    Ok(version)
}

/// The schema version this build migrates to.
pub fn latest_version() -> i64 {
    MIGRATIONS.last().map_or(0, |migration| migration.version)
}

/// The database's version, refusing one this build does not know: running on
/// it could silently misread or corrupt a schema written by a newer build (or
/// by a development database from before the baseline reset).
fn known_version(conn: &Connection, migrations: &[Migration]) -> DbResult<i64> {
    let version = current_version(conn)?;
    let latest = migrations.last().map_or(0, |migration| migration.version);
    if version > latest {
        return Err(DbError::Migration(format!(
            "database schema version {version} is newer than this build ({latest}); \
             delete the development database or install a newer build"
        )));
    }
    Ok(version)
}

/// Whether an existing database (version > 0) is behind this build. A brand new
/// database is not "pending": there is nothing in it to protect. Errors for a
/// database newer than this build.
pub fn has_pending_migrations(conn: &Connection) -> DbResult<bool> {
    has_pending(conn, MIGRATIONS)
}

fn has_pending(conn: &Connection, migrations: &[Migration]) -> DbResult<bool> {
    let version = known_version(conn, migrations)?;
    Ok(version > 0 && version < migrations.last().map_or(0, |m| m.version))
}

/// Apply all pending migrations inside individual transactions.
pub fn migrate(conn: &mut Connection) -> DbResult<Vec<i64>> {
    apply_pending(conn, MIGRATIONS)
}

/// Build a historical schema when verifying a versioned backup in isolation.
pub(crate) fn migrate_through(conn: &mut Connection, version: i64) -> DbResult<Vec<i64>> {
    let end = MIGRATIONS.iter().position(|entry| entry.version == version)
        .ok_or_else(|| DbError::Migration(format!("unknown database schema version {version}")))?;
    apply_pending(conn, &MIGRATIONS[..=end])
}

fn apply_pending(conn: &mut Connection, migrations: &[Migration]) -> DbResult<Vec<i64>> {
    let start = known_version(conn, migrations)?;
    let mut version = start;
    let mut applied = Vec::new();
    for migration in migrations.iter().filter(|m| m.version > start) {
        if migration.version != version + 1 {
            return Err(DbError::Migration(format!(
                "migration gap: have {version}, next {}",
                migration.version
            )));
        }
        apply(conn, migration)?;
        applied.push(migration.version);
        version = migration.version;
    }
    Ok(applied)
}

/// Like [`migrate`], but first writes a `VACUUM INTO` snapshot of an existing
/// database that is about to be migrated, into `snapshot_dir`. A migration
/// rewrites the user's file in place; if the snapshot cannot be taken the
/// migration does not run (fail closed) and the error says why.
pub fn migrate_with_snapshot(
    conn: &mut Connection,
    snapshot_dir: &std::path::Path,
) -> DbResult<Vec<i64>> {
    migrate_slice_with_snapshot(conn, snapshot_dir, MIGRATIONS)
}

fn migrate_slice_with_snapshot(
    conn: &mut Connection,
    snapshot_dir: &std::path::Path,
    migrations: &[Migration],
) -> DbResult<Vec<i64>> {
    if has_pending(conn, migrations)? {
        crate::safety::snapshot_before(conn, snapshot_dir, "migrate").map_err(|error| {
            DbError::Migration(format!(
                "could not snapshot the database before migrating it, so it was left untouched: {error}"
            ))
        })?;
    }
    apply_pending(conn, migrations)
}

fn apply(conn: &mut Connection, migration: &Migration) -> DbResult<()> {
    let Some(table) = migration.rebuilds else {
        return run_in_transaction(conn, migration);
    };
    let enforced: bool = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    conn.execute_batch("PRAGMA foreign_keys = OFF")?;
    let off: bool = conn.query_row("PRAGMA foreign_keys", [], |row| {
        row.get::<_, i64>(0).map(|v| v == 0)
    })?;
    let result = if off {
        run_in_transaction_checked(conn, migration, table)
    } else {
        Err(DbError::Migration(format!(
            "migration {} rebuilds {table} and needs foreign key enforcement off, which cannot be changed here",
            migration.version
        )))
    };
    if enforced {
        // Restore even when the migration failed: a connection must never come
        // back from a failed migration with enforcement silently disabled.
        conn.execute_batch("PRAGMA foreign_keys = ON")?;
    }
    result
}

fn run_in_transaction(conn: &mut Connection, migration: &Migration) -> DbResult<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(migration.sql)?;
    record(&tx, migration)?;
    tx.commit()?;
    Ok(())
}

/// Tables whose foreign keys reference `parent`, read from the live schema so a
/// rebuild check can never drift from the declared keys. SQLite's
/// `foreign_key_check(parent)` covers only the parent's own outgoing keys.
fn foreign_key_children(conn: &Connection, parent: &str) -> DbResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT m.name FROM sqlite_master m, pragma_foreign_key_list(m.name) f
         WHERE m.type = 'table' AND f.\"table\" = ?1 GROUP BY m.name",
    )?;
    let children = stmt
        .query_map([parent], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(children)
}

fn row_count(conn: &Connection, table: &str) -> DbResult<i64> {
    Ok(
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })?,
    )
}

fn foreign_key_violations(conn: &Connection, table: &str) -> DbResult<i64> {
    let mut stmt = conn.prepare(&format!("PRAGMA foreign_key_check({table})"))?;
    let violations = stmt.query_map([], |_| Ok(()))?.count() as i64;
    Ok(violations)
}

fn run_in_transaction_checked(
    conn: &mut Connection,
    migration: &Migration,
    table: &str,
) -> DbResult<()> {
    let tx = conn.transaction()?;
    let before = row_count(&tx, table)?;
    tx.execute_batch(migration.sql)?;
    let after = row_count(&tx, table)?;
    if before != after {
        return Err(DbError::Migration(format!(
            "migration {} changed {table} from {before} to {after} rows; nothing was changed",
            migration.version
        )));
    }
    let mut violations = foreign_key_violations(&tx, table)?;
    for child in foreign_key_children(&tx, table)? {
        violations += foreign_key_violations(&tx, &child)?;
    }
    if violations > 0 {
        return Err(DbError::Migration(format!(
            "migration {} left {violations} foreign key violation(s) around {table}; nothing was changed",
            migration.version
        )));
    }
    record(&tx, migration)?;
    tx.commit()?;
    Ok(())
}

fn record(tx: &rusqlite::Transaction<'_>, migration: &Migration) -> DbResult<()> {
    tx.execute(
        "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![
            migration.version,
            migration.name,
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    Ok(())
}

/// Re-run migrate on a fresh connection to assert idempotency.
pub fn verify_idempotent(conn: &mut Connection) -> DbResult<()> {
    let before = current_version(conn)?;
    let applied = migrate(conn)?;
    if !applied.is_empty() {
        return Err(DbError::Migration(format!(
            "expected no migrations, applied {applied:?}"
        )));
    }
    let after = current_version(conn)?;
    if before != after {
        return Err(DbError::Migration(format!(
            "version changed on idempotent verify: {before} -> {after}"
        )));
    }
    Ok(())
}

pub fn open_and_migrate(path: impl AsRef<std::path::Path>) -> DbResult<Connection> {
    let mut conn = crate::sqlite::open_connection(&crate::sqlite::DbOpenOptions::create(
        path.as_ref().to_path_buf(),
    ))?;
    migrate(&mut conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
        conn
    }

    fn follow_up() -> [Migration; 2] {
        [
            MIGRATIONS[0].clone(),
            Migration {
                version: 2,
                name: "test_follow_up",
                sql: "CREATE TABLE follow_up (id INTEGER PRIMARY KEY);",
                rebuilds: None,
            },
        ]
    }

    #[test]
    fn a_fresh_database_migrates_to_latest_and_is_idempotent() {
        let mut conn = fresh();
        let expected: Vec<_> = MIGRATIONS.iter().map(|migration| migration.version).collect();
        assert_eq!(migrate(&mut conn).unwrap(), expected);
        assert_eq!(current_version(&conn).unwrap(), latest_version());
        verify_idempotent(&mut conn).unwrap();
        assert!(!has_pending_migrations(&conn).unwrap());
    }

    include!("../../../../developer/tests/rust/writing_task1_chart_migration.rs");
    include!("../../../../developer/tests/rust/writing_prompt_profile_migration.rs");

    #[test]
    fn migration_versions_are_consecutive_from_one() {
        for (index, migration) in MIGRATIONS.iter().enumerate() {
            assert_eq!(migration.version, index as i64 + 1, "{}", migration.name);
        }
    }

    #[test]
    fn a_newer_database_is_refused_and_left_untouched() {
        let mut conn = fresh();
        migrate(&mut conn).unwrap();
        let newer = latest_version() + 1;
        conn.execute(
            "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, 'future', 'now')",
            [newer],
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        for error in [
            migrate(&mut conn).unwrap_err(),
            has_pending_migrations(&conn).unwrap_err(),
            migrate_with_snapshot(&mut conn, dir.path()).unwrap_err(),
        ] {
            assert!(matches!(error, DbError::Migration(_)));
            assert!(
                error.to_string().contains("newer than this build"),
                "{error}"
            );
            assert!(!crate::safety::is_corruption(&error));
        }
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    }

    #[test]
    fn a_pending_migration_takes_a_snapshot_first_and_a_new_database_does_not() {
        let migrations = follow_up();
        let dir = tempfile::tempdir().unwrap();

        let mut brand_new = fresh();
        assert!(!has_pending(&brand_new, &migrations).unwrap());
        migrate_slice_with_snapshot(&mut brand_new, dir.path(), &migrations).unwrap();
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());

        let mut existing = fresh();
        apply_pending(&mut existing, &migrations[..1]).unwrap();
        assert!(has_pending(&existing, &migrations).unwrap());
        let applied = migrate_slice_with_snapshot(&mut existing, dir.path(), &migrations).unwrap();
        assert_eq!(applied, vec![2]);
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_some());
        assert!(!has_pending(&existing, &migrations).unwrap());
    }

    #[test]
    fn a_failed_migration_rolls_back_and_a_gap_is_refused() {
        let mut conn = fresh();
        apply_pending(&mut conn, &MIGRATIONS[..1]).unwrap();
        let broken = Migration {
            version: 2,
            name: "broken",
            sql: "CREATE TABLE half_done (id INTEGER); SELECT * FROM missing_table;",
            rebuilds: None,
        };
        apply_pending(&mut conn, &[MIGRATIONS[0].clone(), broken]).unwrap_err();
        assert_eq!(current_version(&conn).unwrap(), 1);
        let half_done: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'half_done'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(half_done, 0);

        let skipping = Migration {
            version: 3,
            ..follow_up()[1].clone()
        };
        let error = apply_pending(&mut conn, &[MIGRATIONS[0].clone(), skipping]).unwrap_err();
        assert!(error.to_string().contains("migration gap"), "{error}");
    }

    #[test]
    fn rebuild_check_finds_foreign_key_children_from_the_schema() {
        let mut conn = fresh();
        migrate(&mut conn).unwrap();
        let children = foreign_key_children(&conn, "practice_assets").unwrap();
        assert!(children.iter().any(|t| t == "attempts"), "{children:?}");
        assert!(children.iter().any(|t| t == "writing_topics"), "{children:?}");
        assert!(foreign_key_children(&conn, "no_such_table").unwrap().is_empty());
    }
}
