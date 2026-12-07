//! Imported source details of a word inside one study list.
//!
//! `vocabulary_list_metadata` holds the free-form fields a progress export
//! carries (frequency, source exam, spelling input...). Rows reference
//! `vocabulary_items` with `ON DELETE CASCADE`, so deleting a word removes them.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ListMetadata {
    pub list_id: String,
    pub item_id: String,
    pub metadata: Value,
}

fn parse(text: String) -> DbResult<Value> {
    serde_json::from_str(&text).map_err(|error| DbError::Validation(error.to_string()))
}

pub fn load(conn: &Connection, list_id: &str, item_id: &str) -> DbResult<Option<Value>> {
    conn.query_row(
        "SELECT metadata_json FROM vocabulary_list_metadata WHERE list_id=?1 AND item_id=?2",
        params![list_id, item_id],
        |row| row.get::<_, String>(0),
    )
    .optional()?
    .map(parse)
    .transpose()
}

pub fn save(conn: &Connection, list_id: &str, item_id: &str, metadata: &Value) -> DbResult<()> {
    conn.execute(
        "INSERT INTO vocabulary_list_metadata (list_id, item_id, metadata_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(list_id, item_id) DO UPDATE SET
           metadata_json=excluded.metadata_json, updated_at=excluded.updated_at",
        params![list_id, item_id, metadata.to_string(), chrono::Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

pub fn list_all(conn: &Connection) -> DbResult<Vec<ListMetadata>> {
    let mut query = conn.prepare(
        "SELECT list_id, item_id, metadata_json FROM vocabulary_list_metadata ORDER BY list_id, item_id",
    )?;
    let rows = query.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
    })?;
    rows.map(|row| {
        let (list_id, item_id, text) = row?;
        Ok(ListMetadata { list_id, item_id, metadata: parse(text)? })
    })
    .collect()
}

/// Drop every word's metadata in one list (an explicit user path: restore or clear).
pub fn clear_list(conn: &Connection, list_id: &str) -> DbResult<()> {
    with_delete_gate(conn, || {
        conn.execute("DELETE FROM vocabulary_list_metadata WHERE list_id=?1", [list_id])?;
        Ok(())
    })
}

/// Drop one word's metadata in one list.
pub fn clear_item(conn: &Connection, list_id: &str, item_id: &str) -> DbResult<()> {
    with_delete_gate(conn, || {
        conn.execute(
            "DELETE FROM vocabulary_list_metadata WHERE list_id=?1 AND item_id=?2",
            [list_id, item_id],
        )?;
        Ok(())
    })
}

/// Copy `item_id`'s metadata from one list to another. An existing target row is kept.
pub fn copy_missing(conn: &Connection, from: &str, to: &str, item_id: &str) -> DbResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO vocabulary_list_metadata (list_id, item_id, metadata_json, updated_at)
         SELECT ?1, item_id, metadata_json, updated_at FROM vocabulary_list_metadata
         WHERE list_id=?2 AND item_id=?3",
        params![to, from, item_id],
    )?;
    Ok(())
}
