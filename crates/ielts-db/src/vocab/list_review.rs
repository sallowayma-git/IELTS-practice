//! Idempotency receipts for vocabulary reviews.
//!
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::ReviewState;
use crate::sqlite::{DbError, DbResult};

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
