//! W3-4: weekly cross-module memory promotion.
//!
//! Runs only inside the weekly report transaction and never calls a model.
//! Rule A promotes a canonical key that is active in at least two activity
//! scopes into one `global` memory. A full global scope skips a promotion instead of failing the
//! weekly report, and a memory the user archived or forgot is never refreshed
//! or recreated.

use std::collections::{BTreeMap, BTreeSet};

use ielts_domain::{is_safe_for_prompt, WeeklyMemoryChange, MAX_ACTIVE_MEMORY_PER_SCOPE};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::memory::{hash_text, normalize_label};
use crate::sqlite::DbResult;

/// The author recorded on every memory this weekly pass creates or refreshes.
pub const CROSS_MODULE_CREATED_BY: &str = "weekly-cross-module";

const CONSOLIDATED_CONTENT_BYTES: usize = 320;
const CONSOLIDATED_CONFIDENCE: f64 = 0.7;


/// Canonical keys promoted (`new`), and existing global rows whose content was
/// refreshed. A key is reported once per pass. `changes` is the same work in
/// the shape the weekly report stores, so a caller that writes both in one
/// transaction can show the promotion instead of hiding it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossModuleReport {
    pub promoted: Vec<String>,
    pub updated: Vec<String>,
    #[serde(default)]
    pub changes: Vec<WeeklyMemoryChange>,
}

/// Promote cross-module memories for one user. The caller owns the transaction
/// (both weekly report paths already run in one); this function never opens a
/// nested transaction and never treats "scope full" as an error.
pub fn promote_cross_module_memories(
    conn: &Connection,
    user_id: &str,
    now: &str,
) -> DbResult<CrossModuleReport> {
    let mut report = CrossModuleReport::default();
    promote_cross_scope_memories(conn, user_id, now, &mut report)?;
    Ok(report)
}

struct ActivityMemory {
    id: String,
    scope: String,
    namespace: String,
    content: String,
}

/// Rule A: the same canonical key in two or more activity scopes.
fn promote_cross_scope_memories(
    conn: &Connection,
    user_id: &str,
    now: &str,
    report: &mut CrossModuleReport,
) -> DbResult<()> {
    let unexpired = crate::memory::unexpired_sql("?2");
    let mut statement = conn.prepare(&format!(
        "SELECT canonical_key,id,scope,namespace,content
         FROM memory_items
         WHERE user_id=?1 AND status='active'
           AND {unexpired}
           AND scope LIKE 'activity:%' AND subject_key IS NULL
           AND namespace <> 'preference'
         ORDER BY canonical_key,scope,id"
    ))?;
    let rows = statement.query_map(params![user_id, now], |row| {
        Ok((
            row.get::<_, String>(0)?,
            ActivityMemory {
                id: row.get(1)?,
                scope: row.get(2)?,
                namespace: row.get(3)?,
                content: row.get(4)?,
            },
        ))
    })?;
    let mut groups: BTreeMap<String, Vec<ActivityMemory>> = BTreeMap::new();
    for row in rows {
        let (canonical_key, memory) = row?;
        groups.entry(topic_key(&canonical_key)).or_default().push(memory);
    }
    for (canonical_key, memories) in groups {
        let Some(candidate) = cross_scope_candidate(&memories) else {
            continue;
        };
        let Some(target_id) = upsert_global_memory(
            conn,
            user_id,
            now,
            &candidate.namespace,
            &canonical_key,
            &normalize_label(&canonical_key),
            &candidate.content,
            Some(&candidate.source_ids),
            report,
        )?
        else {
            continue;
        };
        link_supports_consolidation(conn, &target_id, &candidate.source_ids, now)?;
    }
    Ok(())
}

/// Activity memories are keyed `namespace.activity.topic`, so the same topic
/// learned in two modules has two different canonical keys. Rule A compares
/// the topic, not the activity-scoped spelling; a key without an activity
/// segment is already a topic key and stays unchanged.
fn topic_key(canonical_key: &str) -> String {
    let mut segments = canonical_key.split('.');
    let Some(namespace) = segments.next() else {
        return canonical_key.to_owned();
    };
    let rest: Vec<&str> = segments.collect();
    match rest.split_first() {
        Some((activity, topic)) if !topic.is_empty() && is_activity_segment(activity) => {
            format!("{namespace}.{}", topic.join("."))
        }
        _ => canonical_key.to_owned(),
    }
}

