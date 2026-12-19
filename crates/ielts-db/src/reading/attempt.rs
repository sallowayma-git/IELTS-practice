//! Reading attempt drafts + idempotent submit with scoring (Phase 6).

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, ScoreScale};
use ielts_domain::dto::{
    AttemptAnswer, AttemptRecord, PracticeAssetV2, ReadingAnalysisSignals, SingleAttemptAnalysis,
};

use crate::attempts::upsert_attempt;
use crate::attempts::{persist_with_timeline, timeline};
use crate::modes::timer::{
    load_reading_timer_state, save_reading_timer_state, TimerOwnerScope, TimerState,
};
use crate::reading::analysis::analyze_reading_attempt;
use crate::reading::assets::{load_answer_key, load_controls, load_kinds};
use crate::reading::scoring::{score_attempt, AnswerComparison, ScoreSummary};
use crate::sqlite::{DbError, DbResult};

/// The exact submission fingerprint still controls grading. Only a cosmetic
/// title change may be ignored when comparing two completed attempts.
fn record_comparison_revision(
    conn: &Connection,
    asset_id: &str,
    fingerprint: &str,
    payload: &Value,
    evidence: &mut Value,
) -> DbResult<()> {
    let mut comparable = payload.clone();
    // Older receipts lack a comparison hash. A title snapshot is sufficient
    // only if substituting it reproduces the *entire* original fingerprint.
    let title_path = if comparable.pointer("/meta/title").is_some() { "/meta/title" } else { "/title" };
    let title = payload.pointer(title_path).and_then(Value::as_str);
    let mut previous = conn.prepare(
        "SELECT DISTINCT title_snapshot, submitted_asset_fingerprint FROM attempts
         WHERE activity='reading' AND status='completed' AND asset_id=?1
           AND submitted_asset_fingerprint <> ?2 AND title_snapshot <> ?3
           AND length(submitted_asset_fingerprint) = 64
         ORDER BY submitted_asset_fingerprint, title_snapshot",
    )?;
    let rows = previous.query_map(params![asset_id, fingerprint, title], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut equivalent = Vec::new();
    for row in rows {
        let (title, old) = row?;
        if let Some(slot) = comparable.pointer_mut(title_path) {
            *slot = Value::String(title);
        }
        if super::assets::fingerprint_payload(&comparable) == old {
            equivalent.push(old);
        }
    }
    if !equivalent.is_empty() {
        evidence["equivalentFingerprints"] = serde_json::json!(equivalent);
    }
    if let Some(root) = comparable.as_object_mut() {
        root.remove("title");
    }
    if let Some(meta) = comparable.get_mut("meta").and_then(Value::as_object_mut) {
        meta.remove("title");
    }
    evidence["comparisonFingerprint"] = Value::String(super::assets::fingerprint_payload(&comparable));
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct ReadingDraftCommand {
    pub attempt_id: String,
    pub asset_id: String,
    #[serde(default)]
    pub answers: Value,
    #[serde(default)]
    pub marked_questions: Vec<String>,
    #[serde(default)]
    pub question_timeline: Vec<ReadingQuestionProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_snapshot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer_snapshot: Option<TimerState>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct ReadingSubmitCommand {
    pub attempt_id: String,
    pub asset_id: String,
    /// Optional optimistic-lock fields from the asset the learner opened.
    /// The answer key is never accepted from the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_fingerprint: Option<String>,
    #[serde(default)]
    pub answers: Value,
    #[serde(default)]
    pub marked_questions: Vec<String>,
    #[serde(default)]
    pub question_timeline: Vec<ReadingQuestionProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_snapshot: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct ReadingQuestionProgress {
    pub question_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_count_version: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editing_from: Option<String>,
    #[serde(default)]
    pub change_count: u32,
    #[serde(default)]
    pub visit_count: u32,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSubmitResult {
    pub attempt: AttemptRecord,
    pub score: ScoreSummary,
    pub comparisons: Vec<AnswerComparison>,
    pub idempotent_replay: bool,
    /// Deterministic review analysis derived from `attempt` (never from an LLM).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis_signals: Option<ReadingAnalysisSignals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single_attempt_analysis: Option<SingleAttemptAnalysis>,
}

impl ReadingSubmitResult {
    /// Recompute the deterministic analysis from the scored attempt.
    pub fn with_analysis(mut self) -> Self {
        let (signals, analysis) = analyze_reading_attempt(&self.attempt).unzip();
        self.analysis_signals = signals;
        self.single_attempt_analysis = analysis;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingOpenDraft {
    pub attempt: AttemptRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_state: Option<timeline::TimelineState>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asset_version_unavailable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version_attempt: Option<AttemptRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<TimerState>,
}

pub fn save_reading_draft(conn: &Connection, cmd: &ReadingDraftCommand) -> DbResult<AttemptRecord> {
    let tx = conn.unchecked_transaction()?;
    let attempt = save_reading_draft_in_transaction(&tx, cmd)?;
    tx.commit()?;
    Ok(attempt)
}

pub fn save_reading_draft_in_transaction(
    conn: &Connection,
    cmd: &ReadingDraftCommand,
) -> DbResult<AttemptRecord> {
    save_reading_draft_in_scope(conn, cmd, AttemptMode::Single, None)
}

/// Internal mode adapters must name their ownership up front. They may never
/// create a generic attempt and mutate it into a suite/endless attempt later.
pub(crate) fn save_reading_draft_in_scope(
    conn: &Connection,
    cmd: &ReadingDraftCommand,
    mode: AttemptMode,
    suite_id: Option<&str>,
) -> DbResult<AttemptRecord> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("idempotency_key required".into()));
    }
    ensure_open_reading_attempt_scope(conn, &cmd.attempt_id, &cmd.asset_id, mode, suite_id)?;
    let asset = load_draftable_asset(
        conn,
        &cmd.asset_id,
        cmd.asset_revision,
        cmd.asset_fingerprint.as_deref(),
    )?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let now = chrono::DateTime::from_timestamp_millis(now_ms)
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339();
    let started_at: Option<String> = conn
        .query_row(
            "SELECT started_at FROM attempts WHERE id = ?1",
            params![cmd.attempt_id],
            |row| row.get(0),
        )
        .optional()?;
    let duration_ms = cmd
        .timer_snapshot
        .as_ref()
        .map(|timer| timer.elapsed_ms(now_ms))
        .unwrap_or(0);
    let answers = answers_to_vec(&cmd.answers, &cmd.marked_questions, &cmd.question_timeline);
    let attempt = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: cmd.attempt_id.clone(),
        activity: Activity::Reading,
        asset_id: Some(cmd.asset_id.clone()),
        mode,
        suite_id: suite_id.map(str::to_string),
        status: AttemptStatus::Draft,
        started_at: started_at.unwrap_or_else(|| now.clone()),
        submitted_at: None,
        completed_at: None,
        duration_ms,
        score_value: None,
        score_scale: None,
        correct_count: None,
        question_count: None,
        title_snapshot: Some(
            cmd.title_snapshot
                .clone()
                .unwrap_or_else(|| asset.title.clone()),
        ),
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers,
        annotations: vec![],
    };
    upsert_attempt(conn, &attempt)?;
    timeline::save_draft(conn, &attempt, &cmd.question_timeline)?;
    conn.execute(
        "UPDATE attempts SET submitted_asset_fingerprint = ?1 WHERE id = ?2 AND submitted_asset_fingerprint IS NOT ?1",
        params![asset.fingerprint, attempt.id],
    )?;
    if mode == AttemptMode::Single {
        if let Some(timer) = cmd.timer_snapshot.as_ref() {
            save_reading_timer_state(conn, TimerOwnerScope::Attempt, &cmd.attempt_id, timer)?;
        }
    }
    Ok(attempt)
}

pub fn submit_reading_attempt(
    conn: &Connection,
    cmd: &ReadingSubmitCommand,
) -> DbResult<ReadingSubmitResult> {
    submit_with_revisions(conn, cmd, None)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerRevision {
    answer: String,
    elapsed_ms: u64,
}

pub type Revisions = std::collections::HashMap<String, AnswerRevision>;

pub fn submit_with_revisions(
    conn: &Connection,
    cmd: &ReadingSubmitCommand,
    revisions: Option<&Revisions>,
) -> DbResult<ReadingSubmitResult> {
    let tx = conn.unchecked_transaction()?;
    let result = submit_reading_attempt_in_scope(&tx, cmd, AttemptMode::Single, None, revisions)?;
    tx.commit()?;
    Ok(result)
}

/// Modes submit in their caller-owned transaction.
pub(crate) fn submit_reading_attempt_in_scope(
    conn: &Connection,
    cmd: &ReadingSubmitCommand,
    mode: AttemptMode,
    suite_id: Option<&str>,
    revisions: Option<&Revisions>,
) -> DbResult<ReadingSubmitResult> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("idempotency_key required".into()));
    }

    // Idempotent replay
    if let Some(prev) =
        lookup_submit_response(conn, &cmd.idempotency_key, &cmd.attempt_id, &cmd.asset_id)?
    {
        return Ok(prev);
    }

    ensure_open_reading_attempt_scope(conn, &cmd.attempt_id, &cmd.asset_id, mode, suite_id)?;

    let loaded = load_answerable_asset(
        conn,
        &cmd.asset_id,
        Activity::Reading,
        cmd.asset_revision,
        cmd.asset_fingerprint.as_deref(),
    )?;
    let answer_key = load_answer_key(&loaded.payload);
    if loaded.payload["idictation"]["subject"] == "reading" {
        return Err(DbError::Validation("爱听写真题需要官方交卷".into()));
    }
    if answer_key.is_empty() {
        return Err(DbError::Validation(format!(
            "reading asset is not answerable: {}",
            cmd.asset_id
        )));
    }
    let controls = load_controls(&loaded.payload);
    let kinds = load_kinds(&loaded.payload);
    let mut user_map = value_to_map(&cmd.answers);
    super::scoring::align_checkbox_answers(&loaded.payload, &answer_key, &mut user_map);

    let (summary, comparisons) = score_attempt(&answer_key, &user_map, &controls, &kinds);
    let now = chrono::Utc::now().to_rfc3339();
    let progress = progress_by_question(&cmd.question_timeline);
    let answers = comparisons
        .iter()
        .map(|c| {
            let timeline = progress.get(&c.question_id);
            AttemptAnswer {
                question_id: c.question_id.clone(),
                answer: c.user_answer.clone(),
                is_correct: c.is_correct,
                weight: c.weight,
                question_kind: c.question_kind.clone(),
                change_count: timeline.map(|p| p.change_count).unwrap_or(0),
                visit_count: timeline.map(|p| p.visit_count).unwrap_or(0),
                elapsed_ms: timeline.map(|p| p.elapsed_ms).unwrap_or(0),
                marked: cmd
                    .marked_questions
                    .iter()
                    .any(|m| crate::reading::scoring::normalize_question_id(m) == c.question_id),
                answered_at: timeline
                    .and_then(|p| p.answered_at.clone())
                    .or_else(|| Some(now.clone())),
            }
        })
        .collect();

    let attempt = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: cmd.attempt_id.clone(),
        activity: Activity::Reading,
        asset_id: Some(cmd.asset_id.clone()),
        mode,
        suite_id: suite_id.map(str::to_string),
        status: AttemptStatus::Completed,
        started_at: now.clone(),
        submitted_at: Some(now.clone()),
        completed_at: Some(now.clone()),
        duration_ms: cmd.duration_ms.unwrap_or(0),
        score_value: Some(summary.accuracy),
        score_scale: Some(ScoreScale::Ratio),
        correct_count: Some(summary.correct),
        question_count: Some(summary.total as u32),
        title_snapshot: Some(loaded.asset.title),
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers,
        annotations: vec![],
    };

    persist_with_timeline(conn, &attempt, &loaded.asset.fingerprint, Some(&cmd.question_timeline))?;

    let result = ReadingSubmitResult {
        attempt: attempt.clone(),
        score: summary.clone(),
        comparisons: comparisons.clone(),
        idempotent_replay: false,
        analysis_signals: None,
        single_attempt_analysis: None,
    }
    .with_analysis();
    // Only retain graded transitions, never the text of a discarded answer.
    let mut evidence = serde_json::json!({
        "scoringVersion": super::scoring::LOCAL_SCORING_VERSION,
        "score": summary,
        "comparisons": comparisons,
    });
    record_comparison_revision(conn, &cmd.asset_id, &loaded.asset.fingerprint, &loaded.payload, &mut evidence)?;
    if let Some(revisions) = revisions.filter(|rows| !rows.is_empty()) {
        let mut changes = Vec::new();
        for item in &comparisons {
            let id = &item.question_id;
            let (Some(first), Some(last), Some(timing)) =
                (revisions.get(id), item.is_correct, progress.get(id)) else { continue };
            let control = controls.get(id).and_then(Value::as_str);
            if control == Some("checkbox") || item.question_kind.as_deref() == Some("multi_choice")
                || first.answer.trim().is_empty() || item.normalized_user.is_empty() { continue; }
            let (correct, tokens, _, _) = super::scoring::compare_answer(
                &Value::String(first.answer.clone()), &item.correct_answer, control);
            let Some(initial) = correct else { continue };
            if tokens == item.normalized_user { continue; }
            changes.push(serde_json::json!({
                "kind": item.question_kind, "initial": initial, "final": last,
                "elapsed": timing.elapsed_ms, "edit": first.elapsed_ms.min(timing.elapsed_ms)
            }));
        }
        if !changes.is_empty() { evidence["revisions"] = Value::Array(changes); }
    }
    let response_json = crate::attempts::receipt::encode(&attempt, evidence);
    conn.execute(
        "INSERT INTO attempt_idempotency (scope, idempotency_key, attempt_id, evaluation_id, response_json, created_at)
         VALUES ('reading.submit', ?1, ?2, NULL, ?3, ?4)",
        params![cmd.idempotency_key, cmd.attempt_id, response_json, now],
    )?;
    Ok(result)
}

