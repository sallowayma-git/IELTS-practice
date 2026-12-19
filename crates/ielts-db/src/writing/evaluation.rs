//! Persisted writing evaluation state machine (Phase 5).
//!
//! Stages: Preparing → Scoring → Reviewing → Finalizing
//! Checkpoints after each stage. Cancel aborts executor only; inputs remain.
//! Retries create lineage via `retry_of` without losing prior evaluation rows.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use ielts_domain::domain::{AttemptStatus, EvaluationStage, EvaluationStatus, WritingTaskType};
use ielts_domain::dto::{
    EvaluationDegradation, LexicalSource, WritingDiagnosisV4, WritingEvaluationV4, WritingFeedbackV4,
    WritingLexicalV1, WritingScoreV4,
};
use ielts_domain::ErrorEnvelope;

use crate::attempts::writing_task_type_str;
use crate::learning_events::{append_learning_event, NewLearningEvent};
use crate::sqlite::{DbError, DbResult};
use crate::writing::draft::get_writing_draft;
use crate::writing::eval_resolve::{
    resolve_lexical_override, restamp_lexical_version, resolve_writing_eval_policy,
    WritingPromptOverrides,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationEvent {
    pub evaluation_id: String,
    pub sequence: u32,
    pub revision: u32,
    pub event_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<EvaluationStage>,
    pub payload: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationActivity {
    Waiting,
    Receiving,
    Working,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationProgress {
    pub completed: usize,
    pub total: usize,
    pub activity: EvaluationActivity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub received: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_completed: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_total: Option<usize>,
}

#[derive(Debug)]
pub struct WritingReviewFailure {
    pub error: ProviderError,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationSession {
    pub attempt_id: String,
    pub evaluation_id: String,
    pub status: EvaluationStatus,
    pub stage: EvaluationStage,
    pub revision: u32,
    pub sequence: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub started_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartEvaluationCommand {
    pub attempt_id: String,
    pub idempotency_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_of: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationRunResult {
    pub session: EvaluationSession,
    pub evaluation: WritingEvaluationV4,
    pub events: Vec<EvaluationEvent>,
}

/// Durable handle returned before provider I/O begins.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationHandle {
    pub attempt_id: String,
    pub evaluation_id: String,
    pub status: EvaluationStatus,
    pub stage: EvaluationStage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_of: Option<String>,
    pub sequence: u32,
}

#[derive(Debug, Clone)]
pub struct PreparedEvaluation {
    pub evaluation_id: String,
    /// Owned by the executing task. A committed cancellation survives removal
    /// of the SQLite row, even if a restore later puts an old row back.
    pub cancelled: Arc<AtomicBool>,
    pub essay: String,
    pub prompt: Option<String>,
    pub chart_facts: Option<String>,
    pub topic_category: Option<String>,
    pub task_type: Option<WritingTaskType>,
    /// The learner's guidance for each model call, appended after the built-in prompt.
    pub overrides: WritingPromptOverrides,
    /// Sampling temperature resolved from model settings for this task.
    pub temperature: f32,
    /// Active prompt profile that supplied guidance, if any.
    pub prompt_id: Option<String>,
    pub prompt_version: String,
    pub handle: EvaluationHandle,
    pub existing: Option<EvaluationRunResult>,
}

/// Rubric generation recorded on each evaluation row.
const RUBRIC_VERSION: &str = "rubric-v2";
const LANGUAGE_FEEDBACK_VERSION: &str = "review-v2+lexical-v1";

/// Provider abstraction: production plugs real HTTP/AI; tests use Fake/Deterministic.
pub trait WritingProvider: Send + Sync {
    fn id(&self) -> &str;
    fn model(&self) -> &str;
    fn score(
        &self,
        essay: &str,
        prompt: Option<&str>,
        task_type: Option<WritingTaskType>,
    ) -> Result<WritingScoreV4, ProviderError>;
    fn review(
        &self,
        essay: &str,
        score: &WritingScoreV4,
    ) -> Result<WritingFeedbackV4, ProviderError>;
    /// Criterion rationale and task analysis that justify the score, if any.
    fn diagnosis(&self) -> Option<WritingDiagnosisV4> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct ProviderError {
    pub message: String,
    pub retryable: bool,
    pub recovery: Option<ErrorEnvelope>,
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

pub(crate) const DETERMINISTIC_PROVIDER_ID: &str = "deterministic";

/// Only an identified offline provider is evidence of a word-count estimate.
/// A missing provider on a historical model score is not such evidence.
pub(crate) fn is_writing_estimate(provider: Option<&str>) -> bool {
    provider.is_some_and(|id| id.trim().eq_ignore_ascii_case(DETERMINISTIC_PROVIDER_ID))
}

/// SQL for a writing_evaluations row aliased as e. Synced results carry
/// only the estimate flag. Legacy rows may still have the completion event
/// as evidence, but a missing provider alone never implies an estimate.
pub(crate) const EVALUATION_PROVIDER_SQL: &str = "COALESCE(NULLIF(trim(e.provider_id), ''),
    CASE WHEN json_valid(e.result_json) THEN
        CASE WHEN json_type(e.result_json, '$.offlineWordCountEstimate')='true'
              AND json_extract(e.result_json, '$.id')=e.id
             THEN 'deterministic' END
    END, (
    SELECT CASE WHEN json_valid(le.payload_json) THEN
        CASE WHEN json_type(le.payload_json, '$.providerId')='text'
              AND json_extract(le.payload_json, '$.evaluationId')=e.id
             THEN trim(json_extract(le.payload_json, '$.providerId')) END
    END
    FROM learning_events le
    WHERE le.attempt_id=e.attempt_id AND le.source_id=e.id
      AND le.event_type='writing_evaluation_completed' AND le.sensitivity='normal'
      AND le.consolidation_state<>'quarantined'
    ORDER BY le.occurred_at DESC, le.id DESC LIMIT 1
))";

/// Deterministic offline provider for tests and degraded local runs.
#[derive(Debug, Default)]
pub struct DeterministicProvider;

impl WritingProvider for DeterministicProvider {
    fn id(&self) -> &str {
        DETERMINISTIC_PROVIDER_ID
    }
    fn model(&self) -> &str {
        "local-v1"
    }
    fn score(
        &self,
        essay: &str,
        _prompt: Option<&str>,
        _task_type: Option<WritingTaskType>,
    ) -> Result<WritingScoreV4, ProviderError> {
        let words = essay.split_whitespace().count().max(1) as f64;
        // Stable pseudo-band from word count (5.0–8.0)
        let overall = ((words / 50.0).clamp(0.0, 1.0) * 3.0 + 5.0).min(8.0);
        let overall = (overall * 2.0).round() / 2.0;
        Ok(WritingScoreV4 {
            overall,
            task_response: overall,
            coherence: (overall - 0.5).max(5.0),
            lexical: overall,
            grammar: (overall - 0.5).max(5.0),
        })
    }
    fn review(
        &self,
        _essay: &str,
        score: &WritingScoreV4,
    ) -> Result<WritingFeedbackV4, ProviderError> {
        Ok(WritingFeedbackV4 {
            strengths: Some(format!(
                "Deterministic review: overall band {:.1}. Focus on development and precision.",
                score.overall
            )),
            plan: vec![
                "Strengthen topic sentences".into(),
                "Add one concrete example per body paragraph".into(),
            ],
            ..WritingFeedbackV4::default()
        })
    }
}

/// Orchestrator with priority, failure counts, cooldown (minimal Phase 5).
#[derive(Debug, Default)]
pub struct ProviderOrchestrator {
    pub failure_count: u32,
    pub cooldown_until: Option<i64>,
}

impl ProviderOrchestrator {
    pub fn select<'a>(
        &self,
        providers: &'a [&'a dyn WritingProvider],
    ) -> Option<&'a dyn WritingProvider> {
        if let Some(until) = self.cooldown_until {
            if chrono::Utc::now().timestamp() < until {
                return None;
            }
        }
        providers.first().copied()
    }

    pub fn record_failure(&mut self) {
        self.failure_count = self.failure_count.saturating_add(1);
        if self.failure_count >= 3 {
            self.cooldown_until = Some(chrono::Utc::now().timestamp() + 30);
        }
    }
}

pub fn start_evaluation(
    conn: &Connection,
    cmd: &StartEvaluationCommand,
    provider: &dyn WritingProvider,
) -> DbResult<EvaluationRunResult> {
    let prepared = prepare_evaluation(conn, cmd, provider.id(), provider.model())?;
    if let Some(existing) = prepared.existing {
        return Ok(existing);
    }
    let score = provider.score(
        &prepared.essay,
        prepared.prompt.as_deref(),
        prepared.task_type,
    );
    let (feedback, review_error) = match score.as_ref() {
        Ok(score) => match provider.review(&prepared.essay, score) {
            Ok(feedback) => (Some(feedback), None),
            Err(error) => (None, Some(WritingReviewFailure {
                error,
                missing: vec!["feedback".into(), "annotations".into()],
            })),
        },
        Err(_) => (None, None),
    };
    finish_evaluation(
        conn,
        &prepared,
        score,
        provider.diagnosis(),
        feedback,
        review_error,
        None,
    )
}

/// Creates the persisted session and returns an owned provider request.
/// The caller must release its database lock before performing network I/O.
pub fn prepare_evaluation(
    conn: &Connection,
    cmd: &StartEvaluationCommand,
    provider_id: &str,
    model: &str,
) -> DbResult<PreparedEvaluation> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("idempotency_key required".into()));
    }

    // Hold the autosave and submit write lock until all evaluation inputs are queued.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let frozen_topic = super::simulation::evaluation_topic_category(&tx, &cmd.attempt_id)?;
    if let Some(retry_of) = cmd.retry_of.as_deref() {
        let valid: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM writing_evaluations WHERE id = ?1 AND attempt_id = ?2)",
            params![retry_of, cmd.attempt_id],
            |row| row.get(0),
        )?;
        if !valid {
            return Err(DbError::Validation(
                "retry_of must reference an evaluation for the same attempt".into(),
            ));
        }
    }

    let existing_eval: Option<String> = tx
        .query_row(
            "SELECT evaluation_id FROM attempt_idempotency
             WHERE scope = 'writing.evaluate' AND idempotency_key = ?1",
            [&cmd.idempotency_key],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    if let Some(eval_id) = existing_eval {
        if let Some(session) = load_evaluation_state(&tx, &eval_id)? {
            if session.attempt_id != cmd.attempt_id || session.retry_of != cmd.retry_of {
                return Err(DbError::Validation(
                    "idempotency_key already belongs to a different evaluation request".into(),
                ));
            }
            let evaluation = load_evaluation_result(&tx, &eval_id)?.unwrap_or_else(|| {
                empty_eval(
                    eval_id.clone(),
                    EvaluationStatus::Running,
                    EvaluationStage::Preparing,
                )
            });
            let events = list_events(&tx, &eval_id, 0)?;
            return Ok(PreparedEvaluation {
                evaluation_id: eval_id,
                cancelled: Arc::default(),
                essay: String::new(),
                prompt: None,
                chart_facts: None,
                topic_category: None,
                task_type: None,
                overrides: WritingPromptOverrides::default(),
                temperature: 0.2,
                prompt_id: None,
                prompt_version: crate::writing::BUILTIN_PROMPT_VERSION.into(),
                handle: handle_from_session(&session),
                existing: Some(EvaluationRunResult {
                    session,
                    evaluation,
                    events,
                }),
            });
        }
    }

    let draft = get_writing_draft(&tx, &cmd.attempt_id)?
        .ok_or_else(|| DbError::Validation("draft required before evaluation".into()))?;
    if draft.content_text.trim().is_empty() {
        return Err(DbError::Validation("empty essay".into()));
    }

    let topic_category = match frozen_topic {
        Some(category) => Some(category).filter(|value| !value.trim().is_empty()),
        None => tx
            .query_row(
                "SELECT NULLIF(TRIM(pa.category), '') FROM writing_topics wt
                 JOIN practice_assets pa ON pa.id = wt.asset_id WHERE wt.asset_id = ?1",
                [draft.asset_id.as_deref()],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten(),
    };
    let requested_task_type = parse_task(cmd.task_type.as_deref())?;
    let task_type = reconcile_attempt_task_type(draft.task_type, requested_task_type)?;
    let policy = resolve_writing_eval_policy(&tx, task_type)?;
    let now = chrono::Utc::now().to_rfc3339();
    let evaluation_id = Uuid::new_v4().to_string();
    let revision = 1u32;
    let mut initial_evaluation = empty_eval(
        evaluation_id.clone(),
        EvaluationStatus::Queued,
        EvaluationStage::Preparing,
    );
    initial_evaluation.task_type = task_type;
    let initial_result_json = serde_json::to_string(&initial_evaluation)
        .map_err(|error| DbError::Message(error.to_string()))?;

    persist_attempt_task_type(&tx, &cmd.attempt_id, task_type)?;
    tx.execute("UPDATE attempts SET content_text=?2,prompt_snapshot=?3
                WHERE id=?1 AND status IN ('draft','active')",
               params![cmd.attempt_id,draft.content_text,draft.prompt_snapshot])?;
    // The ordinary submit command already captured the snapshot. Direct starts
    // can also evaluate an open draft, so capture its topic before queuing.
    let chart_facts = if task_type == Some(WritingTaskType::Task1) {
        let is_open: bool = tx.query_row(
            "SELECT status IN ('draft', 'active') AND submitted_at IS NULL FROM attempts WHERE id = ?1",
            [&cmd.attempt_id],
            |row| row.get(0),
        )?;
        if is_open {
            super::draft::snapshot_chart_source(&tx, &draft, task_type)?
        } else {
            draft.chart_facts.clone()
        }
    } else {
        None
    };

    tx.execute(
        "INSERT INTO writing_evaluations (
            id, attempt_id, status, stage, provider_id, model, rubric_version, prompt_version,
            result_json, degradation_json, error_json, started_at, completed_at, updated_at, retry_of
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL, ?10, NULL, ?10, ?11)",
        params![
            evaluation_id,
            cmd.attempt_id,
            status_str(EvaluationStatus::Queued),
            stage_str(EvaluationStage::Preparing),
            provider_id,
            model,
            RUBRIC_VERSION,
            policy.prompt_version.as_str(),
            initial_result_json,
            now,
            cmd.retry_of,
        ],
    )?;

    let initial_event = append_event(
        &tx,
        &evaluation_id,
        revision,
        "stage",
        Some(EvaluationStage::Preparing),
        json!({ "stage": "preparing", "status": "queued" }),
    )?;

    // A retry reopens the same attempt. Derive its visible state from the
    // newest evaluation row so an older result can never leak through while
    // the retry is queued.
    sync_attempt_from_latest_evaluation(&tx, &cmd.attempt_id, &now)?;

    tx.execute(
        "INSERT INTO attempt_idempotency (scope, idempotency_key, attempt_id, evaluation_id, response_json, created_at)
         VALUES ('writing.evaluate', ?1, ?2, ?3, ?4, ?5)",
        params![
            cmd.idempotency_key,
            cmd.attempt_id,
            evaluation_id,
            json!({ "evaluationId": evaluation_id }).to_string(),
            now
        ],
    )?;

    tx.commit()?;

    Ok(PreparedEvaluation {
        evaluation_id: evaluation_id.clone(),
        cancelled: Arc::default(),
        essay: draft.content_text,
        prompt: draft.prompt_snapshot,
        chart_facts,
        topic_category,
        task_type,
        overrides: policy.overrides,
        temperature: policy.temperature,
        prompt_id: policy.prompt_id,
        prompt_version: policy.prompt_version,
        handle: EvaluationHandle {
            attempt_id: cmd.attempt_id.clone(),
            evaluation_id: evaluation_id.clone(),
            status: EvaluationStatus::Queued,
            stage: EvaluationStage::Preparing,
            retry_of: cmd.retry_of.clone(),
            sequence: initial_event.sequence,
        },
        existing: None,
    })
}

