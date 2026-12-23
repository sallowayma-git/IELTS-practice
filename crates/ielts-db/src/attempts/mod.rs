//! Canonical attempt persistence (hot path).
//!
//! Lives outside `import/` — product writes must not go through "legacy import".

pub(crate) mod receipt;
pub(crate) mod time;
pub mod timeline;

use rusqlite::{params, Connection, OptionalExtension};

use ielts_domain::domain::{Activity, AttemptMode, ScoreScale, WritingTaskType};
use ielts_domain::dto::AttemptRecord;

use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

/// Complete a scored attempt inside its caller-owned transaction.
/// Provider adapters supply verified grades and keep their receipt in that same transaction.
pub fn persist_completed_attempt(
    conn: &Connection,
    attempt: &AttemptRecord,
    fingerprint: &str,
) -> DbResult<()> {
    persist_with_timeline(conn, attempt, fingerprint, None)
}

pub fn persist_with_timeline(
    conn: &Connection,
    attempt: &AttemptRecord,
    fingerprint: &str,
    progress: Option<&[crate::reading::ReadingQuestionProgress]>,
) -> DbResult<()> {
    if conn.is_autocommit()
        || attempt.status != ielts_domain::AttemptStatus::Completed
        || !matches!(attempt.activity, Activity::Reading | Activity::Listening)
        || fingerprint.is_empty()
    {
        return Err(DbError::Validation(
            "completed practice requires a transaction and revision".into(),
        ));
    }
    upsert_attempt(conn, attempt)?;
    timeline::finish(conn, attempt, progress)?;
    conn.execute(
        "UPDATE attempts SET submitted_asset_fingerprint = ?1 WHERE id = ?2",
        params![fingerprint, attempt.id],
    )?;
    match attempt.activity {
        Activity::Reading => crate::project_reading_attempt_events(conn, attempt)?,
        Activity::Listening => crate::project_listening_attempt_events(conn, attempt)?,
        _ => unreachable!(),
    };
    if attempt.suite_id.is_none() {
        crate::device_sync::settle_local_submission(conn, &attempt.id)?;
    }
    Ok(())
}

