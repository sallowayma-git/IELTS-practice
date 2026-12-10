//! User feedback attached to an immutable, evaluated writing submission.

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::sqlite::{DbError, DbResult};

const MAX_TEXT_BYTES: usize = 65_536;
const COLUMNS: &str =
    "id, attempt_id, kind, body, anchor_start, anchor_end, created_at, updated_at, revision";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritingFeedbackEntryKind {
    Note,
    Revision,
}

impl WritingFeedbackEntryKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Revision => "revision",
        }
    }

    fn from_str(kind: &str) -> Option<Self> {
        match kind {
            "note" => Some(Self::Note),
            "revision" => Some(Self::Revision),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingFeedbackAnchor {
    /// Half-open UTF-16 offsets in the original submission.
    pub start: u32,
    pub end: u32,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingFeedbackEntry {
    pub id: String,
    pub attempt_id: String,
    pub kind: WritingFeedbackEntryKind,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<WritingFeedbackAnchor>,
    pub created_at: String,
    pub updated_at: String,
    pub revision: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveWritingFeedbackEntry {
    pub id: String,
    pub attempt_id: String,
    pub kind: WritingFeedbackEntryKind,
    pub body: String,
    pub anchor: Option<WritingFeedbackAnchor>,
    pub expected_revision: Option<u32>,
}

fn invalid(message: &str) -> DbError {
    DbError::Validation(message.to_owned())
}

fn validate_entry_id(id: &str) -> DbResult<()> {
    if Uuid::parse_str(id).is_ok_and(|uuid| uuid.hyphenated().to_string() == id) {
        Ok(())
    } else {
        Err(invalid("笔记或修订编号无效。"))
    }
}

fn essay(conn: &Connection, attempt_id: &str) -> DbResult<String> {
    let original: Option<String> = conn
        .query_row(
            "SELECT a.content_text FROM attempts a
             WHERE a.id = ?1 AND a.activity = 'writing' AND a.content_text IS NOT NULL
               AND EXISTS (
                 SELECT 1 FROM writing_evaluations e
                 WHERE e.attempt_id = a.id AND e.status IN ('completed', 'degraded')
                   AND e.completed_at IS NOT NULL AND json_valid(e.result_json)
               )",
            [attempt_id],
            |row| row.get(0),
        )
        .optional()?;
    original
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| invalid("这条记录没有可引用的已评测原文。"))
}

fn validate_content(
    original: &str,
    kind: WritingFeedbackEntryKind,
    body: &str,
    anchor: Option<&WritingFeedbackAnchor>,
) -> DbResult<()> {
    if body.trim().is_empty() || body.len() > MAX_TEXT_BYTES || body.contains('\0') {
        return Err(invalid("内容须非空且不超过 64 KiB（UTF-8）。"));
    }
    let Some(anchor) = anchor else {
        return Ok(());
    };
    if kind == WritingFeedbackEntryKind::Revision {
        return Err(invalid("全文修订稿不能绑定选区。"));
    }
    if anchor.quote.len() > MAX_TEXT_BYTES
        || utf16_excerpt(original, anchor.start, anchor.end) != Some(anchor.quote.as_str())
    {
        return Err(invalid("选区与提交原文不符，请重新选取文本。"));
    }
    Ok(())
}

fn utf16_excerpt(original: &str, start: u32, end: u32) -> Option<&str> {
    if start >= end {
        return None;
    }
    let mut offset = 0usize;
    let (start, end) = (start as usize, end as usize);
    let mut beginning = None;
    for (byte, character) in original.char_indices() {
        if offset == start {
            beginning = Some(byte);
        }
        if offset == end {
            return original.get(beginning?..byte);
        }
        if offset > end {
            return None;
        }
        offset += character.len_utf16();
    }
    (offset == end)
        .then(|| original.get(beginning?..))
        .flatten()
}

fn stored_anchor(
    original: &str,
    offsets: Option<(u32, u32)>,
) -> DbResult<Option<WritingFeedbackAnchor>> {
    offsets
        .map(|(start, end)| {
            let quote = utf16_excerpt(original, start, end)
                .ok_or_else(|| invalid("保存的笔记选区无效。"))?;
            Ok(WritingFeedbackAnchor {
                start,
                end,
                quote: quote.to_owned(),
            })
        })
        .transpose()
}

fn row_to_entry(row: &Row<'_>, original: &str) -> rusqlite::Result<WritingFeedbackEntry> {
    let kind = WritingFeedbackEntryKind::from_str(&row.get::<_, String>(2)?)
        .ok_or(rusqlite::Error::InvalidQuery)?;
    let offsets = match (row.get::<_, Option<u32>>(4)?, row.get::<_, Option<u32>>(5)?) {
        (Some(start), Some(end)) => Some((start, end)),
        (None, None) => None,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let anchor = stored_anchor(original, offsets).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            4,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })?;
    Ok(WritingFeedbackEntry {
        id: row.get(0)?,
        attempt_id: row.get(1)?,
        kind,
        body: row.get(3)?,
        anchor,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        revision: row.get(8)?,
    })
}

pub(crate) fn validate_saved_feedback_entry(
    original: &str,
    id: &str,
    kind: &str,
    body: &str,
    offsets: Option<(u32, u32)>,
) -> DbResult<()> {
    validate_entry_id(id)?;
    let kind = WritingFeedbackEntryKind::from_str(kind)
        .ok_or_else(|| invalid("未知的笔记或修订类型。"))?;
    let anchor = stored_anchor(original, offsets)?;
    validate_content(original, kind, body, anchor.as_ref())
}

pub fn list_writing_feedback_entries(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Vec<WritingFeedbackEntry>> {
    let original = essay(conn, attempt_id)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM writing_feedback_entries
         WHERE attempt_id = ?1 ORDER BY updated_at DESC, id"
    ))?;
    let entries = stmt.query_map([attempt_id], |row| row_to_entry(row, &original))?;
    Ok(entries.collect::<Result<_, _>>()?)
}

pub fn save_writing_feedback_entry(
    conn: &Connection,
    cmd: &SaveWritingFeedbackEntry,
) -> DbResult<WritingFeedbackEntry> {
    validate_entry_id(&cmd.id)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let original = essay(&tx, &cmd.attempt_id)?;
    validate_content(&original, cmd.kind, &cmd.body, cmd.anchor.as_ref())?;
    let previous = tx
        .query_row(
            &format!("SELECT {COLUMNS} FROM writing_feedback_entries WHERE id = ?1"),
            [&cmd.id],
            |row| row_to_entry(row, &original),
        )
        .optional()?;
    let revision = match &previous {
        Some(entry) if entry.attempt_id != cmd.attempt_id || entry.kind != cmd.kind => {
            return Err(DbError::WritingFeedbackConflict);
        }
        Some(entry) if entry.body == cmd.body && entry.anchor == cmd.anchor => {
            return Ok(entry.clone());
        }
        Some(entry) if cmd.expected_revision == Some(entry.revision) => entry
            .revision
            .checked_add(1)
            .ok_or(DbError::WritingFeedbackConflict)?,
        None if cmd.expected_revision.is_none() => 1,
        _ => return Err(DbError::WritingFeedbackConflict),
    };
    let updated_at = chrono::Utc::now().to_rfc3339();
    let created_at = previous.map_or_else(|| updated_at.clone(), |entry| entry.created_at);
    let (anchor_start, anchor_end) = cmd.anchor.as_ref().map_or((None, None), |anchor| {
        (Some(anchor.start), Some(anchor.end))
    });
    tx.execute(
        "INSERT INTO writing_feedback_entries
             (id, attempt_id, kind, body, anchor_start, anchor_end, created_at, updated_at, revision)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET body = excluded.body, anchor_start = excluded.anchor_start,
             anchor_end = excluded.anchor_end,
             updated_at = excluded.updated_at, revision = excluded.revision",
        params![
            cmd.id,
            cmd.attempt_id,
            cmd.kind.as_str(),
            cmd.body,
            anchor_start,
            anchor_end,
            created_at,
            updated_at,
            revision
        ],
    )?;
    tx.commit()?;
    Ok(WritingFeedbackEntry {
        id: cmd.id.clone(),
        attempt_id: cmd.attempt_id.clone(),
        kind: cmd.kind,
        body: cmd.body.clone(),
        anchor: cmd.anchor.clone(),
        created_at,
        updated_at,
        revision,
    })
}

pub fn delete_writing_feedback_entry(
    conn: &Connection,
    attempt_id: &str,
    entry_id: &str,
    expected_revision: u32,
) -> DbResult<bool> {
    validate_entry_id(entry_id)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let revision: Option<u32> = tx
        .query_row(
            "SELECT revision FROM writing_feedback_entries WHERE id = ?1 AND attempt_id = ?2",
            params![entry_id, attempt_id],
            |row| row.get(0),
        )
        .optional()?;
    match revision {
        None => return Ok(false),
        Some(value) if value != expected_revision => return Err(DbError::WritingFeedbackConflict),
        Some(_) => {}
    }
    tx.execute(
        "DELETE FROM writing_feedback_entries WHERE id = ?1 AND attempt_id = ?2",
        params![entry_id, attempt_id],
    )?;
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/writing_feedback_entries.rs"]
mod tests;