/// Read the key retained by the scorer, independent of the installed edition.
pub(crate) fn retained_correct_answers(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<serde_json::Map<String, Value>>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT response_json FROM attempt_idempotency
             WHERE scope='reading.submit' AND attempt_id=?1 AND response_json IS NOT NULL
             ORDER BY created_at, idempotency_key LIMIT 1",
            params![attempt_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(receipt) = raw.and_then(|raw| serde_json::from_str::<Value>(&raw).ok()) else {
        return Ok(None);
    };
    let map: serde_json::Map<String, Value> = receipt["comparisons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry.get("questionId")?.as_str()?;
            let correct = entry.get("correctAnswer")?.clone();
            Some((super::scoring::normalize_question_id(id), correct))
        })
        .collect();
    Ok((!map.is_empty()).then_some(map))
}

#[derive(Debug)]
struct ExistingReadingAttempt {
    activity: String,
    asset_id: Option<String>,
    mode: String,
    suite_id: Option<String>,
    status: String,
    asset_version_unavailable: bool,
}

fn ensure_open_reading_attempt_scope(
    conn: &Connection,
    attempt_id: &str,
    asset_id: &str,
    mode: AttemptMode,
    suite_id: Option<&str>,
) -> DbResult<()> {
    let Some(existing) = load_existing_reading_attempt(conn, attempt_id)? else {
        return Ok(());
    };
    validate_open_reading_attempt_scope(&existing, asset_id, mode, suite_id)
}

