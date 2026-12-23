use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Days, NaiveDate, Utc};
use ielts_domain::{
    answer_value_is_given, Activity, DailyFinding, DailyNextStep, DailyPoint, DailyResult,
    DailyReview, DailyRoute, PracticeLink, WritingEvaluationV4, WritingScoreV4,
};
use rusqlite::{params, Connection};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::local_day::{day_bounds, day_bounds_in, day_of_in};
use crate::sqlite::{DbError, DbResult};
use crate::writing::evaluation::{is_writing_estimate, EVALUATION_PROVIDER_SQL};

const HISTORY_DAYS: u64 = 14;
const MIN_COMPARISON_QUESTIONS: usize = 5;

#[derive(Clone, serde::Serialize)]
struct Answer {
    id: String,
    kind: Option<String>,
    section: Option<u8>,
    correct: Option<bool>,
    answered: bool,
    weight: f64,
}

#[derive(Clone, Default, serde::Serialize)]
struct Questions(Vec<Answer>);

impl Questions {
    fn graded(&self) -> usize {
        self.0
            .iter()
            .filter(|answer| answer.answered && answer.correct.is_some())
            .count()
    }

    fn result(&self) -> Option<DailyResult> {
        let mut total = 0.0;
        let mut correct = 0.0;
        let mut unanswered = 0;
        for answer in &self.0 {
            if !answer.answered {
                unanswered += 1;
            } else if let Some(is_correct) = answer.correct {
                total += answer.weight;
                correct += if is_correct { answer.weight } else { 0.0 };
            }
        }
        (total > 0.0 || unanswered > 0).then_some(DailyResult::Questions {
            correct,
            total,
            unanswered,
        })
    }

    fn next_step(&self) -> Option<DailyNextStep> {
        let mut by_kind = BTreeMap::<&str, (usize, usize)>::new();
        for answer in self.0.iter().filter(|answer| answer.answered) {
            if let (Some(kind), Some(correct)) = (&answer.kind, answer.correct) {
                let count = by_kind.entry(kind).or_default();
                count.0 += 1;
                count.1 += usize::from(!correct);
            }
        }
        by_kind
            .into_iter()
            .filter(|(_, (total, missed))| *total >= 4 && *missed >= 2)
            .max_by_key(|(kind, (_, missed))| (*missed, std::cmp::Reverse(*kind)))
            .map(|(kind, _)| DailyNextStep::QuestionType(kind.to_owned()))
    }
}

#[derive(serde::Serialize)]
struct Unit {
    activity: Activity,
    at: DateTime<Utc>,
    day: String,
    title: String,
    group: String,
    resource: Option<Vec<(String, Option<String>)>>,
    questions: Questions,
    writing: Option<WritingScoreV4>,
    scoring_policy: Option<(String, String, Option<String>, Option<String>)>,
    breakdown: Vec<DailyPoint>,
    review: Option<PracticeLink>,
}

impl Unit {
    fn point(&self) -> Option<DailyPoint> {
        let result = if let Some(score) = &self.writing {
            DailyResult::Band {
                value: score.overall,
            }
        } else {
            self.questions.result()?
        };
        Some(DailyPoint {
            label: self.title.clone(),
            day: self.day.clone(),
            result,
        })
    }

    fn comparable(&self) -> bool {
        match self.activity {
            Activity::Writing => self.writing.is_some() && self.scoring_policy.is_some(),
            _ => self.questions.graded() >= MIN_COMPARISON_QUESTIONS,
        }
    }

    fn next_step(&self) -> Option<DailyNextStep> {
        if let Some(score) = &self.writing {
            let mut criteria = [
                ("taskResponse", score.task_response),
                ("coherence", score.coherence),
                ("lexical", score.lexical),
                ("grammar", score.grammar),
            ];
            criteria.sort_by(|left, right| left.1.total_cmp(&right.1));
            return (criteria[1].1 - criteria[0].1 >= 0.5)
                .then(|| DailyNextStep::WritingCriterion(criteria[0].0.to_owned()));
        }
        self.questions.next_step()
    }
}

