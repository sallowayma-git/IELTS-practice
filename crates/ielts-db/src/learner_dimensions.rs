//! Learner dimensions: host-measured behaviour facts about the learner.
//!
//! Each dimension is one closed-catalog formula (a count or a ratio) over data
//! that is already persisted. The host, not a model, decides what deviates:
//! `salience = min(|value - reference| / scale, 1)`. References sit at the
//! natural bound of the measure (0 for a share, 14 for active days), so only
//! reading pace is two-sided. Too little evidence (`n < min_n`) means the
//! dimension does not exist; it is never reported as zero. Pure reads: nothing
//! here writes, caches or hashes.

use std::collections::HashSet;

use chrono::{DateTime, Days, Duration, Local, Utc};
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, Params, Row};
use serde_json::Value;

use ielts_domain::{answer_value_is_given, is_safe_for_prompt, Activity};

use crate::coach::ProfileStatement;
use crate::local_day::local_day_of;
use crate::practice_facts::practice_times;
use crate::vocab::projection::{vocabulary_projection, TermState, VocabularyProjection};
use crate::sqlite::DbResult;
use crate::writing::evaluation::{
    DETERMINISTIC_PROVIDER_ID, EVALUATION_PROVIDER_SQL, LATEST_EVALUATION_ORDER,
};

const WINDOW_DAYS: i64 = 30;
const CADENCE_DAYS: u64 = 14;
/// A dimension is only worth a prompt slot at or above this salience.
const SALIENCE_FLOOR: f64 = 0.5;
const MAX_STATEMENT_CHARS: usize = 300;
const CRITERIA: [&str; 4] =
    ["Task Response", "Coherence and Cohesion", "Lexical Resource", "Grammatical Range and Accuracy"];

/// Attempts that count as practice, whatever the activity.
const COMPLETED: &str = "status = 'completed' AND mode != 'memorize'";
/// `?1` = window start, `?2` = window end (RFC3339, compared as instants).
const IN_WINDOW: &str = "julianday(ielts_attempt_time(completed_at)) BETWEEN julianday(?1) AND julianday(?2)";

/// `(value, n, statement)` of one measurement.
type Reading = (f64, usize, String);

