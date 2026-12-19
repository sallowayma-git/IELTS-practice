//! Writing draft repository + idempotent submit tokens (Phase 5).

use std::borrow::Cow;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};

use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, WritingTaskType};
use ielts_domain::dto::{
    AttemptRecord, CloneWritingDraftCommand, SaveDraftCommand, SubmitAttemptCommand,
};
use uuid::Uuid;

use crate::attempts::{parse_writing_task_type, upsert_attempt};
use crate::sqlite::{DbError, DbResult};

use super::topics::{normalize_chart_facts, validate_inline_chart_image};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingDraft {
    pub attempt_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    /// Durable attempt identity: retry/resume must never infer this from a
    /// missing asset id or a prompt string. It is absent only for a malformed
    /// legacy orphan, which remains readable but cannot be retried blindly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<AttemptMode>,
    pub content_text: String,
    pub prompt_snapshot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_facts: Option<String>,
    pub task_type: Option<WritingTaskType>,
    pub word_count: u32,
    pub idempotency_key: Option<String>,
    pub duration_ms: u64,
    pub updated_at: String,
}

pub fn save_writing_draft(conn: &Connection, cmd: &SaveDraftCommand) -> DbResult<WritingDraft> {
    save_writing_draft_with_chart_selection(conn, cmd, false)
}

pub fn save_writing_draft_with_chart_selection(
    conn: &Connection,
    cmd: &SaveDraftCommand,
    use_current_catalog_chart: bool,
) -> DbResult<WritingDraft> {
    save_writing_draft_if_unchanged(conn, cmd, use_current_catalog_chart, None)
}

