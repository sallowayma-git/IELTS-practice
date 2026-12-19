//! The answer rows always contain the live values. One optional, attempt-owned
//! checkpoint keeps each committed value while its replacement is being
//! edited. Completion retains only the counting convention for ledger rebuilds.
use std::collections::BTreeMap;

use ielts_domain::dto::AttemptRecord;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::reading::{fingerprint_payload, ReadingQuestionProgress};
use crate::sqlite::{DbError, DbResult};

pub(crate) const ROUND_VERSION: u8 = 2;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimelineState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_count_version: Option<u8>,
    // Two devices can leave different fields mid-edit on the same draft.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) editing: BTreeMap<String, TextEdit>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TextEdit {
    from: String,
    pub(crate) current_hash: String,
}

impl TimelineState {
    pub(crate) fn is_empty(&self) -> bool {
        self.change_count_version.is_none() && self.editing.is_empty()
    }
}

fn version(rows: &[ReadingQuestionProgress]) -> Option<u8> {
    (!rows.is_empty() && rows.iter().all(|row| row.change_count_version == Some(ROUND_VERSION)))
        .then_some(ROUND_VERSION)
}

// A separate scope keeps existing submit receipts and the fixed sync row layout
// unchanged. The attempt FK owns cleanup, including explicit history deletion.
pub(crate) fn write(conn: &Connection, id: &str, state: TimelineState) -> DbResult<usize> {
    if state.is_empty() {
        return Ok(conn.execute(
            "DELETE FROM attempt_idempotency WHERE scope='practice.timeline' AND idempotency_key=?1",
            [id],
        )?);
    }
    let data = serde_json::to_string(&state).map_err(|e| DbError::Message(e.to_string()))?;
    Ok(conn.execute(
        "INSERT INTO attempt_idempotency(scope,idempotency_key,attempt_id,response_json,created_at)
         VALUES ('practice.timeline',?1,?1,?2,?3)
         ON CONFLICT(scope,idempotency_key) DO UPDATE SET response_json=excluded.response_json
         WHERE attempt_idempotency.response_json IS NOT excluded.response_json",
        params![id, data, chrono::Utc::now().to_rfc3339()],
    )?)
}

pub(crate) fn read(conn: &Connection, id: &str) -> DbResult<Option<TimelineState>> {
    let raw: Option<String> = conn.query_row(
        "SELECT response_json FROM attempt_idempotency
         WHERE scope='practice.timeline' AND idempotency_key=?1 AND attempt_id=?1",
        [id], |row| row.get(0),
    ).optional()?;
    Ok(raw.and_then(|s| serde_json::from_str::<TimelineState>(&s).ok()))
}

pub(crate) fn ledger_version(conn: &Connection, id: &str) -> DbResult<Option<u8>> {
    let by_round: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM learning_events WHERE attempt_id=?1
         AND event_type IN ('attempt_completed','reading_question_outcome','listening_question_outcome')
         AND json_extract(CASE WHEN json_valid(payload_json) THEN payload_json END,
                          '$.changeCountVersion')=?2)",
        params![id, ROUND_VERSION], |row| row.get(0),
    )?;
    Ok(by_round.then_some(ROUND_VERSION))
}

/// Remote submissions carry their original events. Retire any pending local
/// edits and keep the version recoverable even after a full ledger rebuild.
pub(crate) fn adopt_submission(conn: &Connection, id: &str) -> DbResult<()> {
    let change_count_version = ledger_version(conn, id)?;
    write(conn, id, TimelineState { change_count_version, editing: BTreeMap::new() })?;
    Ok(())
}

pub(crate) fn load(conn: &Connection, attempt: &AttemptRecord) -> DbResult<Option<TimelineState>> {
    let Some(mut state) = read(conn, &attempt.id)? else { return Ok(None) };
    // A newer draft adopted from another device owns its answer, even when
    // this machine still has a checkpoint from an interrupted local edit.
    state.editing.retain(|qid, edit| attempt.answers.iter().any(|a| {
        &a.question_id == qid && fingerprint_payload(&a.answer) == edit.current_hash
    }));
    Ok((!state.is_empty()).then_some(state))
}

pub(crate) fn save_draft(
    conn: &Connection,
    attempt: &AttemptRecord,
    rows: &[ReadingQuestionProgress],
) -> DbResult<()> {
    let editing = rows.iter().filter_map(|row| {
        let from = row.editing_from.as_ref()?;
        let question = crate::reading::normalize_question_id(&row.question_id);
        let answer = attempt.answers.iter().find(|a| a.question_id == question)?;
        Some((question, TextEdit {
            from: from.clone(),
            current_hash: fingerprint_payload(&answer.answer),
        }))
    }).collect();
    let state = TimelineState { change_count_version: version(rows), editing };
    if write(conn, &attempt.id, state)? > 0 {
        // A paused draft can confirm an edit without changing the answer row.
        // Let the same catalog trigger notice it, leaving duplicate saves alone.
        conn.execute("UPDATE attempts SET updated_at=?1 WHERE id=?2",
            params![chrono::Utc::now().to_rfc3339(), attempt.id])?;
    }
    Ok(())
}

/// An official receipt may finish the original ID while later answers are
/// retained under a new draft ID. Copy only the timeline for those answers.
pub fn recover_draft(
    conn: &Connection,
    previous_id: &str,
    recovered: &AttemptRecord,
    progress: Option<&[ReadingQuestionProgress]>,
) -> DbResult<()> {
    if let Some(rows) = progress {
        return save_draft(conn, recovered, rows);
    }
    let Some(state) = read(conn, previous_id)? else { return Ok(()) };
    write(conn, &recovered.id, state)?;
    Ok(())
}

pub(super) fn finish(
    conn: &Connection,
    attempt: &AttemptRecord,
    rows: Option<&[ReadingQuestionProgress]>,
) -> DbResult<()> {
    let change_count_version = match rows {
        Some(rows) => version(rows),
        None => load(conn, attempt)?.and_then(|state| state.change_count_version),
    };
    write(conn, &attempt.id, TimelineState { change_count_version, editing: BTreeMap::new() })?;
    Ok(())
}

/// Whole-paper submit can include an earlier passage that never remounted.
pub(crate) fn for_submission(
    conn: &Connection,
    draft: &AttemptRecord,
) -> DbResult<Vec<ReadingQuestionProgress>> {
    let state = load(conn, draft)?.unwrap_or_default();
    let now = chrono::Utc::now().to_rfc3339();
    Ok(draft.answers.iter().map(|a| {
        let text = a.answer.as_str().unwrap_or_default().trim();
        let changed = state.editing.get(&a.question_id).filter(|edit| text != edit.from.as_str());
        let revised = changed.is_some_and(|edit| !edit.from.is_empty());
        ReadingQuestionProgress {
            question_id: a.question_id.clone(),
            change_count: a.change_count.saturating_add(u32::from(revised)),
            change_count_version: state.change_count_version,
            editing_from: None,
            visit_count: a.visit_count,
            elapsed_ms: a.elapsed_ms,
            answered_at: if changed.is_some() && !text.is_empty() {
                Some(now.clone())
            } else {
                a.answered_at.clone()
            },
        }
    }).collect())
}
