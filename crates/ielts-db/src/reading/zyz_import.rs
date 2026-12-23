//! Preview and append Atlas, PASSAGE and ZYZ practice without overwriting local work.
#[path = "atlas_import.rs"]
mod atlas;

#[path = "zyz_checksum.rs"]
mod checksum;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, ScoreScale};
use ielts_domain::dto::{
    answer_value_is_given, AttemptAnnotationDto, AttemptAnswer, AttemptRecord,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::reading::{
    compare_token_sets, load_answer_key, load_controls, load_kinds, load_verified_reading_payload,
    normalize_question_id, normalize_token, question_weight, split_answer_tokens,
};
use crate::{get_history_detail, upsert_attempt, DbError, DbResult};

const STORES: [&str; 3] = [
    "practiceSummaries",
    "practiceDetails",
    "practiceAnnotations",
];
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;
const ORIGIN_SCOPE: &str = "source";
const ORIGIN_KIND: &str = "zyz-import";
type QuestionMap = BTreeMap<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ZyzImportStatus {
    Ready,
    Duplicate,
    Conflict,
    OtherActivity,
    UnsupportedRecord,
    IncompleteSuiteChild,
    UnknownAsset,
    QuestionMismatch,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzImportRow {
    pub record_id: String,
    pub parent_record_id: Option<String>,
    pub part_index: Option<usize>,
    pub exam_id: Option<String>,
    pub title: Option<String>,
    pub status: ZyzImportStatus,
    pub score_available: bool,
    pub unknown_question_grades: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzImportCounts {
    pub ready: usize,
    pub duplicate: usize,
    pub conflict: usize,
    pub skipped: usize,
    pub history_only: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzImportPreview {
    pub format: &'static str,
    pub plan_id: String,
    pub counts: ZyzImportCounts,
    pub rows: Vec<ZyzImportRow>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzImportResult {
    pub imported: usize,
    pub duplicate: usize,
    pub conflict: usize,
    pub skipped: usize,
}

fn invalid(message: &str) -> DbError {
    DbError::Validation(message.into())
}

fn object(value: &Value) -> DbResult<&Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| invalid("Atlas V2 备份结构无效"))
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|value| !value.trim().is_empty())
}

fn valid_revision(value: &Value) -> bool {
    value
        .as_u64()
        .is_some_and(|number| (1..MAX_SAFE_INTEGER).contains(&number))
}

fn verify_checksum(expected: &Value, computed: String) -> DbResult<()> {
    if expected.as_str() != Some(computed.as_str()) {
        return Err(invalid("Atlas V2 备份校验和不一致，请在原应用重新导出"));
    }
    Ok(())
}

fn validate_snapshot(snapshot: &Value) -> DbResult<()> {
    if snapshot["format"] != "ielts-atlas-data-v2"
        || snapshot["schemaVersion"].as_u64() != Some(2)
        || !matches!(snapshot["scope"].as_str(), Some("partial" | "full"))
    {
        return Err(invalid("请选择有效的 Atlas V2 JSON"));
    }
    let envelopes = object(&snapshot["envelopes"])?;
    let entities = object(&snapshot["entities"])?;
    if entities.len() != STORES.len() || STORES.iter().any(|store| !entities.contains_key(*store)) {
        return Err(invalid("Atlas V2 备份缺少完整的练习记录层"));
    }
    verify_checksum(
        &snapshot["checksum"],
        checksum::snapshot_checksum(&snapshot["entities"], &snapshot["envelopes"]),
    )?;
    for envelope in envelopes.values() {
        if envelope["schemaVersion"].as_u64() != Some(2)
            || !valid_revision(&envelope["revision"])
            || text(&envelope["operationId"]).is_none()
            || text(&envelope["updatedAt"]).is_none()
            || !matches!(envelope["state"].as_str(), Some("present" | "cleared"))
            || envelope.get("data").is_none()
            || envelope["state"] == "cleared" && !envelope["data"].is_null()
        {
            return Err(invalid("Atlas V2 备份的封装记录无效"));
        }
        verify_checksum(
            &envelope["checksum"],
            checksum::value_checksum(&envelope["data"]),
        )?;
    }
    Ok(())
}

fn record_layer<'a>(snapshot: &'a Value, store: &str) -> DbResult<BTreeMap<&'a str, &'a Value>> {
    let Some(rows) = snapshot["entities"][store].as_array() else {
        return Err(invalid("Atlas V2 备份的练习记录层无效"));
    };
    let identity = if store == STORES[0] { "id" } else { "recordId" };
    let mut records = BTreeMap::new();
    for row in rows {
        let id = text(&row["recordId"]).ok_or_else(|| invalid("Atlas V2 备份有记录缺少编号"))?;
        let data = &row["data"];
        if data[identity].as_str() != Some(id)
            || !valid_revision(&row["revision"])
            || text(&row["operationId"]).is_none()
            || text(&row["updatedAt"]).is_none()
            || records.insert(id, data).is_some()
        {
            return Err(invalid("ZYZ 练习记录编号不一致或重复"));
        }
        verify_checksum(&row["checksum"], checksum::value_checksum(data))?;
    }
    Ok(records)
}

struct LocalPaper {
    id: String,
    fingerprint: String,
    key: QuestionMap,
    order: Vec<String>,
    kinds: Map<String, Value>,
    controls: Map<String, Value>,
}

fn retired_exam_id(id: &str) -> &str {
    match id {
        "p2-high-192" => "p2-low-104",
        "p2-low-051" => "p2-low-140",
        "p2-medium-058" => "p2-low-147",
        _ => id,
    }
}

fn load_local_paper(conn: &Connection, exam_id: &str) -> DbResult<Option<LocalPaper>> {
    let canonical = retired_exam_id(exam_id);
    let asset_id: Option<String> = conn
        .query_row(
            "SELECT id FROM practice_assets WHERE id IN (?1, ?2) AND activity = 'reading'
         AND pdf_only = 0 AND content_ref IS NOT NULL
         AND json_extract(metadata_json, '$.remoteProvider') IS NULL
         ORDER BY id = ?1 DESC LIMIT 1",
            params![canonical, exam_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(id) = asset_id else { return Ok(None) };
    let loaded = match load_verified_reading_payload(conn, &id) {
        Ok(value) => value,
        Err(DbError::Validation(_) | DbError::Io(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let key: QuestionMap = load_answer_key(&loaded.payload).into_iter().collect();
    let order = loaded.payload["questionOrder"]
        .as_array()
        .and_then(question_ids);
    let Some(order) = order.filter(|order| {
        !key.is_empty() && order.len() == key.len() && order.iter().all(|id| key.contains_key(id))
    }) else {
        return Ok(None);
    };
    Ok(Some(LocalPaper {
        id,
        fingerprint: loaded.asset.fingerprint,
        key,
        order,
        kinds: load_kinds(&loaded.payload),
        controls: load_controls(&loaded.payload),
    }))
}

fn question_ids(ids: &Vec<Value>) -> Option<Vec<String>> {
    let normalized: Vec<String> = ids
        .iter()
        .map(|id| text(id).map(normalize_question_id))
        .collect::<Option<_>>()?;
    let unique: std::collections::BTreeSet<_> = normalized.iter().collect();
    (unique.len() == normalized.len()).then_some(normalized)
}

fn question_map(value: &Value) -> Option<QuestionMap> {
    if value.is_null() {
        return Some(QuestionMap::new());
    }
    let mut normalized = QuestionMap::new();
    for (id, answer) in value.as_object()? {
        let id = normalize_question_id(id);
        if id.is_empty() || normalized.insert(id, answer.clone()).is_some() {
            return None;
        }
    }
    Some(normalized)
}

fn equivalent_key(source: &Value, local: &Value) -> bool {
    match (source, local) {
        (Value::String(source), Value::String(local)) => {
            normalize_token(source) == normalize_token(local)
        }
        (Value::Array(source), Value::Array(local)) => {
            source.len() == local.len()
                && source.iter().zip(local).all(|(a, b)| equivalent_key(a, b))
        }
        _ => false,
    }
}

fn same_recorded_answer(preferred: &Value, compared: &Value) -> bool {
    if preferred == compared {
        return true;
    }
    let left = split_answer_tokens(preferred);
    let right = split_answer_tokens(compared);
    compare_token_sets(&left, &right)
        && (!left.is_empty()
            || (!answer_value_is_given(preferred) && !answer_value_is_given(compared)))
}

fn supported_record(summary: &Value) -> bool {
    let disallowed = [
        "demo",
        "onboarding-demo",
        "onboarding_demo",
        "onboardingdemo",
        "e2e-seed",
        "e2e_seed",
        "test",
        "mock",
        "preview",
        "manual",
        "simulated",
    ];
    summary["status"] == "completed"
        && !matches!(
            summary["mode"].as_str(),
            Some("memorize" | "preview" | "manual")
        )
        && ["dataSource", "source"].into_iter().all(|key| {
            [&summary[key], &summary["metadata"][key]]
                .into_iter()
                .all(|value| {
                    !text(value).is_some_and(|value| {
                        disallowed.contains(&value.trim().to_ascii_lowercase().as_str())
                    })
                })
        })
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Origin {
    record_id: String,
    session_id: Option<String>,
    submission_id: Option<String>,
    parent_record_id: Option<String>,
    part_index: Option<usize>,
}

impl Origin {
    fn aliases(&self) -> Vec<(String, String)> {
        let mut aliases = vec![("record".into(), self.record_id.clone())];
        if let Some(id) = &self.session_id {
            aliases.push(("session".into(), id.clone()));
        }
        if let Some(id) = &self.submission_id {
            aliases.push(("submission".into(), id.clone()));
        }
        aliases
    }

    fn annotation(
        &self,
        attempt: &AttemptRecord,
        matched_fingerprint: &str,
    ) -> AttemptAnnotationDto {
        let mut anchor = json!(self);
        anchor["text"] = json!("zyz-reading-import");
        anchor["occurrence"] = json!(0);
        // The source export contains answers and their key, not a historical
        // fingerprint. This marks the compatible current paper for reference.
        anchor["matchedFingerprint"] = json!(matched_fingerprint);
        AttemptAnnotationDto {
            id: format!("{}:origin", attempt.id),
            attempt_id: Some(attempt.id.clone()),
            asset_id: attempt.asset_id.clone().expect("a matched reading asset"),
            scope: ORIGIN_SCOPE.into(),
            question_id: None,
            kind: ORIGIN_KIND.into(),
            anchor,
            note_text: None,
        }
    }
}

struct SourceInput<'a> {
    origin: Origin,
    summary: Cow<'a, Value>,
    detail: &'a Value,
    skip: Option<ZyzImportStatus>,
}

fn first_text<'a>(values: impl IntoIterator<Item = &'a Value>) -> Option<String> {
    values.into_iter().find_map(text).map(str::to_owned)
}

fn child_summary(entry: &Value, light: &Value) -> Value {
    let mut summary = light.as_object().cloned().unwrap_or_default();
    for field in [
        "examId",
        "title",
        "startTime",
        "completedAt",
        "endTime",
        "date",
        "timestamp",
        "duration",
        "graded",
        "gradable",
        "browseScore",
        "dataSource",
        "metadata",
        "mode",
    ] {
        if let Some(value) = entry.get(field).filter(|value| !value.is_null()) {
            summary.insert(field.into(), value.clone());
        }
    }
    summary.insert("type".into(), json!("reading"));
    summary.insert(
        "status".into(),
        entry.get("status").cloned().unwrap_or(json!("completed")),
    );
    Value::Object(summary)
}

fn source_inputs<'a>(
    items: &'a BTreeMap<String, Value>,
    include_listening: bool,
) -> Vec<SourceInput<'a>> {
    let mut suites = Vec::new();
    let mut singles = Vec::new();
    for (key, summary) in items {
        let id = key.as_str();
        let detail = summary;
        let activity = summary["type"].as_str();
        let suite = matches!(activity, Some("reading" | "reading-suite"))
            && (activity == Some("reading-suite")
                || detail["suiteMode"] == true
                || detail["suiteEntries"]
                    .as_array()
                    .is_some_and(|entries| !entries.is_empty()));
        if suite {
            let entries = detail["suiteEntries"]
                .as_array()
                .filter(|entries| !entries.is_empty());
            let light = summary["suiteEntrySummaries"].as_array();
            let mut parent = summary.clone();
            if parent["status"].is_null()
                && timestamp(&parent["browseScore"]["submittedAt"]).is_some()
            {
                parent["status"] = json!("completed");
            }
            if let Some(entries) = entries.filter(|_| supported_record(&parent)) {
                for (index, entry) in entries.iter().enumerate() {
                    let projection = light
                        .and_then(|rows| rows.get(index))
                        .unwrap_or(&Value::Null);
                    let child = child_summary(entry, projection);
                    let session_id = first_text([
                        &entry["sessionId"],
                        &entry["suiteEntrySessionId"],
                        &entry["readingTiming"]["attemptId"],
                        &projection["sessionId"],
                    ])
                    .filter(|session| {
                        session != id && Some(session.as_str()) != text(&summary["sessionId"])
                    });
                    let submission_id =
                        first_text([&entry["submissionId"], &entry["metadata"]["submissionId"]])
                            .filter(|child| Some(child.as_str()) != text(&detail["submissionId"]));
                    let record_id =
                        first_text([&entry["recordId"], &entry["id"], &projection["id"]])
                            .filter(|record| record != id)
                            .or_else(|| session_id.as_ref().map(|id| format!("record_{id}")))
                            .unwrap_or_else(|| format!("suite:{id}:part:{}", index + 1));
                    let aligned = match (text(&entry["examId"]), text(&projection["examId"])) {
                        (Some(exam), Some(expected)) => exam == expected,
                        (Some(_), None) => true,
                        _ => false,
                    };
                    let skip = (!aligned || !supported_record(&child))
                        .then_some(ZyzImportStatus::IncompleteSuiteChild);
                    suites.push(SourceInput {
                        origin: Origin {
                            record_id,
                            session_id,
                            submission_id,
                            parent_record_id: Some(id.into()),
                            part_index: Some(index + 1),
                        },
                        summary: Cow::Owned(child),
                        detail: entry,
                        skip,
                    });
                }
                continue;
            }
        }
        let skip = match activity {
            Some("reading") if !suite && supported_record(summary) => None,
            Some("listening" | "listening-suite")
                if include_listening && supported_record(summary) =>
            {
                None
            }
            Some("reading" | "reading-suite") => Some(ZyzImportStatus::UnsupportedRecord),
            _ => Some(ZyzImportStatus::OtherActivity),
        };
        singles.push(SourceInput {
            origin: Origin {
                record_id: id.into(),
                session_id: text(&summary["sessionId"]).map(str::to_owned),
                submission_id: first_text([
                    &detail["submissionId"],
                    &detail["metadata"]["submissionId"],
                ]),
                parent_record_id: None,
                part_index: None,
            },
            summary: Cow::Borrowed(summary),
            detail,
            skip,
        });
    }
    suites.extend(singles);
    suites
}

fn timestamp(value: &Value) -> Option<DateTime<Utc>> {
    if let Some(milliseconds) = value.as_i64() {
        return DateTime::from_timestamp_millis(milliseconds);
    }
    let raw = text(value)?;
    crate::local_day::practice_instant(raw).map(|value| value.to_utc()).or_else(|| {
        let day = NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
        crate::local_day::midnight_utc(day, &chrono::Local).ok()
    })
}

fn attempt_times(
    summary: &Value, duration_ms: u64, clock: impl Fn(&Value) -> Option<DateTime<Utc>>,
) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let completed = [
        &summary["browseScore"]["submittedAt"],
        &summary["completedAt"],
        &summary["endTime"],
        &summary["date"],
        &summary["timestamp"],
    ]
    .into_iter()
    .find_map(&clock)?;
    let started = clock(&summary["startTime"])
        .or_else(|| {
            completed.checked_sub_signed(chrono::Duration::milliseconds(duration_ms as i64))
        })
        .filter(|start| *start <= completed)?;
    Some((started, completed))
}

fn duration_ms(summary: &Value) -> Option<u64> {
    let seconds = summary["duration"].as_f64().unwrap_or(0.0);
    (0.0..=(MAX_SAFE_INTEGER / 1000) as f64)
        .contains(&seconds)
        .then_some((seconds * 1000.0).round() as u64)
}

fn iso(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn to_attempt(
    record_id: &str,
    summary: &Value,
    detail: &Value,
    paper: &LocalPaper,
) -> Result<AttemptRecord, ZyzImportStatus> {
    use ZyzImportStatus::{QuestionMismatch, UnsupportedRecord};
    let comparison = question_map(&detail["answerComparison"]).ok_or(QuestionMismatch)?;
    let mut source_key = question_map(&detail["correctAnswerMap"]).ok_or(QuestionMismatch)?;
    if source_key.is_empty() {
        source_key = comparison
            .iter()
            .filter_map(|(id, row)| {
                row.get("correctAnswer")
                    .map(|answer| (id.clone(), answer.clone()))
            })
            .collect();
    }
    if source_key.len() != paper.key.len()
        || !paper.key.iter().all(|(id, local)| {
            source_key
                .get(id)
                .is_some_and(|source| equivalent_key(source, local))
        })
    {
        return Err(QuestionMismatch);
    }
    if comparison.iter().any(|(id, row)| {
        text(&row["questionId"]).is_some_and(|declared| normalize_question_id(declared) != *id)
            || row
                .get("correctAnswer")
                .filter(|answer| !answer.is_null())
                .is_some_and(|answer| {
                    !paper
                        .key
                        .get(id)
                        .is_some_and(|local| equivalent_key(answer, local))
                })
    }) {
        return Err(QuestionMismatch);
    }
    if let Some(order) = detail.get("questionOrder").filter(|order| !order.is_null()) {
        if order.as_array().and_then(question_ids).as_ref() != Some(&paper.order) {
            return Err(QuestionMismatch);
        }
    }
    let answers = question_map(&detail["answers"]).ok_or(QuestionMismatch)?;
    if answers
        .keys()
        .chain(comparison.keys())
        .any(|id| !paper.key.contains_key(id))
    {
        return Err(QuestionMismatch);
    }
    let ungraded = summary["graded"] == false
        || summary["gradable"] == false
        || detail["graded"] == false
        || detail["gradable"] == false;
    let rows: Vec<_> = paper
        .order
        .iter()
        .map(|id| {
            let comparison = comparison.get(id).unwrap_or(&Value::Null);
            let compared = comparison.get("userAnswer");
            let answer = answers.get(id).or(compared).cloned().unwrap_or(Value::Null);
            let is_correct = (!ungraded
                && compared.is_none_or(|saved| same_recorded_answer(&answer, saved)))
            .then(|| comparison["isCorrect"].as_bool())
            .flatten();
            let weight = question_weight(
                &paper.key[id],
                paper.controls.get(id).and_then(Value::as_str),
            );
            AttemptAnswer {
                question_id: id.clone(),
                answer,
                is_correct,
                weight,
                question_kind: paper
                    .kinds
                    .get(id)
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                change_count: 0,
                visit_count: 0,
                elapsed_ms: 0,
                marked: false,
                answered_at: None,
            }
        })
        .collect();
    if !rows.iter().any(|row| answer_value_is_given(&row.answer)) {
        return Err(UnsupportedRecord);
    }
    build_attempt(record_id, summary, Some(paper), rows)
}

fn build_attempt(
    record_id: &str,
    summary: &Value,
    paper: Option<&LocalPaper>,
    rows: Vec<AttemptAnswer>,
) -> Result<AttemptRecord, ZyzImportStatus> {
    use ZyzImportStatus::UnsupportedRecord;
    let ungraded = summary["graded"] == false || summary["gradable"] == false;
    let duration_ms = duration_ms(summary).ok_or(UnsupportedRecord)?;
    let (started, completed) = attempt_times(summary, duration_ms, timestamp).ok_or(UnsupportedRecord)?;
    let earned = summary["browseScore"]["earned"].as_f64();
    let possible = summary["browseScore"]["possible"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    let (correct_count, question_count) = match (earned, possible) {
        (Some(n), Some(total))
            if !ungraded
                && (0.0..=f64::from(total)).contains(&n)
                && (paper.is_none()
                    || rows.iter().map(|row| row.weight).sum::<f64>() == f64::from(total)) =>
        {
            (Some(n), Some(total))
        }
        _ => (None, None),
    };
    let score_value = correct_count
        .zip(question_count)
        .map(|(right, total)| right / f64::from(total));
    let title =
        first_text([&summary["title"], &summary["examId"]]).or_else(|| Some(record_id.into()));
    let listening = matches!(
        summary["type"].as_str(),
        Some("listening" | "listening-suite")
    );
    Ok(AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: format!(
            "{}:{}",
            if listening {
                "atlas-listening"
            } else {
                "zyz-reading"
            },
            hex::encode(Sha256::digest(record_id.as_bytes()))
        ),
        activity: if listening {
            Activity::Listening
        } else {
            Activity::Reading
        },
        mode: AttemptMode::Single,
        suite_id: None,
        status: AttemptStatus::Completed,
        asset_id: paper.map(|p| p.id.clone()),
        started_at: iso(started),
        submitted_at: Some(iso(completed)),
        completed_at: Some(iso(completed)),
        duration_ms,
        score_value,
        score_scale: score_value.map(|_| ScoreScale::Ratio),
        correct_count,
        question_count,
        title_snapshot: title,
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers: rows,
        annotations: vec![],
    })
}

struct PlannedImport {
    preview: ZyzImportPreview,
    inserts: Vec<AttemptRecord>,
    history_origins: Vec<(String, Origin)>,
}

fn estimate_status(conn: &Connection, attempt: &AttemptRecord, summary: &Value) -> DbResult<ZyzImportStatus> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM attempts WHERE id = ?1)",
        [&attempt.id],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(ZyzImportStatus::Ready);
    }
    let existing = get_history_detail(conn, &attempt.id)?.attempt;
    if same_attempt(&existing, attempt) {
        return Ok(ZyzImportStatus::Duplicate);
    }
    // Compare only. Older imports recorded date-only values at UTC midnight
    // and skipped bare clocks. Reimporting the same source must stay idempotent.
    let legacy_clock = |value: &Value| {
        if let Some(milliseconds) = value.as_i64() {
            return DateTime::from_timestamp_millis(milliseconds);
        }
        let raw = text(value)?;
        DateTime::parse_from_rfc3339(raw).ok().map(|at| at.to_utc()).or_else(|| {
            Some(NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)?.and_utc())
        })
    };
    if let Some((start, end)) = attempt_times(summary, attempt.duration_ms, legacy_clock) {
        let mut legacy = attempt.clone();
        legacy.started_at = iso(start);
        legacy.completed_at = Some(iso(end));
        legacy.submitted_at = legacy.completed_at.clone();
        if same_attempt(&existing, &legacy) {
            return Ok(ZyzImportStatus::Duplicate);
        }
    }
    Ok(ZyzImportStatus::Conflict)
}