pub fn save_writing_draft_if_unchanged(
    conn: &Connection,
    cmd: &SaveDraftCommand,
    use_current_catalog_chart: bool,
    expected_draft: Option<&WritingDraft>,
) -> DbResult<WritingDraft> {
    if cmd.activity != Activity::Writing {
        return Err(DbError::Validation(
            "save_writing_draft requires activity=writing".into(),
        ));
    }
    if !matches!(cmd.mode, AttemptMode::Freeform | AttemptMode::Bank) {
        return Err(DbError::Validation(
            "writing drafts require mode=freeform or mode=bank".into(),
        ));
    }
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("idempotency_key required".into()));
    }
    let task_type = cmd.task_type.ok_or_else(|| {
        DbError::Validation("writing drafts require an explicit task_type (task1 or task2)".into())
    })?;
    let chart_facts = normalize_chart_facts(cmd.chart_facts.as_deref())?;
    let chart_facts =
        chart_facts.filter(|_| task_type == WritingTaskType::Task1 && cmd.asset_id.is_none());

    // Take the write lock before inspecting an existing attempt.  A stale
    // autosave must either see the newer terminal state and fail, or lose the
    // write race; it must never overwrite that state with `draft`.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    super::simulation::reject_ordinary_write(&tx, &cmd.attempt_id)?;
    // Submission clears the shared compose slot only if it still holds the
    // saved version. A chart-only edit can leave writing_drafts.updated_at
    // unchanged because the chart and duration live on the attempt.
    if let Some(expected) = expected_draft {
        if get_writing_draft(&tx, &cmd.attempt_id)?.as_ref() != Some(expected) {
            return Err(DbError::Validation("writing draft changed before cleanup".into()));
        }
    }
    let cloned_source = if has_cloned_chart_source(&tx, &cmd.attempt_id)? {
        get_writing_draft(&tx, &cmd.attempt_id)?
    } else {
        None
    };
    let select_catalog_chart = use_current_catalog_chart
        && task_type == WritingTaskType::Task1
        && cmd.mode == AttemptMode::Bank
        && cmd.asset_id.is_some();
    let preserve_chart = !select_catalog_chart
        && cloned_source.as_ref().is_some_and(|draft| {
            draft.asset_id == cmd.asset_id
                && draft.mode == Some(cmd.mode)
                && comparable_prompt(draft.prompt_snapshot.as_deref())
                    == comparable_prompt(cmd.prompt_snapshot.as_deref())
                && draft.task_type == Some(task_type)
                && (draft.asset_id.is_some() || draft.chart_facts == chart_facts)
        });
    let prompt_snapshot = if preserve_chart {
        cloned_source
            .as_ref()
            .and_then(|draft| draft.prompt_snapshot.clone())
    } else {
        cmd.prompt_snapshot.clone()
    };
    if !preserve_chart {
        validate_topic_task_type(&tx, cmd.asset_id.as_deref(), task_type)?;
    }
    let existing_open_status = ensure_open_writing_draft_scope(&tx, cmd)?;

    let now = chrono::Utc::now().to_rfc3339();
    let content = cmd.content_text.clone().unwrap_or_default();
    let word_count = count_words(&content);
    let title_snapshot = title_from_prompt(prompt_snapshot.as_deref());

    let stored: Option<u64> = tx
        .query_row("SELECT duration_ms FROM attempts WHERE id = ?1", [&cmd.attempt_id], |row| row.get(0))
        .optional()?;
    let duration_ms = cmd.duration_ms.or(stored).unwrap_or(0);

    // A new attempt begins as a draft.  An already-active attempt stays
    // active: autosave changes its content, never its lifecycle direction.
    let attempt = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: cmd.attempt_id.clone(),
        activity: Activity::Writing,
        asset_id: cmd.asset_id.clone(),
        mode: cmd.mode,
        suite_id: None,
        status: existing_open_status.unwrap_or(AttemptStatus::Draft),
        started_at: now.clone(),
        submitted_at: None,
        completed_at: None,
        duration_ms,
        score_value: None,
        score_scale: None,
        correct_count: None,
        question_count: None,
        title_snapshot,
        prompt_snapshot: None,
        content_text: None,
        task_type: Some(task_type),
        answers: vec![],
        annotations: vec![],
    };
    upsert_attempt(&tx, &attempt)?;
    let chart_facts = if preserve_chart {
        cloned_source.and_then(|draft| draft.chart_facts)
    } else {
        if cloned_source.is_some() {
            clear_cloned_chart_source(&tx, &cmd.attempt_id)?;
        }
        set_chart_snapshot(&tx, &cmd.attempt_id, chart_facts.as_deref(), None)?;
        chart_facts
    };

    let saved = tx.execute(
        "INSERT INTO writing_drafts (
            attempt_id, content_text, prompt_snapshot, word_count, idempotency_key, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(attempt_id) DO UPDATE SET
            content_text = excluded.content_text,
            prompt_snapshot = excluded.prompt_snapshot,
            word_count = excluded.word_count,
            idempotency_key = excluded.idempotency_key,
            updated_at = excluded.updated_at
         WHERE (content_text,prompt_snapshot,word_count) IS NOT (?2,?3,?4)",
        params![
            cmd.attempt_id,
            content,
            prompt_snapshot,
            word_count as i64,
            cmd.idempotency_key,
            now,
        ],
    )?;

    if saved == 0 {
        let unchanged = get_writing_draft(&tx, &cmd.attempt_id)?
            .ok_or_else(|| DbError::Validation("missing draft".into()))?;
        tx.commit()?;
        return Ok(unchanged);
    }
    tx.commit()?;

    Ok(WritingDraft {
        attempt_id: cmd.attempt_id.clone(),
        asset_id: cmd.asset_id.clone(),
        mode: Some(cmd.mode),
        content_text: content,
        prompt_snapshot,
        chart_facts,
        task_type: Some(task_type),
        word_count,
        idempotency_key: Some(cmd.idempotency_key.clone()),
        duration_ms,
        updated_at: now,
    })
}

/// The draft as the learner opens it: what another device saved meanwhile is
/// merged in first. Sync itself reads through `get_writing_draft`.
pub fn open_writing_draft(conn: &Connection, attempt_id: &str) -> DbResult<Option<WritingDraft>> {
    let _ = crate::device_sync::adopt_on_open(conn, &format!("v:draft:{attempt_id}"));
    get_writing_draft(conn, attempt_id)
}

