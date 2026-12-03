//! Three memory layers, kept apart so one question type never leaks into another.
//!
//! - **Global** memories describe the learner in general (`scope = 'global'`).
//! - **Activity** memories describe one activity, e.g. reading
//!   (`scope = 'activity:reading'`, `subject_key` NULL). The thread-frozen
//!   learner profile in [`crate::system_context`] carries these two layers.
//! - **Question-type** memories describe one question type inside an activity,
//!   e.g. reading TFNG (`scope = 'activity:reading'`, `subject_key = 'reading.tfng'`).
//!   They never enter the frozen profile: they are chosen per turn, from the
//!   questions the learner is asking about, and placed in the final user message.
//!   That per-turn block is the memories first, then up to
//!   [`crate::recent_signals::QUESTION_TYPE_SIGNAL_MAX`] unconfirmed signals of the
//!   same types; a signal whose text a selected memory already says is dropped.
//!
//! A question type is a top-level `skill_catalog` row (`parent_key IS NULL`).
//! Sub-skills point to it, and questions map to skills through `question_skill_map`.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use ielts_domain::{is_safe_for_prompt, Activity, MemoryScope};

use crate::coach::{ProfileStatement, WEAK_SKILL_MASTERY_CEILING};
use crate::reading::scoring::normalize_question_id;
use crate::recent_signals::question_type_signals;
use crate::sqlite::DbResult;
use crate::system_context::identity;

/// Most question-type memories offered in one turn, across all types.
pub const QUESTION_TYPE_MEMORY_MAX: usize = 3;
/// Memories for a type the learner is weak at, or has no state for.
const WEAK_TYPE_QUOTA: usize = 2;
/// Memories for a type the learner has mastered.
const STRONG_TYPE_QUOTA: usize = 1;
/// A statement longer than this is skipped, never cut mid-sentence.
const MAX_STATEMENT_CHARS: usize = 300;
/// Parent links followed before giving up on a malformed catalog.
const MAX_PARENT_STEPS: usize = 8;

/// The top-level question type a skill belongs to, or `None` for an unknown skill.
pub fn question_type_of(conn: &Connection, skill_key: &str) -> DbResult<Option<String>> {
    let mut current = skill_key.to_owned();
    for _ in 0..MAX_PARENT_STEPS {
        let parent: Option<Option<String>> = conn
            .query_row("SELECT parent_key FROM skill_catalog WHERE skill_key=?1 AND active=1", [&current], |row| row.get(0))
            .optional()?;
        match parent {
            None => return Ok(None),
            Some(None) => return Ok(Some(current)),
            Some(Some(parent)) => current = parent,
        }
    }
    Ok(None)
}

/// The question-type key of a canonical key such as `strategy.reading.tfng.x`:
/// `reading.tfng` when that is an active top-level reading type, else `None`.
pub fn subject_key_for(conn: &Connection, canonical_key: &str) -> DbResult<Option<String>> {
    let segments: Vec<&str> = canonical_key.split('.').collect();
    if segments.len() < 4 {
        return Ok(None);
    }
    let candidate = format!("{}.{}", segments[1], segments[2]);
    let is_type: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM skill_catalog
           WHERE skill_key=?1 AND activity=?2 AND parent_key IS NULL AND active=1)",
        params![candidate, segments[1]],
        |row| row.get(0),
    )?;
    Ok(is_type.then_some(candidate))
}

/// Question types of the questions in `question_ids` on the thread's passage,
/// in first-seen order and without repeats. Empty without an asset or a mapping.
pub fn question_types_for_thread(conn: &Connection, thread_id: &str, question_ids: &[String]) -> DbResult<Vec<String>> {
    let Some(asset_id) = thread_asset_id(conn, thread_id)? else {
        return Ok(Vec::new());
    };
    let mut types: Vec<String> = Vec::new();
    for question_id in question_ids {
        let normalized = normalize_question_id(question_id);
        for skill_key in mapped_skills(conn, &asset_id, &normalized)? {
            push_type(conn, &mut types, &skill_key)?;
        }
    }
    Ok(types)
}