struct Attempt {
    unit: Unit,
    suite: Option<(String, usize, Option<DateTime<Utc>>)>,
}

fn timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value).map(|date| date.to_utc()).ok()
}

fn bounded_title(title: Option<String>, fallback: &str) -> String {
    title
        .filter(|title| !title.trim().is_empty())
        .map(|title| title.trim().chars().take(100).collect())
        .unwrap_or_else(|| fallback.to_owned())
}

fn writing_score(raw: &str) -> Option<WritingScoreV4> {
    let score = serde_json::from_str::<WritingEvaluationV4>(raw)
        .ok()?
        .score?;
    [
        score.overall,
        score.task_response,
        score.coherence,
        score.lexical,
        score.grammar,
    ]
    .iter()
    .all(|value| (0.0..=9.0).contains(value))
    .then_some(score)
}

fn load_attempts(
    conn: &Connection, user: &str, start: &str, end: &str, zone: &impl chrono::TimeZone,
) -> DbResult<Vec<Attempt>> {
    use crate::attempts::time::{TIMED_ATTEMPTS, TIMED_SUITES};
    let mut st = conn.prepare(
        &format!("SELECT a.id, a.activity, a.asset_id, a.submitted_asset_fingerprint,
                COALESCE(a.submitted_at, a.completed_at), a.title_snapshot,
                CASE WHEN i.item_index IS NOT NULL THEN 'P' || (i.item_index + 1) ELSE p.category END, a.task_type,
                i.suite_id, i.item_index, CASE WHEN s.status = 'completed' THEN s.completed_at END,
                CASE WHEN e.status IN ('completed', 'degraded') THEN e.result_json END,
                e.rubric_version, e.prompt_version, {EVALUATION_PROVIDER_SQL}, e.model
         FROM {TIMED_ATTEMPTS} a
         LEFT JOIN practice_assets p ON p.id = a.asset_id AND p.activity = a.activity
         LEFT JOIN reading_suite_items i ON i.suite_id = a.suite_id AND i.attempt_id = a.id
            AND i.status = 'submitted' AND a.activity = 'reading'
         LEFT JOIN {TIMED_SUITES} s ON s.id = i.suite_id
         LEFT JOIN writing_evaluations e ON e.id = (
            SELECT w.id FROM writing_evaluations w WHERE a.activity = 'writing' AND w.attempt_id = a.id
            ORDER BY COALESCE(w.started_at, w.updated_at) DESC, w.rowid DESC, w.id DESC LIMIT 1
         )
         WHERE a.mode != 'memorize'
           AND (a.status = 'completed' OR (a.activity = 'writing' AND a.submitted_at IS NOT NULL
                AND a.status IN ('submitted', 'reviewing', 'failed', 'interrupted')))
           AND ((julianday(COALESCE(a.submitted_at, a.completed_at)) >= julianday(?1)
                AND julianday(COALESCE(a.submitted_at, a.completed_at)) < julianday(?2))
             OR (s.status = 'completed' AND julianday(s.completed_at) >= julianday(?1)
                AND julianday(s.completed_at) < julianday(?2)))
         ORDER BY julianday(COALESCE(a.submitted_at, a.completed_at)), a.id"),
    )?;
    let mut answer_query = conn.prepare(
        "SELECT a.question_id, a.question_kind, a.is_correct, a.weight, a.answer_json,
                CASE WHEN ?3 THEN (SELECT json_extract(e.payload_json, '$.section') FROM learning_events e
                 WHERE e.attempt_id = a.attempt_id AND e.question_id = a.question_id
                   AND e.user_id = ?2 AND e.event_type = 'listening_question_outcome'
                 ORDER BY e.occurred_at DESC, e.id DESC LIMIT 1) END
         FROM attempt_answers a WHERE a.attempt_id = ?1 ORDER BY a.question_id",
    )?;
    let mut rows = st.query(params![start, end])?;
    let mut attempts = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let activity = match row.get::<_, String>(1)?.as_str() {
            "reading" => Activity::Reading,
            "listening" => Activity::Listening,
            "writing" => Activity::Writing,
            _ => continue,
        };
        let asset: Option<String> = row.get(2)?;
        let revision = row
            .get::<_, Option<String>>(3)?
            .filter(|hash| !hash.is_empty());
        let Some(at) = row
            .get::<_, Option<String>>(4)?
            .as_deref()
            .and_then(timestamp)
        else {
            continue;
        };
        let day = day_of_in(&at, zone);
        let category: Option<String> = row.get(6)?;
        let task: Option<String> = row.get(7)?;
        let suite: Option<String> = row.get(8)?;
        let suite_index: Option<usize> = row.get(9)?;
        let suite_completed = row
            .get::<_, Option<String>>(10)?
            .as_deref()
            .and_then(timestamp);
        let writing = row
            .get::<_, Option<String>>(11)?
            .as_deref()
            .and_then(writing_score);
        let rubric: Option<String> = row.get(12)?;
        let prompt: Option<String> = row.get(13)?;
        let provider: Option<String> = row.get(14)?;
        let model = row.get(15)?;
        let mut questions = if activity == Activity::Writing {
            Questions::default()
        } else {
            let answers = answer_query
                .query_map(params![id, user, activity == Activity::Listening], |r| {
                    let weight: f64 = r.get(3)?;
                    let raw: String = r.get(4)?;
                    let Some(value) = serde_json::from_str::<Value>(&raw).ok() else {
                        return Ok(None);
                    };
                    if !weight.is_finite() || weight <= 0.0 {
                        return Ok(None);
                    }
                    let kind = r.get::<_, Option<String>>(1)?.and_then(|kind| {
                        if activity == Activity::Listening {
                            return crate::listening::question_kinds::is_allowed_kind(&kind)
                                .then_some(kind);
                        }
                        let key = crate::learner::canonical_reading_skill_key(&kind);
                        let suffix = key.trim_start_matches("reading.");
                        (suffix != "unknown").then(|| suffix.to_owned())
                    });
                    Ok(Some(Answer {
                        id: r.get(0)?,
                        kind,
                        correct: r.get(2)?,
                        weight,
                        answered: answer_value_is_given(&value),
                        section: r.get::<_, Option<u8>>(5)?.filter(|n| (1..=4).contains(n)),
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Questions(answers.into_iter().flatten().collect())
        };

        let mut breakdown = Vec::new();
        let (group, fallback, review) = match activity {
            Activity::Reading => {
                let group = match category
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_uppercase()
                    .as_str()
                {
                    "P1" => "P1",
                    "P2" => "P2",
                    "P3" => "P3",
                    _ => "",
                };
                let review = asset.as_deref().map(|asset| {
                    let mut link = PracticeLink::reading_review(asset, &id);
                    if let Some(suite_id) = &suite {
                        link.query.insert("suiteSessionId".into(), suite_id.clone());
                    }
                    link
                });
                (group.to_owned(), "阅读练习", review)
            }
            Activity::Listening => {
                let (group, points) = listening_structure(&mut questions, revision.is_some(), &day);
                breakdown = points;
                (
                    group,
                    "听力练习",
                    asset.as_deref().map(|asset| {
                        PracticeLink::new(
                            "PracticeListeningReview",
                            &[("assetId", asset), ("attemptId", &id)],
                        )
                    }),
                )
            }
            Activity::Writing => {
                let task = match task.as_deref() {
                    Some("task1") => "Task 1",
                    Some("task2") => "Task 2",
                    _ => "",
                };
                (
                    task.to_owned(),
                    "写作练习",
                    writing.as_ref().map(|_| PracticeLink::writing_result(&id)),
                )
            }
            _ => continue,
        };
        attempts.push(Attempt {
            unit: Unit {
                activity,
                at,
                day,
                group,
                questions,
                // Keep the practice and its result link, never infer a daily
                // comparison or a weak criterion from the offline word count.
                writing: writing.filter(|_| !is_writing_estimate(provider.as_deref())),
                breakdown,
                review,
                title: bounded_title(row.get(5)?, fallback),
                resource: asset.map(|id| vec![(id, revision)]),
                scoring_policy: rubric
                    .zip(prompt)
                    .filter(|(r, p)| !r.is_empty() && !p.is_empty())
                    .map(|(rubric, prompt)| (rubric, prompt, provider, model)),
            },
            suite: suite
                .zip(suite_index)
                .map(|(id, index)| (id, index, suite_completed)),
        });
    }
    Ok(attempts)
}

fn listening_structure(
    questions: &mut Questions,
    known_revision: bool,
    day: &str,
) -> (String, Vec<DailyPoint>) {
    if !known_revision || questions.0.iter().any(|answer| answer.section.is_none()) {
        return (String::new(), Vec::new());
    }
    let covered: BTreeSet<u8> = questions
        .0
        .iter()
        .filter(|a| a.answered && a.correct.is_some())
        .filter_map(|a| a.section)
        .collect();
    if covered.len() == 1 {
        let section = covered.first().copied();
        questions.0.retain(|answer| answer.section == section);
        return (
            format!("Section {}", section.expect("one section")),
            Vec::new(),
        );
    }
    let group = match covered.len() {
        4 => "完整听力".into(),
        _ => String::new(),
    };
    let mapped: BTreeSet<u8> = questions.0.iter().filter_map(|a| a.section).collect();
    let breakdown = if mapped.len() == 4 && covered.len() >= 2 {
        mapped
            .into_iter()
            .filter_map(|section| {
                let part = Questions(
                    questions
                        .0
                        .iter()
                        .filter(|answer| answer.section == Some(section))
                        .cloned()
                        .collect(),
                );
                Some(DailyPoint {
                    label: format!("Section {section}"),
                    day: day.to_owned(),
                    result: part.result()?,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    (group, breakdown)
}

fn merge_suites(attempts: Vec<Attempt>, zone: &impl chrono::TimeZone) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut suites = BTreeMap::<String, Vec<(usize, DateTime<Utc>, Unit)>>::new();
    for attempt in attempts {
        if let Some((id, index, Some(completed))) = attempt.suite {
            suites
                .entry(id)
                .or_default()
                .push((index, completed, attempt.unit));
        } else {
            units.push(attempt.unit);
        }
    }
    for (id, mut parts) in suites {
        parts.sort_by_key(|(index, _, _)| *index);
        if parts.len() != 3 || parts.iter().map(|part| part.0).ne(0..3) {
            units.extend(parts.into_iter().map(|(_, _, unit)| unit));
            continue;
        }
        let at = parts[0].1;
        let day = day_of_in(&at, zone);
        let mut questions = Questions::default();
        let resource: Option<Vec<_>> = parts
            .iter()
            .map(|(_, _, unit)| unit.resource.as_ref()?.first().cloned())
            .collect();
        let mut breakdown = Vec::new();
        for (index, _, mut part) in parts {
            if let Some(result) = part.questions.result() {
                breakdown.push(DailyPoint {
                    label: format!("P{}", index + 1),
                    day: day.clone(),
                    result,
                });
            }
            // Full result is shown once, on completion day. Earlier dates can
            // still display the work done on the individual part that day.
            if part.day < day {
                units.push(Unit {
                    questions: part.questions.clone(),
                    breakdown: Vec::new(),
                    activity: part.activity,
                    at: part.at,
                    day: part.day,
                    title: part.title,
                    group: part.group,
                    resource: part.resource,
                    writing: None,
                    scoring_policy: None,
                    review: part.review,
                });
            }
            for answer in &mut part.questions.0 {
                answer.id = format!("{index}:{}", answer.id);
            }
            questions.0.extend(part.questions.0);
        }
        let qualified = breakdown.len() == 3;
        units.push(Unit {
            activity: Activity::Reading,
            at,
            day,
            questions: if qualified {
                questions
            } else {
                Questions::default()
            },
            title: "阅读套题".into(),
            group: "阅读套题".into(),
            resource,
            writing: None,
            scoring_policy: None,
            breakdown: if qualified { breakdown } else { Vec::new() },
            review: Some(PracticeLink::new(
                "PracticeReadingSuiteReview",
                &[("sessionId", &id)],
            )),
        });
    }
    units.sort_by_key(|unit| unit.at);
    units
}

fn same_resource(current: &Unit, old: &Unit) -> bool {
    current.activity != Activity::Writing
        && current.group == old.group
        && (current.activity != Activity::Listening || !current.group.is_empty())
        && current.resource == old.resource
        && current
            .resource
            .as_ref()
            .is_some_and(|assets| assets.iter().all(|(_, revision)| revision.is_some()))
}

fn same_group(current: &Unit, old: &Unit) -> bool {
    if current.group.is_empty()
        || current.group != old.group
        || current.scoring_policy != old.scoring_policy
    {
        return false;
    }
    if current.activity == Activity::Writing {
        return true;
    }
    // A comparison of the same questions needs a trusted submission version.
    match (&current.resource, &old.resource) {
        (Some(left), Some(right))
            if left
                .iter()
                .map(|(id, _)| id)
                .eq(right.iter().map(|(id, _)| id)) =>
        {
            same_resource(current, old)
        }
        _ => true,
    }
}

fn pick_pair<'a>(
    today: &[&'a Unit],
    history: &[&'a Unit],
) -> Option<(DailyRoute, &'a Unit, &'a Unit)> {
    let eligible: Vec<_> = today
        .iter()
        .copied()
        .filter(|unit| unit.comparable())
        .collect();
    let recent_pair = |matches: fn(&Unit, &Unit) -> bool| {
        eligible
            .iter()
            .rev()
            .enumerate()
            .find_map(|(offset, newer)| {
                eligible
                    .iter()
                    .rev()
                    .skip(offset + 1)
                    .find(|older| matches(newer, older))
                    .map(|older| (*newer, *older))
            })
    };
    if let Some((newer, older)) = recent_pair(same_resource) {
        return Some((DailyRoute::Repeat, newer, older));
    }
    if let Some((newer, older)) = recent_pair(same_group) {
        return Some((DailyRoute::Today, newer, older));
    }
    let newest = *eligible.last()?;
    for matches in [same_resource, same_group] {
        if let Some(older) = history
            .iter()
            .rev()
            .find(|unit| unit.comparable() && matches(newest, unit))
        {
            let route = if same_resource(newest, older) {
                DailyRoute::Repeat
            } else {
                DailyRoute::Previous
            };
            return Some((route, newest, *older));
        }
    }
    None
}

fn recovered(current: &Unit, older: &Unit) -> u32 {
    let previous_wrong: BTreeSet<_> = older
        .questions
        .0
        .iter()
        .filter(|a| a.answered && a.correct == Some(false))
        .map(|a| &a.id)
        .collect();
    current
        .questions
        .0
        .iter()
        .filter(|a| a.answered && a.correct == Some(true) && previous_wrong.contains(&a.id))
        .count() as u32
}

fn structure(today: &[&Unit], latest: &Unit) -> Vec<DailyPoint> {
    if let Some(unit) = today.iter().rev().find(|unit| !unit.breakdown.is_empty()) {
        return unit.breakdown.clone();
    }
    if latest.activity != Activity::Reading || today.len() < 3 {
        return Vec::new();
    }
    let mut categories = BTreeMap::new();
    for unit in today
        .iter()
        .filter(|unit| matches!(unit.group.as_str(), "P1" | "P2" | "P3"))
    {
        *categories.entry(unit.group.as_str()).or_insert(0) += 1;
    }
    if categories.len() < 2 || categories.values().sum::<usize>() < 3 {
        return Vec::new();
    }
    ["P1", "P2", "P3"]
        .into_iter()
        .map(|label| DailyPoint {
            label: label.into(),
            day: latest.day.clone(),
            result: DailyResult::Volume {
                value: *categories.get(label).unwrap_or(&0),
            },
        })
        .collect()
}

fn finding(
    activity: Activity,
    units: &[Unit],
    day: &str,
    earliest_day: &str,
) -> Option<(DailyFinding, DateTime<Utc>)> {
    let (today, history): (Vec<_>, Vec<_>) = units
        .iter()
        .filter(|unit| {
            unit.activity == activity
                && unit.day.as_str() >= earliest_day
                && unit.day.as_str() <= day
        })
        .partition(|unit| unit.day == day);
    let latest = *today.last()?;
    let (route, focus, points, fixed) =
        if let Some((route, newest, older)) = pick_pair(&today, &history) {
            let fixed = if route == DailyRoute::Repeat {
                recovered(newest, older)
            } else {
                0
            };
            (route, newest, vec![older.point()?, newest.point()?], fixed)
        } else {
            let points = structure(&today, latest);
            if points.is_empty() {
                (
                    DailyRoute::Record,
                    latest,
                    latest.point().into_iter().collect(),
                    0,
                )
            } else {
                let focus = today
                    .iter()
                    .rev()
                    .find(|unit| !unit.breakdown.is_empty())
                    .copied()
                    .unwrap_or(latest);
                (DailyRoute::Structure, focus, points, 0)
            }
        };
    Some((
        DailyFinding {
            activity,
            route,
            count: today.len(),
            focus_label: focus.group.clone(),
            points,
            next_step: focus.next_step(),
            review: focus.review.clone(),
            recovered: fixed,
        },
        latest.at,
    ))
}

pub(super) fn build(
    conn: &Connection,
    user: &str,
    day: &str,
    day_end: &str,
) -> DbResult<DailyReview> {
    let first = earliest_day(day)?;
    let (start, _) = day_bounds(&first)?;
    let units = if user == "local" {
        merge_suites(load_attempts(conn, user, &start, day_end, &chrono::Local)?, &chrono::Local)
    } else {
        Vec::new()
    };
    Ok(review_for_day(&units, day, &first))
}

fn earliest_day(day: &str) -> DbResult<String> {
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map_err(|_| DbError::Validation("invalid journal date".into()))?;
    Ok(date.checked_sub_days(Days::new(HISTORY_DAYS)).unwrap_or(date).to_string())
}

fn review_for_day(units: &[Unit], day: &str, first: &str) -> DailyReview {
    let mut findings: Vec<_> = [Activity::Reading, Activity::Listening, Activity::Writing]
        .into_iter()
        .filter_map(|activity| finding(activity, units, day, first))
        .collect();
    findings
        .sort_by_key(|(finding, at)| (std::cmp::Reverse(finding.route), std::cmp::Reverse(*at)));
    DailyReview {
        version: 1,
        findings: findings.into_iter().map(|(finding, _)| finding).collect(),
    }
}

/// The scanner reads each submitted attempt and its answer rows once. Overlapping
/// comparisons then share the same units, ordered exactly as a single-day read.
pub(super) struct ReviewHistory {
    units: Vec<Unit>,
    fingerprints: BTreeMap<String, [u8; 32]>,
}

impl ReviewHistory {
    pub(super) fn load(
        conn: &Connection, first: &str, last: &str, zone: &impl chrono::TimeZone,
    ) -> DbResult<Self> {
        let (start, _) = day_bounds_in(&earliest_day(first)?, zone)?;
        let (_, end) = day_bounds_in(last, zone)?;
        let units = merge_suites(load_attempts(conn, "local", &start, &end, zone)?, zone);
        let mut fingerprints = BTreeMap::new();
        for group in units.chunk_by(|a, b| a.day == b.day) {
            let bytes = serde_json::to_vec(group).map_err(|error| DbError::Message(error.to_string()))?;
            fingerprints.insert(group[0].day.clone(), Sha256::digest(bytes).into());
        }
        Ok(Self { units, fingerprints })
    }

    pub(super) fn hash_window(&self, day: &str, digest: &mut Sha256) -> DbResult<()> {
        // Without a practice unit today, history alone can never yield a finding.
        if self.fingerprints.contains_key(day) {
            let first = earliest_day(day)?;
            for (date, hash) in self.fingerprints.range(first..=day.to_owned()) {
                digest.update(date.as_bytes());
                digest.update(hash);
            }
        }
        Ok(())
    }

    pub(super) fn review(&self, day: &str) -> DbResult<DailyReview> {
        let first = earliest_day(day)?;
        let start = self.units.partition_point(|unit| unit.day.as_str() < first.as_str());
        let end = self.units.partition_point(|unit| unit.day.as_str() <= day);
        Ok(review_for_day(&self.units[start..end], day, &first))
    }
}
