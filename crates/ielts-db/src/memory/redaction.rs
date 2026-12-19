//! Permanent forgetting follows structured memory ids. Ordinary archives and
//! learner-authored practice text do not invalidate a frozen profile.
use std::collections::BTreeSet;

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::{DbError, DbResult};

/// Both the internal request and provider wire formats carry compact JSON
/// blocks inside message strings. Decode one layer only, and look at typed
/// references, never at loose matches against prose or statement text.
pub fn coach_request_memory_ids(request: &Value) -> BTreeSet<String> {
    fn collect(value: &Value, decode_blocks: bool, ids: &mut BTreeSet<String>) {
        match value {
            Value::Object(map) => {
                if map.contains_key("statement") || value["kind"] == "memory" {
                    ids.extend(value["id"].as_str().map(str::to_owned));
                }
                if value["source"] == "memory" {
                    ids.extend(value["refId"].as_str().map(str::to_owned));
                }
                ids.extend(value["memoryId"].as_str().map(str::to_owned));
                for field in map.values() {
                    collect(field, decode_blocks, ids);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect(item, decode_blocks, ids);
                }
            }
            Value::String(text) if decode_blocks => {
                for line in text.lines().map(str::trim).filter(|line| {
                    line.starts_with(['{', '[']) && (line.contains("\"statement\"")
                        || line.contains("\"memoryId\"") || line.contains("\"memory\""))
                }) {
                    if let Ok(block) = serde_json::from_str(line) {
                        collect(&block, false, ids);
                    }
                }
            }
            _ => {}
        }
    }
    let mut ids = BTreeSet::new();
    collect(request, true, &mut ids);
    ids
}

pub(crate) fn deleted_references(conn: &Connection, ids: &BTreeSet<String>) -> DbResult<BTreeSet<String>> {
    if ids.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut stmt = conn.prepare(
        "SELECT id FROM memory_items WHERE status='deleted' AND id IN (SELECT value FROM json_each(?1))",
    )?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn ensure_coach_memories_current(conn: &Connection, ids: &BTreeSet<String>) -> DbResult<()> {
    if !deleted_references(conn, ids)?.is_empty() {
        return Err(DbError::Validation("学习记忆已变更，请重新提问。".into()));
    }
    Ok(())
}

pub(crate) fn redact_profile(raw: &str, deleted: &BTreeSet<String>) -> DbResult<Option<String>> {
    let mut profile: Value = serde_json::from_str(raw)?;
    let mut changed = false;
    for field in ["preferences", "memories", "global_memories"] {
        let Some(entries) = profile.get_mut(field).and_then(Value::as_array_mut) else { continue };
        let before = entries.len();
        entries.retain(|entry| !entry["id"].as_str().is_some_and(|id| deleted.contains(id)));
        changed |= before != entries.len();
    }
    Ok(changed.then(|| profile.to_string()))
}

/// Keep the original bytes of unrelated snapshots, including any fields from
/// a previous release. Finish reading before updating the same table.
pub(crate) fn redact_derived(conn: &Connection, deleted: &BTreeSet<String>) -> DbResult<()> {
    if deleted.is_empty() {
        return Ok(());
    }
    let mut stmt = conn.prepare(
        "SELECT id,learner_profile_json FROM coach_threads WHERE learner_profile_json IS NOT NULL",
    )?;
    let mut rows = stmt.query([])?;
    let mut updates = Vec::new();
    while let Some(row) = rows.next()? {
        if let Some(profile) = redact_profile(&row.get::<_, String>(1)?, deleted)? {
            updates.push((row.get::<_, String>(0)?, profile));
        }
    }
    for (id, profile) in updates {
        conn.execute("UPDATE coach_threads SET learner_profile_json=?1 WHERE id=?2", params![profile, id])?;
    }
    Ok(())
}