fn is_activity_segment(value: &str) -> bool {
    matches!(value, "reading" | "writing" | "listening" | "vocabulary")
}

struct CrossScopeCandidate {
    content: String,
    namespace: String,
    source_ids: Vec<String>,
}

/// A group qualifies only when every row agrees on namespace.
/// Disagreement is ambiguous, so the group is skipped rather than guessed.
fn cross_scope_candidate(memories: &[ActivityMemory]) -> Option<CrossScopeCandidate> {
    let scopes: BTreeSet<&str> = memories
        .iter()
        .map(|memory| memory.scope.as_str())
        .collect();
    if scopes.len() < 2 {
        return None;
    }
    let namespace = memories.first()?.namespace.clone();
    if memories
        .iter()
        .any(|memory| memory.namespace != namespace)
    {
        return None;
    }
    let mut contents: Vec<&str> = Vec::new();
    for memory in memories {
        let content = memory.content.as_str();
        if !content.trim().is_empty() && !contents.contains(&content) {
            contents.push(content);
        }
    }
    let content = join_whole(&contents, CONSOLIDATED_CONTENT_BYTES);
    if content.is_empty() || !is_safe_for_prompt(&content) {
        return None;
    }
    Some(CrossScopeCandidate {
        content,
        namespace,
        source_ids: memories.iter().map(|memory| memory.id.clone()).collect(),
    })
}

/// Insert the global memory, or refresh an existing active one. Returns the
/// target id, or `None` when the user already archived/forgot this key or a new
/// insert would exceed the scope cap.
#[allow(clippy::too_many_arguments)]
fn upsert_global_memory(
    conn: &Connection,
    user_id: &str,
    now: &str,
    namespace: &str,
    canonical_key: &str,
    normalized_label: &str,
    content: &str,
    source_ids: Option<&[String]>,
    report: &mut CrossModuleReport,
) -> DbResult<Option<String>> {
    let existing = conn
        .query_row(
            "SELECT id,content,source_class FROM memory_items
             WHERE user_id=?1 AND scope='global' AND canonical_key=?2 AND status='active'
             ORDER BY id LIMIT 1",
            params![user_id, canonical_key],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    if let Some((id, stored_content, source_class)) = existing {
        if source_class == "user_explicit" {
            return Ok(None);
        }
        if stored_content != content {
            // Content changed: refresh it, confirm freshness, and bump the
            // version the same way REFINE/REINFORCE/archive do, so a stale
            // `expected_version` can never archive the row the pass just wrote.
            conn.execute(
                "UPDATE memory_items
                 SET content=?1,content_hash=?2,version=version+1,
                     last_observed_at=?3,updated_at=?3
                 WHERE id=?4 AND status='active'",
                params![content, hash_text(content), now, id],
            )?;
            report.updated.push(canonical_key.to_owned());
            report.changes.push(WeeklyMemoryChange {
                action: "REFINE".into(),
                memory_id: id.clone(),
                statement: content.to_owned(),
            });
        } else {
            // Unchanged: the pass still observed it now. Without this the stale
            // sweep could archive a memory the weekly pass just confirmed.
            // `updated_at` stays the last content change.
            conn.execute(
                "UPDATE memory_items SET last_observed_at=?1 WHERE id=?2 AND status='active'",
                params![now, id],
            )?;
        }
        return Ok(Some(id));
    }

    // No active row. The user may have archived ("inaccurate", "outdated", "not
    // about me") or forgotten a memory this pass promoted earlier; that verdict
    // is durable, so the content must not come back.
    if promotion_was_rejected(conn, user_id, canonical_key, source_ids)? {
        return Ok(None);
    }

    let active_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM memory_items
         WHERE user_id=?1 AND scope='global' AND status='active'",
        [user_id],
        |row| row.get(0),
    )?;
    if active_count >= MAX_ACTIVE_MEMORY_PER_SCOPE as i64 {
        return Ok(None);
    }

    let id = format!("mem-{}", Uuid::new_v4());
    conn.execute(
        "INSERT INTO memory_items (
           id,user_id,namespace,scope,canonical_key,normalized_label,content,
           status,source_class,confidence,
           improvement_state,first_observed_at,last_observed_at,version,created_by,
           content_hash,created_at,updated_at
         ) VALUES (?1,?2,?3,'global',?4,?5,?6,'active','consolidated',?7,
                   'baseline',?8,?8,1,?9,?10,?8,?8)",
        params![
            id,
            user_id,
            namespace,
            canonical_key,
            normalized_label,
            content,
            CONSOLIDATED_CONFIDENCE,
            now,
            CROSS_MODULE_CREATED_BY,
            hash_text(content),
        ],
    )?;
    report.promoted.push(canonical_key.to_owned());
    report.changes.push(WeeklyMemoryChange {
        action: "ADD".into(),
        memory_id: id.clone(),
        statement: content.to_owned(),
    });
    Ok(Some(id))
}

