//! Sets that mix subjects, and the runs through them.
//!
//! Exam pages know nothing about sets: a member is practised as usual. One
//! ordinary submission goes to the member opened most recently before it, among
//! the unfinished members of all running sets. The link is made once;
//! `submitted_at` keeps the member done when its attempt is deleted later.

use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use ielts_domain::authored::AUTHORED_ASSET_PREFIX;

use crate::authoring::{latest_version_of, recording_ready};
use crate::{DbError, DbResult};

const MAX_ITEMS: usize = 12;

// Error codes the pages word.
const NO_TITLE: &str = "practice_sets.title";
const BAD_COUNT: &str = "practice_sets.count";
const REPEATED: &str = "practice_sets.repeated";
const MISSING_PAPER: &str = "practice_sets.missing_paper";
const NOT_FOUND: &str = "practice_sets.not_found";
const CLOSED: &str = "practice_sets.closed";
const AUDIO_MISSING: &str = "practice_sets.audio_missing";

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    /// My sets, the runs still going and the latest finished ones.
    List,
    Candidates { activity: String },
    Create { title: String, asset_ids: Vec<String> },
    Update { id: String, title: String, asset_ids: Vec<String> },
    Delete { id: String },
    /// The set's running session, or a new one.
    Start { id: String },
    Session { id: String },
    Open { session_id: String, position: u32 },
    Cancel { session_id: String },
}

struct Paper {
    asset_id: String,
    activity: String,
    title: String,
    /// Deleted, or not answerable.
    missing: bool,
    audio_missing: bool,
}

/// `dir` is the app's authored folder, where recordings are.
pub fn apply(conn: &Connection, dir: &Path, action: Action) -> DbResult<Value> {
    let tx = conn.unchecked_transaction()?;
    let value = match action {
        Action::List => list(&tx, dir)?,
        Action::Candidates { activity } => json!({ "items": candidates(&tx, dir, &activity)? }),
        Action::Create { title, asset_ids } => {
            let id = format!("set-{}", Uuid::new_v4());
            tx.execute(
                "INSERT INTO practice_sets (id, title, created_at, updated_at) VALUES (?1, '', ?2, ?2)",
                params![id, now()],
            )?;
            save_set(&tx, dir, &id, &title, &asset_ids)?
        }
        Action::Update { id, title, asset_ids } => save_set(&tx, dir, &id, &title, &asset_ids)?,
        Action::Delete { id } => delete_set(&tx, &id)?,
        Action::Start { id } => start(&tx, dir, &id)?,
        Action::Session { id } => read_session(&tx, dir, &id)?,
        Action::Open { session_id, position } => open(&tx, dir, &session_id, position)?,
        Action::Cancel { session_id } => cancel(&tx, dir, &session_id)?,
    };
    tx.commit()?;
    Ok(value)
}

