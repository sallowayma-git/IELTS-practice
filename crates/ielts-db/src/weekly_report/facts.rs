//! The week's practice as plain facts: the one input every block skill reads.
//!
//! Built from the same sources as the weekly pack (the M2 observation
//! projection plus the canonical rows it does not cover), so the report and the
//! model's pack never disagree. Resolve the desktop offset at each instant.
//! A simulated clock can pin the entire window to one explicit offset.

use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::Value;

use crate::cognitive_read::ensure_observations_fresh;
use crate::reading::scoring::normalize_question_id;
use crate::sqlite::DbResult;
use crate::weekly_pack::{field, instant, window_observations, writing_issue_counts, AssetBook, Obs, WritingIssueCounts};

pub use super::coach_facts::{AskedQuestion, CoachFact, NoteFact, NoteVerdict, RedoQuestion, StrategyFeedback, Tally};
use super::coach_facts::coach_week;

/// The score exactly as the attempt's observation recorded it. Older events
/// carry no counts, so each part may be missing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordedScore {
    pub correct: Option<f64>,
    pub total: Option<u64>,
    /// Blanks, when the event separated them from wrong answers.
    pub unanswered: Option<u64>,
    /// The attempt's 0..1 score.
    pub value: f64,
}

/// One finished reading attempt.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadingAttemptFact {
    pub obs_id: String,
    pub attempt_id: String,
    pub asset_id: String,
    pub title: String,
    pub day: NaiveDate,
    /// Questions of the passage.
    pub total: u32,
    /// Questions answered right / wrong. Blank answers are neither.
    pub correct: u32,
    pub wrong: u32,
    pub duration_ms: i64,
    /// 1 for a first attempt of the passage, 2+ for a redo.
    pub ordinal: u32,
    pub recorded: RecordedScore,
}

impl ReadingAttemptFact {
    pub fn answered(&self) -> u32 {
        self.correct + self.wrong
    }

    pub fn blank(&self) -> u32 {
        self.total.saturating_sub(self.answered())
    }
}

/// One wrong answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissFact {
    pub obs_id: String,
    pub attempt_id: String,
    pub asset_id: String,
    /// Comparable only when both submissions have a known question revision.
    pub revision: Option<String>,
    pub title: String,
    pub question_id: String,
    /// "q5" when the passage numbers its questions, else the normalized id.
    pub label: String,
    /// Question type key (`tfng`, `matching_headings`, …).
    pub qtype: String,
    pub day: NaiveDate,
}

/// One redo of an earlier passage and what it did to the earlier misses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedoFact {
    pub attempt_id: String,
    pub asset_id: String,
    pub title: String,
    pub day: NaiveDate,
    pub fixed: Vec<String>,
    pub still_wrong: Vec<String>,
    pub newly_wrong: Vec<String>,
    /// The redo's observations, still-wrong first, then corrected, then the
    /// rest (the order a citation wants: misses are the evidence).
    pub obs_ids: Vec<String>,
}

/// One evaluated essay.
#[derive(Debug, Clone, PartialEq)]
pub struct WritingFact {
    pub obs_id: String,
    /// Attempt identity used by the writing result route.
    pub attempt_id: String,
    pub task_type: String,
    /// A word-count estimate counts as practice only.
    pub is_estimate: bool,
    pub band: f64,
    /// Criterion scores, lowest first.
    pub criteria: Vec<(String, f64)>,
    pub(crate) issue_counts: WritingIssueCounts,
    pub day: NaiveDate,
}

/// Everything the block skills read about one window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeekFacts {
    /// Local days the window covers, oldest first.
    pub days: Vec<NaiveDate>,
    pub practice_days: Vec<NaiveDate>,
    pub reading: Vec<ReadingAttemptFact>,
    pub misses: Vec<MissFact>,
    pub redos: Vec<RedoFact>,
    pub writing: Vec<WritingFact>,
    pub coach: Vec<CoachFact>,
    /// Questions the learner asked the coach about, one entry per ask.
    pub coach_questions: Vec<AskedQuestion>,
    /// Earlier misses redone in the window, with whether the coach was asked first.
    pub coach_redos: Vec<RedoQuestion>,
    /// What the learner signalled about each teaching strategy, by strategy id.
    pub coach_strategies: Vec<StrategyFeedback>,
    /// Per question type: (answered right, answered wrong). Blanks are neither.
    pub type_totals: BTreeMap<String, (u32, u32)>,
}