pub fn get_writing_draft(conn: &Connection, attempt_id: &str) -> DbResult<Option<WritingDraft>> {
    let mut stmt = conn.prepare(
        "SELECT d.attempt_id, a.asset_id, a.mode, d.content_text, d.prompt_snapshot,
                a.task_type, d.word_count, d.idempotency_key, d.updated_at,
                a.chart_facts_snapshot, COALESCE(a.duration_ms, 0)
         FROM writing_drafts d
         LEFT JOIN attempts a ON a.id = d.attempt_id
         WHERE d.attempt_id = ?1",
    )?;
    let mut rows = stmt.query(params![attempt_id])?;
    if let Some(row) = rows.next()? {
        let persisted_task_type: Option<String> = row.get(5)?;
        Ok(Some(WritingDraft {
            attempt_id: row.get(0)?,
            asset_id: row.get(1)?,
            mode: row
                .get::<_, Option<String>>(2)?
                .as_deref()
                .map(parse_attempt_mode),
            content_text: row.get(3)?,
            prompt_snapshot: row.get(4)?,
            chart_facts: row.get(9)?,
            task_type: parse_writing_task_type(persisted_task_type),
            word_count: row.get::<_, i64>(6)? as u32,
            idempotency_key: row.get(7)?,
            duration_ms: row.get(10)?,
            updated_at: row.get(8)?,
        }))
    } else {
        Ok(None)
    }
}

/// A submitted/evaluated writing attempt is a historical input snapshot. When a
/// learner chooses “return and edit”, copy that snapshot into a brand-new open
/// draft rather than weakening the terminal-state guard used by autosave and
/// submit.
pub fn clone_writing_draft(
    conn: &Connection,
    cmd: &CloneWritingDraftCommand,
) -> DbResult<WritingDraft> {
    if cmd.source_attempt_id.trim().is_empty() || cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation(
            "source_attempt_id and idempotency_key are required".into(),
        ));
    }

    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    if let Some(existing) = lookup_idempotency(&tx, "writing.clone", &cmd.idempotency_key)? {
        let draft = get_writing_draft(&tx, &existing.attempt_id)?.ok_or_else(|| {
            DbError::Message("writing clone idempotency points to a missing draft".into())
        })?;
        tx.commit()?;
        return Ok(draft);
    }

    let source = load_existing_writing_attempt(&tx, &cmd.source_attempt_id)?.ok_or_else(|| {
        DbError::Validation(format!(
            "writing attempt does not exist: {}",
            cmd.source_attempt_id
        ))
    })?;
    if source.activity != "writing" {
        return Err(DbError::Validation(
            "only a writing attempt may be cloned to a draft".into(),
        ));
    }
    if matches!(source.status.as_str(), "draft" | "active") {
        return Err(DbError::Validation(
            "open writing attempts should be edited directly, not cloned".into(),
        ));
    }
    if source.suite_id.is_some() {
        return Err(DbError::Validation(
            "suite writing attempts cannot be cloned as a standalone draft".into(),
        ));
    }

    let source_draft = get_writing_draft(&tx, &cmd.source_attempt_id)?.ok_or_else(|| {
        DbError::Validation("source writing attempt has no durable draft snapshot".into())
    })?;
    let mode = source_draft
        .mode
        .ok_or_else(|| DbError::Validation("source writing attempt has no durable mode".into()))?;
    if !matches!(mode, AttemptMode::Freeform | AttemptMode::Bank) {
        return Err(DbError::Validation(
            "source writing attempt has an unsupported editable mode".into(),
        ));
    }
    let task_type = source_draft.task_type.ok_or_else(|| {
        DbError::Validation("source writing attempt has no durable task type".into())
    })?;

    let attempt_id = format!("attempt-{}", Uuid::new_v4());
    let now = chrono::Utc::now().to_rfc3339();
    let attempt = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: attempt_id.clone(),
        activity: Activity::Writing,
        asset_id: source_draft.asset_id.clone(),
        mode,
        suite_id: None,
        status: AttemptStatus::Draft,
        started_at: now.clone(),
        submitted_at: None,
        completed_at: None,
        duration_ms: 0,
        score_value: None,
        score_scale: None,
        correct_count: None,
        question_count: None,
        title_snapshot: title_from_prompt(source_draft.prompt_snapshot.as_deref()),
        prompt_snapshot: None,
        content_text: None,
        task_type: Some(task_type),
        answers: vec![],
        annotations: vec![],
    };
    upsert_attempt(&tx, &attempt)?;
    let chart_frozen = task_type == WritingTaskType::Task1;
    if chart_frozen {
        tx.execute(
            "UPDATE attempts SET (chart_facts_snapshot, chart_image_snapshot) =
               (SELECT chart_facts_snapshot, chart_image_snapshot FROM attempts WHERE id = ?1)
             WHERE id = ?2",
            params![cmd.source_attempt_id, attempt_id],
        )?;
    }
    tx.execute(
        "INSERT INTO writing_drafts (
            attempt_id, content_text, prompt_snapshot, word_count, idempotency_key, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            attempt_id,
            source_draft.content_text,
            source_draft.prompt_snapshot,
            source_draft.word_count as i64,
            cmd.idempotency_key,
            now,
        ],
    )?;
    tx.execute(
        "INSERT INTO attempt_idempotency (
            scope, idempotency_key, attempt_id, evaluation_id, response_json, created_at
         ) VALUES ('writing.clone', ?1, ?2, NULL, ?3, ?4)",
        params![
            cmd.idempotency_key,
            attempt.id,
            serde_json::json!({
                "attemptId": attempt.id,
                "chartSourceFrozen": chart_frozen
            }).to_string(),
            now,
        ],
    )?;
    tx.commit()?;

    Ok(WritingDraft {
        attempt_id,
        asset_id: source_draft.asset_id,
        mode: Some(mode),
        content_text: source_draft.content_text,
        prompt_snapshot: source_draft.prompt_snapshot,
        chart_facts: source_draft.chart_facts,
        task_type: Some(task_type),
        word_count: source_draft.word_count,
        idempotency_key: Some(cmd.idempotency_key.clone()),
        duration_ms: 0,
        updated_at: now,
    })
}