pub fn upsert_attempt(conn: &Connection, attempt: &AttemptRecord) -> DbResult<()> {
    ensure_attempt_identity(conn, attempt)?;
    ensure_task_type_scope(attempt)?;
    let now = chrono::Utc::now().to_rfc3339();
    let header = conn.execute(
        "INSERT INTO attempts (
            id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, completed_at,
            duration_ms, score_value, score_scale, correct_count, question_count, title_snapshot,
            prompt_snapshot, content_text, task_type, schema_version, created_at, updated_at
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
            ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21
        )
        ON CONFLICT(id) DO UPDATE SET
            status=excluded.status,
            submitted_at=excluded.submitted_at,
            completed_at=excluded.completed_at,
            duration_ms=excluded.duration_ms,
            score_value=excluded.score_value,
            score_scale=excluded.score_scale,
            correct_count=excluded.correct_count,
            question_count=excluded.question_count,
            title_snapshot=excluded.title_snapshot,
            prompt_snapshot=excluded.prompt_snapshot,
            content_text=excluded.content_text,
            task_type=excluded.task_type,
            updated_at=excluded.updated_at
        WHERE (status,submitted_at,completed_at,duration_ms,score_value,score_scale,
               correct_count,question_count,title_snapshot,prompt_snapshot,content_text,task_type)
           IS NOT (?6,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
        ",
        params![
            attempt.id,
            activity_str(attempt.activity),
            attempt.asset_id,
            mode_str(attempt.mode),
            attempt.suite_id,
            format!("{:?}", attempt.status).to_ascii_lowercase(),
            attempt.started_at,
            attempt.submitted_at,
            attempt.completed_at,
            attempt.duration_ms as i64,
            attempt.score_value,
            attempt.score_scale.map(|s| match s {
                ScoreScale::Ratio => "ratio",
                ScoreScale::Band9 => "band9",
            }),
            attempt.correct_count,
            attempt.question_count.map(|v| v as i64),
            attempt.title_snapshot,
            attempt.prompt_snapshot,
            attempt.content_text,
            attempt.task_type.map(writing_task_type_str),
            attempt.schema_version as i64,
            now,
            now,
        ],
    )?;

    // The incoming set is authoritative, including cleared answers. Only
    // remove missing IDs so unchanged rows never fire sync triggers.
    let ids: std::collections::HashSet<_> = attempt.answers.iter()
        .map(|a| a.question_id.as_str()).collect();
    if ids.len() != attempt.answers.len() {
        return Err(DbError::Validation("duplicate question id".into()));
    }
    let mut query = conn.prepare_cached(
        "SELECT question_id FROM attempt_answers WHERE attempt_id=?1")?;
    let mut changed = false;
    let previous = query.query_map([&attempt.id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in previous {
        if !ids.contains(id.as_str()) {
            with_delete_gate(conn, || Ok(conn.execute(
                "DELETE FROM attempt_answers WHERE attempt_id=?1 AND question_id=?2",
                params![attempt.id, id],
            )?))?;
            changed = true;
        }
    }
    let mut save = conn.prepare_cached(
        "INSERT INTO attempt_answers (
            attempt_id, question_id, answer_json, is_correct, weight, question_kind,
            change_count, visit_count, elapsed_ms, marked, answered_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT(attempt_id,question_id) DO UPDATE SET
            (answer_json,is_correct,weight,question_kind,change_count,visit_count,elapsed_ms,marked,answered_at)
            = (?3,?4,?5,?6,?7,?8,?9,?10,?11)
        WHERE (answer_json,is_correct,weight,question_kind,change_count,visit_count,elapsed_ms,marked,answered_at)
            IS NOT (?3,?4,?5,?6,?7,?8,?9,?10,?11)")?;
    for answer in &attempt.answers {
        changed |= save.execute(
            params![
                attempt.id,
                answer.question_id,
                answer.answer.to_string(),
                answer.is_correct.map(|b| if b { 1 } else { 0 }),
                answer.weight,
                answer.question_kind,
                answer.change_count as i64,
                answer.visit_count as i64,
                answer.elapsed_ms as i64,
                if answer.marked { 1 } else { 0 },
                answer.answered_at,
            ],
        )? > 0;
    }
    if changed && header == 0 {
        conn.execute("UPDATE attempts SET updated_at=?1 WHERE id=?2", params![now, attempt.id])?;
    }

    for ann in &attempt.annotations {
        let changed = conn.execute(
            // Not REPLACE: a replacement is an implicit DELETE that bypasses the
            // delete gate. Update the row in place on id conflict instead.
            "INSERT INTO attempt_annotations (
                id, attempt_id, asset_id, scope, question_id, kind, anchor_json, note_text, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(id) DO UPDATE SET
                attempt_id = excluded.attempt_id, asset_id = excluded.asset_id,
                scope = excluded.scope, question_id = excluded.question_id, kind = excluded.kind,
                anchor_json = excluded.anchor_json, note_text = excluded.note_text,
                updated_at = excluded.updated_at
            WHERE attempt_annotations.attempt_id IS excluded.attempt_id
              AND attempt_annotations.asset_id = excluded.asset_id",
            params![
                ann.id,
                ann.attempt_id,
                ann.asset_id,
                ann.scope,
                ann.question_id,
                ann.kind,
                ann.anchor.to_string(),
                ann.note_text,
                now,
                now,
            ],
        )?;
        if changed == 0 {
            return Err(DbError::Validation(format!(
                "annotation id belongs to another attempt or asset: {}",
                ann.id
            )));
        }
    }

    Ok(())
}

fn ensure_task_type_scope(attempt: &AttemptRecord) -> DbResult<()> {
    if attempt.activity == Activity::Reading && attempt.task_type.is_some() {
        return Err(DbError::Validation(
            "reading attempts cannot carry a writing task_type".into(),
        ));
    }
    Ok(())
}

fn ensure_attempt_identity(conn: &Connection, attempt: &AttemptRecord) -> DbResult<()> {
    let existing: Option<(String, Option<String>, String, Option<String>)> = conn
        .query_row(
            "SELECT activity, asset_id, mode, suite_id FROM attempts WHERE id = ?1",
            params![attempt.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((activity, asset_id, mode, suite_id)) = existing else {
        return Ok(());
    };
    if activity == activity_str(attempt.activity)
        && asset_id == attempt.asset_id
        && mode == mode_str(attempt.mode)
        && suite_id == attempt.suite_id
    {
        return Ok(());
    }
    Err(DbError::Validation(format!(
        "attempt identity is immutable: {}",
        attempt.id
    )))
}

pub fn ensure_asset_stub(
    conn: &Connection,
    asset_id: &str,
    activity: Activity,
    title: &str,
    source_key: Option<&str>,
) -> DbResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO practice_assets (
            id, activity, source_kind, source_key, title, category, difficulty, frequency,
            content_ref, schema_version, fingerprint, pdf_only, metadata_json, created_at, updated_at
        ) VALUES (
            ?1, ?2, 'imported', ?3, ?4, NULL, NULL, NULL,
            NULL, 2, ?5, 0, NULL, ?6, ?7
        )",
        params![
            asset_id,
            activity_str(activity),
            source_key,
            title,
            format!("import:{asset_id}"),
            now,
            now,
        ],
    )?;
    Ok(())
}

pub fn count_attempts(conn: &Connection) -> DbResult<i64> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM attempts", [], |r| r.get(0))?;
    Ok(n)
}

fn activity_str(activity: Activity) -> &'static str {
    match activity {
        Activity::Reading => "reading",
        Activity::Writing => "writing",
        Activity::Listening => "listening",
        Activity::Vocabulary => "vocabulary",
    }
}

fn mode_str(mode: AttemptMode) -> &'static str {
    match mode {
        AttemptMode::Single => "single",
        AttemptMode::Suite => "suite",
        AttemptMode::Endless => "endless",
        AttemptMode::Memorize => "memorize",
        AttemptMode::Freeform => "freeform",
        AttemptMode::Bank => "bank",
    }
}

pub(crate) fn writing_task_type_str(task_type: WritingTaskType) -> &'static str {
    match task_type {
        WritingTaskType::Task1 => "task1",
        WritingTaskType::Task2 => "task2",
    }
}

pub(crate) fn parse_writing_task_type(raw: Option<String>) -> Option<WritingTaskType> {
    raw.as_deref().and_then(WritingTaskType::parse_loose)
}