fn rejected(code: &str) -> DbError {
    DbError::Validation(code.into())
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

/// An authored recording is not in backups, so it can be absent here.
fn audio_missing(conn: &Connection, dir: &Path, activity: &str, asset_id: &str) -> DbResult<bool> {
    Ok(activity == "listening"
        && asset_id.starts_with(AUTHORED_ASSET_PREFIX)
        && !recording_ready(conn, dir, asset_id)?)
}

fn mark_audio(conn: &Connection, dir: &Path, items: &mut [Value]) -> DbResult<()> {
    for item in items {
        let activity = item["activity"].as_str().unwrap_or_default();
        let asset_id = item["assetId"].as_str().unwrap_or_default();
        let absent = audio_missing(conn, dir, activity, asset_id)?;
        item["audioMissing"] = absent.into();
    }
    Ok(())
}

// Candidate lists and saved sets must agree on which built-in exams can be scored.
const BUILTIN: &str = "pa.source_kind = 'builtin' AND pa.pdf_only = 0
    AND (pa.activity = 'listening' OR (pa.activity = 'reading'
         AND pa.id NOT GLOB 'idictation-reading-*'
         AND CASE WHEN json_valid(pa.metadata_json)
                  THEN json_extract(pa.metadata_json, '$.answerable') ELSE 0 END IS 1))";

fn available(activity: &str, path: Option<&str>) -> bool {
    activity == "writing" || path.is_some_and(|path| Path::new(path).is_file())
}

/// What a set member points at today. An authored paper is its newest version.
fn paper(conn: &Connection, dir: &Path, asset_id: &str) -> DbResult<Option<Paper>> {
    let newest = if asset_id.starts_with(AUTHORED_ASSET_PREFIX) {
        latest_version_of(conn, asset_id)?
    } else {
        None
    };
    let asset_id = newest.as_deref().unwrap_or(asset_id);
    let row = conn
        .query_row(
            &format!("SELECT pa.activity, pa.title, pa.content_ref,
                    CASE WHEN pa.activity = 'writing'
                         THEN EXISTS(SELECT 1 FROM writing_topics w WHERE w.asset_id = pa.id)
                         ELSE {BUILTIN}
                    END
             FROM practice_assets pa WHERE pa.id = ?1"),
            [asset_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((activity, title, path, answerable)) = row else {
        return Ok(None);
    };
    let missing = !(answerable || newest.is_some()) || !available(&activity, path.as_deref());
    let audio_missing = !missing && audio_missing(conn, dir, &activity, asset_id)?;
    Ok(Some(Paper {
        asset_id: asset_id.into(),
        activity,
        title,
        missing,
        audio_missing,
    }))
}

/// `kept` are papers the set already has: one that went missing since must not
/// block renaming or reordering. Starting a run keeps none.
fn members(conn: &Connection, dir: &Path, asset_ids: &[String], kept: &[String]) -> DbResult<Vec<Paper>> {
    if asset_ids.is_empty() || asset_ids.len() > MAX_ITEMS {
        return Err(rejected(BAD_COUNT));
    }
    let mut members: Vec<Paper> = Vec::with_capacity(asset_ids.len());
    for id in asset_ids {
        let paper = paper(conn, dir, id)?
            .filter(|paper| paper.activity != "vocabulary")
            .ok_or_else(|| rejected(MISSING_PAPER))?;
        let kept = kept.contains(&paper.asset_id);
        if paper.missing && !kept {
            return Err(rejected(MISSING_PAPER));
        }
        if paper.audio_missing && !kept {
            return Err(rejected(AUDIO_MISSING));
        }
        // One submission must not finish two members.
        if members.iter().any(|other| other.asset_id == paper.asset_id) {
            return Err(rejected(REPEATED));
        }
        members.push(paper);
    }
    Ok(members)
}

fn candidates(conn: &Connection, dir: &Path, activity: &str) -> DbResult<Vec<Value>> {
    let mut statement = conn.prepare(&format!(
        "SELECT pa.id, pa.title, COALESCE(pa.category, ''), 0 AS authored, pa.content_ref
         FROM practice_assets pa
         WHERE pa.activity = ?1 AND {BUILTIN}
         UNION ALL
         SELECT pa.id, pa.title, COALESCE(pa.category, ''), 0, pa.content_ref
         FROM practice_assets pa JOIN writing_topics w ON w.asset_id = pa.id
         WHERE ?1 = 'writing' AND pa.activity = 'writing'
         UNION ALL
         SELECT pa.id, pa.title, COALESCE(pa.category, ''), 1, pa.content_ref
         FROM authored_versions v
         JOIN authored_exams e ON e.id = v.exam_id
         JOIN practice_assets pa ON pa.id = v.asset_id
         WHERE e.activity = ?1 AND e.deleted_at IS NULL
           AND v.version = (SELECT MAX(version) FROM authored_versions WHERE exam_id = e.id)
         ORDER BY authored DESC, 3, 2, 1",
    ))?;
    let mut items = statement
        .query_map([activity], |row| {
            if !available(activity, row.get::<_, Option<String>>(4)?.as_deref()) {
                return Ok(None);
            }
            Ok(Some(json!({
                "assetId": row.get::<_, String>(0)?,
                "activity": activity,
                "title": row.get::<_, String>(1)?,
                "category": row.get::<_, String>(2)?,
                "authored": row.get::<_, bool>(3)?,
            })))
        })?
        .filter_map(Result::transpose)
        .collect::<rusqlite::Result<Vec<_>>>()?;
    mark_audio(conn, dir, &mut items)?;
    Ok(items)
}

fn save_set(
    conn: &Connection,
    dir: &Path,
    id: &str,
    title: &str,
    asset_ids: &[String],
) -> DbResult<Value> {
    let title = title.trim();
    if title.is_empty() {
        return Err(rejected(NO_TITLE));
    }
    let mut kept = Vec::new();
    for asset_id in set_asset_ids(conn, id)? {
        kept.extend(paper(conn, dir, &asset_id)?.map(|paper| paper.asset_id));
    }
    let members = members(conn, dir, asset_ids, &kept)?;
    let changed = conn.execute(
        "UPDATE practice_sets SET title = ?2, updated_at = ?3 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, title, now()],
    )?;
    if changed == 0 {
        return Err(rejected(NOT_FOUND));
    }
    conn.execute("DELETE FROM practice_set_items WHERE set_id = ?1", [id])?;
    for (position, member) in members.iter().enumerate() {
        conn.execute(
            "INSERT INTO practice_set_items (set_id, position, asset_id) VALUES (?1, ?2, ?3)",
            params![id, position as i64, member.asset_id],
        )?;
    }
    Ok(json!({ "set": set_view(conn, dir, id)? }))
}

fn set_asset_ids(conn: &Connection, id: &str) -> DbResult<Vec<String>> {
    let mut statement = conn
        .prepare("SELECT asset_id FROM practice_set_items WHERE set_id = ?1 ORDER BY position")?;
    let ids = statement
        .query_map([id], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

fn set_view(conn: &Connection, dir: &Path, id: &str) -> DbResult<Value> {
    let (title, updated_at): (String, String) = conn
        .query_row(
            "SELECT title, updated_at FROM practice_sets WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rejected(NOT_FOUND))?;
    let mut items = Vec::new();
    for asset_id in set_asset_ids(conn, id)? {
        let paper = paper(conn, dir, &asset_id)?.ok_or_else(|| rejected(NOT_FOUND))?;
        items.push(json!({
            "assetId": paper.asset_id,
            "activity": paper.activity,
            "title": paper.title,
            "missing": paper.missing,
            "audioMissing": paper.audio_missing,
        }));
    }
    Ok(json!({ "id": id, "title": title, "items": items, "updatedAt": updated_at }))
}

fn ids(conn: &Connection, sql: &str) -> DbResult<Vec<String>> {
    let mut statement = conn.prepare(sql)?;
    let ids = statement
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

const ACTIVE_SESSIONS: &str =
    "SELECT id FROM practice_set_sessions WHERE status = 'active' ORDER BY started_at DESC, id";
const FINISHED_SESSIONS: &str = "SELECT id FROM practice_set_sessions WHERE status != 'active'
     ORDER BY julianday(ended_at) DESC, ended_at DESC, id LIMIT 10";

fn list(conn: &Connection, dir: &Path) -> DbResult<Value> {
    link(conn)?;
    let sets = ids(
        conn,
        "SELECT id FROM practice_sets WHERE deleted_at IS NULL ORDER BY updated_at DESC, id",
    )?
    .iter()
    .map(|id| set_view(conn, dir, id))
    .collect::<DbResult<Vec<_>>>()?;
    let mut runs = ids(conn, ACTIVE_SESSIONS)?;
    runs.extend(ids(conn, FINISHED_SESSIONS)?);
    let sessions = runs
        .iter()
        .map(|id| session_view(conn, dir, id))
        .collect::<DbResult<Vec<_>>>()?;
    Ok(json!({ "sets": sets, "sessions": sessions }))
}

fn delete_set(conn: &Connection, id: &str) -> DbResult<Value> {
    let changed = conn.execute(
        "UPDATE practice_sets SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if changed == 0 {
        return Err(rejected(NOT_FOUND));
    }
    if let Some(session) = active_session(conn, id)? {
        end_run(conn, &session)?;
    }
    Ok(json!({ "deleted": true }))
}

fn active_session(conn: &Connection, set_id: &str) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM practice_set_sessions WHERE set_id = ?1 AND status = 'active'",
            [set_id],
            |row| row.get(0),
        )
        .optional()?)
}

fn start(conn: &Connection, dir: &Path, set_id: &str) -> DbResult<Value> {
    let title: String = conn
        .query_row(
            "SELECT title FROM practice_sets WHERE id = ?1 AND deleted_at IS NULL",
            [set_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| rejected(NOT_FOUND))?;
    // Linking may finish the running session; then this start is a new run.
    link(conn)?;
    if let Some(id) = active_session(conn, set_id)? {
        return Ok(json!({ "session": session_view(conn, dir, &id)? }));
    }
    let members = members(conn, dir, &set_asset_ids(conn, set_id)?, &[])?;
    let id = format!("set-session-{}", Uuid::new_v4());
    conn.execute(
        "INSERT INTO practice_set_sessions (id, set_id, title, status, started_at)
         VALUES (?1, ?2, ?3, 'active', ?4)",
        params![id, set_id, title, now()],
    )?;
    for (position, member) in members.iter().enumerate() {
        conn.execute(
            "INSERT INTO practice_set_session_items (session_id, position, activity, asset_id, title)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, position as i64, member.activity, member.asset_id, member.title],
        )?;
    }
    Ok(json!({ "session": session_view(conn, dir, &id)? }))
}

/// Every unlinked submission an unfinished member could take, oldest submission
/// first and, for each, the most recently opened member first. Suite, endless,
/// memorisation, writing simulation and imported records are not ordinary
/// practice. An essay counts from submission, scored or not.
const PENDING: &str = "SELECT a.id, a.submitted_at, i.session_id, i.position
     FROM practice_set_session_items i
     JOIN practice_set_sessions s ON s.id = i.session_id AND s.status = 'active'
     JOIN attempts a ON a.asset_id = i.asset_id AND a.activity = i.activity
     WHERE i.submitted_at IS NULL
       AND a.suite_id IS NULL
       AND julianday(a.submitted_at) >= julianday(i.opened_at)
       AND CASE a.activity
             WHEN 'writing' THEN a.mode = 'bank'
               AND a.status NOT IN ('draft', 'active', 'cancelled')
               AND NOT EXISTS (SELECT 1 FROM writing_simulations w
                               WHERE a.id IN (w.task1_attempt_id, w.task2_attempt_id))
             ELSE a.mode = 'single' AND a.status = 'completed'
               AND a.id NOT LIKE 'zyz-reading:%' AND a.id NOT LIKE 'atlas-listening:%'
           END
       AND NOT EXISTS (SELECT 1 FROM practice_set_session_items d WHERE d.attempt_id = a.id)
     ORDER BY julianday(a.submitted_at), a.id,
              julianday(i.opened_at) DESC, i.opened_at DESC, i.session_id, i.position";

struct Pending {
    attempt_id: String,
    submitted_at: String,
    session_id: String,
    position: u32,
}

fn pending(conn: &Connection) -> DbResult<Vec<Pending>> {
    let mut statement = conn.prepare(PENDING)?;
    let rows = statement
        .query_map([], |row| {
            Ok(Pending {
                attempt_id: row.get(0)?,
                submitted_at: row.get(1)?,
                session_id: row.get(2)?,
                position: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Hand out pending submissions across all running sessions, so the result does
/// not depend on which one is read. Then close the runs that have them all.
fn link(conn: &Connection) -> DbResult<()> {
    for row in pending(conn)? {
        // Skipped once the member has a result or the attempt has a member.
        conn.execute(
            "UPDATE practice_set_session_items SET attempt_id = ?1, submitted_at = ?2
             WHERE session_id = ?3 AND position = ?4 AND submitted_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM practice_set_session_items WHERE attempt_id = ?1)",
            params![row.attempt_id, row.submitted_at, row.session_id, row.position],
        )?;
    }
    // A finished run ended when its last member was submitted.
    conn.execute(
        "UPDATE practice_set_sessions SET status = 'completed', ended_at = (
             SELECT i.submitted_at FROM practice_set_session_items i
             WHERE i.session_id = practice_set_sessions.id
             ORDER BY julianday(i.submitted_at) DESC LIMIT 1
         )
         WHERE status = 'active'
           AND NOT EXISTS (SELECT 1 FROM practice_set_session_items i
                           WHERE i.session_id = practice_set_sessions.id
                             AND i.submitted_at IS NULL)",
        [],
    )?;
    Ok(())
}

fn read_session(conn: &Connection, dir: &Path, id: &str) -> DbResult<Value> {
    link(conn)?;
    Ok(json!({ "session": session_view(conn, dir, id)? }))
}

/// The latest opening counts. What was submitted before it is linked first, so
/// reopening never moves an earlier submission.
fn open(conn: &Connection, dir: &Path, session_id: &str, position: u32) -> DbResult<Value> {
    let (activity, asset_id): (String, String) = conn
        .query_row(
            "SELECT i.activity, i.asset_id FROM practice_set_session_items i
             JOIN practice_set_sessions s ON s.id = i.session_id AND s.status = 'active'
             WHERE i.session_id = ?1 AND i.position = ?2",
            params![session_id, position],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| rejected(CLOSED))?;
    link(conn)?;
    let unfinished = conn.execute(
        "UPDATE practice_set_session_items SET opened_at = ?3
         WHERE session_id = ?1 AND position = ?2 AND submitted_at IS NULL",
        params![session_id, position, now()],
    )?;
    // A submitted member stays viewable without its recording.
    if unfinished > 0 && audio_missing(conn, dir, &activity, &asset_id)? {
        return Err(rejected(AUDIO_MISSING));
    }
    Ok(json!({ "session": session_view(conn, dir, session_id)? }))
}

/// Work already submitted stays in the summary.
fn end_run(conn: &Connection, session_id: &str) -> DbResult<()> {
    link(conn)?;
    conn.execute(
        "UPDATE practice_set_sessions SET status = 'cancelled', ended_at = ?2
         WHERE id = ?1 AND status = 'active'",
        params![session_id, now()],
    )?;
    Ok(())
}

fn cancel(conn: &Connection, dir: &Path, session_id: &str) -> DbResult<Value> {
    end_run(conn, session_id)?;
    Ok(json!({ "session": session_view(conn, dir, session_id)? }))
}

fn session_items(conn: &Connection, dir: &Path, session_id: &str) -> DbResult<Vec<Value>> {
    // Scores are read from the attempt, never copied. A provisional offline
    // essay estimate is not a band.
    let estimate = crate::history::writing_estimate_sql();
    let mut statement = conn.prepare(&format!(
        "SELECT i.position, i.activity, i.asset_id, i.title,
                CASE WHEN i.activity = 'writing' THEN COALESCE(w.task_type, h.task_type) END,
                i.opened_at, i.attempt_id, i.submitted_at, h.correct_count, h.question_count,
                CASE WHEN NOT ({estimate}) THEN h.score_value END
         FROM practice_set_session_items i
         LEFT JOIN writing_topics w ON w.asset_id = i.asset_id
         LEFT JOIN attempts h ON h.id = i.attempt_id
         WHERE i.session_id = ?1
         ORDER BY i.position"
    ))?;
    let mut items = statement
        .query_map([session_id], |row| {
            Ok(json!({
                "position": row.get::<_, u32>(0)?,
                "activity": row.get::<_, String>(1)?,
                "assetId": row.get::<_, String>(2)?,
                "title": row.get::<_, String>(3)?,
                "taskType": row.get::<_, Option<String>>(4)?,
                "openedAt": row.get::<_, Option<String>>(5)?,
                "attemptId": row.get::<_, Option<String>>(6)?,
                "submittedAt": row.get::<_, Option<String>>(7)?,
                "correctCount": row.get::<_, Option<f64>>(8)?,
                "questionCount": row.get::<_, Option<i64>>(9)?,
                "scoreValue": row.get::<_, Option<f64>>(10)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    mark_audio(conn, dir, &mut items)?;
    Ok(items)
}

fn session_view(conn: &Connection, dir: &Path, id: &str) -> DbResult<Value> {
    let (set_id, title, status, started_at, ended_at): (
        String,
        String,
        String,
        String,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT set_id, title, status, started_at, ended_at
             FROM practice_set_sessions WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| rejected(NOT_FOUND))?;
    Ok(json!({
        "id": id,
        "setId": set_id,
        "title": title,
        "status": status,
        "startedAt": started_at,
        "endedAt": ended_at,
        "items": session_items(conn, dir, id)?,
    }))
}