fn parse_attempt_mode(raw: &str) -> AttemptMode {
    match raw {
        "suite" => AttemptMode::Suite,
        "endless" => AttemptMode::Endless,
        "memorize" => AttemptMode::Memorize,
        "freeform" => AttemptMode::Freeform,
        "bank" => AttemptMode::Bank,
        _ => AttemptMode::Single,
    }
}

#[derive(Debug)]
struct ExistingWritingAttempt {
    activity: String,
    asset_id: Option<String>,
    mode: String,
    suite_id: Option<String>,
    status: String,
}

/// A draft save may create an attempt, or update the same still-open writing
/// attempt.  It is never a generic upsert: submitted, evaluating and terminal
/// attempts are immutable input snapshots for evaluation/history.
fn ensure_open_writing_draft_scope(
    conn: &Connection,
    cmd: &SaveDraftCommand,
) -> DbResult<Option<AttemptStatus>> {
    let Some(existing) = load_existing_writing_attempt(conn, &cmd.attempt_id)? else {
        return Ok(None);
    };

    let status = require_open_writing_attempt(&existing, &cmd.attempt_id)?;
    if existing.suite_id.is_some() {
        return Err(DbError::Validation(
            "writing draft belongs to another mode, session, or asset".into(),
        ));
    }
    let same_scope = existing.asset_id.as_deref() == cmd.asset_id.as_deref()
        && existing.mode == writing_attempt_mode_name(cmd.mode);
    if same_scope {
        return Ok(Some(status));
    }
    // A never-submitted draft is the compose scratch slot: the learner may
    // switch topic or mode before submitting.  Refusing that write silently
    // drops every later autosave.  Once an attempt is active its scope is
    // part of what is being evaluated and stays frozen.
    if status != AttemptStatus::Draft {
        return Err(DbError::Validation(
            "writing draft belongs to another mode, session, or asset".into(),
        ));
    }
    conn.execute(
        "UPDATE attempts SET asset_id = ?2, mode = ?3 WHERE id = ?1 AND status = 'draft'",
        params![
            cmd.attempt_id,
            cmd.asset_id,
            writing_attempt_mode_name(cmd.mode)
        ],
    )?;
    Ok(Some(status))
}