/// Persist a replayable progress snapshot before pushing it to the learner.
/// The same transaction lock is used by cancellation and finalization.
pub fn record_evaluation_progress(
    conn: &Connection,
    evaluation_id: &str,
    stage: EvaluationStage,
    progress: &EvaluationProgress,
) -> DbResult<Option<EvaluationEvent>> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let session = require_evaluation_state(&tx, evaluation_id)?;
    if evaluation_is_terminal(&session) {
        return Ok(None);
    }
    if session.stage != stage || session.status == EvaluationStatus::Queued {
        let mut evaluation = load_recoverable_evaluation(&tx, evaluation_id, session.stage)?;
        evaluation.status = EvaluationStatus::Running;
        evaluation.stage = stage;
        persist_stage(&tx, evaluation_id, evaluation.status, stage, &evaluation)?;
    }
    let event = append_event(
        &tx,
        evaluation_id,
        session.revision,
        "progress",
        Some(stage),
        json!(progress),
    )?;
    tx.commit()?;
    Ok(Some(event))
}

pub fn finish_evaluation(
    conn: &Connection,
    prepared: &PreparedEvaluation,
    score: Result<WritingScoreV4, ProviderError>,
    diagnosis: Option<WritingDiagnosisV4>,
    feedback: Option<WritingFeedbackV4>,
    review_error: Option<WritingReviewFailure>,
    lexical: Option<Result<WritingLexicalV1, ProviderError>>,
) -> DbResult<EvaluationRunResult> {
    // Provider I/O is already complete. Serialize the terminal check and the
    // durable transitions with cancellation on other connections.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let session = require_evaluation_state(&tx, &prepared.evaluation_id)?;
    if prepared.handle.evaluation_id != session.evaluation_id
        || prepared.handle.attempt_id != session.attempt_id
        || prepared.handle.retry_of != session.retry_of
    {
        return Err(DbError::Validation("writing evaluation session changed".into()));
    }
    if evaluation_is_terminal(&session) {
        let mut evaluation = load_recoverable_evaluation(&tx, &prepared.evaluation_id, session.stage)?;
        evaluation.status = session.status;
        evaluation.stage = session.stage;
        let events = list_events(&tx, &prepared.evaluation_id, 0)?;
        return Ok(EvaluationRunResult {
            session,
            evaluation,
            events,
        });
    }
    if prepared.cancelled.load(Ordering::Acquire) {
        return Err(DbError::Validation("writing evaluation was cancelled".into()));
    }
    if lexical.as_ref().is_some_and(|result| {
        !matches!(
            result,
            Ok(WritingLexicalV1 {
                source: LexicalSource::BankOnly,
                ..
            })
        )
    }) {
        let prompt_version = format!("{}+{LANGUAGE_FEEDBACK_VERSION}", prepared.prompt_version);
        tx.execute(
            "UPDATE writing_evaluations SET prompt_version = ?1 WHERE id = ?2",
            params![prompt_version, prepared.evaluation_id],
        )?;
    }
    let provider = EvaluationResultParts {
        score,
        diagnosis,
        feedback,
        review_error,
    };
    let result = run_state_machine(
        &tx,
        &session,
        provider,
        prepared.task_type,
        lexical,
    )?;
    tx.commit()?;
    Ok(result)
}