pub struct DimensionSpec {
    pub key: &'static str,
    /// `None` is a global dimension, present in every activity's profile.
    pub activity: Option<Activity>,
    pub reference: f64,
    pub scale: f64,
    pub min_n: u32,
    measure: fn(&Connection, DateTime<Utc>) -> DbResult<Option<Reading>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredDimension {
    pub key: &'static str,
    pub activity: Option<Activity>,
    pub value: f64,
    pub n: u32,
    pub salience: f64,
    pub statement: String,
}

/// The closed catalog. A model cannot add to it.
pub const DIMENSION_CATALOG: &[DimensionSpec] = &[
    DimensionSpec { key: "reading.pace", activity: Some(Activity::Reading), reference: 90.0, scale: 30.0, min_n: 20, measure: reading_pace },
    DimensionSpec { key: "reading.answer_change_share", activity: Some(Activity::Reading), reference: 0.0, scale: 0.4, min_n: 20, measure: reading_answer_change_share },
    DimensionSpec { key: "reading.unanswered_share", activity: Some(Activity::Reading), reference: 0.0, scale: 0.2, min_n: 3, measure: reading_unanswered_share },
    DimensionSpec { key: "writing.weakest_criterion", activity: Some(Activity::Writing), reference: 0.0, scale: 1.0, min_n: 3, measure: writing_weakest_criterion },
    DimensionSpec { key: "vocabulary.overdue_share", activity: Some(Activity::Vocabulary), reference: 0.0, scale: 0.4, min_n: 20, measure: vocabulary_overdue_share },
    DimensionSpec { key: "practice.active_days_14d", activity: None, reference: 14.0, scale: 14.0, min_n: 14, measure: practice_active_days },
    DimensionSpec { key: "coach.feedback_pattern", activity: None, reference: 0.0, scale: 0.5, min_n: 3, measure: coach_feedback_pattern },
    DimensionSpec { key: "reading.redo_fix_share", activity: Some(Activity::Reading), reference: 0.0, scale: 0.6, min_n: 5, measure: reading_redo_share },
    DimensionSpec { key: "vocabulary.chronic_misses", activity: Some(Activity::Vocabulary), reference: 0.0, scale: 0.3, min_n: 20, measure: chronic_vocabulary_misses },
    DimensionSpec { key: "vocabulary.profile", activity: None, reference: 0.0, scale: 0.2, min_n: 20, measure: vocabulary_profile },
];

/// Every catalog dimension with enough evidence, by key. No salience filter.
pub fn measure_dimensions_at(conn: &Connection, now: DateTime<Utc>) -> DbResult<Vec<MeasuredDimension>> {
    let mut out = measure_specs(conn, DIMENSION_CATALOG.iter(), now)?;
    out.sort_by(|a, b| a.key.cmp(b.key));
    Ok(out)
}

/// The prompt-sized subset for one activity: its own and the global dimensions,
/// salient ones only, most deviating first (ties by key), at most `max`.
pub fn salient_dimensions_for_activity(
    conn: &Connection,
    activity: Activity,
    now: DateTime<Utc>,
    max: usize,
) -> DbResult<Vec<ProfileStatement>> {
    let specs = DIMENSION_CATALOG.iter().filter(|s| s.activity.is_none_or(|own| own == activity));
    let mut found = measure_specs(conn, specs, now)?;
    found.retain(|dimension| dimension.salience >= SALIENCE_FLOOR - 1e-9);
    found.sort_by(|a, b| b.salience.total_cmp(&a.salience).then_with(|| a.key.cmp(b.key)));
    found.truncate(max);
    Ok(found
        .into_iter()
        .map(|d| ProfileStatement { id: format!("dim:{}", d.key), statement: d.statement })
        .collect())
}

fn measure_specs<'a>(
    conn: &Connection,
    specs: impl Iterator<Item = &'a DimensionSpec>,
    now: DateTime<Utc>,
) -> DbResult<Vec<MeasuredDimension>> {
    let mut out = Vec::new();
    for spec in specs {
        let Some((value, n, statement)) = (spec.measure)(conn, now)? else { continue };
        let n = u32::try_from(n).unwrap_or(u32::MAX);
        if n < spec.min_n {
            continue;
        }
        let salience = ((value - spec.reference).abs() / spec.scale).min(1.0);
        out.push(MeasuredDimension { key: spec.key, activity: spec.activity, value, n, salience, statement });
    }
    Ok(out)
}

// ---- shared plumbing -------------------------------------------------------

/// `[now - days, now]` as RFC3339.
fn window(now: DateTime<Utc>, days: i64) -> (String, String) {
    ((now - Duration::days(days)).to_rfc3339(), now.to_rfc3339())
}