/// Submission has no creation semantics.  An idempotency replay is handled
/// before this guard, but every new submit must target an open writing attempt.
fn require_open_writing_attempt_by_id(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<AttemptStatus> {
    let existing = load_existing_writing_attempt(conn, attempt_id)?.ok_or_else(|| {
        DbError::Validation(format!("writing attempt does not exist: {attempt_id}"))
    })?;
    require_open_writing_attempt(&existing, attempt_id)
}

fn require_open_writing_attempt(
    existing: &ExistingWritingAttempt,
    attempt_id: &str,
) -> DbResult<AttemptStatus> {
    if existing.activity != "writing" {
        return Err(DbError::Validation(format!(
            "attempt is not a writing attempt: {attempt_id}"
        )));
    }
    match existing.status.as_str() {
        "draft" => Ok(AttemptStatus::Draft),
        "active" => Ok(AttemptStatus::Active),
        _ => Err(DbError::Validation(
            "only an open writing attempt may be changed".into(),
        )),
    }
}

fn load_existing_writing_attempt(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<ExistingWritingAttempt>> {
    conn.query_row(
        "SELECT activity, asset_id, mode, suite_id, status FROM attempts WHERE id = ?1",
        params![attempt_id],
        |row| {
            Ok(ExistingWritingAttempt {
                activity: row.get(0)?,
                asset_id: row.get(1)?,
                mode: row.get(2)?,
                suite_id: row.get(3)?,
                status: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn writing_attempt_mode_name(mode: AttemptMode) -> &'static str {
    match mode {
        AttemptMode::Single => "single",
        AttemptMode::Suite => "suite",
        AttemptMode::Endless => "endless",
        AttemptMode::Memorize => "memorize",
        AttemptMode::Freeform => "freeform",
        AttemptMode::Bank => "bank",
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedCatalogChart {
    pub topic_id: String,
    pub updated_at: String,
}

/// Mark attempt submitted. Idempotent: same key returns prior attempt_id without re-mutating.
pub fn submit_writing_attempt(
    conn: &Connection,
    cmd: &SubmitAttemptCommand,
) -> DbResult<AttemptRecord> {
    submit_writing_attempt_with_catalog_chart(conn, cmd, None)
}

pub fn submit_writing_attempt_with_catalog_chart(
    conn: &Connection,
    cmd: &SubmitAttemptCommand,
    expected_catalog_chart: Option<&ExpectedCatalogChart>,
) -> DbResult<AttemptRecord> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("idempotency_key required".into()));
    }

    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    super::simulation::reject_ordinary_write(&tx, &cmd.attempt_id)?;
    if let Some(existing) = lookup_idempotency(&tx, "writing.submit", &cmd.idempotency_key)? {
        let attempt = load_attempt_minimal(&tx, &existing.attempt_id)?;
        tx.commit()?;
        return Ok(attempt);
    }

    let now = chrono::Utc::now().to_rfc3339();
    require_open_writing_attempt_by_id(&tx, &cmd.attempt_id)?;
    let draft = get_writing_draft(&tx, &cmd.attempt_id)?
        .ok_or_else(|| DbError::Validation(format!("no draft for {}", cmd.attempt_id)))?;

    if draft.content_text.trim().is_empty() {
        return Err(DbError::Validation("cannot submit empty essay".into()));
    }

    snapshot_chart_source_at_revision(&tx, &draft, draft.task_type, expected_catalog_chart)?;
    let mut attempt = load_attempt_minimal(&tx, &cmd.attempt_id)?;
    attempt.status = AttemptStatus::Submitted;
    attempt.submitted_at = Some(now.clone());
    attempt.content_text = Some(draft.content_text.clone());
    attempt.prompt_snapshot = draft.prompt_snapshot.clone();
    upsert_attempt(&tx, &attempt)?;
    crate::device_sync::settle_local_submission(&tx, &attempt.id)?;

    let response = serde_json::json!({ "attemptId": attempt.id, "status": "submitted" });
    tx.execute(
        "INSERT INTO attempt_idempotency (scope, idempotency_key, attempt_id, evaluation_id, response_json, created_at)
         VALUES ('writing.submit', ?1, ?2, NULL, ?3, ?4)",
        params![
            cmd.idempotency_key,
            attempt.id,
            response.to_string(),
            now
        ],
    )?;

    tx.commit()?;

    Ok(attempt)
}

/// Resolve linked chart facts and image together when the draft becomes immutable.
pub(super) fn snapshot_chart_source(
    conn: &Connection,
    draft: &WritingDraft,
    task_type: Option<WritingTaskType>,
) -> DbResult<Option<String>> {
    snapshot_chart_source_at_revision(conn, draft, task_type, None)
}

fn snapshot_chart_source_at_revision(
    conn: &Connection,
    draft: &WritingDraft,
    task_type: Option<WritingTaskType>,
    expected: Option<&ExpectedCatalogChart>,
) -> DbResult<Option<String>> {
    if let Some(expected) = expected {
        if task_type != Some(WritingTaskType::Task1)
            || draft.mode != Some(AttemptMode::Bank)
            || draft.asset_id.as_deref() != Some(expected.topic_id.as_str())
        {
            return Err(DbError::WritingTopicChanged);
        }
    }
    if task_type != Some(WritingTaskType::Task1) {
        return Ok(None);
    }
    if has_cloned_chart_source(conn, &draft.attempt_id)? {
        return if expected.is_some() {
            Err(DbError::WritingTopicChanged)
        } else {
            Ok(draft.chart_facts.clone())
        };
    }
    let Some(asset_id) = draft.asset_id.as_deref() else {
        return Ok(draft.chart_facts.clone());
    };
    let topic = conn
        .query_row(
            "SELECT wt.chart_facts, wt.image_path, pa.updated_at
             FROM writing_topics wt JOIN practice_assets pa ON pa.id = wt.asset_id
             WHERE wt.asset_id = ?1 AND wt.task_type = 'task1'",
            [asset_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    if let Some(expected) = expected {
        if !topic.as_ref().is_some_and(|(_, _, updated_at)| updated_at == &expected.updated_at) {
            return Err(DbError::WritingTopicChanged);
        }
    }
    let (facts, image, _) = topic.unwrap_or_default();
    // Current uploads are self-contained data URLs. Opaque legacy paths
    // cannot identify immutable content and are not displayed by the client.
    let image = image.map(|s| crate::charts::expand(conn,s)).transpose()?
        .filter(|value| validate_inline_chart_image(value).is_ok());
    set_chart_snapshot(conn, &draft.attempt_id, facts.as_deref(), image.as_deref())?;
    Ok(facts)
}

fn set_chart_snapshot(
    conn: &Connection,
    attempt_id: &str,
    facts: Option<&str>,
    image: Option<&str>,
) -> DbResult<()> {
    let image = image.map(|v| crate::charts::store(conn,v)).transpose()?;
    conn.execute(
        "UPDATE attempts SET chart_facts_snapshot = ?1, chart_image_snapshot = ?2 WHERE id = ?3
         AND (chart_facts_snapshot,chart_image_snapshot) IS NOT (?1,?2)",
        params![facts, image, attempt_id],
    )?;
    Ok(())
}

fn has_cloned_chart_source(conn: &Connection, attempt_id: &str) -> DbResult<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM attempt_idempotency
         WHERE scope = 'writing.clone' AND attempt_id = ?1
           AND json_extract(response_json, '$.chartSourceFrozen') = 1)",
        [attempt_id],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

fn clear_cloned_chart_source(conn: &Connection, attempt_id: &str) -> DbResult<()> {
    conn.execute(
        "UPDATE attempt_idempotency
         SET response_json = json_remove(response_json, '$.chartSourceFrozen')
         WHERE scope = 'writing.clone' AND attempt_id = ?1",
        [attempt_id],
    )?;
    Ok(())
}

#[derive(Debug)]
struct IdemRow {
    attempt_id: String,
}

fn lookup_idempotency(conn: &Connection, scope: &str, key: &str) -> DbResult<Option<IdemRow>> {
    let mut stmt = conn.prepare(
        "SELECT attempt_id FROM attempt_idempotency WHERE scope = ?1 AND idempotency_key = ?2",
    )?;
    let mut rows = stmt.query(params![scope, key])?;
    if let Some(row) = rows.next()? {
        Ok(Some(IdemRow {
            attempt_id: row.get(0)?,
        }))
    } else {
        Ok(None)
    }
}

fn load_attempt_minimal(conn: &Connection, id: &str) -> DbResult<AttemptRecord> {
    conn.query_row(
        "SELECT id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, completed_at,
                duration_ms, score_value, score_scale, correct_count, question_count, title_snapshot,
                prompt_snapshot, content_text, schema_version, task_type
         FROM attempts WHERE id = ?1",
        params![id],
        |row| {
            use ielts_domain::domain::ScoreScale;
            Ok(AttemptRecord {
                schema_version: row.get::<_, i64>(17)? as u32,
                id: row.get(0)?,
                activity: match row.get::<_, String>(1)?.as_str() {
                    "reading" => Activity::Reading,
                    "writing" => Activity::Writing,
                    "listening" => Activity::Listening,
                    "vocabulary" => Activity::Vocabulary,
                    value => return Err(crate::sqlite::invalid_column_value(1, value, "activity")),
                },
                asset_id: row.get(2)?,
                mode: match row.get::<_, String>(3)?.as_str() {
                    "suite" => AttemptMode::Suite,
                    "endless" => AttemptMode::Endless,
                    "memorize" => AttemptMode::Memorize,
                    "freeform" => AttemptMode::Freeform,
                    "bank" => AttemptMode::Bank,
                    _ => AttemptMode::Single,
                },
                suite_id: row.get(4)?,
                status: match row.get::<_, String>(5)?.as_str() {
                    "draft" => AttemptStatus::Draft,
                    "active" => AttemptStatus::Active,
                    "submitted" => AttemptStatus::Submitted,
                    "reviewing" => AttemptStatus::Reviewing,
                    "cancelled" => AttemptStatus::Cancelled,
                    "failed" => AttemptStatus::Failed,
                    "interrupted" => AttemptStatus::Interrupted,
                    _ => AttemptStatus::Completed,
                },
                started_at: row.get(6)?,
                submitted_at: row.get(7)?,
                completed_at: row.get(8)?,
                duration_ms: row.get::<_, i64>(9)? as u64,
                score_value: row.get(10)?,
                score_scale: row.get::<_, Option<String>>(11)?.and_then(|s| match s.as_str() {
                    "ratio" => Some(ScoreScale::Ratio),
                    "band9" => Some(ScoreScale::Band9),
                    _ => None,
                }),
                correct_count: row.get(12)?,
                question_count: row.get::<_, Option<i64>>(13)?.map(|v| v as u32),
                title_snapshot: row.get(14)?,
                prompt_snapshot: row.get(15)?,
                content_text: row.get(16)?,
                task_type: parse_writing_task_type(row.get(18)?),
                answers: vec![],
                annotations: vec![],
            })
        },
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => {
            DbError::Validation(format!("attempt not found: {id}"))
        }
        other => other.into(),
    })
}

fn count_words(text: &str) -> u32 {
    text.split_whitespace().filter(|w| !w.is_empty()).count() as u32
}

/// Autosave wraps the question in editor metadata; submitted drafts may have
/// the same question as plain text. Only unwrap the recognized editor shape.
fn comparable_prompt(prompt: Option<&str>) -> Option<Cow<'_, str>> {
    #[derive(serde::Deserialize)]
    struct EditorPrompt {
        task_type: String,
        topic_mode: String,
        topic_text: String,
    }

    let prompt = prompt?.trim();
    let metadata = serde_json::from_str::<EditorPrompt>(prompt)
        .ok()
        .filter(|metadata| {
            matches!(metadata.task_type.as_str(), "task1" | "task2")
                && matches!(metadata.topic_mode.as_str(), "bank" | "free")
        });
    Some(metadata.map_or(Cow::Borrowed(prompt), |value| {
        Cow::Owned(value.topic_text.trim().to_owned())
    }))
}

/// History list title from the first non-empty prompt line (truncated).
fn title_from_prompt(prompt: Option<&str>) -> Option<String> {
    let line = prompt?.lines().map(str::trim).find(|s| !s.is_empty())?;
    const MAX: usize = 80;
    let count = line.chars().count();
    if count <= MAX {
        Some(line.to_string())
    } else {
        let mut out: String = line.chars().take(MAX).collect();
        out.push('…');
        Some(out)
    }
}

fn validate_topic_task_type(
    conn: &Connection,
    asset_id: Option<&str>,
    task_type: WritingTaskType,
) -> DbResult<()> {
    let Some(asset_id) = asset_id.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(());
    };
    let topic_task_type: Option<String> = conn
        .query_row(
            "SELECT task_type FROM writing_topics WHERE asset_id = ?1",
            params![asset_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(topic_task_type) = parse_writing_task_type(topic_task_type) else {
        return Ok(());
    };
    if topic_task_type == task_type {
        return Ok(());
    }
    Err(DbError::Validation(format!(
        "writing topic {asset_id} belongs to a different task type"
    )))
}