struct EvaluationResultParts {
    score: Result<WritingScoreV4, ProviderError>,
    diagnosis: Option<WritingDiagnosisV4>,
    feedback: Option<WritingFeedbackV4>,
    review_error: Option<WritingReviewFailure>,
}

fn run_state_machine(
    conn: &Connection,
    session: &EvaluationSession,
    result: EvaluationResultParts,
    task_type: Option<WritingTaskType>,
    lexical: Option<Result<WritingLexicalV1, ProviderError>>,
) -> DbResult<EvaluationRunResult> {
    let evaluation_id = &session.evaluation_id;
    let mut events = Vec::new();
    let mut revision = session.revision;
    let publishes_live_progress = session.status == EvaluationStatus::Running;
    let stage_event = |stage, revision| {
        append_event(conn, evaluation_id, revision, "stage", Some(stage),
            json!({ "message": stage_str(stage) }))
    };
    let mut evaluation = empty_eval(
        evaluation_id.clone(),
        EvaluationStatus::Running,
        session.stage,
    );
    evaluation.task_type = task_type;
    if !publishes_live_progress {
        events.push(stage_event(EvaluationStage::Preparing, revision)?);
        events.push(stage_event(EvaluationStage::Scoring, revision)?);
        evaluation.stage = EvaluationStage::Scoring;
    }

    let score = match result.score {
        Ok(s) => s,
        Err(err) => {
            match lexical {
                Some(Ok(lexical)) => evaluation.lexical = Some(lexical),
                Some(Err(error)) => {
                    evaluation.degradation = Some(lexical_degradation(evaluation.stage, error));
                }
                None => {}
            }
            return finalize_failed(conn, evaluation_id, evaluation, events, err);
        }
    };
    revision += 1;
    events.push(append_event(
        conn,
        evaluation_id,
        revision,
        "score",
        Some(EvaluationStage::Scoring),
        serde_json::to_value(&score).unwrap_or(Value::Null),
    )?);
    evaluation.score = Some(score);
    evaluation.diagnosis = result.diagnosis;
    if !publishes_live_progress {
        events.push(stage_event(EvaluationStage::Reviewing, revision)?);
    }

    let lexical_error = match lexical {
        Some(Ok(lexical)) => {
            evaluation.lexical = Some(lexical);
            None
        }
        Some(Err(error)) => Some(error),
        None => None,
    };
    let review_error = result.review_error.or_else(|| result.feedback.is_none().then(|| WritingReviewFailure {
        error: ProviderError {
            message: "provider returned no feedback".into(),
            retryable: false,
            recovery: None,
        },
        missing: vec!["feedback".into(), "annotations".into()],
    }));
    evaluation.feedback = result.feedback;
    if let Some(feedback) = evaluation.feedback.as_ref() {
        revision += 1;
        events.push(append_event(
            conn,
            evaluation_id,
            revision,
            "review",
            Some(EvaluationStage::Reviewing),
            serde_json::to_value(feedback).unwrap_or(Value::Null),
        )?);
    }
    if let Some(WritingReviewFailure { error: err, mut missing }) = review_error {
            if lexical_error.is_some() {
                missing.push("lexical".into());
            }
            evaluation.degradation = Some(EvaluationDegradation {
                stage: EvaluationStage::Reviewing,
                reason: err.message.clone(),
                missing,
                suggest_api_key: err.recovery.as_ref().is_some_and(|recovery| {
                    recovery.code.starts_with("ai.subscription.")
                        && recovery.context.as_ref().is_some_and(|context| {
                            context["suggest_api_key"].as_bool() == Some(true)
                        })
                }),
            });
            revision += 1;
            let mut payload = json!({ "reason": err.message });
            if let Some(recovery) = err.recovery {
                payload["context"] = json!(recovery.context);
            }
            events.push(append_event(
                conn,
                evaluation_id,
                revision,
                "degraded",
                Some(EvaluationStage::Reviewing),
                payload,
            )?);
            return finalize_completed(conn, evaluation_id, evaluation, events, true);
    }

    evaluation.stage = EvaluationStage::Finalizing;
    if let Some(error) = lexical_error {
        evaluation.degradation = Some(lexical_degradation(evaluation.stage, error));
    }
    if !publishes_live_progress {
        events.push(stage_event(EvaluationStage::Finalizing, revision + 1)?);
    }

    finalize_completed(conn, evaluation_id, evaluation, events, false)
}