fn collect<T, P: Params>(
    conn: &Connection,
    sql: &str,
    params: P,
    map: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> DbResult<Vec<T>> {
    let mut query = conn.prepare(sql)?;
    let rows = query.query_map(params, map)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Column `index` as text, or `None` for NULL and every non-text type.
fn text(row: &Row, index: usize) -> rusqlite::Result<Option<String>> {
    Ok(row.get_ref(index)?.as_str().ok().map(str::to_owned))
}

/// Column `index` as a number, or `None` for NULL and every non-numeric type.
fn number(row: &Row, index: usize) -> rusqlite::Result<Option<f64>> {
    Ok(match row.get_ref(index)? {
        ValueRef::Integer(value) => Some(value as f64),
        ValueRef::Real(value) => Some(value),
        _ => None,
    })
}

fn is_given(answer_json: &str) -> bool {
    serde_json::from_str::<Value>(answer_json).is_ok_and(|value| answer_value_is_given(&value))
}

fn percent(share: f64) -> i64 {
    (share * 100.0).round() as i64
}

/// A measurement whose statement is safe and short enough for a prompt.
fn measured(value: f64, n: usize, statement: String) -> Option<Reading> {
    let statement = statement.trim().to_owned();
    let fits = statement.chars().count() <= MAX_STATEMENT_CHARS && is_safe_for_prompt(&statement);
    fits.then_some((value, n, statement))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 { values[mid] } else { (values[mid - 1] + values[mid]) / 2.0 }
}

// ---- reading ---------------------------------------------------------------

struct AnswerRow {
    attempt: String,
    answered: bool,
    changed: bool,
    visited: bool,
    elapsed_ms: i64,
}

fn reading_rows(conn: &Connection, now: DateTime<Utc>) -> DbResult<Vec<AnswerRow>> {
    let (from, to) = window(now, WINDOW_DAYS);
    collect(
        conn,
        &format!(
            "SELECT attempt_id, answer_json, change_count, visit_count, elapsed_ms
               FROM attempt_answers JOIN attempts ON attempts.id = attempt_answers.attempt_id
              WHERE activity = 'reading' AND {COMPLETED} AND {IN_WINDOW}"
        ),
        params![from, to],
        |row| {
            Ok(AnswerRow {
                attempt: row.get(0)?,
                answered: text(row, 1)?.is_some_and(|answer| is_given(&answer)),
                changed: number(row, 2)?.unwrap_or(0.0) > 0.0,
                visited: number(row, 3)?.unwrap_or(0.0) > 0.0,
                elapsed_ms: number(row, 4)?.unwrap_or(0.0) as i64,
            })
        },
    )
}

fn reading_pace(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let rows = reading_rows(conn, now)?;
    let timed: Vec<&AnswerRow> = rows.iter().filter(|r| r.answered && r.elapsed_ms > 0).collect();
    let attempts: HashSet<&str> = timed.iter().map(|r| r.attempt.as_str()).collect();
    if attempts.len() < 2 {
        return Ok(None);
    }
    let seconds = median(timed.iter().map(|r| r.elapsed_ms as f64 / 1000.0).collect()).round();
    Ok(measured(seconds, timed.len(), format!("Reading pace: median {seconds}s per answered question.")))
}

fn reading_answer_change_share(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let rows = reading_rows(conn, now)?;
    // Some pages submit an empty timeline (no visits at all): those attempts
    // say nothing about changes, so only attempts with a timeline count.
    let timeline: HashSet<&str> = rows.iter().filter(|r| r.visited).map(|r| r.attempt.as_str()).collect();
    let answered: Vec<&AnswerRow> = rows.iter().filter(|r| r.answered && timeline.contains(r.attempt.as_str())).collect();
    if answered.is_empty() {
        return Ok(None);
    }
    let share = answered.iter().filter(|r| r.changed).count() as f64 / answered.len() as f64;
    let text = format!("Reading answer changes: {}% of answered questions changed before submitting.", percent(share));
    Ok(measured(share, answered.len(), text))
}

/// Blank rows over answer rows (a weighted multi-select is still one row);
/// `n` is the attempts that have rows.
fn reading_unanswered_share(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let rows = reading_rows(conn, now)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let attempts: HashSet<&str> = rows.iter().map(|r| r.attempt.as_str()).collect();
    let share = rows.iter().filter(|r| !r.answered).count() as f64 / rows.len() as f64;
    Ok(measured(share, attempts.len(), format!("Reading unanswered: {}% of questions.", percent(share))))
}

// ---- writing ---------------------------------------------------------------

const EVALUATION_COMPLETED: &str = "user_id = 'local' AND event_type = 'writing_evaluation_completed'
    AND attempt_id IS NOT NULL AND json_valid(payload_json) AND json_extract(payload_json,'$.status') = 'completed'";

/// The four criterion scores of each attempt's canonical evaluation, when completed in the window.
/// Ledger-only imports fall back to their latest completion event.
fn latest_evaluation_scores(conn: &Connection, now: DateTime<Utc>) -> DbResult<Vec<[f64; 4]>> {
    let (from, to) = window(now, WINDOW_DAYS);
    let rows = collect(
        conn,
        &format!(
            "WITH scores AS (
                 SELECT payload_json,
                        COALESCE(NULLIF(trim(json_extract(payload_json,'$.providerId')), ''), (
                            SELECT {EVALUATION_PROVIDER_SQL} FROM writing_evaluations e
                            WHERE e.id=json_extract(ev.payload_json,'$.evaluationId') AND e.attempt_id=ev.attempt_id
                        )) AS provider,
                        ROW_NUMBER() OVER (
                            PARTITION BY attempt_id ORDER BY julianday(occurred_at) DESC, id DESC
                        ) AS rank
                   FROM learning_events ev
                  WHERE {EVALUATION_COMPLETED}
                    AND julianday(occurred_at) BETWEEN julianday(?1) AND julianday(?2)
                    AND COALESCE((
                        SELECT id IS json_extract(ev.payload_json,'$.evaluationId')
                          FROM writing_evaluations
                         WHERE attempt_id = ev.attempt_id
                         ORDER BY {LATEST_EVALUATION_ORDER}
                         LIMIT 1
                    ), 1)
             )
             SELECT json_extract(payload_json,'$.score.taskResponse'), json_extract(payload_json,'$.score.coherence'),
                    json_extract(payload_json,'$.score.lexical'), json_extract(payload_json,'$.score.grammar')
               FROM scores WHERE rank = 1 AND lower(trim(COALESCE(provider, ''))) <> ?3"
        ),
        // Filter only after selecting the current evaluation. An offline
        // retry must not bring a superseded model score back into the sample.
        params![from, to, DETERMINISTIC_PROVIDER_ID],
        |row| {
            let scores = [number(row, 0)?, number(row, 1)?, number(row, 2)?, number(row, 3)?];
            Ok(scores.iter().all(Option::is_some).then(|| scores.map(Option::unwrap_or_default)))
        },
    )?;
    Ok(rows.into_iter().flatten().collect())
}

fn writing_weakest_criterion(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let rows = latest_evaluation_scores(conn, now)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let means: Vec<f64> = (0..4).map(|i| rows.iter().map(|r| r[i]).sum::<f64>() / rows.len() as f64).collect();
    let lowest = (1..4).fold(0, |best, i| if means[i] < means[best] { i } else { best });
    let gap = (means.iter().sum::<f64>() - means[lowest]) / 3.0 - means[lowest];
    let text = format!("Recent writing evaluations: {} averages {gap:.1} band below the other three.", CRITERIA[lowest]);
    Ok(measured(gap, rows.len(), text))
}

// ---- vocabulary ------------------------------------------------------------

/// Share of reviewed words whose due time has passed.
fn vocabulary_overdue_share(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let (overdue, total): (u32, u32) = conn.query_row(
        "SELECT COUNT(CASE WHEN julianday(due_at) < julianday(?1) THEN 1 END), COUNT(*)
           FROM vocabulary_memory
          WHERE julianday(last_reviewed_at) <= julianday(?1) AND julianday(due_at) IS NOT NULL",
        [now.to_rfc3339()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if total == 0 {
        return Ok(None);
    }
    let share = f64::from(overdue) / f64::from(total);
    let text = format!("Vocabulary: {}% of reviewed words are due for review.", percent(share));
    Ok(measured(share, total as usize, text))
}

// ---- practice cadence ------------------------------------------------------

/// Active local days among the last 14. `n` is the days since the first
/// practice, so a newcomer has no cadence while a learner who stopped reports
/// 0 days, the strongest deviation.
fn practice_active_days(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let epoch = DateTime::<Utc>::UNIX_EPOCH.to_rfc3339();
    let Some(first) = practice_times(conn, &epoch, &now.to_rfc3339(), 1)?.first().copied() else {
        return Ok(None);
    };
    let (from, to) = window(now, CADENCE_DAYS as i64 + 1);
    let active: HashSet<String> = practice_times(conn, &from, &to, i64::MAX)?.iter().map(local_day_of).collect();
    let today = now.with_timezone(&Local).date_naive();
    let days = (0..CADENCE_DAYS)
        .filter_map(|back| today.checked_sub_days(Days::new(back)))
        .filter(|day| active.contains(&day.format("%Y-%m-%d").to_string()))
        .count();
    let history_days = (now - first).num_days().max(0) as usize;
    Ok(measured(days as f64, history_days, format!("Practice: active on {days} of the last {CADENCE_DAYS} days.")))
}

fn coach_feedback_pattern(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let (from, to) = window(now, WINDOW_DAYS);
    let result = conn.query_row(
        "WITH ratings AS (
            SELECT coach_message_id AS message, feedback_kind AS kind FROM coach_feedback
            WHERE user_id='local' AND julianday(created_at) BETWEEN julianday(?1) AND julianday(?2)
            UNION
            SELECT parent_assistant_message_id, feedback_kind FROM coach_reask_links
            WHERE julianday(created_at) BETWEEN julianday(?1) AND julianday(?2)
         )
         SELECT kind, COUNT(*), (SELECT COUNT(DISTINCT message) FROM ratings)
         FROM ratings GROUP BY kind HAVING kind NOT IN ('thumbs_up','thumbs_down','style_correction')
         ORDER BY COUNT(*) DESC, kind LIMIT 1",
        params![from, to],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?, row.get::<_, u32>(2)?)),
    );
    let Some((kind, count, rated)) = rusqlite::OptionalExtension::optional(result)? else { return Ok(None) };
    let description = match kind.as_str() {
        "too_long" => "were marked too long",
        "too_short" => "were marked too short",
        "too_abstract" => "were marked too abstract",
        "need_example" => "received a request for an example",
        "need_step_by_step" => "received a request for step-by-step reasoning",
        "incorrect" => "were marked incorrect",
        "not_relevant" => "were marked irrelevant",
        "reask_same_question" => "were followed by a repeat question",
        _ => return Ok(None),
    };
    let share = f64::from(count) / f64::from(rated);
    Ok(measured(share, rated as usize, format!(
        "Coach feedback: {}% of rated answers {description}.", percent(share)
    )))
}