impl WeekFacts {
    pub fn is_empty(&self) -> bool {
        self.reading.is_empty() && self.writing.is_empty() && self.coach.is_empty() && self.practice_days.is_empty()
    }

    pub fn active_days(&self) -> usize {
        self.practice_days.iter().copied()
            .chain(self.reading.iter().map(|r| r.day))
            .chain(self.writing.iter().map(|w| w.day))
            .collect::<std::collections::BTreeSet<_>>().len()
    }
}

/// Display label of a reading question type, shared by every block (and the
/// model, which writes about types by these names).
pub fn question_type_label(qtype: &str) -> String {
    match qtype {
        "classification" => "分类题",
        "diagram_completion" => "图示填空",
        "flow_chart_completion" => "流程图填空",
        "matching_headings" => "段落大意配对",
        "matching_information" => "信息配对",
        "matching_features" => "特征配对",
        "matching_sentence_endings" => "句尾配对",
        "matching" => "配对题",
        "multi_choice" => "多选题",
        "notes_completion" => "笔记填空",
        "sentence_completion" => "句子填空",
        "short_answer" => "简答题",
        "single_choice" => "单选题",
        "summary_completion" => "摘要填空",
        "table_completion" => "表格填空",
        "tfng" | "true_false_not_given" => "判断题",
        "yng" | "yes_no_not_given" => "是非题",
        _ => "其他题型",
    }
    .to_owned()
}

/// Display label of a writing criterion.
pub fn criterion_label(criterion: &str) -> String {
    match criterion {
        "taskResponse" => "任务回应",
        "coherence" => "连贯与衔接",
        "lexical" => "词汇资源",
        "grammar" => "语法",
        _ => "其他维度",
    }
    .to_owned()
}

pub(crate) fn report_day<Tz: chrono::TimeZone>(at: &DateTime<Tz>, offset: Option<FixedOffset>) -> NaiveDate {
    match offset {
        Some(zone) => at.with_timezone(&zone).date_naive(),
        None => at.with_timezone(&chrono::Local).date_naive(),
    }
}

pub(super) fn local_day(at: &str, offset: Option<FixedOffset>) -> NaiveDate {
    crate::local_day::practice_instant(at)
        .map(|instant| report_day(&instant, offset))
        .unwrap_or_else(|| NaiveDate::parse_from_str(at.get(..10).unwrap_or(""), "%Y-%m-%d").unwrap_or_default())
}

fn window_days(start: DateTime<Utc>, end: DateTime<Utc>, offset: Option<FixedOffset>) -> Vec<NaiveDate> {
    let first = report_day(&(start + chrono::Duration::seconds(1)), offset);
    let last = report_day(&end, offset);
    first.iter_days().take_while(|day| *day <= last).collect()
}

fn count(value: Option<&Value>) -> u32 {
    value.and_then(Value::as_f64).map_or(0, |number| number.max(0.0).round() as u32)
}

fn attempt_duration(conn: &Connection, attempt: &str) -> i64 {
    conn.query_row("SELECT duration_ms FROM attempts WHERE id = ?1", [attempt], |row| row.get(0)).unwrap_or(0)
}

fn reading_facts(conn: &Connection, window: &[Obs], assets: &mut AssetBook<'_>, offset: Option<FixedOffset>) -> Vec<ReadingAttemptFact> {
    let mut outcomes: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for o in window.iter().filter(|o| o.kind == "reading.question.outcome") {
        let entry = outcomes.entry(field(&o.payload, "attemptId")).or_default();
        match o.polarity.as_deref() {
            Some("positive") => entry.0 += 1,
            Some("negative") => entry.1 += 1,
            _ => {}
        }
    }
    window
        .iter()
        .filter(|o| o.kind == "reading.attempt.score")
        .map(|o| {
            let attempt = field(&o.payload, "attemptId");
            let asset = field(&o.payload, "assetId");
            let total = count(o.payload.get("questionCount"));
            let (correct, wrong) = outcomes
                .get(attempt)
                .copied()
                .unwrap_or_else(|| {
                    let correct = count(o.payload.get("correctCount"));
                    (correct, total.saturating_sub(correct))
                });
            ReadingAttemptFact {
                obs_id: o.id.clone(),
                attempt_id: attempt.to_owned(),
                asset_id: asset.to_owned(),
                title: assets.title(asset, attempt),
                day: local_day(&o.at, offset),
                total: total.max(correct + wrong),
                correct,
                wrong,
                duration_ms: attempt_duration(conn, attempt),
                ordinal: count(o.payload.get("attemptOrdinal")).max(1),
                recorded: RecordedScore {
                    correct: o.payload.get("correctCount").and_then(Value::as_f64),
                    total: o.payload.get("questionCount").and_then(Value::as_u64),
                    unanswered: o.payload.get("unansweredCount").and_then(Value::as_u64),
                    value: o.value_num.unwrap_or_default(),
                },
            }
        })
        .collect()
}