fn same_attempt(existing: &AttemptRecord, incoming: &AttemptRecord) -> bool {
    let normalize = |attempt: &AttemptRecord| {
        let mut attempt = attempt.clone();
        attempt.annotations.clear();
        attempt.title_snapshot = None;
        attempt
            .answers
            .sort_by(|a, b| a.question_id.cmp(&b.question_id));
        attempt
    };
    normalize(existing) == normalize(incoming)
}

#[derive(Clone)]
struct SourceOwner {
    attempt_id: String,
    submission_id: Option<String>,
}

#[derive(Default)]
struct SourceOwners {
    aliases: BTreeMap<(String, String), BTreeMap<String, SourceOwner>>,
}

impl SourceOwners {
    fn insert(&mut self, attempt_id: &str, origin: &Origin) {
        for alias in origin.aliases() {
            let owner = self
                .aliases
                .entry(alias)
                .or_default()
                .entry(attempt_id.into())
                .or_insert_with(|| SourceOwner {
                    attempt_id: attempt_id.into(),
                    submission_id: None,
                });
            if owner.submission_id.is_none() {
                owner.submission_id = origin.submission_id.clone();
            }
        }
    }

    fn find(&self, origin: &Origin) -> Result<Option<&SourceOwner>, ZyzImportStatus> {
        let mut owners = BTreeSet::new();
        let mut found = None;
        for alias in origin
            .aliases()
            .iter()
            .filter_map(|alias| self.aliases.get(alias))
        {
            for owner in alias.values() {
                owners.insert(&owner.attempt_id);
                if let (Some(a), Some(b)) = (&owner.submission_id, &origin.submission_id) {
                    if a != b {
                        return Err(ZyzImportStatus::Conflict);
                    }
                }
                found = Some(owner);
            }
        }
        if owners.len() > 1 {
            Err(ZyzImportStatus::Conflict)
        } else {
            Ok(found)
        }
    }
}