fn reading_redo_share(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let (from, to) = window(now, WINDOW_DAYS);
    use crate::attempts::time::TIMED_OBSERVATIONS;
    let (still_wrong, total): (u32, u32) = conn.query_row(
        &format!("SELECT COUNT(CASE WHEN observation_type='reading.repeat.still_wrong' THEN 1 END), COUNT(*)
         FROM {TIMED_OBSERVATIONS}
         WHERE user_id='local' AND observation_type IN ('reading.repeat.still_wrong','reading.repeat.corrected')
         AND julianday(observed_at) BETWEEN julianday(?1) AND julianday(?2)"),
        params![from, to],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if total == 0 {
        return Ok(None);
    }
    let share = f64::from(still_wrong) / f64::from(total);
    Ok(measured(share, total as usize, format!(
        "Reading redo: {}% of previously missed questions were still wrong on redo.", percent(share)
    )))
}

fn chronic_vocabulary_misses(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let rows = collect(
        conn,
        "WITH reviewed AS (
           SELECT item_id, lapses FROM vocabulary_memory
            WHERE julianday(last_reviewed_at) <= julianday(?1)
         )
         SELECT v.term, v.source_asset_id, reviewed.lapses>=3 AND EXISTS (
              SELECT 1 FROM learning_events e
               WHERE e.user_id='local' AND e.event_type='reading_question_outcome'
                 AND e.asset_id=v.source_asset_id
                 AND json_extract(e.payload_json,'$.isCorrect')=0
                 AND COALESCE(json_extract(e.payload_json,'$.answered'),1)=1
                 AND julianday(ielts_attempt_time(e.occurred_at)) <= julianday(?1)
            ) AS chronic
           FROM reviewed JOIN vocabulary_items v ON v.id=reviewed.item_id
          ORDER BY reviewed.lapses DESC, v.normalized_term, v.id",
        [now.to_rfc3339()],
        |row| Ok((row.get::<_, String>(0)?, text(row, 1)?, row.get::<_, Option<bool>>(2)?.unwrap_or(false))),
    )?;
    let matches: Vec<_> = rows.iter().filter(|(_, _, chronic)| *chronic).collect();
    let assets: HashSet<_> = matches.iter().take(5).filter_map(|(_, asset, _)| asset.as_deref()).collect();
    if assets.len() < 2 {
        return Ok(None);
    }
    let share = matches.len() as f64 / rows.len() as f64;
    let examples = matches.iter().map(|(term, _, _)| term.as_str())
        .filter(|term| term.chars().count() <= 40 && is_safe_for_prompt(term))
        .take(3).collect::<Vec<_>>().join(", ");
    let mut statement = format!("Vocabulary: {}% of reviewed words had repeated lapses and came from passages with reading errors.", percent(share));
    if !examples.is_empty() {
        statement.push_str(&format!(" Examples: {examples}."));
    }
    Ok(measured(share, rows.len(), statement))
}

// ---- vocabulary profile ----------------------------------------------------

const PROFILE_WORDS: usize = 5;
const PROFILE_SOURCE_CHARS: usize = 14;
const PROFILE_TERM_CHARS: usize = 40;

/// The learner's vocabulary in one line: counts, weakest dimensions, hard words.
/// `n` is the learned words; the value is the share of them that are weak.
fn vocabulary_profile(conn: &Connection, now: DateTime<Utc>) -> DbResult<Option<Reading>> {
    let projection = vocabulary_projection(conn, now.timestamp_millis())?;
    if projection.learned == 0 {
        return Ok(None);
    }
    let share = f64::from(projection.weak) / f64::from(projection.learned);
    Ok(measured(share, projection.learned as usize, profile_statement(&projection)))
}

fn profile_statement(p: &VocabularyProjection) -> String {
    let mut statement = format!("词汇：已学 {}·掌握 {}·难词 {}", p.learned, p.mastered, p.weak);
    let weakest = weakest_dimensions(p);
    if !weakest.is_empty() {
        statement.push_str(&format!("；薄弱维度：{}", weakest.join("、")));
    }
    let mut separator = "；难词：";
    for note in p.weak_words.iter().filter_map(word_note).take(PROFILE_WORDS) {
        if statement.chars().count() + separator.chars().count() + note.chars().count() >= MAX_STATEMENT_CHARS {
            break;
        }
        statement.push_str(separator);
        statement.push_str(&note);
        separator = "、";
    }
    statement
}

fn weakest_dimensions(p: &VocabularyProjection) -> Vec<String> {
    let listed = p.dimensions.iter().filter(|stat| p.weakest.contains(&stat.label));
    listed
        .map(|stat| {
            if stat.error_rate > 0.0 {
                format!("{}(错误率 {}%)", stat.label, percent(stat.error_rate))
            } else {
                stat.label.clone()
            }
        })
        .collect()
}

/// `term(topic·level·source)`, or `None` when the term may not enter a prompt.
fn word_note(word: &TermState) -> Option<String> {
    let term = word.term.as_str();
    if term.chars().count() > PROFILE_TERM_CHARS || !is_safe_for_prompt(term) {
        return None;
    }
    let details: Vec<String> = word_details(word).into_iter().filter(|part| is_safe_for_prompt(part)).collect();
    if details.is_empty() {
        return Some(term.to_owned());
    }
    Some(format!("{term}({})", details.join("·")))
}

fn word_details(word: &TermState) -> Vec<String> {
    let topic = word.labels.iter().find_map(|label| label.strip_prefix("话题·"));
    let level = word.labels.iter().find(|label| label.starts_with('L')).and_then(|label| label.split(' ').next());
    let source = word.sources.first().map(|hit| match &hit.label {
        Some(label) => label.chars().take(PROFILE_SOURCE_CHARS).collect::<String>(),
        None => source_kind_name(&hit.kind).to_owned(),
    });
    [topic.map(str::to_owned), level.map(str::to_owned), source].into_iter().flatten().collect()
}

fn source_kind_name(kind: &str) -> &'static str {
    match kind {
        "reading" => "阅读",
        "listening" => "听力",
        "writing" => "写作",
        _ => "练习",
    }
}
