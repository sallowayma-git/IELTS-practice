//! Per-list review progress and request receipts.
//!
//! A study list keeps its own schedule for a word in `vocabulary_list_review`
//! (the global schedule stays in `vocabulary_review_state`). Rows reference
//! `vocabulary_items` with `ON DELETE CASCADE`, so deleting a word removes them.

use ielts_domain::vocab_sm2::DEFAULT_EASE_FACTOR;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;

use super::ReviewState;
use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

const COLUMNS: &str = "ease_factor, interval_days, repetitions, intra_cycles, correct_count, \
                       lapses, due_at, last_reviewed_at";

/// One list's review state of one word, as the vocabulary UI reads it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ListReview {
    pub list_id: String,
    pub item_id: String,
    pub review: ReviewState,
}

fn map_review(row: &Row<'_>, at: usize) -> rusqlite::Result<ReviewState> {
    let ease: Option<f64> = row.get(at)?;
    Ok(ReviewState {
        ease: ease.unwrap_or(DEFAULT_EASE_FACTOR),
        initialized: ease.is_some(),
        interval_days: row.get(at + 1)?,
        repetitions: row.get(at + 2)?,
        intra_cycles: row.get(at + 3)?,
        correct_count: row.get(at + 4)?,
        lapses: row.get(at + 5)?,
        due_at: row.get(at + 6)?,
        last_reviewed_at: row.get(at + 7)?,
    })
}

pub fn load(conn: &Connection, list_id: &str, item_id: &str) -> DbResult<Option<ReviewState>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM vocabulary_list_review WHERE list_id=?1 AND item_id=?2"),
        params![list_id, item_id],
        |row| map_review(row, 0),
    )
    .optional()
    .map_err(Into::into)
}

pub fn save(conn: &Connection, list_id: &str, item_id: &str, review: &ReviewState) -> DbResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO vocabulary_list_review (list_id, item_id, {COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(list_id, item_id) DO UPDATE SET
               ease_factor=excluded.ease_factor, interval_days=excluded.interval_days,
               repetitions=excluded.repetitions, intra_cycles=excluded.intra_cycles,
               correct_count=excluded.correct_count, lapses=excluded.lapses,
               due_at=excluded.due_at, last_reviewed_at=excluded.last_reviewed_at"
        ),
        params![
            list_id,
            item_id,
            review.initialized.then_some(review.ease),
            review.interval_days,
            review.repetitions,
            review.intra_cycles,
            review.correct_count,
            review.lapses,
            review.due_at,
            review.last_reviewed_at,
        ],
    )?;
    Ok(())
}

pub fn list_all(conn: &Connection) -> DbResult<Vec<ListReview>> {
    let mut query = conn.prepare(&format!(
        "SELECT list_id, item_id, {COLUMNS} FROM vocabulary_list_review ORDER BY list_id, item_id"
    ))?;
    let rows = query.query_map([], |row| {
        Ok(ListReview { list_id: row.get(0)?, item_id: row.get(1)?, review: map_review(row, 2)? })
    })?;
    rows.collect::<Result<_, _>>().map_err(Into::into)
}

/// Drop every word's state in one list (an explicit user path: restore or clear).
pub fn clear_list(conn: &Connection, list_id: &str) -> DbResult<()> {
    with_delete_gate(conn, || {
        conn.execute("DELETE FROM vocabulary_list_review WHERE list_id=?1", [list_id])?;
        Ok(())
    })
}

/// Drop one word's state in one list.
pub fn clear_item(conn: &Connection, list_id: &str, item_id: &str) -> DbResult<()> {
    with_delete_gate(conn, || {
        conn.execute(
            "DELETE FROM vocabulary_list_review WHERE list_id=?1 AND item_id=?2",
            [list_id, item_id],
        )?;
        Ok(())
    })
}

/// Give `item_id` a state in `to` copied from `from`, or else from its global
/// schedule when that has real progress. An existing target row is kept.
pub fn seed_from(conn: &Connection, from: &str, to: &str, item_id: &str) -> DbResult<()> {
    if load(conn, to, item_id)?.is_some() {
        return Ok(());
    }
    let copied = conn.execute(
        &format!(
            "INSERT INTO vocabulary_list_review (list_id, item_id, {COLUMNS})
             SELECT ?1, item_id, {COLUMNS} FROM vocabulary_list_review WHERE list_id=?2 AND item_id=?3"
        ),
        params![to, from, item_id],
    )?;
    if copied == 0 {
        conn.execute(
            "INSERT INTO vocabulary_list_review
                (list_id, item_id, ease_factor, interval_days, repetitions, intra_cycles,
                 correct_count, lapses, due_at, last_reviewed_at)
             SELECT ?1, item_id, ease_factor, interval_days, repetitions, intra_cycles,
                    correct_count, lapses, due_at, last_reviewed_at
             FROM vocabulary_review_state
             WHERE item_id=?2 AND (ease_factor IS NOT NULL OR last_reviewed_at IS NOT NULL)",
            params![to, item_id],
        )?;
    }
    Ok(())
}

/// A stored answer to one idempotent review request.
pub struct Receipt {
    pub signature: Value,
    pub review: Option<ReviewState>,
}

pub fn receipt(conn: &Connection, request_id: &str) -> DbResult<Option<Receipt>> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT signature_json, review_json FROM vocabulary_review_receipts WHERE request_id=?1",
            [request_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let parse = |error: serde_json::Error| DbError::Validation(error.to_string());
    row.map(|(signature, review)| {
        Ok(Receipt {
            signature: serde_json::from_str(&signature).map_err(parse)?,
            review: serde_json::from_str(&review).map_err(parse)?,
        })
    })
    .transpose()
}

pub fn save_receipt(
    conn: &Connection,
    request_id: &str,
    item_id: &str,
    signature: &Value,
    review: Option<&ReviewState>,
) -> DbResult<()> {
    let review = serde_json::to_string(&review).map_err(|error| DbError::Message(error.to_string()))?;
    conn.execute(
        "INSERT INTO vocabulary_review_receipts (request_id, item_id, signature_json, review_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![request_id, item_id, signature.to_string(), review, chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}
