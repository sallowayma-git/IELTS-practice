//! Cheap structural health check of a SQLite file (`PRAGMA quick_check`).
//!
//! Used at startup (before anything is written) and to vet every snapshot, so
//! a damaged database is never migrated, snapshotted or rotated over good copies.

use rusqlite::{ffi::ErrorCode, Connection};

use crate::sqlite::{DbError, DbResult};

/// `None` when the database is structurally sound, otherwise a short detail.
/// Corruption reported as an error by SQLite itself (a file that is not a
/// database, a malformed page) counts as damage, not as a failure to check.
pub fn quick_check(conn: &Connection) -> DbResult<Option<String>> {
    let rows = conn.prepare("PRAGMA quick_check").and_then(|mut stmt| {
        stmt.query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    });
    match rows {
        Ok(rows) if rows == ["ok"] => Ok(None),
        Ok(rows) => Ok(Some(rows.into_iter().take(5).collect::<Vec<_>>().join("; "))),
        Err(error) => {
            let error = DbError::Sqlite(error);
            if is_corruption(&error) {
                Ok(Some(error.to_string()))
            } else {
                Err(error)
            }
        }
    }
}

/// [`quick_check`] for a file that must be sound to go on.
pub fn check_integrity(conn: &Connection) -> DbResult<()> {
    match quick_check(conn)? {
        Some(detail) => Err(DbError::Validation(detail)),
        None => Ok(()),
    }
}

/// SQLite said the file is damaged or is not a database at all.
pub fn is_corruption(error: &DbError) -> bool {
    matches!(
        error,
        DbError::Sqlite(rusqlite::Error::SqliteFailure(failure, _))
            if matches!(failure.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_is_sound_and_a_garbage_file_is_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = Connection::open(dir.path().join("fresh.db")).unwrap();
        assert_eq!(quick_check(&fresh).unwrap(), None);

        let path = dir.path().join("garbage.db");
        std::fs::write(&path, vec![0x42u8; 8192]).unwrap();
        let garbage = Connection::open(&path).unwrap();
        assert!(quick_check(&garbage).unwrap().is_some());
    }
}
