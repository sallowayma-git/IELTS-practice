//! Deterministic M2 projection from the immutable learning-event ledger.
//!
//! This module deliberately has no model, network, Coach, or business-record
//! write path. The three observation tables are derived state: they can be
//! deleted and rebuilt from the ledger and immutable submission revisions.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use ielts_domain::{question_transition_state, LearningEventType};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::sqlite::{DbError, DbResult};
use crate::writing::evaluation::EVALUATION_PROVIDER_SQL;

pub const LEARNING_OBSERVATION_PROJECTOR_KEY: &str = "learning_observation_v1";
pub const LEARNING_OBSERVATION_PROJECTOR_VERSION: i64 = 3;
// Invalidate the freshness marker, not the IDs of unchanged observations
// already cited by saved reports and memories.
const OBSERVATION_BUILD_VERSION: i64 = 5;
const SHORT_REPEAT_GAP_HOURS: f64 = 24.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservationEvidence {
    pub event_id: String,
    pub evidence_role: String,
    pub ordinal: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningObservationsRebuildReport {
    pub projector_key: String,
    pub projector_version: i64,
    pub status: String,
    pub input_count: u64,
    pub output_count: u64,
    pub skipped_sensitive: u64,
    pub quarantined: u64,
    pub quarantined_event_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningObservationsVerifyReport {
    pub projector_key: String,
    pub projector_version: i64,
    pub consistent: bool,
    pub input_count: u64,
    pub stored_count: u64,
    pub expected_count: u64,
    pub skipped_sensitive: u64,
    pub quarantined: u64,
    pub mismatches: Vec<String>,
}

#[derive(Debug, Clone)]
struct LedgerEvent {
    id: String,
    user_id: String,
    event_type: Option<LearningEventType>,
    source_id: Option<String>,
    activity: Option<String>,
    asset_id: Option<String>,
    attempt_id: Option<String>,
    reading_revision: Option<String>,
    question_id: Option<String>,
    occurred_at: String,
    payload: Value,
    payload_valid: bool,
    schema_version: i64,
    sensitivity: String,
    consolidation_state: String,
}

#[derive(Debug, Clone)]
pub(crate) struct RawLedgerEvent {
    pub id: String,
    pub user_id: String,
    pub event_type_raw: String,
    pub source_id: Option<String>,
    pub activity: Option<String>,
    pub asset_id: Option<String>,
    pub attempt_id: Option<String>,
    pub question_id: Option<String>,
    pub occurred_at: String,
    pub payload_json: String,
    pub schema_version: i64,
    pub sensitivity: String,
    pub consolidation_state: String,
}

impl From<RawLedgerEvent> for LedgerEvent {
    fn from(event: RawLedgerEvent) -> Self {
        let (payload, parsed) = match serde_json::from_str::<Value>(&event.payload_json) {
            Ok(payload) => (payload, true),
            Err(_) => (Value::Null, false),
        };
        let payload_valid = parsed;
        Self {
            id: event.id,
            user_id: event.user_id,
            event_type: parse_event_type(&event.event_type_raw),
            source_id: event.source_id,
            activity: event.activity,
            asset_id: event.asset_id,
            attempt_id: event.attempt_id,
            reading_revision: None,
            question_id: event.question_id,
            occurred_at: event.occurred_at,
            payload,
            payload_valid,
            schema_version: event.schema_version,
            sensitivity: event.sensitivity,
            consolidation_state: event.consolidation_state,
        }
    }
}

/// Evidence reads and projection share the same ledger trust boundary.
pub(crate) fn validated_learning_event_payload(event: RawLedgerEvent) -> Result<Value, String> {
    let event = LedgerEvent::from(event);
    validate_ledger_event(&event)?;
    Ok(event.payload)
}

fn validate_ledger_event(event: &LedgerEvent) -> Result<(), String> {
    if event.sensitivity != "normal" || event.consolidation_state == "quarantined" {
        return Err("event is sensitive or quarantined".into());
    }
    if !event.payload_valid || !event.payload.is_object() {
        return Err("event payload is invalid or its hash does not match".into());
    }
    if event.schema_version != LearningEventType::SCHEMA_VERSION {
        return Err("unsupported event schema version".into());
    }
    match event.event_type {
        Some(LearningEventType::AttemptCompleted)
            if event.activity.as_deref() == Some("reading") =>
        {
            validate_reading_attempt_payload(event, &decode_payload(event)?)
        }
        Some(LearningEventType::ReadingQuestionOutcome) => {
            validate_reading_question_payload(event, &decode_payload(event)?)
        }
        Some(LearningEventType::WritingEvaluationCompleted) => {
            validate_writing_payload(event, &decode_payload(event)?)
        }
        Some(LearningEventType::CoachQuestionAsked)
        | Some(LearningEventType::CoachResponseGenerated) => {
            validate_coach_payload(event, &decode_payload(event)?)
        }
        Some(_) => Ok(()),
        None => Err("unknown learning event type".into()),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ObservationRecord {
    id: String,
    user_id: String,
    observation_type: String,
    namespace: String,
    scope_kind: String,
    scope_key: String,
    polarity: Option<String>,
    value_num: Option<f64>,
    value_text: Option<String>,
    payload: Value,
    confidence: f64,
    evidence_strength: f64,
    observed_at: String,
    source_fingerprint: String,
    evidence: Vec<ObservationEvidence>,
}

#[derive(Debug, Clone)]
struct ObservationCandidate {
    user_id: String,
    observation_type: String,
    namespace: String,
    scope_kind: String,
    scope_key: String,
    polarity: Option<String>,
    value_num: Option<f64>,
    value_text: Option<String>,
    payload: Value,
    confidence: f64,
    evidence_strength: f64,
    observed_at: String,
    evidence_ids: Vec<String>,
}

#[derive(Debug, Default)]
struct ProjectionBuild {
    records: Vec<ObservationRecord>,
    skipped_sensitive: u64,
    quarantined_event_ids: Vec<String>,
}

#[derive(Debug, Clone)]
struct ReadingQuestionEvent {
    event: LedgerEvent,
    attempt_id: String,
    asset_id: String,
    question_id: String,
    is_correct: Option<bool>,
    attempt_ordinal: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadingAttemptPayload {
    attempt_id: String,
    asset_id: String,
    attempt_ordinal: u64,
    #[serde(default)]
    correct_count: Option<f64>,
    #[serde(default)]
    question_count: Option<u32>,
    #[serde(default)]
    answered_count: Option<u32>,
    #[serde(default)]
    unanswered_count: Option<u32>,
    score_value: Option<f64>,
    duration_ms: u64,
    mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadingQuestionPayload {
    attempt_id: String,
    asset_id: String,
    question_id: String,
    #[serde(default)]
    attempt_ordinal: u64,
    #[serde(default)]
    is_correct: Option<bool>,
    /// Absent on events recorded before the answered/unanswered split.
    #[serde(default)]
    answered: Option<bool>,
    #[serde(default)]
    question_kind: Option<String>,
    change_count: u64,
    visit_count: u64,
    elapsed_ms: u64,
    #[serde(default)]
    first_try_correct: Option<bool>,
}

impl ReadingQuestionPayload {
    fn unanswered(&self) -> bool {
        self.answered == Some(false)
    }

    /// Correctness as learning evidence. A blank is scored wrong on the exam
    /// sheet but carries no skill signal, so it is neither right nor wrong here.
    fn evidence_correct(&self) -> Option<bool> {
        if self.unanswered() {
            None
        } else {
            self.is_correct
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WritingScorePayload {
    overall: f64,
    task_response: f64,
    coherence: f64,
    lexical: f64,
    grammar: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WritingDegradationPayload {
    stage: String,
    reason: String,
    missing: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WritingEvaluationPayload {
    evaluation_id: String,
    attempt_id: String,
    status: String,
    stage: String,
    #[serde(default)]
    task_type: Option<String>,
    #[serde(default)]
    score: Option<WritingScorePayload>,
    #[serde(default)]
    degradation: Option<WritingDegradationPayload>,
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoachPayload {
    message_id: String,
    thread_id: String,
    role: String,
    sequence: u64,
    #[serde(default)]
    question_context: Option<String>,
}

/// Rebuild all M2 observations from the ledger in one transaction.
pub fn learning_observations_rebuild(
    conn: &Connection,
) -> DbResult<LearningObservationsRebuildReport> {
    let tx = conn.unchecked_transaction()?;
    let report = learning_observations_rebuild_in_transaction(&tx)?;
    tx.commit()?;
    Ok(report)
}

/// Rebuild the derived rows inside a caller-owned transaction.
///
/// History deletion uses this boundary so deleting a middle attempt can
/// rebuild the now-adjacent repeat transition before the business transaction
/// commits.
pub(crate) fn learning_observations_rebuild_in_transaction(
    conn: &Connection,
) -> DbResult<LearningObservationsRebuildReport> {
    let events = load_ledger_events(conn)?;
    let build = build_projection(&events);

    // Apply only the difference, keyed by the deterministic observation id:
    // unchanged rows are left alone. A row whose evidence changed is deleted
    // and reinserted (evidence deletes cascade to the observation).
    let stored = load_stored_records(conn)?;
    let built = build
        .records
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect::<BTreeMap<_, _>>();
    let mut remove = Vec::new();
    let mut write = Vec::new();
    let mut unchanged = BTreeSet::new();
    for record in &stored {
        match built.get(record.id.as_str()) {
            None => remove.push(record.id.clone()),
            Some(next) if next.evidence != record.evidence => remove.push(record.id.clone()),
            Some(next) if record_row(next) == record_row(record) => {
                unchanged.insert(record.id.as_str());
            }
            Some(_) => {}
        }
    }
    for record in &build.records {
        if !unchanged.contains(record.id.as_str()) {
            write.push(record.clone());
        }
    }
    let mut delete_statement =
        conn.prepare("DELETE FROM learner_observations WHERE id = ?1 AND projector_key = ?2")?;
    for id in &remove {
        delete_statement.execute(params![id, LEARNING_OBSERVATION_PROJECTOR_KEY])?;
    }
    conn.execute(
        "DELETE FROM learner_observation_evidence
         WHERE NOT EXISTS (
           SELECT 1 FROM learner_observations o
           WHERE o.id = learner_observation_evidence.observation_id
         )",
        [],
    )?;
    insert_records(conn, &write)?;

    // Read the epoch only after our own writes: they bump it too.
    write_projection_marker(conn, current_ledger_epoch(conn)?)?;
    Ok(LearningObservationsRebuildReport {
        projector_key: LEARNING_OBSERVATION_PROJECTOR_KEY.into(),
        projector_version: LEARNING_OBSERVATION_PROJECTOR_VERSION,
        status: "completed".into(),
        input_count: events.len() as u64,
        output_count: build.records.len() as u64,
        skipped_sensitive: build.skipped_sensitive,
        quarantined: build.quarantined_event_ids.len() as u64,
        quarantined_event_ids: build.quarantined_event_ids,
    })
}

/// The ledger change counter: bumped by triggers on every write to
/// `learning_events` or `learner_observations`.
pub(crate) fn current_ledger_epoch(conn: &Connection) -> DbResult<i64> {
    conn.query_row(
        "SELECT epoch FROM learning_ledger_epoch WHERE singleton = 1",
        [],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

/// Freshness marker of M2: the ledger epoch the stored rows were built at.
pub(crate) fn write_projection_marker(conn: &Connection, source_epoch: i64) -> DbResult<()> {
    write_marker(
        conn,
        LEARNING_OBSERVATION_PROJECTOR_KEY,
        OBSERVATION_BUILD_VERSION,
        source_epoch,
    )
}

pub(crate) fn read_projection_marker(conn: &Connection) -> DbResult<Option<(i64, String)>> {
    read_marker(conn, LEARNING_OBSERVATION_PROJECTOR_KEY, OBSERVATION_BUILD_VERSION)
}

/// UPSERT one projection's freshness marker.
pub(crate) fn write_marker(
    conn: &Connection,
    key: &str,
    version: i64,
    source_epoch: i64,
) -> DbResult<()> {
    conn.execute(
        "INSERT INTO learning_projection_runs (projector_key, projector_version, source_epoch, finished_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(projector_key) DO UPDATE SET
           projector_version = excluded.projector_version,
           source_epoch = excluded.source_epoch,
           finished_at = excluded.finished_at",
        params![key, version, source_epoch, Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

/// The stored marker `(source_epoch, finished_at)` when it is for `version`.
pub(crate) fn read_marker(
    conn: &Connection,
    key: &str,
    version: i64,
) -> DbResult<Option<(i64, String)>> {
    conn.query_row(
        "SELECT source_epoch, finished_at FROM learning_projection_runs
         WHERE projector_key = ?1 AND projector_version = ?2",
        params![key, version],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(Into::into)
}

/// Diagnostic only: compare the stored rows with a fresh projection, field by
/// field. Never on a read path.
pub fn learning_observations_verify(
    conn: &Connection,
) -> DbResult<LearningObservationsVerifyReport> {
    let events = load_ledger_events(conn)?;
    let build = build_projection(&events);
    let stored = load_stored_records(conn)?;
    let expected = build
        .records
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect::<BTreeMap<_, _>>();
    let actual = stored
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect::<BTreeMap<_, _>>();
    let mut mismatches = Vec::new();
    if stored.len() != build.records.len() {
        mismatches.push(format!(
            "count mismatch: stored={}, expected={}",
            stored.len(),
            build.records.len()
        ));
    }
    for id in expected.keys().filter(|id| !actual.contains_key(*id)).take(20) {
        mismatches.push(format!("missing observation: {id}"));
    }
    for id in actual.keys().filter(|id| !expected.contains_key(*id)).take(20) {
        mismatches.push(format!("unexpected observation: {id}"));
    }
    let changed = expected
        .iter()
        .filter(|(id, record)| actual.get(*id).is_some_and(|stored| stored != *record));
    for (id, _) in changed.take(20) {
        mismatches.push(format!("changed observation: {id}"));
    }
    Ok(LearningObservationsVerifyReport {
        projector_key: LEARNING_OBSERVATION_PROJECTOR_KEY.into(),
        projector_version: LEARNING_OBSERVATION_PROJECTOR_VERSION,
        consistent: mismatches.is_empty(),
        input_count: events.len() as u64,
        stored_count: stored.len() as u64,
        expected_count: build.records.len() as u64,
        skipped_sensitive: build.skipped_sensitive,
        quarantined: build.quarantined_event_ids.len() as u64,
        mismatches,
    })
}

/// Only multi-edition assets need their receipts inspected. A new receipt
/// can also identify an older attempt with the exact same submission hash.
fn reading_revisions(conn: &Connection) -> DbResult<BTreeMap<String, (String, String)>> {
    let mut query = conn.prepare(
        "WITH submitted AS (
            SELECT id, asset_id, submitted_asset_fingerprint AS fingerprint FROM attempts
            WHERE activity='reading' AND status='completed' AND asset_id IS NOT NULL
              AND trim(submitted_asset_fingerprint) <> ''
         ), changed AS (
            SELECT asset_id FROM submitted GROUP BY asset_id HAVING COUNT(DISTINCT fingerprint) > 1
         )
         SELECT s.id, s.asset_id, s.fingerprint,
                CASE WHEN s.asset_id IN (SELECT asset_id FROM changed) THEN (
                    SELECT CASE WHEN json_valid(response_json)
                                THEN json_extract(response_json, '$.comparisonFingerprint',
                                                  '$.equivalentFingerprints') END
                    FROM attempt_idempotency WHERE scope='reading.submit' AND attempt_id=s.id
                    ORDER BY created_at, idempotency_key LIMIT 1
                ) END
         FROM submitted s ORDER BY s.id",
    )?;
    let rows = query.query_map([], |row| Ok((
        row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
        row.get::<_, Option<String>>(3)?,
    )))?;
    let mut aliases = BTreeMap::new();
    let mut attempts = BTreeMap::new();
    let hash = |value: &str| value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit());
    for row in rows {
        let (id, asset, fingerprint, comparison) = row?;
        let proof = comparison.and_then(|raw|
            serde_json::from_str::<(String, Option<Vec<String>>)>(&raw).ok()
        );
        if let Some((alias, older)) = proof.filter(|(alias, _)| hash(alias)) {
            for old in older.into_iter().flatten().filter(|old| hash(old)) {
                aliases.insert((asset.clone(), old), alias.clone());
            }
            aliases.insert((asset.clone(), fingerprint.clone()), alias);
        }
        attempts.insert(id, (asset, fingerprint));
    }
    for revision in attempts.values_mut() {
        if let Some(alias) = aliases.get(&*revision) {
            revision.1 = alias.clone();
        }
    }
    Ok(attempts)
}

fn load_ledger_events(conn: &Connection) -> DbResult<Vec<LedgerEvent>> {
    let revisions = reading_revisions(conn)?;
    let mut statement = conn.prepare(&format!(
        "SELECT id, user_id, event_type, source_id, activity, asset_id, attempt_id, question_id,
                occurred_at, payload_json, schema_version, sensitivity, consolidation_state,
                CASE WHEN event_type='writing_evaluation_completed' THEN (
                    SELECT {EVALUATION_PROVIDER_SQL} FROM writing_evaluations e
                    WHERE e.id=ev.source_id AND e.attempt_id=ev.attempt_id
                ) END
         FROM learning_events ev
         ORDER BY occurred_at ASC, id ASC"
    ))?;
    let rows = statement.query_map([], |row| {
        let raw = RawLedgerEvent {
            id: row.get(0)?,
            user_id: row.get(1)?,
            event_type_raw: row.get(2)?,
            source_id: row.get(3)?,
            activity: row.get(4)?,
            asset_id: row.get(5)?,
            attempt_id: row.get(6)?,
            question_id: row.get(7)?,
            occurred_at: row.get(8)?,
            payload_json: row.get(9)?,
            schema_version: row.get(10)?,
            sensitivity: row.get(11)?,
            consolidation_state: row.get(12)?,
        };
        Ok((raw, row.get::<_, Option<String>>(13)?))
    })?;
    rows.map(|row| {
        let (raw, provider) = row?;
        let mut event = LedgerEvent::from(raw);
        // Enrich only the in-memory projection input. Imported event payloads
        // can lack the source that was retained on the evaluation itself.
        if let Some(provider) = provider {
            let source = &event.payload["providerId"];
            if event.payload.is_object()
                && (source.is_null() || source.as_str().is_some_and(|id| id.trim().is_empty()))
            {
                event.payload["providerId"] = Value::String(provider);
            }
        }
        if event.activity.as_deref() == Some("reading") {
            event.reading_revision = match event.attempt_id.as_ref() {
                Some(id) => revisions.get(id)
                    .filter(|(asset, _)| Some(asset) == event.asset_id.as_ref())
                    .map(|(_, version)| version.clone()),
                // Standalone ledger imports can carry their own frozen identity.
                None => event.payload["submittedAssetFingerprint"].as_str()
                    .filter(|value| !value.trim().is_empty()).map(str::to_owned),
            };
        }
        Ok(event)
    }).collect()
}

fn build_projection(events: &[LedgerEvent]) -> ProjectionBuild {
    let mut candidates = Vec::new();
    let mut reading_events = Vec::new();
    let mut quarantined = BTreeSet::new();
    let mut skipped_sensitive = 0;

    for event in events {
        if event.sensitivity != "normal" {
            skipped_sensitive += 1;
            continue;
        }
        if validate_ledger_event(event).is_err() {
            quarantined.insert(event.id.clone());
            continue;
        }
        let result = match event.event_type {
            Some(LearningEventType::AttemptCompleted) => project_reading_attempt(event),
            Some(LearningEventType::ReadingQuestionOutcome) => {
                let result = project_reading_question(event);
                if result.is_ok() {
                    if let Ok(payload) = decode_payload::<ReadingQuestionPayload>(event) {
                        reading_events.push(ReadingQuestionEvent {
                            event: event.clone(),
                            is_correct: payload.evidence_correct(),
                            attempt_id: payload.attempt_id,
                            asset_id: payload.asset_id,
                            question_id: payload.question_id,
                            attempt_ordinal: payload.attempt_ordinal,
                        });
                    }
                }
                result
            }
            Some(LearningEventType::ListeningQuestionOutcome) => project_listening_question(event),
            Some(LearningEventType::WritingEvaluationCompleted) => project_writing(event),
            Some(LearningEventType::CoachQuestionAsked)
            | Some(LearningEventType::CoachResponseGenerated) => project_coach(event),
            _ => Ok(Vec::new()),
        };
        match result {
            Ok(mut values) => candidates.append(&mut values),
            Err(_) => {
                quarantined.insert(event.id.clone());
            }
        }
    }

    candidates.extend(project_reading_repeats(&reading_events));
    let mut records = BTreeMap::new();
    for candidate in candidates {
        let record = materialize(candidate);
        records.entry(record.id.clone()).or_insert(record);
    }

    ProjectionBuild {
        records: records.into_values().collect(),
        skipped_sensitive,
        quarantined_event_ids: quarantined.into_iter().collect(),
    }
}

fn project_reading_attempt(event: &LedgerEvent) -> Result<Vec<ObservationCandidate>, String> {
    if event.activity.as_deref() != Some("reading") {
        return Ok(Vec::new());
    }
    let payload: ReadingAttemptPayload = decode_payload(event)?;
    validate_reading_attempt_payload(event, &payload)?;
    let Some(score) = payload.score_value else {
        return Ok(Vec::new());
    };
    let asset_id = payload.asset_id.clone();
    let attempt_id = payload.attempt_id.clone();
    let mut score_payload = json!({
        "attemptId": attempt_id,
        "assetId": asset_id,
        "attemptOrdinal": payload.attempt_ordinal,
        "correctCount": payload.correct_count,
        "questionCount": payload.question_count,
        "durationMs": payload.duration_ms,
        "mode": payload.mode,
    });
    if let Some(revision) = &event.reading_revision {
        score_payload["comparisonRevision"] = json!(revision);
    }
    // Events recorded before the answered/unanswered split carry no counts;
    // their observations stay byte-identical.
    if let (Some(answered), Some(unanswered)) = (payload.answered_count, payload.unanswered_count) {
        score_payload["answeredCount"] = json!(answered);
        score_payload["unansweredCount"] = json!(unanswered);
    }
    Ok(vec![candidate(
        event,
        vec![event.id.clone()],
        "reading.attempt.score",
        "reading",
        "asset",
        asset_id.clone(),
        None,
        Some(score),
        None,
        score_payload,
    )])
}

fn project_reading_question(event: &LedgerEvent) -> Result<Vec<ObservationCandidate>, String> {
    let payload: ReadingQuestionPayload = decode_payload(event)?;
    validate_reading_question_payload(event, &payload)?;
    let asset_id = payload.asset_id.clone();
    let question_id = payload.question_id.clone();
    let is_correct = payload.is_correct;
    let question_kind = payload.question_kind.clone();
    let change_count = payload.change_count;
    let visit_count = payload.visit_count;
    let elapsed_ms = payload.elapsed_ms;
    let first_try_correct = payload.first_try_correct;
    let scope_key = format!("{asset_id}:{question_id}");
    let mut base_payload = json!({
        "eventId": event.id,
        "attemptId": payload.attempt_id,
        "assetId": asset_id,
        "questionId": question_id,
        "attemptOrdinal": payload.attempt_ordinal,
        "questionKind": question_kind,
        "isCorrect": is_correct,
        "firstTryCorrect": first_try_correct,
    });
    if let Some(answered) = payload.answered {
        base_payload["answered"] = json!(answered);
    }
    if let Some(revision) = &event.reading_revision {
        base_payload["comparisonRevision"] = json!(revision);
    }
    let outcome = match payload.evidence_correct() {
        Some(true) => (Some("positive".into()), Some(1.0), "correct"),
        Some(false) => (Some("negative".into()), Some(0.0), "incorrect"),
        None if payload.unanswered() => (None, None, "unanswered"),
        None => (None, None, "unscored"),
    };
    Ok(vec![
        candidate(
            event,
            vec![event.id.clone()],
            "reading.question.outcome",
            "reading",
            "question",
            scope_key.clone(),
            outcome.0,
            outcome.1,
            Some(outcome.2.into()),
            base_payload.clone(),
        ),
        candidate(
            event,
            vec![event.id.clone()],
            "reading.question.answer_change_count",
            "reading",
            "question",
            scope_key.clone(),
            None,
            Some(change_count as f64),
            None,
            json!({"eventId": event.id, "questionId": question_id, "changeCount": change_count}),
        ),
        candidate(
            event,
            vec![event.id.clone()],
            "reading.question.visit_count",
            "reading",
            "question",
            scope_key.clone(),
            None,
            Some(visit_count as f64),
            None,
            json!({"eventId": event.id, "questionId": question_id, "visitCount": visit_count}),
        ),
        candidate(
            event,
            vec![event.id.clone()],
            "reading.question.elapsed_ms",
            "reading",
            "question",
            scope_key,
            None,
            Some(elapsed_ms as f64),
            None,
            json!({"eventId": event.id, "questionId": question_id, "elapsedMs": elapsed_ms}),
        ),
    ])
}

fn project_listening_question(event: &LedgerEvent) -> Result<Vec<ObservationCandidate>, String> {
    if event.activity.as_deref() != Some("listening") {
        return Err("listening event has incompatible activity".into());
    }
    let payload: ReadingQuestionPayload = decode_payload(event)?;
    validate_question_identity(event, &payload)?;
    let section = event.payload["section"]
        .as_u64()
        .filter(|number| (1..=4).contains(number))
        .ok_or("listening question section missing")?;
    let kind = payload
        .question_kind
        .as_deref()
        .ok_or("listening question kind missing")?;
    if event.payload["skillKey"] != format!("listening.{kind}") {
        return Err("listening question skill mismatch".into());
    }
    let (polarity, score, outcome) = match payload.evidence_correct() {
        Some(true) => (Some("positive".into()), Some(1.0), "correct"),
        Some(false) => (Some("negative".into()), Some(0.0), "incorrect"),
        None if payload.unanswered() => (None, None, "unanswered"),
        None => (None, None, "unscored"),
    };
    Ok(vec![candidate(
        event,
        vec![event.id.clone()],
        "listening.question.outcome",
        "listening",
        "question",
        format!("{}:{}", payload.asset_id, payload.question_id),
        polarity,
        score,
        Some(outcome.into()),
        json!({
            "eventId": event.id, "attemptId": payload.attempt_id, "assetId": payload.asset_id,
            "questionId": payload.question_id, "questionKind": kind, "section": section,
            "isCorrect": payload.is_correct, "answered": payload.answered,
            "firstTryCorrect": payload.first_try_correct,
        }),
    )])
}

fn project_writing(event: &LedgerEvent) -> Result<Vec<ObservationCandidate>, String> {
    let payload: WritingEvaluationPayload = decode_payload(event)?;
    validate_writing_payload(event, &payload)?;
    let status = payload.status.to_ascii_lowercase();
    let attempt_id = payload.attempt_id.clone();
    let task_type = payload.task_type.clone();
    let stage = payload.stage.to_ascii_lowercase();
    let provider_id = payload.provider_id.clone();
    let model = payload.model.clone();
    let estimate = crate::writing::evaluation::is_writing_estimate(provider_id.as_deref());
    let status_payload = json!({
        "eventId": event.id,
        "evaluationId": payload.evaluation_id,
        "attemptId": attempt_id,
        "status": status,
        "stage": stage,
        "taskType": task_type,
        "providerId": provider_id,
        "model": model,
    });
    let mut output = vec![candidate(
        event,
        vec![event.id.clone()],
        "writing.evaluation.status",
        "writing",
        "attempt",
        attempt_id.clone(),
        None,
        None,
        Some(status.clone()),
        status_payload,
    )];

    if matches!(status.as_str(), "completed" | "degraded") {
        if let Some(score) = payload.score.as_ref() {
            for (field, observation_type) in [
                ("overall", "writing.evaluation.overall_band"),
                ("taskResponse", "writing.evaluation.criterion_score"),
                ("coherence", "writing.evaluation.criterion_score"),
                ("lexical", "writing.evaluation.criterion_score"),
                ("grammar", "writing.evaluation.criterion_score"),
            ] {
                let value = writing_score_value(score, field);
                let scope_kind = if field == "overall" {
                    "attempt"
                } else {
                    "criterion"
                };
                let scope_key = if field == "overall" {
                    attempt_id.clone()
                } else {
                    format!("{attempt_id}:{field}")
                };
                let mut observation = candidate(
                    event,
                    vec![event.id.clone()],
                    observation_type,
                    "writing",
                    scope_kind,
                    scope_key,
                    None,
                    Some(value),
                    Some(field.into()),
                    json!({
                        "eventId": event.id, "evaluationId": payload.evaluation_id,
                        "attemptId": attempt_id, "criterion": field, "taskType": task_type,
                        "providerId": provider_id, "model": model, "isEstimate": estimate,
                    }),
                );
                // Keep the exact score and its stable observation ID for
                // history, but give a word-count estimate no inferential weight.
                if estimate {
                    observation.confidence = 0.0;
                    observation.evidence_strength = 0.0;
                }
                output.push(observation);
            }
        }
    }

    if status == "degraded" {
        let degradation = payload
            .degradation
            .as_ref()
            .ok_or_else(|| "degraded writing evaluation has no degradation object".to_string())?;
        let category = degradation_category(degradation)?;
        output.push(candidate(
            event,
            vec![event.id.clone()],
            "writing.evaluation.degraded",
            "writing",
            "attempt",
            attempt_id,
            Some("degraded".into()),
            None,
            Some(category.to_string()),
            json!({
                "eventId": event.id,
                "category": category,
                "stage": degradation.stage,
                "taskType": task_type,
            }),
        ));
    }
    Ok(output)
}

fn project_coach(event: &LedgerEvent) -> Result<Vec<ObservationCandidate>, String> {
    let payload: CoachPayload = decode_payload(event)?;
    validate_coach_payload(event, &payload)?;
    let thread_id = payload.thread_id.clone();
    let observation_type = match event.event_type {
        Some(LearningEventType::CoachQuestionAsked) => "coach.question.asked",
        Some(LearningEventType::CoachResponseGenerated) => "coach.response.generated",
        _ => return Ok(Vec::new()),
    };
    Ok(vec![candidate(
        event,
        vec![event.id.clone()],
        observation_type,
        "coach",
        "thread",
        thread_id.clone(),
        None,
        Some(1.0),
        None,
        json!({
            "eventId": event.id,
            "messageId": payload.message_id,
            "threadId": thread_id,
            "attemptId": event.attempt_id,
            "assetId": event.asset_id,
            "questionId": payload.question_context,
            "sequence": payload.sequence,
        }),
    )])
}

fn project_reading_repeats(events: &[ReadingQuestionEvent]) -> Vec<ObservationCandidate> {
    let mut grouped: BTreeMap<(&str, &str, &str, &str), Vec<&ReadingQuestionEvent>> =
        BTreeMap::new();
    for question in events {
        let Some(revision) = question.event.reading_revision.as_deref() else { continue };
        grouped
            .entry((
                &question.event.user_id,
                &question.asset_id,
                &question.question_id,
                revision,
            ))
            .or_default()
            .push(question);
    }

    let mut output = Vec::new();
    for ((_user_id, asset_id, question_id, revision), mut observations) in grouped {
        observations.sort_by(|left, right| {
            left.event
                .occurred_at
                .cmp(&right.event.occurred_at)
                .then_with(|| left.attempt_ordinal.cmp(&right.attempt_ordinal))
                .then_with(|| left.attempt_id.cmp(&right.attempt_id))
                .then_with(|| left.event.id.cmp(&right.event.id))
        });
        let mut last_scored: Option<&ReadingQuestionEvent> = None;
        for current in observations {
            let Some(current_is_correct) = current.is_correct else {
                // Keep the unscored observation in the base stream, but never
                // let it replace the last scored state used for transitions.
                continue;
            };
            let previous = last_scored;
            let state = question_transition_state(
                previous.as_ref().and_then(|event| event.is_correct),
                Some(current_is_correct),
            );
            last_scored = Some(current);
            let Some(previous) = previous else {
                continue;
            };
            let Some(observation_type) = (match state {
                "corrected" => Some("reading.repeat.corrected"),
                "still_wrong" => Some("reading.repeat.still_wrong"),
                "newly_wrong" => Some("reading.repeat.newly_wrong"),
                "still_correct" => Some("reading.repeat.still_correct"),
                _ => None,
            }) else {
                continue;
            };
            let gap_hours = gap_hours(&previous.event.occurred_at, &current.event.occurred_at);
            let familiarity_risk =
                gap_hours.is_some_and(|gap| gap >= 0.0 && gap < SHORT_REPEAT_GAP_HOURS);
            let polarity = if matches!(state, "corrected" | "still_correct") {
                Some("positive".into())
            } else {
                Some("negative".into())
            };
            output.push(candidate(
                &current.event,
                vec![previous.event.id.clone(), current.event.id.clone()],
                observation_type,
                "reading",
                "question",
                format!("{asset_id}:{question_id}"),
                polarity,
                None,
                Some(state.into()),
                json!({
                    "previousEventId": previous.event.id,
                    "currentEventId": current.event.id,
                    "previousAttemptId": previous.attempt_id,
                    "currentAttemptId": current.attempt_id,
                    "comparisonRevision": revision,
                    "assetId": asset_id,
                    "questionId": question_id,
                    "previousCorrect": previous.is_correct,
                    "currentCorrect": current.is_correct,
                    "gapHours": gap_hours,
                    "familiarityRisk": familiarity_risk,
                }),
            ));
        }
    }
    output
}

fn candidate(
    event: &LedgerEvent,
    evidence_ids: Vec<String>,
    observation_type: &str,
    namespace: &str,
    scope_kind: &str,
    scope_key: String,
    polarity: Option<String>,
    value_num: Option<f64>,
    value_text: Option<String>,
    payload: Value,
) -> ObservationCandidate {
    let mut seen = BTreeSet::new();
    let evidence_ids = evidence_ids
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect();
    ObservationCandidate {
        user_id: event.user_id.clone(),
        observation_type: observation_type.into(),
        namespace: namespace.into(),
        scope_kind: scope_kind.into(),
        scope_key,
        polarity,
        value_num,
        value_text,
        payload,
        confidence: 1.0,
        evidence_strength: 1.0,
        observed_at: event.occurred_at.clone(),
        evidence_ids,
    }
}

fn materialize(candidate: ObservationCandidate) -> ObservationRecord {
    let observation_key = canonical_json(&json!({
        "userId": candidate.user_id,
        "observationType": candidate.observation_type,
        "namespace": candidate.namespace,
        "scopeKind": candidate.scope_kind,
        "scopeKey": candidate.scope_key,
        "polarity": candidate.polarity,
        "valueNum": candidate.value_num,
        "valueText": candidate.value_text,
    }));
    let evidence_key = candidate
        .evidence_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    let source_fingerprint = sha256_hex(&format!(
        "{}|v{}|{}|{}",
        LEARNING_OBSERVATION_PROJECTOR_KEY,
        LEARNING_OBSERVATION_PROJECTOR_VERSION,
        evidence_key,
        observation_key
    ));
    let id = format!("obs-{source_fingerprint}");
    let evidence = candidate
        .evidence_ids
        .into_iter()
        .enumerate()
        .map(|(ordinal, event_id)| ObservationEvidence {
            event_id,
            evidence_role: "support".into(),
            ordinal: ordinal as i64,
        })
        .collect();
    ObservationRecord {
        id,
        user_id: candidate.user_id,
        observation_type: candidate.observation_type,
        namespace: candidate.namespace,
        scope_kind: candidate.scope_kind,
        scope_key: candidate.scope_key,
        polarity: candidate.polarity,
        value_num: candidate.value_num,
        value_text: candidate.value_text,
        payload: candidate.payload,
        confidence: candidate.confidence,
        evidence_strength: candidate.evidence_strength,
        observed_at: candidate.observed_at,
        source_fingerprint,
        evidence,
    }
}

fn insert_records(conn: &Connection, records: &[ObservationRecord]) -> DbResult<()> {
    let created_at = Utc::now().to_rfc3339();
    let mut observation_statement = conn.prepare(
        "INSERT INTO learner_observations
         (id, user_id, observation_type, namespace, scope_kind, scope_key, polarity,
          value_num, value_text, payload_json, confidence, evidence_strength, observed_at,
          projector_key, projector_version, source_fingerprint, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
         ON CONFLICT(projector_key, projector_version, source_fingerprint) DO UPDATE SET
           user_id = excluded.user_id,
           observation_type = excluded.observation_type,
           namespace = excluded.namespace,
           scope_kind = excluded.scope_kind,
           scope_key = excluded.scope_key,
           polarity = excluded.polarity,
           value_num = excluded.value_num,
           value_text = excluded.value_text,
           payload_json = excluded.payload_json,
           confidence = excluded.confidence,
           evidence_strength = excluded.evidence_strength,
           observed_at = excluded.observed_at",
    )?;
    let mut evidence_statement = conn.prepare(
        "INSERT OR IGNORE INTO learner_observation_evidence
         (observation_id, event_id, evidence_role, ordinal)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for record in records {
        observation_statement.execute(params![
            record.id,
            record.user_id,
            record.observation_type,
            record.namespace,
            record.scope_kind,
            record.scope_key,
            record.polarity,
            record.value_num,
            record.value_text,
            canonical_json(&record.payload),
            record.confidence,
            record.evidence_strength,
            record.observed_at,
            LEARNING_OBSERVATION_PROJECTOR_KEY,
            LEARNING_OBSERVATION_PROJECTOR_VERSION,
            record.source_fingerprint,
            created_at,
        ])?;
        for evidence in &record.evidence {
            evidence_statement.execute(params![
                record.id,
                evidence.event_id,
                evidence.evidence_role,
                evidence.ordinal,
            ])?;
        }
    }
    Ok(())
}

fn load_stored_records(conn: &Connection) -> DbResult<Vec<ObservationRecord>> {
    let mut records = {
        let mut statement = conn.prepare(
            "SELECT id, user_id, observation_type, namespace, scope_kind, scope_key, polarity,
                    value_num, value_text, payload_json, confidence, evidence_strength, observed_at,
                    source_fingerprint
             FROM learner_observations
             WHERE projector_key = ?1
             ORDER BY id",
        )?;
        let rows = statement.query_map(params![LEARNING_OBSERVATION_PROJECTOR_KEY], |row| {
            let payload_json: String = row.get(9)?;
            Ok(ObservationRecord {
                id: row.get(0)?,
                user_id: row.get(1)?,
                observation_type: row.get(2)?,
                namespace: row.get(3)?,
                scope_kind: row.get(4)?,
                scope_key: row.get(5)?,
                polarity: row.get(6)?,
                value_num: row.get(7)?,
                value_text: row.get(8)?,
                payload: serde_json::from_str(&payload_json)
                    .unwrap_or_else(|_| Value::String(payload_json)),
                confidence: row.get(10)?,
                evidence_strength: row.get(11)?,
                observed_at: row.get(12)?,
                source_fingerprint: row.get(13)?,
                evidence: Vec::new(),
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let mut statement = conn.prepare(
        "SELECT evidence.observation_id, evidence.event_id, evidence.evidence_role, evidence.ordinal
         FROM learner_observation_evidence AS evidence
         INNER JOIN learner_observations AS observation
           ON observation.id = evidence.observation_id
         WHERE observation.projector_key = ?1
         ORDER BY evidence.observation_id, evidence.ordinal, evidence.event_id, evidence.evidence_role",
    )?;
    let rows = statement.query_map(params![LEARNING_OBSERVATION_PROJECTOR_KEY], |row| {
        Ok((
            row.get::<_, String>(0)?,
            ObservationEvidence {
                event_id: row.get(1)?,
                evidence_role: row.get(2)?,
                ordinal: row.get(3)?,
            },
        ))
    })?;
    let mut record_index = 0_usize;
    for row in rows {
        let (observation_id, evidence) = row?;
        while record_index < records.len() && records[record_index].id < observation_id {
            record_index += 1;
        }
        let Some(record) = records.get_mut(record_index) else {
            return Err(DbError::Message(format!(
                "evidence references unowned observation {observation_id}"
            )));
        };
        if record.id != observation_id {
            return Err(DbError::Message(format!(
                "evidence references missing observation {observation_id}"
            )));
        }
        record.evidence.push(evidence);
    }
    Ok(records)
}

/// One record as the canonical row the incremental rebuild compares to decide what "changed" means.
fn record_row(record: &ObservationRecord) -> String {
    canonical_json(&json!({
        "id": record.id,
        "userId": record.user_id,
        "observationType": record.observation_type,
        "namespace": record.namespace,
        "scopeKind": record.scope_kind,
        "scopeKey": record.scope_key,
        "polarity": record.polarity,
        "valueNum": record.value_num,
        "valueText": record.value_text,
        "payload": record.payload,
        "confidence": record.confidence,
        "evidenceStrength": record.evidence_strength,
        "observedAt": record.observed_at,
        "sourceFingerprint": record.source_fingerprint,
        "evidence": record.evidence,
    }))
}

fn decode_payload<T: DeserializeOwned>(event: &LedgerEvent) -> Result<T, String> {
    if !event.payload_valid {
        return Err("payload is not valid JSON".into());
    }
    serde_json::from_value(event.payload.clone())
        .map_err(|error| format!("payload schema mismatch: {error}"))
}

fn validate_reading_attempt_payload(
    event: &LedgerEvent,
    payload: &ReadingAttemptPayload,
) -> Result<(), String> {
    require_text(&payload.attempt_id, "attemptId")?;
    require_text(&payload.asset_id, "assetId")?;
    require_text(&payload.mode, "mode")?;
    require_event_reference(
        event.attempt_id.as_deref(),
        &payload.attempt_id,
        "attemptId",
    )?;
    require_event_reference(event.asset_id.as_deref(), &payload.asset_id, "assetId")?;
    if payload.attempt_ordinal == 0 {
        return Err("attemptOrdinal must be positive".into());
    }
    validate_ratio(payload.score_value, "scoreValue")?;
    validate_nonnegative_finite(payload.correct_count, "correctCount")?;
    Ok(())
}

fn validate_reading_question_payload(
    event: &LedgerEvent,
    payload: &ReadingQuestionPayload,
) -> Result<(), String> {
    validate_question_identity(event, payload)?;
    if payload.attempt_ordinal == 0 {
        return Err("attemptOrdinal must be positive".into());
    }
    Ok(())
}

fn validate_question_identity(
    event: &LedgerEvent,
    payload: &ReadingQuestionPayload,
) -> Result<(), String> {
    require_text(&payload.attempt_id, "attemptId")?;
    require_text(&payload.asset_id, "assetId")?;
    require_text(&payload.question_id, "questionId")?;
    require_event_reference(
        event.attempt_id.as_deref(),
        &payload.attempt_id,
        "attemptId",
    )?;
    require_event_reference(event.asset_id.as_deref(), &payload.asset_id, "assetId")?;
    require_event_reference(
        event.question_id.as_deref(),
        &payload.question_id,
        "questionId",
    )?;
    if let Some(question_kind) = payload.question_kind.as_deref() {
        require_text(question_kind, "questionKind")?;
    }
    Ok(())
}

fn validate_writing_payload(
    event: &LedgerEvent,
    payload: &WritingEvaluationPayload,
) -> Result<(), String> {
    if event.activity.as_deref() != Some("writing") {
        return Err("writing evaluation event has non-writing activity".into());
    }
    require_text(&payload.evaluation_id, "evaluationId")?;
    require_text(&payload.attempt_id, "attemptId")?;
    require_source_reference(
        event.source_id.as_deref(),
        &payload.evaluation_id,
        "evaluationId",
    )?;
    require_event_reference(
        event.attempt_id.as_deref(),
        &payload.attempt_id,
        "attemptId",
    )?;
    let status = payload.status.to_ascii_lowercase();
    if !matches!(status.as_str(), "completed" | "degraded" | "failed") {
        return Err(format!("non-terminal writing status: {}", payload.status));
    }
    validate_stage(&payload.stage, "stage")?;
    validate_optional_text(payload.task_type.as_deref(), "taskType")?;
    validate_optional_text(payload.provider_id.as_deref(), "providerId")?;
    validate_optional_text(payload.model.as_deref(), "model")?;
    if let Some(score) = payload.score.as_ref() {
        validate_writing_score(score)?;
    }
    if let Some(degradation) = payload.degradation.as_ref() {
        validate_degradation(degradation)?;
    }
    if status == "degraded" && payload.degradation.is_none() {
        return Err("degraded writing evaluation has no degradation object".into());
    }
    Ok(())
}

fn validate_coach_payload(event: &LedgerEvent, payload: &CoachPayload) -> Result<(), String> {
    require_text(&payload.message_id, "messageId")?;
    require_text(&payload.thread_id, "threadId")?;
    require_source_reference(event.source_id.as_deref(), &payload.message_id, "messageId")?;
    if payload.sequence == 0 {
        return Err("coach sequence must be positive".into());
    }
    let expected_role = match event.event_type {
        Some(LearningEventType::CoachQuestionAsked) => "user",
        Some(LearningEventType::CoachResponseGenerated) => "assistant",
        _ => return Err("unsupported Coach event type".into()),
    };
    if payload.role != expected_role {
        return Err(format!(
            "Coach role does not match event type: expected {expected_role}, got {}",
            payload.role
        ));
    }
    validate_optional_text(payload.question_context.as_deref(), "questionContext")?;
    Ok(())
}

fn validate_writing_score(score: &WritingScorePayload) -> Result<(), String> {
    for (field, value) in [
        ("overall", score.overall),
        ("taskResponse", score.task_response),
        ("coherence", score.coherence),
        ("lexical", score.lexical),
        ("grammar", score.grammar),
    ] {
        if !value.is_finite() || !(0.0..=9.0).contains(&value) {
            return Err(format!("writing score field is outside 0..=9: {field}"));
        }
    }
    Ok(())
}

fn writing_score_value(score: &WritingScorePayload, field: &str) -> f64 {
    match field {
        "overall" => score.overall,
        "taskResponse" => score.task_response,
        "coherence" => score.coherence,
        "lexical" => score.lexical,
        "grammar" => score.grammar,
        _ => unreachable!("validated writing score field"),
    }
}

fn validate_degradation(degradation: &WritingDegradationPayload) -> Result<(), String> {
    validate_stage(&degradation.stage, "degradation.stage")?;
    require_text(&degradation.reason, "degradation.reason")?;
    for missing in &degradation.missing {
        require_text(missing, "degradation.missing")?;
    }
    Ok(())
}

fn degradation_category(degradation: &WritingDegradationPayload) -> Result<&'static str, String> {
    validate_degradation(degradation)?;
    let stage = degradation.stage.to_ascii_lowercase();
    let has_feedback_gap = degradation.missing.iter().any(|field| {
        let field = field.to_ascii_lowercase();
        field == "feedback"
            || field == "sentences"
            || field.starts_with("feedback.")
            || field.starts_with("sentences.")
    });
    Ok(match (stage.as_str(), has_feedback_gap) {
        ("reviewing", true) => "review_feedback_missing",
        ("preparing", _) => "preparation_incomplete",
        ("scoring", _) => "scoring_output_missing",
        ("finalizing", _) => "finalization_incomplete",
        _ => "evaluation_degraded",
    })
}

fn validate_stage(value: &str, field: &str) -> Result<(), String> {
    let stage = value.to_ascii_lowercase();
    if matches!(
        stage.as_str(),
        "preparing" | "scoring" | "reviewing" | "finalizing"
    ) {
        Ok(())
    } else {
        Err(format!("invalid {field}: {value}"))
    }
}

fn require_text(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("{field} is empty"))
    } else {
        Ok(())
    }
}

fn validate_optional_text(value: Option<&str>, field: &str) -> Result<(), String> {
    if let Some(value) = value {
        require_text(value, field)?;
    }
    Ok(())
}

fn require_event_reference(
    event_value: Option<&str>,
    payload_value: &str,
    field: &str,
) -> Result<(), String> {
    if let Some(event_value) = event_value {
        if event_value != payload_value {
            return Err(format!("event/payload {field} mismatch"));
        }
    }
    Ok(())
}

fn require_source_reference(
    source_id: Option<&str>,
    payload_value: &str,
    field: &str,
) -> Result<(), String> {
    if let Some(source_id) = source_id {
        if source_id != payload_value {
            return Err(format!("event/payload {field} mismatch"));
        }
    }
    Ok(())
}

fn validate_nonnegative_finite(value: Option<f64>, field: &str) -> Result<(), String> {
    if let Some(value) = value {
        if !value.is_finite() || value < 0.0 {
            return Err(format!("{field} must be a finite nonnegative number"));
        }
    }
    Ok(())
}

fn validate_ratio(value: Option<f64>, field: &str) -> Result<(), String> {
    if let Some(value) = value {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(format!("{field} must be a finite ratio in 0..=1"));
        }
    }
    Ok(())
}

fn gap_hours(previous: &str, current: &str) -> Option<f64> {
    let previous = DateTime::parse_from_rfc3339(previous).ok()?;
    let current = DateTime::parse_from_rfc3339(current).ok()?;
    Some((current - previous).num_seconds() as f64 / 3600.0)
}

fn parse_event_type(raw: &str) -> Option<LearningEventType> {
    match raw {
        "attempt_started" => Some(LearningEventType::AttemptStarted),
        "answer_changed" => Some(LearningEventType::AnswerChanged),
        "attempt_submitted" => Some(LearningEventType::AttemptSubmitted),
        "attempt_completed" => Some(LearningEventType::AttemptCompleted),
        "reading_question_outcome" => Some(LearningEventType::ReadingQuestionOutcome),
        "listening_question_outcome" => Some(LearningEventType::ListeningQuestionOutcome),
        "writing_evaluation_completed" => Some(LearningEventType::WritingEvaluationCompleted),
        "coach_question_asked" => Some(LearningEventType::CoachQuestionAsked),
        "coach_response_generated" => Some(LearningEventType::CoachResponseGenerated),
        "coach_feedback_provided" => Some(LearningEventType::CoachFeedbackProvided),
        "vocabulary_review_completed" => Some(LearningEventType::VocabularyReviewCompleted),
        "annotation_created" => Some(LearningEventType::AnnotationCreated),
        _ => None,
    }
}

fn canonical_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => serde_json::to_string(value).expect("JSON string serialization"),
        Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(canonical_json)
                .collect::<Vec<_>>()
                .join(",")
        ),
        Value::Object(values) => {
            let mut keys = values.keys().collect::<Vec<_>>();
            keys.sort();
            format!(
                "{{{}}}",
                keys.into_iter()
                    .map(|key| {
                        format!(
                            "{}:{}",
                            serde_json::to_string(key).expect("JSON key serialization"),
                            canonical_json(&values[key])
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
    }
}

fn sha256_hex(value: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(value.as_bytes());
    hex::encode(digest.finalize())
}