fn type_totals(window: &[Obs]) -> BTreeMap<String, (u32, u32)> {
    let mut totals: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for o in window.iter().filter(|o| o.kind == "reading.question.outcome") {
        let qtype = o.payload.get("questionKind").and_then(Value::as_str).unwrap_or("unknown");
        match o.polarity.as_deref() {
            Some("positive") => totals.entry(qtype.to_owned()).or_default().0 += 1,
            Some("negative") => totals.entry(qtype.to_owned()).or_default().1 += 1,
            _ => {}
        }
    }
    totals
}

fn miss_facts(window: &[Obs], assets: &mut AssetBook<'_>, offset: Option<FixedOffset>) -> Vec<MissFact> {
    window
        .iter()
        .filter(|o| o.kind == "reading.question.outcome" && o.polarity.as_deref() == Some("negative"))
        .map(|o| {
            let (asset, qid) = (field(&o.payload, "assetId"), field(&o.payload, "questionId"));
            let attempt = field(&o.payload, "attemptId");
            MissFact {
                obs_id: o.id.clone(),
                attempt_id: attempt.to_owned(),
                asset_id: asset.to_owned(),
                revision: o.payload["comparisonRevision"].as_str().map(str::to_owned),
                title: assets.title(asset, attempt),
                question_id: normalize_question_id(qid),
                label: assets.label(asset, attempt, qid),
                qtype: o.payload.get("questionKind").and_then(Value::as_str).unwrap_or("unknown").to_owned(),
                day: local_day(&o.at, offset),
            }
        })
        .collect()
}

fn redo_facts(window: &[Obs], assets: &mut AssetBook<'_>, offset: Option<FixedOffset>) -> Vec<RedoFact> {
    let mut groups: BTreeMap<&str, Vec<&Obs>> = BTreeMap::new();
    for o in window.iter().filter(|o| o.kind.starts_with("reading.repeat.")) {
        groups.entry(field(&o.payload, "currentAttemptId")).or_default().push(o);
    }
    groups
        .into_iter()
        .map(|(attempt, group)| {
            let asset = field(&group[0].payload, "assetId");
            let labels = |assets: &mut AssetBook<'_>, kind: &str| -> Vec<String> {
                group
                    .iter()
                    .filter(|o| o.kind == kind)
                    .map(|o| assets.label(asset, attempt, field(&o.payload, "questionId")))
                    .collect()
            };
            let fixed = labels(assets, "reading.repeat.corrected");
            let still_wrong = labels(assets, "reading.repeat.still_wrong");
            let newly_wrong = labels(assets, "reading.repeat.newly_wrong");
            let mut cited: Vec<&&Obs> = group.iter().collect();
            cited.sort_by_key(|o| (o.kind != "reading.repeat.still_wrong", o.kind != "reading.repeat.corrected"));
            RedoFact {
                attempt_id: attempt.to_owned(),
                asset_id: asset.to_owned(),
                title: assets.title(asset, attempt),
                day: local_day(&group[0].at, offset),
                fixed,
                still_wrong,
                newly_wrong,
                obs_ids: cited.iter().map(|o| o.id.clone()).collect(),
            }
        })
        .collect()
}

