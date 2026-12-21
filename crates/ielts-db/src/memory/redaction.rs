//! Forgetting and learner withdrawals follow structured memory ids. System
//! archives and capacity evictions do not invalidate a frozen coach profile.
use std::collections::BTreeSet;

use ielts_domain::rendered_hash;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

use crate::device_sync::{digest, Record};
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

/// Frozen profiles and already assembled sends must agree about withdrawals.
/// A correction archives the old inference in the same transaction.
pub(crate) fn withdrawn_coach_references(conn: &Connection, ids: &BTreeSet<String>) -> DbResult<BTreeSet<String>> {
    if ids.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut stmt = conn.prepare(
        "SELECT i.id FROM memory_items i
          WHERE i.id IN (SELECT value FROM json_each(?1))
            AND (i.status='deleted' OR (i.status='archived' AND
                 (SELECT m.actor_type='user' AND COALESCE(m.reason,'')!='capacity'
                    FROM memory_mutations m
                   WHERE m.memory_id=i.id AND m.operation='archive'
                   ORDER BY m.created_at DESC, m.rowid DESC LIMIT 1)=1))",
    )?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn ensure_coach_memories_current(conn: &Connection, ids: &BTreeSet<String>) -> DbResult<()> {
    if !withdrawn_coach_references(conn, ids)?.is_empty() {
        return Err(DbError::Validation("学习记忆已变更，请重新提问。".into()));
    }
    Ok(())
}

/// Use only the tombstones of the database being read. A full restore may
/// replace unrelated data, so it must never import ids from the previous DB.
pub(crate) fn deleted_ids(conn: &Connection) -> DbResult<BTreeSet<String>> {
    let mut stmt = conn.prepare("SELECT id FROM memory_items WHERE status='deleted'")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A receiving device can hold an AI archive without the original memory
/// table row. Its sync forget markers apply only to archived documents.
pub(crate) fn archive_deletions(conn: &Connection) -> DbResult<BTreeSet<String>> {
    let mut ids = deleted_ids(conn)?;
    let mut stmt = conn.prepare(
        "SELECT substr(object_key,length('v:aiMemory:')+1) FROM sync_revisions
         WHERE state='forget' AND object_key GLOB 'v:aiMemory:*'
         AND NOT EXISTS (SELECT 1 FROM memory_items WHERE id=substr(object_key,length('v:aiMemory:')+1))",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    for id in rows {
        ids.insert(id?);
    }
    Ok(ids)
}

fn redact_profile(raw: &str, deleted: &BTreeSet<String>) -> DbResult<Option<String>> {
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

/// Weekly output receipts hash each change's id and action in order, never
/// its statement. Keep that sequence and the rest of the report intact.
pub(crate) fn redact_weekly(raw: &str, deleted: &BTreeSet<String>) -> DbResult<Option<String>> {
    if deleted.is_empty() || !raw.contains("memoryChanges") {
        return Ok(None);
    }
    let mut report: Value = serde_json::from_str(raw)?;
    let Some(changes) = report.get_mut("memoryChanges").and_then(Value::as_array_mut) else {
        return Ok(None);
    };
    let mut changed = false;
    for change in changes {
        if change["memoryId"].as_str().is_some_and(|id| deleted.contains(id))
            && change["statement"].as_str().is_some_and(|s| !s.is_empty())
        {
            change["statement"] = json!("");
            changed = true;
        }
    }
    Ok(changed.then(|| report.to_string()))
}

/// Use the same digest-only convention as remote evidence. The invocation
/// and evidence receipts describe the original request. The snapshot hash
/// always describes what is actually stored after redaction.
fn redact_trace(raw: &str, deleted: &BTreeSet<String>) -> Option<String> {
    let request: Value = serde_json::from_str(raw).ok()?;
    let ids = coach_request_memory_ids(&request);
    (!ids.is_disjoint(deleted)).then(|| {
        json!({"storage":"forgotten_memory_digest","requestHash":rendered_hash(raw)}).to_string()
    })
}

/// Sync keeps both current and historical copies of weekly reports. A
/// changed document must name its former revision as a parent so a peer
/// cannot turn the unredacted version back into a competing update.
pub(crate) fn redact_weekly_revision(r: &Record, deleted: &BTreeSet<String>) -> DbResult<Option<Record>> {
    let Record::Document { body, parents } = r else { return Ok(None) };
    let Some(raw) = body["digest_json"].as_str() else { return Ok(None) };
    let Some(report) = redact_weekly(raw, deleted)? else { return Ok(None) };
    let mut body = body.clone();
    body["digest_json"] = Value::String(report);
    let mut next = vec![digest(r)?];
    next.extend(parents.iter().take(23).cloned());
    Ok(Some(Record::Document { body, parents: next }))
}

/// A relay cannot sign a locally redacted copy as its own. Keep that copy
/// as a private archive, leaving room for a new signed head from the author.
pub(crate) fn remote_weekly(conn: &Connection, key: &str) -> DbResult<bool> {
    let Some(id) = key.strip_prefix("v:aiWeekly:") else { return Ok(false) };
    Ok(conn.query_row("SELECT NOT EXISTS(SELECT 1 FROM weekly_digests WHERE run_id=?1)",
        [id], |row| row.get(0))?)
}

/// SQLite updates and read-only backup exports use the same field map.
pub(crate) struct Projection {
    pub table: &'static str,
    pub field: &'static str,
    pub hash: Option<&'static str>,
    filter: &'static str,
}

pub(crate) const PROJECTIONS: &[Projection] = &[
    Projection { table: "coach_threads", field: "learner_profile_json", hash: None, filter: "learner_profile_json IS NOT NULL" },
    Projection { table: "weekly_digests", field: "digest_json", hash: None, filter: "1" },
    Projection { table: "agent_context_snapshots", field: "rendered_context", hash: Some("content_hash"), filter: "scope GLOB 'coach:*'" },
    Projection { table: "sync_revisions", field: "payload", hash: Some("revision"), filter: "object_key GLOB 'v:aiWeekly:*' AND payload <> 'null'" },
];

impl Projection {
    pub fn redact(&self, raw: &str, deleted: &BTreeSet<String>) -> DbResult<Option<(String, Option<String>)>> {
        let replacement = match self.table {
            "coach_threads" => redact_profile(raw, deleted)?.map(|text| (text, None)),
            "weekly_digests" => redact_weekly(raw, deleted)?.map(|text| (text, None)),
            "agent_context_snapshots" => redact_trace(raw, deleted).map(|text| {
                let hash = rendered_hash(&text);
                (text, Some(hash))
            }),
            "sync_revisions" if raw.contains("memoryChanges") => {
                let record: Record = serde_json::from_str(raw)?;
                let Some(next) = redact_weekly_revision(&record, deleted)? else { return Ok(None) };
                Some((serde_json::to_string(&next)?, Some(digest(&next)?)))
            }
            _ => None,
        };
        Ok(replacement)
    }

    fn apply(&self, conn: &Connection, deleted: &BTreeSet<String>) -> DbResult<()> {
        if deleted.is_empty() {
            return Ok(());
        }
        let (table, field, filter) = (self.table, self.field, self.filter);
        // Most forget operations affect just one generated id. Avoid decoding
        // the rest of a long request history in that case.
        let needle = deleted.first().filter(|id| deleted.len() == 1 &&
            id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).map(String::as_str).unwrap_or("");
        let mut stmt = conn.prepare(&format!(
            "SELECT rowid,{field} FROM {table} WHERE {filter} AND (?1='' OR instr({field},?1)>0)"
        ))?;
        let mut rows = stmt.query([needle])?;
        let mut updates = Vec::new();
        while let Some(row) = rows.next()? {
            if let Some((text, hash)) = self.redact(&row.get::<_, String>(1)?, deleted)? {
                updates.push((row.get::<_, i64>(0)?, text, hash));
            }
        }
        let mut set_hash = self.hash.map(|col| format!(",{col}=?3")).unwrap_or_default();
        if table == "sync_revisions" {
            set_hash.push_str(",state=CASE WHEN state='head' AND NOT EXISTS (
                SELECT 1 FROM weekly_digests WHERE 'v:aiWeekly:'||run_id=object_key
            ) THEN 'archive' ELSE state END");
        }
        let mut update = conn.prepare(&format!("UPDATE {table} SET {field}=?2{set_hash} WHERE rowid=?1"))?;
        for (rowid, text, hash) in updates {
            if table == "sync_revisions" {
                conn.execute(
                    "INSERT INTO sync_changes(object_key,removed)
                     SELECT object_key,0 FROM sync_revisions WHERE rowid=?1 AND state='head'
                     AND EXISTS(SELECT 1 FROM sync_binding)
                     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0",
                    [rowid],
                )?;
            }
            match hash {
                Some(hash) => update.execute(params![rowid, text, hash])?,
                None => update.execute(params![rowid, text])?,
            };
        }
        Ok(())
    }
}

/// Keep original bytes for unrelated rows. Each write goes through the
/// source table so its normal FTS and sync triggers see the change.
pub(crate) fn redact_derived(conn: &Connection, deleted: &BTreeSet<String>) -> DbResult<()> {
    for projection in PROJECTIONS {
        projection.apply(conn, deleted)?;
    }
    Ok(())
}

/// Historical exports and restores have to account for archive-only
/// tombstones. A newly requested forget only needs its exact target id.
pub(crate) fn redact_existing(conn: &Connection) -> DbResult<()> {
    let deleted = deleted_ids(conn)?;
    for projection in PROJECTIONS {
        if projection.table != "sync_revisions" {
            projection.apply(conn, &deleted)?;
        } else if conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='sync_revisions')",
            [], |row| row.get::<_, bool>(0),
        )? {
            projection.apply(conn, &archive_deletions(conn)?)?;
        }
    }
    Ok(())
}

pub(crate) fn redact_peer_archives(conn: &Connection, id: &str) -> DbResult<()> {
    if conn.query_row("SELECT EXISTS(SELECT 1 FROM memory_items WHERE id=?1)", [id], |row| row.get::<_, bool>(0))? {
        return Ok(());
    }
    for projection in PROJECTIONS.iter().filter(|p| p.table == "sync_revisions") {
        projection.apply(conn, &BTreeSet::from([id.to_owned()]))?;
    }
    Ok(())
}