fn lexical_degradation(stage: EvaluationStage, error: ProviderError) -> EvaluationDegradation {
    EvaluationDegradation {
        stage,
        reason: error.message,
        missing: vec!["lexical".into()],
        suggest_api_key: false,
    }
}

fn finalize_completed(
    conn: &Connection,
    evaluation_id: &str,
    mut evaluation: WritingEvaluationV4,
    mut events: Vec<EvaluationEvent>,
    degraded: bool,
) -> DbResult<EvaluationRunResult> {
    let now = chrono::Utc::now().to_rfc3339();
    if degraded {
        evaluation.status = EvaluationStatus::Degraded;
    } else {
        evaluation.status = EvaluationStatus::Completed;
    }
    evaluation.stage = EvaluationStage::Finalizing;
    let result_json =
        serde_json::to_string(&evaluation).map_err(|e| DbError::Message(e.to_string()))?;
    let degradation_json = evaluation
        .degradation
        .as_ref()
        .map(|d| serde_json::to_string(d).unwrap_or_else(|_| "null".into()));

    // Sync omits provider configuration but preserves result_json byte for
    // byte. Mark new estimates here so exporting an old revision never changes it.
    conn.execute(
        "UPDATE writing_evaluations SET status = ?1, stage = ?2,
            result_json = CASE WHEN lower(trim(provider_id)) = ?7
                THEN json_set(?3, '$.offlineWordCountEstimate', json('true'))
                ELSE ?3 END,
            degradation_json = ?4, completed_at = ?5, updated_at = ?5 WHERE id = ?6",
        params![
            status_str(evaluation.status),
            stage_str(EvaluationStage::Finalizing),
            result_json,
            degradation_json,
            now,
            evaluation_id,
            DETERMINISTIC_PROVIDER_ID,
        ],
    )?;


    let session = require_evaluation_state(conn, evaluation_id)?;
    // Do not let an older provider request which happened to finish later
    // overwrite the attempt-level view of a newer retry.
    sync_attempt_from_latest_evaluation(conn, &session.attempt_id, &now)?;

    let score = evaluation
        .score
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| DbError::Message(error.to_string()))?;
    let degradation = evaluation
        .degradation
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| DbError::Message(error.to_string()))?;
    append_learning_event(
        conn,
        NewLearningEvent::writing_evaluation_completed(
            evaluation_id,
            &session.attempt_id,
            status_str(evaluation.status),
            stage_str(evaluation.stage),
            evaluation.task_type.map(writing_task_type_str),
            score.as_ref(),
            degradation.as_ref(),
            None,
            session.provider_id.as_deref(),
            session.model.as_deref(),
            now.clone(),
        ),
    )?;

    let mut completed = append_event(
        conn, evaluation_id, 0, "completed", Some(EvaluationStage::Finalizing),
        json!({ "$resultV1": "completed" }),
    )?;
    completed.payload = json!({ "status": status_str(evaluation.status), "evaluation": &evaluation });
    events.push(completed);
    // Only replace byte-identical events from this run. Partial progress,
    // errors and older producer formats remain independently replayable.
    for event in events.iter().filter(|event| matches!(event.event_type.as_str(), "score" | "review")) {
        conn.execute("UPDATE evaluation_events SET payload_json=?1
                      WHERE evaluation_id=?2 AND sequence=?3 AND payload_json=?4",
            params![json!({"$resultV1": event.event_type}).to_string(), evaluation_id,
                    event.sequence, event.payload.to_string()])?;
    }

    Ok(EvaluationRunResult {
        session: require_evaluation_state(conn, evaluation_id)?,
        evaluation,
        events,
    })
}

fn finalize_failed(
    conn: &Connection,
    evaluation_id: &str,
    mut evaluation: WritingEvaluationV4,
    mut events: Vec<EvaluationEvent>,
    err: ProviderError,
) -> DbResult<EvaluationRunResult> {
    let now = chrono::Utc::now().to_rfc3339();
    evaluation.status = EvaluationStatus::Failed;
    let envelope = err.recovery.unwrap_or_else(|| ErrorEnvelope::new(
        "provider.failed", err.message, err.retryable,
    ));
    evaluation.error = Some(envelope.clone());
    let result_json = serde_json::to_string(&evaluation).unwrap_or_else(|_| "{}".into());
    let error_json = serde_json::to_string(evaluation.error.as_ref().unwrap()).unwrap();
    let degradation = evaluation
        .degradation
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| DbError::Message(error.to_string()))?;
    conn.execute(
        "UPDATE writing_evaluations
         SET status = ?1, stage = ?2, result_json = ?3, error_json = ?4,
             degradation_json = ?7,
             completed_at = ?5, updated_at = ?5
         WHERE id = ?6",
        params![
            status_str(EvaluationStatus::Failed),
            stage_str(evaluation.stage),
            result_json,
            error_json,
            now,
            evaluation_id,
            degradation.as_ref().map(Value::to_string),
        ],
    )?;
    let session = require_evaluation_state(conn, evaluation_id)?;
    sync_attempt_from_latest_evaluation(conn, &session.attempt_id, &now)?;
    let error = evaluation
        .error
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| DbError::Message(error.to_string()))?;
    append_learning_event(
        conn,
        NewLearningEvent::writing_evaluation_completed(
            evaluation_id,
            &session.attempt_id,
            status_str(evaluation.status),
            stage_str(evaluation.stage),
            evaluation.task_type.map(writing_task_type_str),
            None,
            degradation.as_ref(),
            error.as_ref(),
            session.provider_id.as_deref(),
            session.model.as_deref(),
            now.clone(),
        ),
    )?;
    events.push(append_event(
        conn,
        evaluation_id,
        0,
        "failed",
        Some(evaluation.stage),
        json!(envelope),
    )?);
    Ok(EvaluationRunResult {
        session: require_evaluation_state(conn, evaluation_id)?,
        evaluation,
        events,
    })
}