/// One fact per essay. The window already holds only each essay's canonical
/// evaluation (`weekly_pack::canonical_writing`), so a band's criteria are the
/// scores of its own ledger event.
fn writing_facts(conn: &Connection, window: &[Obs], offset: Option<FixedOffset>) -> Vec<WritingFact> {
    let mut criteria: BTreeMap<&str, Vec<(String, f64)>> = BTreeMap::new();
    for o in window.iter().filter(|o| o.kind == "writing.evaluation.criterion_score") {
        if let (Some(name), Some(value)) = (o.value_text.as_deref(), o.value_num) {
            criteria.entry(field(&o.payload, "eventId")).or_default().push((name.to_owned(), value));
        }
    }
    window
        .iter()
        .filter(|o| o.kind == "writing.evaluation.overall_band")
        .map(|o| {
            let event = field(&o.payload, "eventId");
            let evaluation_id = field(&o.payload, "evaluationId");
            let is_estimate = o.payload["isEstimate"] == true;
            let mut scores = criteria.get(event).cloned().unwrap_or_default();
            scores.sort_by(|left, right| left.1.total_cmp(&right.1).then(left.0.cmp(&right.0)));
            WritingFact {
                obs_id: o.id.clone(),
                attempt_id: field(&o.payload, "attemptId").to_owned(),
                task_type: o.payload.get("taskType").and_then(Value::as_str).unwrap_or("writing").to_owned(),
                is_estimate,
                band: o.value_num.unwrap_or_default(),
                criteria: scores,
                issue_counts: if is_estimate { BTreeMap::new() } else { writing_issue_counts(conn, evaluation_id) },
                day: local_day(&o.at, offset),
            }
        })
        .collect()
}

/// The facts of the window `(start, end]`. None follows the desktop time zone.
pub fn week_facts(
    conn: &Connection,
    user_id: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    offset: impl Into<Option<FixedOffset>>,
) -> DbResult<WeekFacts> {
    ensure_observations_fresh(conn)?;
    let window = window_observations(conn, user_id, &instant(start), &instant(end))?;
    facts_of_window(conn, user_id, &window, &mut AssetBook::new(conn), (start, end), offset.into())
}

/// The facts of an already read window, so the weekly pack (which also needs
/// the raw window and the passage cache) derives its lines from the very same
/// facts the report reads.
pub(crate) fn facts_of_window(
    conn: &Connection,
    user_id: &str,
    window: &[Obs],
    assets: &mut AssetBook<'_>,
    (start, end): (DateTime<Utc>, DateTime<Utc>),
    offset: Option<FixedOffset>,
) -> DbResult<WeekFacts> {
    let (from, to) = (instant(start), instant(end));
    let coach = coach_week(conn, user_id, window, &from, &to, offset)?;
    let practice_days = crate::practice_facts::practice_times(
        conn, &start.to_rfc3339(), &end.to_rfc3339(), i64::MAX,
    )?.into_iter().map(|at| report_day(&at, offset))
        .collect();
    Ok(WeekFacts {
        practice_days,
        days: window_days(start, end, offset),
        reading: reading_facts(conn, window, assets, offset),
        misses: miss_facts(window, assets, offset),
        redos: redo_facts(window, assets, offset),
        writing: writing_facts(conn, window, offset),
        coach: coach.days,
        coach_questions: coach.asked,
        coach_redos: coach.redone,
        coach_strategies: coach.strategies,
        type_totals: type_totals(window),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn days_are_local_days() {
        let beijing = FixedOffset::east_opt(8 * 3600).unwrap();
        // 2026-10-12 23:30 UTC is already the 13th in Beijing.
        assert_eq!(local_day("2026-10-12T23:30:00Z", Some(beijing)), NaiveDate::from_ymd_opt(2026, 10, 13).unwrap());
        let days = window_days(utc("2026-10-03T16:00:00Z"), utc("2026-10-10T15:59:59Z"), Some(beijing));
        assert_eq!(days.first(), NaiveDate::from_ymd_opt(2026, 10, 4).as_ref());
        assert_eq!(days.last(), NaiveDate::from_ymd_opt(2026, 10, 10).as_ref());
        assert_eq!(days.len(), 7);
    }

    #[test]
    fn blanks_are_neither_right_nor_wrong() {
        let fact = ReadingAttemptFact {
            obs_id: "obs".into(),
            attempt_id: "a".into(),
            asset_id: "p".into(),
            title: "t".into(),
            day: NaiveDate::default(),
            total: 13,
            correct: 8,
            wrong: 2,
            duration_ms: 0,
            ordinal: 1,
            recorded: RecordedScore::default(),
        };
        assert_eq!((fact.answered(), fact.blank()), (10, 3));
    }
}