/// Whether the user already took this promotion away. Two independent traces:
///
/// * any `global` row with the same canonical key that is no longer active —
///   archive keeps the key, so this covers both archive verdicts;
/// * for rule A, the `supports_consolidation` lineage from the activity memories
///   that back the candidate. Forget redacts the key itself, but the edge keeps
///   pointing at the stable id, whose status is then `deleted`.
///
/// Rejection feedback is checked as well as status because the verdict is the
/// user's decision, not a side effect of the archive transition.
fn promotion_was_rejected(
    conn: &Connection,
    user_id: &str,
    canonical_key: &str,
    source_ids: Option<&[String]>,
) -> DbResult<bool> {
    let revoked: bool = conn.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM memory_items m
            WHERE m.user_id=?1 AND m.scope='global' AND m.canonical_key=?2
              AND (m.status <> 'active' OR EXISTS(
                    SELECT 1 FROM memory_feedback f
                     WHERE f.memory_id=m.id AND f.user_id=?1
                       AND f.feedback_kind IN ('inaccurate','outdated','not_about_me'))))",
        params![user_id, canonical_key],
        |row| row.get(0),
    )?;
    if revoked {
        return Ok(true);
    }
    let Some(source_ids) = source_ids.filter(|ids| !ids.is_empty()) else {
        return Ok(false);
    };
    let sources = json!(source_ids).to_string();
    let rejected_by_lineage: bool = conn.query_row(
        "SELECT EXISTS(
           SELECT 1
             FROM memory_relations r
             JOIN memory_items t ON t.id=r.target_memory_id
            WHERE r.relation_kind='supports_consolidation'
              AND r.source_memory_id IN (SELECT value FROM json_each(?2))
              AND t.user_id=?1 AND t.scope='global'
              AND (t.status <> 'active' OR EXISTS(
                    SELECT 1 FROM memory_feedback f
                     WHERE f.memory_id=t.id AND f.user_id=?1
                       AND f.feedback_kind IN ('inaccurate','outdated','not_about_me'))))",
        params![user_id, sources],
        |row| row.get(0),
    )?;
    Ok(rejected_by_lineage)
}

/// Idempotent support edges: one row per contributing memory. The unique index
/// is the dedupe, so an existing edge keeps its original id.
fn link_supports_consolidation(
    conn: &Connection,
    target_id: &str,
    source_ids: &[String],
    now: &str,
) -> DbResult<()> {
    let mut linked: BTreeSet<&str> = BTreeSet::new();
    for source_id in source_ids {
        if !linked.insert(source_id.as_str()) {
            continue;
        }
        let exists: bool = conn.query_row(
            "SELECT EXISTS(
               SELECT 1 FROM memory_relations
               WHERE source_memory_id=?1 AND target_memory_id=?2
                 AND relation_kind='supports_consolidation'
             )",
            params![source_id, target_id],
            |row| row.get(0),
        )?;
        if exists {
            continue;
        }
        conn.execute(
            "INSERT INTO memory_relations (
               id,source_memory_id,target_memory_id,relation_kind,created_at
             ) VALUES (?1,?2,?3,'supports_consolidation',?4)",
            params![
                format!("mrel-{}", Uuid::new_v4()),
                source_id,
                target_id,
                now
            ],
        )?;
    }
    Ok(())
}

/// Joins whole statements with " / " while the result stays within `max_bytes`.
/// A statement that would overflow is skipped (a later shorter one may still fit),
/// so a statement is never cut; an empty result means nothing fit.
fn join_whole(statements: &[&str], max_bytes: usize) -> String {
    let mut joined = String::new();
    for statement in statements {
        let separator = if joined.is_empty() { "" } else { " / " };
        if joined.len() + separator.len() + statement.len() <= max_bytes {
            joined.push_str(separator);
            joined.push_str(statement);
        }
    }
    joined
}