/// A missing evaluation cannot be distinguished from a cancelled one that
/// has since been deleted. A completed evaluation is not a cancellation.
pub fn evaluation_cancel_requested(conn: &Connection, evaluation_id: &str) -> DbResult<bool> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM writing_evaluations WHERE id = ?1",
            [evaluation_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(matches!(status.as_deref(), None | Some("interrupted")))
}

/// Model work requires a positive match with the original, still live session.
pub fn evaluation_can_continue(conn: &Connection, prepared: &PreparedEvaluation) -> DbResult<bool> {
    let handle = &prepared.handle;
    if prepared.cancelled.load(Ordering::Acquire)
        || prepared.existing.is_some()
        || prepared.evaluation_id != handle.evaluation_id
    {
        return Ok(false);
    }
    Ok(conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM writing_evaluations e JOIN attempts a ON a.id = e.attempt_id
             WHERE e.id = ?1 AND e.attempt_id = ?2 AND e.retry_of IS ?3
               AND e.status IN ('queued', 'running') AND e.completed_at IS NULL
               AND a.activity = 'writing'
         )",
        params![prepared.evaluation_id, handle.attempt_id, handle.retry_of],
        |row| row.get(0),
    )?)
}

pub fn request_cancel(conn: &Connection, evaluation_id: &str) -> DbResult<bool> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let Some(session) = load_evaluation_state(&tx, evaluation_id)? else {
        return Ok(false);
    };
    if evaluation_is_terminal(&session) {
        return Ok(false);
    }

    let now = chrono::Utc::now().to_rfc3339();
    let mut evaluation = load_evaluation_result(&tx, evaluation_id)?.unwrap_or_else(|| {
        empty_eval(
            evaluation_id.to_string(),
            EvaluationStatus::Interrupted,
            session.stage,
        )
    });
    evaluation.status = EvaluationStatus::Interrupted;
    evaluation.stage = session.stage;
    let result_json =
        serde_json::to_string(&evaluation).map_err(|error| DbError::Message(error.to_string()))?;
    tx.execute(
        "UPDATE writing_evaluations
         SET status = ?1, stage = ?2, result_json = ?3, completed_at = ?4, updated_at = ?4
         WHERE id = ?5",
        params![
            status_str(EvaluationStatus::Interrupted),
            stage_str(session.stage),
            result_json,
            now,
            evaluation_id,
        ],
    )?;
    sync_attempt_from_latest_evaluation(&tx, &session.attempt_id, &now)?;
    append_event(
        &tx,
        evaluation_id,
        session.revision,
        "cancelled",
        Some(session.stage),
        json!({ "evaluationId": evaluation_id, "keptInputs": true }),
    )?;
    tx.commit()?;
    Ok(true)
}