fn source_owners(conn: &Connection) -> DbResult<SourceOwners> {
    let mut query = conn.prepare(
        "SELECT attempt_id, anchor_json FROM attempt_annotations
        WHERE attempt_id IS NOT NULL AND scope = ?1 AND kind = ?2
        UNION ALL
        SELECT attempt_id, response_json FROM attempt_idempotency WHERE scope = 'atlas.import'",
    )?;
    let origins = query.query_map(params![ORIGIN_SCOPE, ORIGIN_KIND], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut owners = SourceOwners::default();
    for origin in origins {
        let (attempt_id, raw) = origin?;
        let origin =
            serde_json::from_str(&raw).map_err(|_| invalid("已有的 ZYZ 导入来源记录无效"))?;
        owners.insert(&attempt_id, &origin);
    }
    Ok(owners)
}

fn estimate_with_origin(
    conn: &Connection,
    attempt: &mut AttemptRecord,
    origin: &Origin,
    owners: &SourceOwners,
    summary: &Value,
    planned: &BTreeMap<String, usize>,
    inserts: &[AttemptRecord],
) -> DbResult<ZyzImportStatus> {
    match owners.find(origin) {
        Ok(Some(owner)) => attempt.id.clone_from(&owner.attempt_id),
        Ok(None) => {}
        Err(status) => return Ok(status),
    }
    if let Some(reserved) = planned.get(&attempt.id) {
        return Ok(if same_attempt(&inserts[*reserved], attempt) {
            ZyzImportStatus::Duplicate
        } else {
            ZyzImportStatus::Conflict
        });
    }
    estimate_status(conn, attempt, summary)
}

fn plan(conn: &Connection, payload: &str) -> DbResult<PlannedImport> {
    plan_for(conn, payload, false)
}

fn plan_for(conn: &Connection, payload: &str, all_history: bool) -> DbResult<PlannedImport> {
    let records = atlas::parse(payload)?;
    let mut digest = Sha256::new();
    digest.update(Sha256::digest(payload.as_bytes()));
    let mut rows = Vec::new();
    let mut inserts = Vec::new();
    let mut history_origins = Vec::new();
    let mut counts = ZyzImportCounts {
        skipped: records.skipped,
        ..Default::default()
    };
    let mut papers = BTreeMap::new();
    let mut owners = source_owners(conn)?;
    let mut planned = BTreeMap::new();
    for input in source_inputs(&records.items, all_history) {
        let summary = &input.summary;
        let origin = &input.origin;
        let exam_id = text(&summary["examId"]);
        let mut row = ZyzImportRow {
            record_id: origin.record_id.clone(),
            parent_record_id: origin.parent_record_id.clone(),
            part_index: origin.part_index,
            exam_id: exam_id.map(str::to_owned),
            title: text(&summary["title"]).map(str::to_owned),
            status: input.skip.unwrap_or(ZyzImportStatus::UnsupportedRecord),
            score_available: false,
            unknown_question_grades: false,
        };
        let mut fingerprint = "";
        let mut bound_attempt_id = None;
        if input.skip.is_none() {
            let reading = summary["type"] == "reading";
            if let Some(id) = exam_id.filter(|id| reading && !papers.contains_key(*id)) {
                papers.insert(id.to_owned(), load_local_paper(conn, id)?);
            }
            let paper = exam_id
                .filter(|_| reading)
                .and_then(|id| papers.get(id))
                .and_then(Option::as_ref);
            let matched = paper
                .ok_or(ZyzImportStatus::UnknownAsset)
                .and_then(|p| to_attempt(&origin.record_id, summary, input.detail, p));
            let candidate = match matched {
                Err(_) if all_history => atlas::historical(origin, summary, input.detail),
                other => other,
            };
            match candidate {
                Ok(mut attempt) => {
                    fingerprint = paper.map_or("", |p| p.fingerprint.as_str());
                    atlas::add_annotations(&mut attempt, input.detail);
                    row.score_available = attempt.score_value.is_some();
                    row.unknown_question_grades = attempt
                        .answers
                        .iter()
                        .any(|answer| answer.is_answered() && answer.is_correct.is_none());
                    row.status = estimate_with_origin(
                        conn,
                        &mut attempt,
                        origin,
                        &owners,
                        summary,
                        &planned,
                        &inserts,
                    )?;
                    bound_attempt_id = Some(attempt.id.clone());
                    if matches!(
                        row.status,
                        ZyzImportStatus::Ready | ZyzImportStatus::Duplicate
                    ) {
                        owners.insert(&attempt.id, origin);
                    }
                    if row.status == ZyzImportStatus::Ready {
                        if attempt.asset_id.is_some() {
                            attempt
                                .annotations
                                .insert(0, origin.annotation(&attempt, fingerprint));
                        } else {
                            history_origins.push((attempt.id.clone(), origin.clone()));
                            counts.history_only += 1;
                        }
                        planned.insert(attempt.id.clone(), inserts.len());
                        inserts.push(attempt);
                    }
                }
                Err(ZyzImportStatus::UnsupportedRecord) if origin.parent_record_id.is_some() => {
                    row.status = ZyzImportStatus::IncompleteSuiteChild;
                }
                Err(status) => row.status = status,
            }
        }
        let stable_status = match row.status {
            ZyzImportStatus::Ready => {
                counts.ready += 1;
                ZyzImportStatus::Ready
            }
            ZyzImportStatus::Duplicate => {
                counts.duplicate += 1;
                ZyzImportStatus::Ready
            }
            ZyzImportStatus::Conflict => {
                counts.conflict += 1;
                ZyzImportStatus::Conflict
            }
            status => {
                counts.skipped += 1;
                status
            }
        };
        let hashed = serde_json::to_vec(&(origin, stable_status, fingerprint, bound_attempt_id))
            .map_err(|_| invalid("无法生成 ZYZ 导入预览"))?;
        digest.update(Sha256::digest(hashed));
        rows.push(row);
    }
    Ok(PlannedImport {
        preview: ZyzImportPreview {
            format: records.format,
            plan_id: hex::encode(digest.finalize()),
            counts,
            rows,
        },
        inserts,
        history_origins,
    })
}

pub fn preview(conn: &Connection, payload: &str) -> DbResult<ZyzImportPreview> {
    Ok(plan(conn, payload)?.preview)
}

pub fn commit(conn: &Connection, payload: &str, plan_id: &str) -> DbResult<ZyzImportResult> {
    commit_for(conn, payload, plan_id, false)
}

pub fn preview_history(conn: &Connection, payload: &str) -> DbResult<ZyzImportPreview> {
    Ok(plan_for(conn, payload, true)?.preview)
}

pub fn commit_history(
    conn: &Connection,
    payload: &str,
    plan_id: &str,
) -> DbResult<ZyzImportResult> {
    commit_for(conn, payload, plan_id, true)
}

fn commit_for(
    conn: &Connection,
    payload: &str,
    plan_id: &str,
    all_history: bool,
) -> DbResult<ZyzImportResult> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let planned = plan_for(&tx, payload, all_history)?;
    if planned.preview.plan_id != plan_id {
        return Err(invalid("记录或本机题库已改变，请重新预览后导入"));
    }
    let imported = planned.inserts.len();
    for attempt in planned.inserts {
        upsert_attempt(&tx, &attempt)?;
    }
    // Unbound attempts cannot own an asset annotation. These receipts follow
    // the attempt through backup/restore and cascade on history deletion.
    for (id, origin) in planned.history_origins {
        tx.execute(
            "INSERT INTO attempt_idempotency
             (scope, idempotency_key, attempt_id, response_json, created_at)
             VALUES ('atlas.import', ?1, ?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))",
            params![id, json!(origin).to_string()],
        )?;
    }
    tx.commit()?;
    let counts = planned.preview.counts;
    Ok(ZyzImportResult {
        imported,
        duplicate: counts.duplicate,
        conflict: counts.conflict,
        skipped: counts.skipped,
    })
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/zyz_reading_import.rs"]
mod tests;