/// The per-turn question-type block for the questions the learner is asking about:
/// the memories first, then up to [`QUESTION_TYPE_SIGNAL_MAX`] unconfirmed signals
/// of the same types. Pure read: a type with a weak or unknown mastery gets two
/// memories, a mastered type one, and the memories never exceed
/// [`QUESTION_TYPE_MEMORY_MAX`]. A signal whose text a selected memory already
/// says is dropped.
pub fn question_type_memories(
    conn: &Connection,
    user_id: &str,
    thread_id: &str,
    activity: Activity,
    question_ids: &[String],
    now: DateTime<Utc>,
) -> DbResult<Vec<ProfileStatement>> {
    let scope = MemoryScope::Activity { key: activity }.storage_key();
    let activity_key = scope.trim_start_matches("activity:");
    let at = now.to_rfc3339();
    let types = question_types_for_thread(conn, thread_id, question_ids)?;
    let mut out: Vec<ProfileStatement> = Vec::new();
    for question_type in &types {
        let room = QUESTION_TYPE_MEMORY_MAX - out.len();
        if room == 0 {
            break;
        }
        let quota = type_quota(conn, user_id, question_type)?.min(room);
        let rows = type_memory_rows(conn, user_id, scope, question_type, &at)?;
        let fresh: Vec<ProfileStatement> =
            rows.into_iter().filter(|row| !out.iter().any(|kept| kept.id == row.id)).take(quota).collect();
        out.extend(fresh);
    }
    let said: HashSet<String> = out.iter().map(|memory| identity(&memory.statement)).collect();
    let signals = question_type_signals(conn, now, activity_key, &types)?;
    out.extend(signals.into_iter().filter(|signal| !said.contains(&identity(&signal.statement))));
    Ok(out)
}

fn thread_asset_id(conn: &Connection, thread_id: &str) -> DbResult<Option<String>> {
    let asset: Option<Option<String>> = conn
        .query_row(
            "SELECT COALESCE(t.asset_id,p.asset_id) FROM coach_threads t
             LEFT JOIN attempts p ON p.id=t.attempt_id WHERE t.id=?1",
            [thread_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(asset.flatten())
}

/// Active skills mapped to one normalized question, strongest mapping first.
fn mapped_skills(conn: &Connection, asset_id: &str, question_id: &str) -> DbResult<Vec<String>> {
    let mut query = conn.prepare(
        "SELECT skill_key FROM question_skill_map
         WHERE asset_id=?1 AND question_id=?2 AND active=1
         ORDER BY weight DESC, skill_key",
    )?;
    let rows = query.query_map(params![asset_id, question_id], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn push_type(conn: &Connection, types: &mut Vec<String>, skill_key: &str) -> DbResult<()> {
    if let Some(question_type) = question_type_of(conn, skill_key)? {
        if !types.contains(&question_type) {
            types.push(question_type);
        }
    }
    Ok(())
}

/// Weak or unknown mastery gets the larger quota: the learner needs more help there.
fn type_quota(conn: &Connection, user_id: &str, question_type: &str) -> DbResult<usize> {
    let mastery: Option<f64> = conn
        .query_row(
            "SELECT mastery_mean FROM learner_skill_state WHERE user_id=?1 AND skill_key=?2",
            params![user_id, question_type],
            |row| row.get(0),
        )
        .optional()?;
    Ok(match mastery {
        Some(mastery) if mastery >= WEAK_SKILL_MASTERY_CEILING => STRONG_TYPE_QUOTA,
        _ => WEAK_TYPE_QUOTA,
    })
}

/// Active, unexpired, normal-sensitivity memories of one type. Learner-stated
/// ones come first, then the same order as the profile's memory rows.
fn type_memory_rows(conn: &Connection, user_id: &str, scope: &str, question_type: &str, now: &str) -> DbResult<Vec<ProfileStatement>> {
    let mut query = conn.prepare(
        "SELECT id,content FROM memory_items
         WHERE user_id=?1 AND scope=?2 AND subject_key=?3 AND status='active'
           AND sensitivity='normal' AND source_class != 'predicted'
           AND (valid_to IS NULL OR valid_to>?4)
         ORDER BY (source_class='user_explicit') DESC,
                  CASE namespace
                    WHEN 'preference' THEN 0 WHEN 'goal' THEN 0 WHEN 'strategy' THEN 1
                    WHEN 'metacognition' THEN 2 WHEN 'behavior' THEN 2 ELSE 3 END,
                  importance DESC, confidence DESC,
                  julianday(COALESCE(last_observed_at,updated_at)) DESC, id",
    )?;
    let rows = query.query_map(params![user_id, scope, question_type, now], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, content) = row?;
        out.extend(statement(id, content));
    }
    Ok(out)
}

fn statement(id: String, content: String) -> Option<ProfileStatement> {
    let statement = content.trim().to_owned();
    (!statement.is_empty() && statement.chars().count() <= MAX_STATEMENT_CHARS && is_safe_for_prompt(&statement))
        .then_some(ProfileStatement { id, statement })
}
