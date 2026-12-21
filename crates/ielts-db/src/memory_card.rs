//! The reads and the one small write behind a coach preference card.
//!
//! A card is the coach asking "should I remember this about you?" under one of
//! its teaching notes. Nothing new is stored for it: the card itself is the
//! assistant message's own `memoryCard` payload, its outcome is the message's
//! `memoryCardState` (`confirmed` | `dismissed`), and a confirmed card is an
//! ordinary memory (`user_explicit` by hand, `consolidated` when auto-saved; see
//! `MemoryService::create_learner_memory`).
//!
//! This module only answers the questions that flow needs from the database: which
//! learner message did this answer reply to (the observation the memory will cite),
//! is there already a memory for this card, and what did the learner decide.

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::cognitive_read::ensure_observations_fresh;
use crate::question_type::question_type_of;
use crate::sqlite::{DbError, DbResult};
use crate::weekly_pack::answered_learner_observation;

/// What the learner decided about a card; the value stored in `memoryCardState`.
pub const CARD_CONFIRMED: &str = "confirmed";
pub const CARD_DISMISSED: &str = "dismissed";

/// A card's note, as far as the confirm flow needs to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryCardSource {
    pub activity: ielts_domain::Activity,
    /// `memoryCardState` of the message, if the learner already decided.
    pub state: Option<String>,
    /// The `coach.question.asked` observation of the learner message this answer
    /// replied to: the evidence a memory built on the card cites, and the way back
    /// to the original message (`memory_coach_sources`).
    pub evidence_observation_id: Option<String>,
}

/// The identity of the memory a card becomes: one card, one memory, whatever the
/// learner edits the text to. The hash keeps message ids out of the key's alphabet.
pub fn memory_card_key(message_id: &str, note_index: usize) -> String {
    memory_card_key_for_activity(message_id, note_index, ielts_domain::Activity::Reading)
}

/// SQL `GLOB` matching every key `memory_card_key_for_activity` builds: the
/// way to tell a saved card (the learner's words) from a model-inferred preference.
/// The forgetting SQL spells it inline; its test pins the two together.
#[cfg(test)]
pub(crate) const CARD_KEY_GLOB: &str = "preference.*.card_*";

pub fn memory_card_key_for_activity(message_id: &str, note_index: usize, activity: ielts_domain::Activity) -> String {
    let digest = Sha256::digest(format!("{message_id}:{note_index}").as_bytes());
    let scope = ielts_domain::MemoryScope::Activity { key: activity }.storage_key();
    format!("preference.{}.card_{}", scope.trim_start_matches("activity:"), hex::encode(&digest[..8]))
}

/// The card under note `note_index` of an assistant message; `None` when there is
/// no such completed assistant message, it has no such note, it has no `memoryCard`,
/// or its `memoryCard` belongs to another note.
pub fn load_memory_card(conn: &Connection, user_id: &str, message_id: &str, note_index: usize) -> DbResult<Option<MemoryCardSource>> {
    let payload: Option<Option<String>> = conn
        .query_row(
            "SELECT structured_payload FROM coach_messages WHERE id = ?1 AND role = 'assistant' AND status = 'completed'",
            [message_id],
            |row| row.get(0),
        )
        .optional()?;
    let payload: Value = payload.flatten().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or(Value::Null);
    let has_note = payload["teachingNotes"].as_array().is_some_and(|notes| note_index < notes.len());
    // Only a card the host actually issued for this note can be confirmed: a message
    // that merely carries a note, or a card for another note, is not a request the
    // learner was ever shown.
    let card_note = payload["memoryCard"]["noteIndex"].as_u64();
    if !has_note || card_note != Some(note_index as u64) {
        return Ok(None);
    }
    ensure_observations_fresh(conn)?;
    let thread_id: String = conn.query_row("SELECT thread_id FROM coach_messages WHERE id=?1", [message_id], |row| row.get(0))?;
    let activity_name = crate::coach::coach_thread_activity(conn, &thread_id)?;
    let activity = serde_json::from_value(serde_json::json!(activity_name))?;
    Ok(Some(MemoryCardSource {
        activity,
        state: payload["memoryCardState"].as_str().map(str::to_owned),
        evidence_observation_id: answered_learner_observation(conn, user_id, message_id),
    }))
}