pub fn list_events(
    conn: &Connection,
    evaluation_id: &str,
    after_seq: u32,
) -> DbResult<Vec<EvaluationEvent>> {
    let mut stmt = conn.prepare(
        "SELECT evaluation_id, sequence, revision, event_type, stage, payload_json, created_at
         FROM evaluation_events
         WHERE evaluation_id = ?1 AND sequence > ?2
         ORDER BY sequence ASC",
    )?;
    let rows = stmt.query_map(params![evaluation_id, after_seq as i64], |row| {
        let stage_raw: Option<String> = row.get(4)?;
        let payload_json: String = row.get(5)?;
        Ok(EvaluationEvent {
            evaluation_id: row.get(0)?,
            sequence: row.get::<_, i64>(1)? as u32,
            revision: row.get::<_, i64>(2)? as u32,
            event_type: row.get(3)?,
            stage: stage_raw.as_deref().and_then(parse_stage),
            payload: serde_json::from_str(&payload_json).unwrap_or(Value::Null),
            created_at: row.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    let mut source = None;
    for r in rows {
        let mut event = r?;
        if event.payload.get("$resultV1").and_then(Value::as_str) == Some(event.event_type.as_str()) {
            if source.is_none() {
                source = load_evaluation_result(conn, evaluation_id)?;
            }
            let result = source.as_ref().ok_or_else(|| DbError::Validation("missing evaluation result".into()))?;
            event.payload = match event.event_type.as_str() {
                "score" => json!(result.score),
                "review" => json!(result.feedback),
                "completed" => json!({"status": status_str(result.status), "evaluation": result}),
                _ => return Err(DbError::Validation("invalid evaluation receipt".into())),
            };
        }
        out.push(event);
    }
    Ok(out)
}

pub fn load_evaluation_for_attempt(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<WritingEvaluationV4>> {
    load_evaluation_with_provider(conn, attempt_id).map(|(evaluation, _)| evaluation)
}

pub(crate) fn load_evaluation_with_provider(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<(Option<WritingEvaluationV4>, Option<String>)> {
    match load_latest_evaluation_row(conn, attempt_id)? {
        Some(latest) => {
            let Some(json) = latest.result_json.filter(|value| !value.is_empty()) else {
                return Ok((None, None));
            };
            let mut v: WritingEvaluationV4 = serde_json::from_str(&json)
                .map_err(|e| DbError::Message(format!("eval parse: {e}")))?;
            v.id = latest.id;
            Ok((Some(v), latest.provider_id))
        }
        None => Ok((None, None)),
    }
}

pub fn recover_interrupted_sessions(conn: &Connection) -> DbResult<u32> {
    // On boot, complete every durable state transition in one transaction. The
    // old implementation changed only the two status columns, leaving result
    // JSON, event replay and attempt history mutually contradictory.
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn.unchecked_transaction()?;
    let evaluation_ids = {
        let mut stmt = tx.prepare(
            "SELECT id FROM writing_evaluations
             WHERE completed_at IS NULL AND status IN ('queued', 'running')
             ORDER BY started_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let mut recovered_attempts = std::collections::BTreeSet::new();
    for evaluation_id in &evaluation_ids {
        let session = require_evaluation_state(&tx, evaluation_id)?;
        let mut evaluation =
            load_recoverable_evaluation(&tx, &session.evaluation_id, session.stage)?;
        evaluation.status = EvaluationStatus::Interrupted;
        evaluation.stage = session.stage;
        let result_json = serde_json::to_string(&evaluation)
            .map_err(|error| DbError::Message(error.to_string()))?;

        tx.execute(
            "UPDATE writing_evaluations
             SET status = ?1, stage = ?2, result_json = ?3, completed_at = ?4, updated_at = ?4
             WHERE id = ?5",
            params![
                status_str(EvaluationStatus::Interrupted),
                stage_str(session.stage),
                result_json,
                now,
                session.evaluation_id,
            ],
        )?;
        append_event(
            &tx,
            &session.evaluation_id,
            session.revision,
            "interrupted",
            Some(session.stage),
            json!({
                "reason": "process_restarted",
                "keptInputs": true,
                "evaluation": evaluation,
            }),
        )?;
        recovered_attempts.insert(session.attempt_id.clone());
    }

    for attempt_id in recovered_attempts {
        sync_attempt_from_latest_evaluation(&tx, &attempt_id, &now)?;
    }

    tx.commit()?;
    Ok(evaluation_ids.len() as u32)
}

fn append_event(
    conn: &Connection,
    evaluation_id: &str,
    revision: u32,
    event_type: &str,
    stage: Option<EvaluationStage>,
    payload: Value,
) -> DbResult<EvaluationEvent> {
    let now = chrono::Utc::now().to_rfc3339();
    let next: u32 = conn.query_row(
        "INSERT INTO evaluation_events (
            evaluation_id, sequence, revision, event_type, stage, payload_json, created_at
         )
         SELECT ?1, COALESCE(MAX(sequence), 0) + 1, ?2, ?3, ?4, ?5, ?6
         FROM evaluation_events WHERE evaluation_id = ?1
         RETURNING sequence",
        params![
            evaluation_id,
            revision,
            event_type,
            stage.map(stage_str),
            payload.to_string(),
            now,
        ],
        |row| row.get(0),
    )?;
    Ok(EvaluationEvent {
        evaluation_id: evaluation_id.to_string(),
        sequence: next,
        revision,
        event_type: event_type.to_string(),
        stage,
        payload,
        created_at: now,
    })
}

fn persist_stage(
    conn: &Connection,
    evaluation_id: &str,
    status: EvaluationStatus,
    stage: EvaluationStage,
    evaluation: &WritingEvaluationV4,
) -> DbResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    let result_json =
        serde_json::to_string(evaluation).map_err(|e| DbError::Message(e.to_string()))?;
    conn.execute(
        "UPDATE writing_evaluations SET status = ?1, stage = ?2, result_json = ?3, updated_at = ?4
         WHERE id = ?5 AND completed_at IS NULL",
        params![status_str(status), stage_str(stage), result_json, now, evaluation_id],
    )?;
    Ok(())
}

fn evaluation_is_terminal(state: &EvaluationSession) -> bool {
    state.completed_at.is_some()
        || !matches!(state.status, EvaluationStatus::Queued | EvaluationStatus::Running)
}

fn require_evaluation_state(conn: &Connection, evaluation_id: &str) -> DbResult<EvaluationSession> {
    load_evaluation_state(conn, evaluation_id)?
        .ok_or_else(|| DbError::Validation(format!("unknown writing evaluation {evaluation_id}")))
}

fn load_evaluation_state(
    conn: &Connection,
    evaluation_id: &str,
) -> DbResult<Option<EvaluationSession>> {
    Ok(conn
        .query_row(
            "SELECT e.attempt_id, e.id, e.status, e.stage,
                    COALESCE((SELECT MAX(revision) FROM evaluation_events WHERE evaluation_id = e.id), 0),
                    COALESCE((SELECT MAX(sequence) FROM evaluation_events WHERE evaluation_id = e.id), 0),
                    e.retry_of, e.provider_id, e.model, COALESCE(e.started_at, e.updated_at),
                    e.updated_at, e.completed_at
             FROM writing_evaluations e WHERE e.id = ?1",
            [evaluation_id],
            |row| {
                Ok(EvaluationSession {
                    attempt_id: row.get(0)?,
                    evaluation_id: row.get(1)?,
                    status: parse_status(&row.get::<_, String>(2)?).unwrap_or(EvaluationStatus::Queued),
                    stage: parse_stage(&row.get::<_, String>(3)?).unwrap_or(EvaluationStage::Preparing),
                    revision: row.get(4)?,
                    sequence: row.get(5)?,
                    retry_of: row.get(6)?,
                    provider_id: row.get(7)?,
                    model: row.get(8)?,
                    started_at: row.get(9)?,
                    updated_at: row.get(10)?,
                    completed_at: row.get(11)?,
                })
            },
        )
        .optional()?)
}

/// A retry is newer because it was created later, not because an older provider
/// call happened to write after it. `rowid` makes the ordering deterministic
/// when tests or fast local calls share the same timestamp.
pub(crate) const LATEST_EVALUATION_ORDER: &str =
    "COALESCE(started_at, updated_at) DESC, rowid DESC, id DESC";

struct LatestEvaluationRow {
    id: String,
    status: EvaluationStatus,
    result_json: Option<String>,
    completed_at: Option<String>,
    provider_id: Option<String>,
}

fn load_latest_evaluation_row(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<LatestEvaluationRow>> {
    let result: Result<(String, String, Option<String>, Option<String>, Option<String>), rusqlite::Error> = conn
        .query_row(
            &format!("SELECT id, status, result_json, completed_at, {EVALUATION_PROVIDER_SQL}
             FROM writing_evaluations e
             WHERE attempt_id = ?1
             ORDER BY {LATEST_EVALUATION_ORDER}
             LIMIT 1"),
            params![attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        );
    match result {
        Ok((id, status, result_json, completed_at, provider_id)) => {
            let status = parse_status(&status).ok_or_else(|| {
                DbError::Validation(format!("unknown writing evaluation status for {id}"))
            })?;
            Ok(Some(LatestEvaluationRow {
                id,
                status,
                result_json,
                completed_at,
                provider_id,
            }))
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Recovery must not be defeated by a missing or malformed historical JSON
/// payload. The durable row still carries the evaluation id and current stage,
/// enough to reconstruct a canonical interrupted result.
fn load_recoverable_evaluation(
    conn: &Connection,
    evaluation_id: &str,
    stage: EvaluationStage,
) -> DbResult<WritingEvaluationV4> {
    let result: Result<Option<String>, rusqlite::Error> = conn.query_row(
        "SELECT result_json FROM writing_evaluations WHERE id = ?1",
        params![evaluation_id],
        |row| row.get(0),
    );
    let result_json = match result {
        Ok(result_json) => result_json,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            return Err(DbError::Validation(format!(
                "missing writing evaluation {evaluation_id}"
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let mut evaluation = result_json
        .as_deref()
        .filter(|json| !json.is_empty())
        .and_then(|json| serde_json::from_str::<WritingEvaluationV4>(json).ok())
        .unwrap_or_else(|| {
            empty_eval(
                evaluation_id.to_string(),
                EvaluationStatus::Interrupted,
                stage,
            )
        });
    evaluation.id = evaluation_id.to_string();
    Ok(evaluation)
}

/// The attempt is only a projection of its latest evaluation. Keeping that
/// projection here prevents retry, cancellation and crash recovery paths from
/// each inventing a subtly different answer.
fn sync_attempt_from_latest_evaluation(
    conn: &Connection,
    attempt_id: &str,
    now: &str,
) -> DbResult<()> {
    let Some(latest) = load_latest_evaluation_row(conn, attempt_id)? else {
        return Ok(());
    };
    let completed_at = latest
        .completed_at
        .clone()
        .unwrap_or_else(|| now.to_string());
    let score = latest
        .result_json
        .as_deref()
        .and_then(|json| serde_json::from_str::<WritingEvaluationV4>(json).ok())
        .and_then(|evaluation| evaluation.score)
        .map(|score| score.overall);
    let (attempt_status, score_value, score_scale, completed_at) = match latest.status {
        EvaluationStatus::Queued | EvaluationStatus::Running => {
            (AttemptStatus::Reviewing, None, None, None)
        }
        EvaluationStatus::Completed | EvaluationStatus::Degraded => (
            AttemptStatus::Completed,
            score,
            score.map(|_| "band9"),
            Some(completed_at),
        ),
        EvaluationStatus::Failed => (AttemptStatus::Failed, None, None, Some(completed_at)),
        EvaluationStatus::Interrupted => {
            (AttemptStatus::Interrupted, None, None, Some(completed_at))
        }
    };
    conn.execute(
        "UPDATE attempts
         SET status = ?1, score_value = ?2, score_scale = ?3, completed_at = ?4, updated_at = ?5
         WHERE id = ?6",
        params![
            status_attempt(attempt_status),
            score_value,
            score_scale,
            completed_at,
            now,
            attempt_id,
        ],
    )?;
    Ok(())
}

#[derive(Debug)]
pub enum LexicalPreparation {
    Cached(WritingLexicalV1),
    Pending(PreparedLexicalReplacement),
}

#[derive(Debug)]
pub struct PreparedLexicalReplacement {
    attempt_id: String,
    evaluation_id: String,
    expected_result_json: String,
    pub essay: String,
    pub prompt: Option<String>,
    pub chart_facts: Option<String>,
    pub topic_category: Option<String>,
    pub task_type: Option<WritingTaskType>,
    pub feedback: Option<WritingFeedbackV4>,
    /// The learner's guidance for the lexical call, appended after the built-in prompt.
    pub lexical_override: Option<String>,
    /// Profile and item revision behind `lexical_override`, recorded on commit.
    lexical_stamp: Option<crate::PromptOverride>,
}

pub fn prepare_lexical_replacement(
    conn: &Connection,
    attempt_id: &str,
    force: bool,
) -> DbResult<LexicalPreparation> {
    if attempt_id.trim().is_empty() {
        return Err(DbError::Validation("attempt_id required".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let latest = load_latest_evaluation_row(&tx, attempt_id)?
        .ok_or_else(|| DbError::Validation("writing evaluation not found".into()))?;
    if !matches!(latest.status, EvaluationStatus::Completed | EvaluationStatus::Degraded) {
        return Err(DbError::Validation(
            "lexical analysis requires a completed writing evaluation".into(),
        ));
    }
    let result_json = latest
        .result_json
        .ok_or_else(|| DbError::Validation("writing evaluation result not retained".into()))?;
    let evaluation: WritingEvaluationV4 = serde_json::from_str(&result_json)
        .map_err(|error| DbError::Message(format!("eval parse: {error}")))?;
    if evaluation.score.is_none() {
        return Err(DbError::Validation("writing evaluation score not retained".into()));
    }
    if !force {
        if let Some(lexical) = evaluation.lexical {
            tx.commit()?;
            return Ok(LexicalPreparation::Cached(lexical));
        }
    }

    // A retained draft only fills absent legacy fields. Read chart facts
    // from the attempt snapshot even if the original topic still exists.
    let (essay, prompt, chart_facts, task_type, topic_category) = tx.query_row(
        "SELECT COALESCE(a.content_text, d.content_text),
                COALESCE(a.prompt_snapshot, d.prompt_snapshot),
                a.chart_facts_snapshot,
                a.task_type,
                NULLIF(TRIM(pa.category), '')
         FROM attempts a
         LEFT JOIN writing_drafts d ON d.attempt_id = a.id
         LEFT JOIN writing_topics wt ON wt.asset_id = a.asset_id
         LEFT JOIN practice_assets pa ON pa.id = wt.asset_id
         WHERE a.id = ?1 AND a.activity = 'writing'",
        [attempt_id],
        |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        },
    )?;
    let topic_category = match super::simulation::evaluation_topic_category(&tx, attempt_id)? {
        Some(category) => Some(category).filter(|value| !value.trim().is_empty()),
        None => topic_category,
    };
    let essay = essay
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| DbError::Validation("writing attempt has no retained essay".into()))?;
    let lexical_stamp = resolve_lexical_override(&tx)?;
    tx.commit()?;

    Ok(LexicalPreparation::Pending(PreparedLexicalReplacement {
        attempt_id: attempt_id.into(),
        evaluation_id: latest.id,
        expected_result_json: result_json,
        essay,
        prompt,
        chart_facts,
        topic_category,
        task_type: evaluation
            .task_type
            .or_else(|| crate::attempts::parse_writing_task_type(task_type)),
        feedback: evaluation.feedback,
        lexical_override: lexical_stamp.as_ref().map(|(body, _, _)| body.clone()),
        lexical_stamp,
    }))
}

/// Commit only successful lexical output. False means the snapshot became stale
/// during analysis. A provider error never calls this function.
pub fn replace_lexical_for_attempt(
    conn: &Connection,
    prepared: &PreparedLexicalReplacement,
    lexical: &WritingLexicalV1,
) -> DbResult<bool> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let Some(latest) = load_latest_evaluation_row(&tx, &prepared.attempt_id)? else {
        return Ok(false);
    };
    if latest.id != prepared.evaluation_id
        || !matches!(latest.status, EvaluationStatus::Completed | EvaluationStatus::Degraded)
        || latest.result_json.as_deref() != Some(prepared.expected_result_json.as_str())
    {
        return Ok(false);
    }

    // Patching raw JSON preserves future fields and historical producer data.
    let mut result: serde_json::Map<String, Value> =
        serde_json::from_str(&prepared.expected_result_json)
            .map_err(|error| DbError::Message(format!("eval parse: {error}")))?;
    result.insert(
        "lexical".into(),
        serde_json::to_value(lexical).map_err(|error| DbError::Message(error.to_string()))?,
    );
    if result.get_mut("degradation").is_some_and(remove_lexical_gap) {
        result.remove("degradation");
    }
    let old_degradation: Option<String> = tx.query_row(
        "SELECT degradation_json FROM writing_evaluations WHERE id = ?1",
        [&prepared.evaluation_id],
        |row| row.get(0),
    )?;
    let degradation = old_degradation.and_then(patch_stored_degradation);
    let updated_json =
        serde_json::to_string(&result).map_err(|error| DbError::Message(error.to_string()))?;
    // Newer guidance must not hide behind the version the evaluation ran with.
    let old_version: String = tx.query_row(
        "SELECT prompt_version FROM writing_evaluations WHERE id = ?1",
        [&prepared.evaluation_id],
        |row| row.get(0),
    )?;
    // Only a model-made result was steered by the guidance; bank-only output claims none.
    let guidance = prepared
        .lexical_stamp
        .as_ref()
        .filter(|_| lexical.source == LexicalSource::Ai);
    let prompt_version = restamp_lexical_version(&old_version, guidance);
    // A lexical regeneration creates a new result. Freeze the original
    // terminal response before replacing it so past event replay stays exact.
    let original = load_evaluation_result(&tx, &prepared.evaluation_id)?
        .ok_or_else(|| DbError::Validation("missing evaluation result".into()))?;
    tx.execute("UPDATE evaluation_events SET payload_json=?1
                WHERE evaluation_id=?2 AND event_type='completed' AND payload_json=?3",
        params![json!({"status":status_str(original.status),"evaluation":original}).to_string(),
            prepared.evaluation_id, json!({"$resultV1":"completed"}).to_string()])?;
    let count = tx.execute(
        "UPDATE writing_evaluations SET result_json = ?1, degradation_json = ?2, prompt_version = ?5
         WHERE id = ?3 AND result_json = ?4",
        params![
            updated_json,
            degradation,
            prepared.evaluation_id,
            prepared.expected_result_json,
            prompt_version,
        ],
    )?;
    tx.commit()?;
    Ok(count == 1)
}

/// Return true when removing the lexical marker leaves no missing component.
fn remove_lexical_gap(degradation: &mut Value) -> bool {
    let Some(missing) = degradation.get_mut("missing").and_then(Value::as_array_mut) else {
        return false;
    };
    let before = missing.len();
    missing.retain(|part| part.as_str() != Some("lexical"));
    before != 0 && missing.is_empty()
}

fn patch_stored_degradation(raw: String) -> Option<String> {
    let Ok(degradation) = serde_json::from_str::<Value>(&raw) else {
        return Some(raw);
    };
    let mut updated = degradation.clone();
    if remove_lexical_gap(&mut updated) {
        None
    } else if updated != degradation {
        Some(updated.to_string())
    } else {
        Some(raw)
    }
}

pub(crate) fn load_evaluation_result(
    conn: &Connection,
    evaluation_id: &str,
) -> DbResult<Option<WritingEvaluationV4>> {
    let json: Option<String> = conn.query_row(
        "SELECT result_json FROM writing_evaluations WHERE id = ?1",
        params![evaluation_id],
        |r| r.get(0),
    )?;
    match json {
        Some(j) if !j.is_empty() => {
            let mut v: WritingEvaluationV4 =
                serde_json::from_str(&j).map_err(|e| DbError::Message(e.to_string()))?;
            v.id = evaluation_id.to_string();
            Ok(Some(v))
        }
        _ => Ok(None),
    }
}

fn empty_eval(id: String, status: EvaluationStatus, stage: EvaluationStage) -> WritingEvaluationV4 {
    WritingEvaluationV4 {
        schema_version: WritingEvaluationV4::SCHEMA_VERSION,
        id,
        status,
        stage,
        task_type: None,
        score: None,
        diagnosis: None,
        feedback: None,
        lexical: None,
        degradation: None,
        error: None,
    }
}

fn handle_from_session(session: &EvaluationSession) -> EvaluationHandle {
    EvaluationHandle {
        attempt_id: session.attempt_id.clone(),
        evaluation_id: session.evaluation_id.clone(),
        status: session.status,
        stage: session.stage,
        retry_of: session.retry_of.clone(),
        sequence: session.sequence,
    }
}

fn status_str(s: EvaluationStatus) -> &'static str {
    match s {
        EvaluationStatus::Queued => "queued",
        EvaluationStatus::Running => "running",
        EvaluationStatus::Completed => "completed",
        EvaluationStatus::Degraded => "degraded",
        EvaluationStatus::Failed => "failed",
        EvaluationStatus::Interrupted => "interrupted",
    }
}

fn stage_str(s: EvaluationStage) -> &'static str {
    match s {
        EvaluationStage::Preparing => "preparing",
        EvaluationStage::Scoring => "scoring",
        EvaluationStage::Reviewing => "reviewing",
        EvaluationStage::Finalizing => "finalizing",
    }
}

fn status_attempt(s: AttemptStatus) -> &'static str {
    match s {
        AttemptStatus::Draft => "draft",
        AttemptStatus::Active => "active",
        AttemptStatus::Submitted => "submitted",
        AttemptStatus::Reviewing => "reviewing",
        AttemptStatus::Completed => "completed",
        AttemptStatus::Cancelled => "cancelled",
        AttemptStatus::Failed => "failed",
        AttemptStatus::Interrupted => "interrupted",
    }
}

fn parse_status(raw: &str) -> Option<EvaluationStatus> {
    Some(match raw {
        "queued" => EvaluationStatus::Queued,
        "running" => EvaluationStatus::Running,
        "completed" => EvaluationStatus::Completed,
        "degraded" => EvaluationStatus::Degraded,
        "failed" => EvaluationStatus::Failed,
        "interrupted" => EvaluationStatus::Interrupted,
        _ => return None,
    })
}

fn parse_stage(raw: &str) -> Option<EvaluationStage> {
    Some(match raw {
        "preparing" => EvaluationStage::Preparing,
        "scoring" => EvaluationStage::Scoring,
        "reviewing" => EvaluationStage::Reviewing,
        "finalizing" => EvaluationStage::Finalizing,
        _ => return None,
    })
}

fn parse_task(raw: Option<&str>) -> DbResult<Option<WritingTaskType>> {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    WritingTaskType::parse_loose(raw)
        .map(Some)
        .ok_or_else(|| DbError::Validation("task_type must be task1 or task2".into()))
}

fn reconcile_attempt_task_type(
    persisted: Option<WritingTaskType>,
    requested: Option<WritingTaskType>,
) -> DbResult<Option<WritingTaskType>> {
    match (persisted, requested) {
        (Some(persisted), Some(requested)) if persisted != requested => Err(DbError::Validation(
            "evaluation task_type conflicts with the persisted writing attempt".into(),
        )),
        (Some(persisted), _) => Ok(Some(persisted)),
        (None, requested) => Ok(requested),
    }
}

fn persist_attempt_task_type(
    conn: &Connection,
    attempt_id: &str,
    task_type: Option<WritingTaskType>,
) -> DbResult<()> {
    let Some(task_type) = task_type else {
        return Ok(());
    };
    let task_type = writing_task_type_str(task_type);
    let updated = conn.execute(
        "UPDATE attempts
         SET task_type = ?1, updated_at = ?2
         WHERE id = ?3
           AND activity = 'writing'
           AND (task_type IS NULL OR task_type = ?1)",
        params![task_type, chrono::Utc::now().to_rfc3339(), attempt_id],
    )?;
    if updated == 1 {
        return Ok(());
    }
    Err(DbError::Validation(
        "writing attempt is missing or its persisted task_type conflicts with evaluation".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_write_leaves_cancelled_evaluation_interrupted() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO attempts (id, activity, mode, status, started_at, schema_version, created_at, updated_at)
             VALUES ('essay', 'writing', 'free', 'reviewing', 'now', 2, 'now', 'now');
             INSERT INTO writing_evaluations (
                 id, attempt_id, status, stage, rubric_version, prompt_version, updated_at
             ) VALUES ('evaluation', 'essay', 'queued', 'preparing', 'rubric', 'prompt', 'now');",
        )
        .unwrap();
        assert!(request_cancel(&conn, "evaluation").unwrap());
        let running = empty_eval(
            "evaluation".into(),
            EvaluationStatus::Running,
            EvaluationStage::Scoring,
        );
        persist_stage(&conn, "evaluation", running.status, running.stage, &running).unwrap();

        let state = require_evaluation_state(&conn, "evaluation").unwrap();
        assert_eq!(state.status, EvaluationStatus::Interrupted);
        assert_eq!(state.stage, EvaluationStage::Preparing);
        assert!(state.completed_at.is_some());
        let evaluation = load_evaluation_for_attempt(&conn, "essay").unwrap().unwrap();
        assert_eq!(evaluation.status, EvaluationStatus::Interrupted);
    }
}
