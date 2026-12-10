//! Words the learner marked as known (标熟). They leave the dictation mistake book.

use rusqlite::{params, Connection, Transaction, TransactionBehavior};

use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

const MAX_IDS: usize = 5000;

fn invalid(what: &str) -> DbError {
    DbError::Validation(format!("invalid dictation known request: {what}"))
}

fn ensure_items_exist(conn: &Connection, item_ids: &[String]) -> DbResult<()> {
    let mut exists = conn.prepare("SELECT 1 FROM vocabulary_items WHERE id = ?1")?;
    for id in item_ids {
        if !exists.exists([id])? {
            return Err(invalid("unknown vocabulary item"));
        }
    }
    Ok(())
}

fn write_one(conn: &Connection, id: &str, known: bool) -> DbResult<()> {
    if known {
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        conn.execute(
            "INSERT OR IGNORE INTO vocabulary_dictation_known (item_id, marked_at) VALUES (?1, ?2)",
            params![id, now],
        )?;
    } else {
        conn.execute("DELETE FROM vocabulary_dictation_known WHERE item_id = ?1", [id])?;
    }
    Ok(())
}

/// Mark (`known`) or unmark every listed word; unknown IDs reject the whole call.
pub fn set_vocab_dictation_known(conn: &Connection, item_ids: &[String], known: bool) -> DbResult<()> {
    if item_ids.len() > MAX_IDS {
        return Err(invalid("too many items"));
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_items_exist(&tx, item_ids)?;
    for id in item_ids {
        write_one(&tx, id, known)?;
    }
    tx.commit()?;
    Ok(())
}

pub fn list_vocab_dictation_known_ids(conn: &Connection) -> DbResult<Vec<String>> {
    let mut query = conn.prepare("SELECT item_id FROM vocabulary_dictation_known ORDER BY marked_at, item_id")?;
    let ids = query.query_map([], |row| row.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// Delete words from the dictation mistake book. Misses up to now stop
/// counting; a later miss reopens the word. With `also_remove_from_review` the
/// word's global review state is deleted too, so it leaves the due queue and
/// starts over as a new word. Unknown IDs reject the whole call.
pub fn dismiss_vocab_dictation_mistakes(
    conn: &Connection,
    item_ids: &[String],
    also_remove_from_review: bool,
) -> DbResult<()> {
    if item_ids.len() > MAX_IDS {
        return Err(invalid("too many items"));
    }
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_items_exist(&tx, item_ids)?;
    for id in item_ids {
        tx.execute(
            "INSERT INTO vocabulary_dictation_dismissals (item_id, dismissed_at) VALUES (?1, ?2)
             ON CONFLICT(item_id) DO UPDATE SET dismissed_at = excluded.dismissed_at",
            params![id, now],
        )?;
    }
    if also_remove_from_review {
        remove_global_review_state(&tx, item_ids)?;
    }
    tx.commit()?;
    Ok(())
}

fn remove_global_review_state(conn: &Connection, item_ids: &[String]) -> DbResult<()> {
    with_delete_gate(conn, || {
        for id in item_ids {
            conn.execute(
                "DELETE FROM vocabulary_review_state WHERE item_id = ?1 AND list_id = ''",
                [id],
            )?;
        }
        Ok(())
    })
}