/// The active memory with this card key, if the card was already saved (by hand or automatically).
pub fn active_card_memory(conn: &Connection, user_id: &str, canonical_key: &str) -> DbResult<Option<String>> {
    conn.query_row(
        "SELECT id FROM memory_items
          WHERE user_id = ?1 AND canonical_key = ?2
            AND source_class IN ('user_explicit','consolidated') AND status = 'active'
          ORDER BY id LIMIT 1",
        params![user_id, canonical_key],
        |row| row.get(0),
    )
    .optional()
    .map_err(Into::into)
}

/// The learner confirms by hand a card that was already auto-saved: the memory becomes
/// theirs (`user_explicit`, full weight, never expires or decays). One version bump and
/// one `promote` audit row. A memory that is not `consolidated` is left alone, so a
/// repeat is a no-op. Returns whether anything changed.
pub fn adopt_card_memory(conn: &Connection, memory_id: &str, actor_id: &str, reason: &str) -> DbResult<bool> {
    let tx = conn.unchecked_transaction()?;
    let state = "SELECT json_object('status',status,'version',version,'sourceClass',source_class)
                 FROM memory_items WHERE id=?1";
    let before: String = tx.query_row(state, [memory_id], |row| row.get(0))?;
    let now = chrono::Utc::now().to_rfc3339();
    let changed = tx.execute(
        "UPDATE memory_items
            SET source_class='user_explicit', confidence=1.0, valid_to=NULL,
                version=version+1, updated_at=?2
          WHERE id=?1 AND status='active' AND source_class='consolidated'",
        params![memory_id, now],
    )?;
    if changed == 0 {
        return Ok(false);
    }
    let after: String = tx.query_row(state, [memory_id], |row| row.get(0))?;
    tx.execute(
        "INSERT INTO memory_mutations
           (id,memory_id,operation,actor_type,actor_id,before_json,after_json,reason,created_at)
         VALUES (?1,?2,'promote','user',?3,?4,?5,?6,?7)",
        params![format!("mmut-{}", Uuid::new_v4()), memory_id, actor_id, before, after, reason, now],
    )?;
    tx.commit()?;
    Ok(true)
}

/// Record the learner's decision in the message's payload: the one key
/// `memoryCardState`, the rest of the payload untouched.
pub fn set_memory_card_state(conn: &Connection, message_id: &str, state: &str) -> DbResult<()> {
    if state != CARD_CONFIRMED && state != CARD_DISMISSED {
        return Err(DbError::Validation(format!("unknown memory card state {state}")));
    }
    let tx = conn.unchecked_transaction()?;
    let changed = tx.execute(
        "UPDATE coach_messages SET structured_payload = json_set(structured_payload, '$.memoryCardState', ?2)
          WHERE id = ?1 AND role = 'assistant' AND json_valid(structured_payload)",
        params![message_id, state],
    )?;
    if changed != 1 {
        return Err(DbError::Validation("coach message has no payload to record the decision in".into()));
    }
    tx.execute(
        "UPDATE coach_threads SET learner_profile_json = NULL WHERE kind!='companion' AND id =
         (SELECT thread_id FROM coach_messages WHERE id = ?1)",
        [message_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Tag a confirmed card's memory with the question type of its note's `skillKey`.
/// No known skill, or a memory that already has a subject, leaves the row untouched.
pub fn tag_card_memory_subject(conn: &Connection, memory_id: &str, message_id: &str, note_index: usize) -> DbResult<()> {
    let payload: Option<Option<String>> = conn
        .query_row("SELECT structured_payload FROM coach_messages WHERE id = ?1", [message_id], |row| row.get(0))
        .optional()?;
    let payload: Value = payload.flatten().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or(Value::Null);
    let Some(skill) = payload["teachingNotes"][note_index]["skillKey"].as_str() else {
        return Ok(());
    };
    let Some(question_type) = question_type_of(conn, skill)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE memory_items SET subject_key = ?1 WHERE id = ?2 AND subject_key IS NULL
           AND EXISTS (SELECT 1 FROM skill_catalog WHERE skill_key = ?1
                       AND active = 1 AND memory_items.scope = 'activity:' || activity)",
        params![question_type, memory_id],
    )?;
    Ok(())
}