fn require_open_standalone_reading_attempt(conn: &Connection, attempt_id: &str) -> DbResult<()> {
    let existing = load_existing_reading_attempt(conn, attempt_id)?.ok_or_else(|| {
        DbError::Validation(format!("reading attempt does not exist: {attempt_id}"))
    })?;
    let asset_id = existing.asset_id.clone().ok_or_else(|| {
        DbError::Validation(format!("reading attempt has no asset: {attempt_id}"))
    })?;
    validate_open_reading_attempt_scope(&existing, &asset_id, AttemptMode::Single, None)
}

fn load_existing_reading_attempt(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<ExistingReadingAttempt>> {
    conn.query_row(
        "SELECT a.activity, a.asset_id, a.mode, a.suite_id, a.status,
                a.submitted_asset_fingerprint IS NOT NULL
                   AND a.submitted_asset_fingerprint IS NOT pa.fingerprint
         FROM attempts a LEFT JOIN practice_assets pa ON pa.id = a.asset_id WHERE a.id = ?1",
        params![attempt_id],
        |row| {
            Ok(ExistingReadingAttempt {
                activity: row.get(0)?,
                asset_id: row.get(1)?,
                mode: row.get(2)?,
                suite_id: row.get(3)?,
                status: row.get(4)?,
                asset_version_unavailable: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

fn validate_open_reading_attempt_scope(
    existing: &ExistingReadingAttempt,
    asset_id: &str,
    mode: AttemptMode,
    suite_id: Option<&str>,
) -> DbResult<()> {
    let expected_mode = attempt_mode_name(mode);
    let expected_suite_id = suite_id.map(str::trim).filter(|id| !id.is_empty());
    if existing.activity != "reading"
        || existing.asset_id.as_deref() != Some(asset_id)
        || existing.mode != expected_mode
        || existing.suite_id.as_deref() != expected_suite_id
    {
        return Err(DbError::Validation(
            "reading attempt belongs to another mode, session, or asset".into(),
        ));
    }
    if !matches!(existing.status.as_str(), "draft" | "active") {
        return Err(DbError::Validation(
            "only an open reading attempt may be changed".into(),
        ));
    }
    if existing.asset_version_unavailable {
        return Err(DbError::Validation(
            "此草稿使用的阅读题目版本已不可用，原作答已保留。".into(),
        ));
    }
    Ok(())
}

fn attempt_mode_name(mode: AttemptMode) -> &'static str {
    match mode {
        AttemptMode::Single => "single",
        AttemptMode::Suite => "suite",
        AttemptMode::Endless => "endless",
        AttemptMode::Memorize => "memorize",
        AttemptMode::Freeform => "freeform",
        AttemptMode::Bank => "bank",
    }
}

/// Latest draft attempt for an asset, with answers hydrated.
pub fn get_open_reading_draft(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<Option<AttemptRecord>> {
    get_open_reading_draft_for_identity(conn, asset_id, AttemptMode::Single, None)
}

/// Latest open draft for an asset within one practice scope.
/// `None` means a standalone single-passage attempt; a suite id selects only
/// that suite's draft and can never fall through to another session.
pub fn get_open_reading_draft_for_scope(
    conn: &Connection,
    asset_id: &str,
    suite_id: Option<&str>,
) -> DbResult<Option<AttemptRecord>> {
    let suite_id = suite_id.map(str::trim).filter(|value| !value.is_empty());
    let mode = if suite_id.is_some() {
        AttemptMode::Suite
    } else {
        AttemptMode::Single
    };
    get_open_reading_draft_for_identity(conn, asset_id, mode, suite_id)
}

pub fn get_open_reading_draft_with_timer(
    conn: &Connection,
    asset_id: &str,
    suite_id: Option<&str>,
    endless_session_id: Option<&str>,
) -> DbResult<Option<ReadingOpenDraft>> {
    get_selected_open_reading_draft(conn, asset_id, suite_id, endless_session_id, None)
}

pub fn get_selected_open_reading_draft(
    conn: &Connection,
    asset_id: &str,
    suite_id: Option<&str>,
    endless_session_id: Option<&str>,
    attempt_id: Option<&str>,
) -> DbResult<Option<ReadingOpenDraft>> {
    let endless_session_id = endless_session_id
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let suite_id = suite_id.map(str::trim).filter(|value| !value.is_empty());
    if suite_id.is_some() && endless_session_id.is_some() {
        return Err(DbError::Validation(
            "reading draft cannot belong to suite and endless simultaneously".into(),
        ));
    }
    let (mode, owner_id) = if let Some(id) = endless_session_id {
        (AttemptMode::Endless, Some(id))
    } else if let Some(id) = suite_id {
        (AttemptMode::Suite, Some(id))
    } else {
        (AttemptMode::Single, None)
    };
    // A suite or endless passage keeps its answers in the owner's document.
    if let Some(owner) = owner_id {
        let kind = if mode == AttemptMode::Suite { "suite" } else { "endless" };
        let _ = crate::device_sync::adopt_on_open(conn, &format!("v:{kind}:{owner}"));
    }
    let Some(mut attempt) = load_open_reading_draft(
        conn, asset_id, attempt_mode_name(mode), owner_id, false, attempt_id,
    )? else {
        return Ok(None);
    };
    // Opening is when what another device saved for this draft is merged in.
    if crate::device_sync::adopt_on_open(conn, &format!("v:draft:{}", attempt.id)).unwrap_or(false) {
        attempt = load_open_reading_draft(
            conn, asset_id, attempt_mode_name(mode), owner_id, false, Some(&attempt.id),
        )?
        .unwrap_or(attempt);
    }
    let timer = match mode {
        AttemptMode::Single => {
            load_reading_timer_state(conn, TimerOwnerScope::Attempt, &attempt.id)?
        }
        AttemptMode::Endless => load_reading_timer_state(
            conn,
            TimerOwnerScope::Endless,
            owner_id.expect("endless owner checked"),
        )?,
        _ => None,
    };
    let asset_version_unavailable = load_existing_reading_attempt(conn, &attempt.id)?
        .is_some_and(|existing| existing.asset_version_unavailable);
    let previous_version_attempt = if mode == AttemptMode::Single && !asset_version_unavailable {
        load_open_reading_draft(conn, asset_id, "single", None, true, None)?
    } else {
        None
    };
    let timeline_state = timeline::load(conn, &attempt)?;
    Ok(Some(ReadingOpenDraft { attempt, timer, timeline_state, asset_version_unavailable, previous_version_attempt }))
}

fn get_open_reading_draft_for_identity(
    conn: &Connection,
    asset_id: &str,
    mode: AttemptMode,
    owner_id: Option<&str>,
) -> DbResult<Option<AttemptRecord>> {
    load_open_reading_draft(conn, asset_id, attempt_mode_name(mode), owner_id, false, None)
}

fn load_open_reading_draft(
    conn: &Connection,
    asset_id: &str,
    mode_name: &str,
    owner_id: Option<&str>,
    previous_version_only: bool,
    attempt_id: Option<&str>,
) -> DbResult<Option<AttemptRecord>> {
    let asset_id = asset_id.trim();
    if asset_id.is_empty() {
        return Err(DbError::Validation("asset_id required".into()));
    }
    let owner_id = owner_id.map(str::trim).filter(|value| !value.is_empty());
    // Open drafts include both `draft` and `active`: patch_reading_answer may promote
    // an in-progress attempt to active, and callers must still resume it.
    let attempt_id: Option<String> = conn
        .query_row(
            "SELECT a.id FROM attempts a LEFT JOIN practice_assets pa ON pa.id = a.asset_id
             WHERE a.activity = 'reading' AND a.asset_id = ?1
               AND lower(a.status) IN ('draft', 'active')
               AND a.mode = ?2
               AND ((?3 IS NULL AND a.suite_id IS NULL) OR a.suite_id = ?3)
               AND (?5 IS NULL OR a.id = ?5)
               AND (NOT ?4 OR (a.submitted_asset_fingerprint IS NOT NULL
                               AND a.submitted_asset_fingerprint IS NOT pa.fingerprint))
             ORDER BY (a.submitted_asset_fingerprint IS NULL OR a.submitted_asset_fingerprint IS pa.fingerprint) DESC,
                      CASE WHEN a.asset_id LIKE 'jiufen-native-%' THEN a.updated_at ELSE a.started_at END DESC,
                      a.started_at DESC, a.id DESC
             LIMIT 1",
            params![asset_id, mode_name, owner_id, previous_version_only, attempt_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(attempt_id) = attempt_id else {
        return Ok(None);
    };

    let mut attempt = conn.query_row(
        "SELECT id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, completed_at,
                duration_ms, score_value, score_scale, correct_count, question_count, title_snapshot,
                prompt_snapshot, content_text, schema_version
         FROM attempts WHERE id = ?1",
        params![attempt_id],
        |row| {
            let activity = match row.get::<_, String>(1)?.as_str() {
                "reading" => Activity::Reading,
                "writing" => Activity::Writing,
                "listening" => Activity::Listening,
                "vocabulary" => Activity::Vocabulary,
                value => return Err(crate::sqlite::invalid_column_value(1, value, "activity")),
            };
            let mode = match row.get::<_, String>(3)?.as_str() {
                "suite" => AttemptMode::Suite,
                "endless" => AttemptMode::Endless,
                "memorize" => AttemptMode::Memorize,
                "freeform" => AttemptMode::Freeform,
                "bank" => AttemptMode::Bank,
                _ => AttemptMode::Single,
            };
            let status = match row.get::<_, String>(5)?.as_str() {
                "submitted" => AttemptStatus::Submitted,
                "completed" => AttemptStatus::Completed,
                "cancelled" => AttemptStatus::Cancelled,
                "failed" => AttemptStatus::Failed,
                "active" => AttemptStatus::Active,
                "reviewing" => AttemptStatus::Reviewing,
                "interrupted" => AttemptStatus::Interrupted,
                _ => AttemptStatus::Draft,
            };
            let score_scale = match row.get::<_, Option<String>>(11)? {
                Some(ref s) if s == "band9" => Some(ScoreScale::Band9),
                Some(ref s) if s == "ratio" => Some(ScoreScale::Ratio),
                _ => None,
            };
            Ok(AttemptRecord {
                schema_version: row.get::<_, i64>(17)? as u32,
                id: row.get(0)?,
                activity,
                asset_id: row.get(2)?,
                mode,
                suite_id: row.get(4)?,
                status,
                started_at: row.get(6)?,
                submitted_at: row.get(7)?,
                completed_at: row.get(8)?,
                duration_ms: row.get::<_, i64>(9)? as u64,
                score_value: row.get(10)?,
                score_scale,
                correct_count: row.get(12)?,
                question_count: row.get::<_, Option<i64>>(13)?.map(|v| v as u32),
                title_snapshot: row.get(14)?,
                prompt_snapshot: row.get(15)?,
                content_text: row.get(16)?,
                task_type: None,
                answers: vec![],
                annotations: vec![],
            })
        },
    )?;

    let mut stmt = conn.prepare(
        "SELECT question_id, answer_json, is_correct, weight, question_kind, change_count, visit_count,
                elapsed_ms, marked, answered_at
         FROM attempt_answers WHERE attempt_id = ?1 ORDER BY question_id",
    )?;
    let rows = stmt.query_map(params![attempt.id], |row| {
        let answer_json: String = row.get(1)?;
        let answer = serde_json::from_str(&answer_json).unwrap_or(Value::Null);
        Ok(AttemptAnswer {
            question_id: row.get(0)?,
            answer,
            is_correct: row.get::<_, Option<i64>>(2)?.map(|v| v != 0),
            weight: row.get(3)?,
            question_kind: row.get(4)?,
            change_count: row.get::<_, i64>(5)? as u32,
            visit_count: row.get::<_, i64>(6)? as u32,
            elapsed_ms: row.get::<_, i64>(7)? as u64,
            marked: row.get::<_, i64>(8)? != 0,
            answered_at: row.get(9)?,
        })
    })?;
    for row in rows {
        attempt.answers.push(row?);
    }
    Ok(Some(attempt))
}

pub(crate) fn replay_mode_submission(conn: &Connection, key: &str, id: &str) -> DbResult<ReadingSubmitResult> {
    let raw: String = conn.query_row(
        "SELECT response_json FROM attempt_idempotency WHERE scope='reading.submit'
         AND idempotency_key=?1 AND attempt_id=?2", params![key,id], |r| r.get(0))?;
    let result: ReadingSubmitResult = crate::attempts::receipt::decode(conn, id, &raw)?;
    Ok(result.with_analysis())
}

fn lookup_submit_response(
    conn: &Connection,
    key: &str,
    attempt_id: &str,
    asset_id: &str,
) -> DbResult<Option<ReadingSubmitResult>> {
    let mut stmt = conn.prepare(
        "SELECT response_json,attempt_id FROM attempt_idempotency WHERE scope = 'reading.submit' AND idempotency_key = ?1",
    )?;
    let mut rows = stmt.query(params![key])?;
    if let Some(row) = rows.next()? {
        let json: String = row.get(0)?;
        let mut result: ReadingSubmitResult =
            crate::attempts::receipt::decode(conn, &row.get::<_, String>(1)?, &json)?;
        if result.attempt.id != attempt_id || result.attempt.asset_id.as_deref() != Some(asset_id) {
            return Err(DbError::Validation(
                "idempotency key belongs to another reading submission".into(),
            ));
        }
        result.idempotent_replay = true;
        Ok(Some(result.with_analysis()))
    } else {
        Ok(None)
    }
}

pub(crate) fn value_to_map(v: &Value) -> serde_json::Map<String, Value> {
    match v {
        Value::Object(m) => m
            .iter()
            .map(|(k, val)| {
                (
                    crate::reading::scoring::normalize_question_id(k),
                    val.clone(),
                )
            })
            .collect(),
        _ => serde_json::Map::new(),
    }
}

pub(crate) fn answers_to_vec(
    answers: &Value,
    marked: &[String],
    timeline: &[ReadingQuestionProgress],
) -> Vec<AttemptAnswer> {
    let mut map = value_to_map(answers);
    let progress = progress_by_question(timeline);
    for question_id in marked {
        map.entry(crate::reading::scoring::normalize_question_id(question_id))
            .or_insert(Value::Null);
    }
    for question_id in progress.keys() {
        map.entry(question_id.clone()).or_insert(Value::Null);
    }
    let mut out = Vec::with_capacity(map.len());
    for (qid, ans) in map {
        let timeline = progress.get(&qid);
        let marked_flag = marked
            .iter()
            .any(|x| crate::reading::scoring::normalize_question_id(x) == qid);
        out.push(AttemptAnswer {
            question_id: qid,
            answer: ans,
            is_correct: None,
            weight: 1.0,
            question_kind: None,
            change_count: timeline.map(|p| p.change_count).unwrap_or(0),
            visit_count: timeline.map(|p| p.visit_count).unwrap_or(0),
            elapsed_ms: timeline.map(|p| p.elapsed_ms).unwrap_or(0),
            marked: marked_flag,
            answered_at: timeline.and_then(|p| p.answered_at.clone()),
        });
    }
    out
}

pub(crate) fn progress_by_question(
    timeline: &[ReadingQuestionProgress],
) -> std::collections::HashMap<String, &ReadingQuestionProgress> {
    timeline
        .iter()
        .filter_map(|entry| {
            let qid = crate::reading::scoring::normalize_question_id(&entry.question_id);
            (!qid.is_empty()).then_some((qid, entry))
        })
        .collect()
}

pub(crate) fn is_jiufen_asset(asset: &PracticeAssetV2) -> bool {
    asset.metadata.as_ref().is_some_and(|metadata| {
        metadata["remoteProvider"] == "jiufen"
            && metadata["jiufenOwner"]
                .as_str()
                .is_some_and(|owner| !owner.trim().is_empty())
    })
}

/// Draft and submit share the checks for activity, content source and version.
pub(crate) fn check_indexed_asset(
    asset: &PracticeAssetV2,
    expected_activity: Activity,
    expected_revision: Option<u32>,
    expected_fingerprint: Option<&str>,
) -> DbResult<()> {
    let label = crate::reading::assets::activity_name(expected_activity);
    let asset_id = &asset.id;
    if asset.activity != expected_activity {
        return Err(DbError::Validation(format!(
            "asset is not a {label} asset: {asset_id}"
        )));
    }
    // Jiufen payloads use the host cache, so their index has no file path.
    let has_file = asset
        .content_ref
        .as_deref()
        .is_some_and(|path| !path.trim().is_empty());
    if asset.pdf_only || !(has_file || is_jiufen_asset(asset)) {
        return Err(DbError::Validation(format!(
            "{label} asset is not answerable: {asset_id}"
        )));
    }
    if expected_revision.is_some_and(|revision| revision != asset.schema_version) {
        return Err(DbError::Validation(format!(
            "{label} asset revision mismatch: {asset_id}"
        )));
    }
    if expected_fingerprint.is_some_and(|fingerprint| fingerprint.trim() != asset.fingerprint) {
        return Err(DbError::Validation(format!(
            "{label} asset fingerprint mismatch: {asset_id}"
        )));
    }
    Ok(())
}

/// Autosave validates from the index only: opening and parsing the payload on
/// every draft is wasted work. `metadata_json.answerable` was decided when the
/// row was written; only an explicit `false` rejects (plugin-written rows carry
/// no flag).
/// Submit still loads the payload and checks the answer key.
fn load_draftable_asset(
    conn: &Connection,
    asset_id: &str,
    expected_revision: Option<u32>,
    expected_fingerprint: Option<&str>,
) -> DbResult<ielts_domain::dto::PracticeAssetV2> {
    let asset = crate::reading::assets::get_practice_asset(conn, asset_id)?;
    check_indexed_asset(&asset, Activity::Reading, expected_revision, expected_fingerprint)?;
    if asset.metadata.as_ref().is_some_and(|m| m["answerable"] == false) {
        return Err(DbError::Validation(format!(
            "reading asset is not answerable: {asset_id}"
        )));
    }
    Ok(asset)
}

fn load_answerable_asset(
    conn: &Connection,
    asset_id: &str,
    expected_activity: Activity,
    expected_revision: Option<u32>,
    expected_fingerprint: Option<&str>,
) -> DbResult<ielts_domain::dto::PracticeAssetV2Payload> {
    let loaded =
        crate::reading::assets::load_practice_asset_payload_for_activity(conn, asset_id, expected_activity)?;
    let label = crate::reading::assets::activity_name(expected_activity);
    check_indexed_asset(&loaded.asset, expected_activity, expected_revision, expected_fingerprint)?;
    if load_answer_key(&loaded.payload).is_empty() && !is_jiufen_asset(&loaded.asset) {
        return Err(DbError::Validation(format!(
            "{label} asset is not answerable: {asset_id}"
        )));
    }
    Ok(loaded)
}

/// Incremental answer save without full resubmit.
pub fn patch_reading_answer(
    conn: &Connection,
    attempt_id: &str,
    question_id: &str,
    answer: &Value,
    marked: bool,
) -> DbResult<()> {
    // One transaction: check + both writes cost a single fsync.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    require_open_standalone_reading_attempt(&tx, attempt_id)?;
    let qid = crate::reading::scoring::normalize_question_id(question_id);
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "INSERT INTO attempt_answers (
            attempt_id, question_id, answer_json, is_correct, weight, question_kind,
            change_count, visit_count, elapsed_ms, marked, answered_at
         ) VALUES (?1, ?2, ?3, NULL, 1, NULL, 1, 1, 0, ?4, ?5)
         ON CONFLICT(attempt_id, question_id) DO UPDATE SET
            answer_json = excluded.answer_json,
            change_count = attempt_answers.change_count + 1,
            marked = excluded.marked,
            answered_at = excluded.answered_at",
        params![
            attempt_id,
            qid,
            answer.to_string(),
            if marked { 1 } else { 0 },
            now
        ],
    )?;
    // Touch attempt without stranding open drafts:
    // - terminal statuses stay terminal
    // - `draft` stays `draft` so get_open_reading_draft still finds it
    // - other non-terminal statuses become/remain `active`
    tx.execute(
        "UPDATE attempts SET updated_at = ?1,
            status = CASE
                WHEN lower(status) IN ('completed', 'submitted', 'cancelled', 'failed', 'reviewing') THEN status
                WHEN lower(status) = 'draft' THEN 'draft'
                ELSE 'active'
            END
         WHERE id = ?2",
        params![now, attempt_id],
    )?;
    tx.commit()?;
    Ok(())
}
