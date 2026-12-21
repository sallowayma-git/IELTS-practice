//! M8 memory lifecycle persistence: user feedback.
//!
//! Feedback and the weekly forgetting sweep archive memory; a pattern whose supports
//! have all gone is archived with them (`propagate_support_change_in_transaction`).
//! Facts are never physically deleted. The pattern-consolidation pipeline that once lived here
//! was removed because nothing produced or consumed it.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use uuid::Uuid;

use ielts_domain::{MemoryFeedbackKind, MemoryFeedbackRecord};

use crate::sqlite::{DbError, DbResult};

/// A pattern memory survives as long as one of its supports is still `active`.
/// After `memory_id` stops being a support (archived, forgotten, refuted), every
/// dependent pattern left with no `active` support is archived, and so is each
/// pattern that loses its last support in turn. Content and lineage are kept.
///
/// The walk never leaves `memory_id`'s owner. A cycle ends by itself: only a row
/// that actually changes status is followed, and no row changes twice.
pub(crate) fn propagate_support_change_in_transaction(
    conn: &Connection,
    memory_id: &str,
    now: &str,
) -> DbResult<()> {
    let owner: String = conn.query_row(
        "SELECT user_id FROM memory_items WHERE id=?1",
        [memory_id],
        |row| row.get(0),
    )?;
    let mut pending = vec![memory_id.to_string()];
    while let Some(support) = pending.pop() {
        for pattern_id in orphaned_patterns(conn, &support, &owner)? {
            if archive_orphan(conn, &pattern_id, now)? {
                pending.push(pattern_id);
            }
        }
    }
    Ok(())
}

/// A superseded memory stops counting as support, so its successor inherits its
/// `supports_consolidation` edges in both directions (as supporter and as pattern).
/// The UNIQUE(source,target,kind) constraint makes the copy idempotent.
pub(crate) fn carry_supports_to_successor(
    conn: &Connection,
    old_id: &str,
    new_id: &str,
    now: &str,
) -> DbResult<()> {
    // (columns selected for new row's source/target, column that must equal the old row)
    for (source, target, anchor) in [
        ("?2", "target_memory_id", "source_memory_id"),
        ("source_memory_id", "?2", "target_memory_id"),
    ] {
        let sql = format!(
            "INSERT OR IGNORE INTO memory_relations
               (id,source_memory_id,target_memory_id,relation_kind,created_at)
             SELECT 'mrel-' || lower(hex(randomblob(16))), {source}, {target},
                    'supports_consolidation', ?3
               FROM memory_relations
              WHERE relation_kind='supports_consolidation' AND {anchor}=?1"
        );
        conn.execute(&sql, params![old_id, new_id, now])?;
    }
    Ok(())
}

/// Patterns of `owner` that `support` backs and that no `active` memory backs any more.
fn orphaned_patterns(conn: &Connection, support: &str, owner: &str) -> DbResult<Vec<String>> {
    let ids = conn
        .prepare(
            "SELECT target.id FROM memory_relations r
             JOIN memory_items target ON target.id=r.target_memory_id
             WHERE r.relation_kind='supports_consolidation' AND r.source_memory_id=?1
               AND target.user_id=?2 AND target.status IN ('active','superseded')
               AND NOT EXISTS (
                 SELECT 1 FROM memory_relations s
                 JOIN memory_items sm ON sm.id=s.source_memory_id
                 WHERE s.relation_kind='supports_consolidation'
                   AND s.target_memory_id=target.id AND sm.status='active')
             ORDER BY target.id",
        )?
        .query_map(params![support, owner], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids)
}

// Archived by actor 'system': a frozen coach thread keeps this pattern even when its
// support memory was archived by the learner. Accepted; see coach/profile.rs.
fn archive_orphan(conn: &Connection, pattern_id: &str, now: &str) -> DbResult<bool> {
    crate::memory::archive_memory_record(
        conn,
        pattern_id,
        "system",
        None,
        "support memory invalidated",
        None,
        now,
    )
}

/// M8-09: record user feedback against a stable memory_id. `inaccurate` is
/// strong contradiction but does NOT delete the underlying learning facts.
pub fn record_memory_feedback(
    conn: &Connection,
    memory_id: &str,
    kind: MemoryFeedbackKind,
    user_id: &str,
    payload: &Value,
    now: &str,
) -> DbResult<MemoryFeedbackRecord> {
    let tx = conn.unchecked_transaction()?;
    let record = record_feedback_in_transaction(&tx, memory_id, kind, user_id, payload, now)?;
    tx.commit()?;
    Ok(record)
}

/// Save the learner's replacement as a Coach preference and retire the old
/// inference in the same transaction. A rejected preference leaves it intact.
pub fn correct_memory(
    conn: &Connection,
    memory_id: &str,
    expected_version: u64,
    user_id: &str,
    text: &str,
    now: &str,
) -> DbResult<MemoryFeedbackRecord> {
    let tx = conn.unchecked_transaction()?;
    let scope: String = tx.query_row(
        "SELECT scope FROM memory_items
         WHERE id=?1 AND user_id=?2 AND version=?3 AND status='active'",
        params![memory_id, user_id, expected_version],
        |row| row.get(0),
    ).optional()?.ok_or_else(|| DbError::Validation("这条记忆已变化，请刷新后再试。".into()))?;
    let preference_key = format!("user_note.{}", Uuid::new_v4().simple());
    crate::memory::upsert_explicit_preference(&tx, &ielts_domain::ExplicitPreferenceUpsert {
        user_id: user_id.into(), preference_key: preference_key.clone(), scope,
        value: json!(text), source: "user".into(),
    })?;
    let record = record_feedback_in_transaction(
        &tx, memory_id, MemoryFeedbackKind::Inaccurate, user_id, &json!({"preferenceKey":preference_key}), now,
    )?;
    // The old inference may be frozen into coach threads: the next turn there
    // re-selects its profile, with the learner's replacement in it.
    crate::coach::unfreeze_threads_citing_memory(&tx, memory_id)?;
    tx.commit()?;
    Ok(record)
}

fn record_feedback_in_transaction(
    conn: &Connection,
    memory_id: &str,
    kind: MemoryFeedbackKind,
    user_id: &str,
    payload: &Value,
    now: &str,
) -> DbResult<MemoryFeedbackRecord> {
    let owned: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM memory_items
         WHERE id=?1 AND user_id=?2 AND status != 'deleted')",
        params![memory_id, user_id],
        |row| row.get(0),
    )?;
    if !owned {
        return Err(DbError::Validation("missing or foreign memory".into()));
    }
    let id = format!("mfb-{}", Uuid::new_v4());
    conn.execute(
        "INSERT INTO memory_feedback (id, memory_id, feedback_kind, user_id, payload_json,
            created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            memory_id,
            kind.as_str(),
            user_id,
            payload.to_string(),
            now
        ],
    )?;
    if kind.is_contradiction() || kind.archives_memory() {
        crate::memory::archive_memory_record(
            conn,
            memory_id,
            "user",
            Some(user_id),
            kind.as_str(),
            None,
            now,
        )?;
        propagate_support_change_in_transaction(conn, memory_id, now)?;
    }
    Ok(MemoryFeedbackRecord {
        id,
        memory_id: memory_id.to_string(),
        feedback_kind: kind,
        user_id: user_id.to_string(),
        payload: payload.clone(),
        created_at: now.to_string(),
    })
}
