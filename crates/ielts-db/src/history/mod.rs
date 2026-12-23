//! Unified history query, export, and detail loading (Phase 4).

mod metrics;
pub use metrics::{widget_metrics, WidgetQuery};

use std::io::Write;
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, ToSql};

use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, ScoreScale, WritingTaskType};
use ielts_domain::dto::{
    ExportHistoryResult, HistoryDetailResponse, HistoryExportFormat,
    ListHistoryPage, ListHistoryQuery, WritingCriterionScores,
    WritingScoreV4, WritingHistoryLatestScore, WritingHistoryStatistics,
    WritingHistoryStatisticsQuery, WritingHistoryStatisticsRange,
};
use ielts_domain::{history_item_from_attempt, AttemptRecord, HistoryListItemVm};

use crate::attempts::time::{timed_attempts, timed_suites, TIMED_ATTEMPTS};
use crate::attempts::{parse_writing_task_type, writing_task_type_str};
use crate::modes::suite::{suite_attempt_id, suite_parts};
use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};
use crate::writing::evaluation::{
    is_writing_estimate, DETERMINISTIC_PROVIDER_ID, EVALUATION_PROVIDER_SQL, LATEST_EVALUATION_ORDER,
};

/// The most attempts one bulk delete may name. A selection is a screenful, not
/// a table.
pub const HISTORY_DELETE_MAX_IDS: usize = 200;

const RETAINABLE_TERMINAL_STATUS_SQL: &str =
    "lower(status) IN ('completed', 'cancelled', 'failed', 'interrupted')";

/// The same, over whole papers: a suite also counts while it is under way.
const RECORD_STATUS_SQL: &str = "(lower(status) IN ('completed','cancelled','failed','interrupted') OR (mode='suite' AND status='active' AND id=suite_id))";

#[derive(Debug, Clone, Default)]
struct HistoryFilter {
    activity: Option<Activity>,
    search: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    min_score: Option<f64>,
    max_score: Option<f64>,
    score_scale: Option<ScoreScale>,
    task_type: Option<WritingTaskType>,
}

impl From<&ListHistoryQuery> for HistoryFilter {
    fn from(q: &ListHistoryQuery) -> Self {
        Self {
            activity: q.activity,
            search: q
                .search
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            start_date: q.start_date.clone().filter(|s| !s.is_empty()),
            end_date: q.end_date.clone().filter(|s| !s.is_empty()),
            min_score: q.min_score,
            max_score: q.max_score,
            score_scale: q.score_scale,
            task_type: q.task_type,
        }
    }
}

/// Keep imported offsets until conversion. SQLite then sees a wall clock
/// with no offset, so date() and strftime() agree even at a DST boundary.
/// Older date-only rows already name a calendar day, with no instant to move.
fn register_history_clock<Tz: TimeZone + Send + 'static>(conn: &Connection, zone: Tz) -> DbResult<()> {
    use rusqlite::functions::FunctionFlags;
    conn.create_scalar_function(
        "ielts_history_time", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        move |ctx| Ok(ctx.get::<Option<String>>(0)?.and_then(|stamp| {
            let stamp = stamp.trim();
            if stamp.len() == 10 {
                return NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok().map(|date| date.to_string());
            }
            let at = crate::local_day::practice_instant_in(stamp, &zone)?;
            Some(at.with_timezone(&zone).naive_local().format("%Y-%m-%d %H:%M").to_string())
        })),
    )?;
    Ok(())
}

fn build_where(filter: &HistoryFilter) -> DbResult<(String, Vec<Box<dyn ToSql>>)> {
    let mut clauses: Vec<String> = Vec::new();
    let mut binds: Vec<Box<dyn ToSql>> = Vec::new();

    // Memorize attempts are temporary read-only sessions; never list in normal history.
    clauses.push("mode != 'memorize'".into());
    // History is terminal work only. `submitted` and `reviewing` are still
    // recoverable workflow state, not a learner-visible historical result.
    clauses.push(RETAINABLE_TERMINAL_STATUS_SQL.into());

    if let Some(activity) = filter.activity {
        clauses.push("activity = ?".into());
        binds.push(Box::new(activity_str(activity).to_string()));
    }
    if let Some(start) = &filter.start_date {
        clauses.push("date(ielts_history_time(COALESCE(submitted_at, started_at))) >= date(?)".into());
        binds.push(Box::new(start.clone()));
    }
    if let Some(end) = &filter.end_date {
        clauses.push("date(ielts_history_time(COALESCE(submitted_at, started_at))) < date(?, '+1 day')".into());
        binds.push(Box::new(end.clone()));
    }
    if let Some(scale) = resolve_score_filter_scale(filter)? {
        clauses.push("score_scale = ?".into());
        binds.push(Box::new(score_scale_str(scale).to_string()));
    }
    if let Some(min) = filter.min_score {
        clauses.push("score_value IS NOT NULL AND score_value >= ?".into());
        binds.push(Box::new(min));
    }
    if let Some(max) = filter.max_score {
        clauses.push("score_value IS NOT NULL AND score_value <= ?".into());
        binds.push(Box::new(max));
    }
    if let Some(task_type) = filter.task_type {
        clauses.push("activity = 'writing'".into());
        clauses.push("task_type = ?".into());
        binds.push(Box::new(writing_task_type_str(task_type).to_string()));
    }
    if let Some(search) = &filter.search {
        clauses.push(
            "(IFNULL(title_snapshot,'') LIKE ? OR IFNULL(prompt_snapshot,'') LIKE ? OR IFNULL(content_text,'') LIKE ? OR id LIKE ?)"
                .into(),
        );
        let like = format!("%{search}%");
        binds.push(Box::new(like.clone()));
        binds.push(Box::new(like.clone()));
        binds.push(Box::new(like.clone()));
        binds.push(Box::new(like));
    }

    let sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    Ok((sql, binds))
}

/// Score values are only meaningful alongside their unit. Keep compatible
/// single-activity callers working by deriving the only valid scale there, but
/// never guess when Reading and Writing are mixed.
fn resolve_score_filter_scale(filter: &HistoryFilter) -> DbResult<Option<ScoreScale>> {
    if filter.min_score.is_none() && filter.max_score.is_none() {
        return Ok(None);
    }

    let activity_scale = filter.activity.map(score_scale_for_activity);
    let scale = match (filter.score_scale, activity_scale) {
        (Some(requested), Some(activity)) if requested != activity => {
            return Err(DbError::Message(
                "history score scale does not match the requested activity".into(),
            ));
        }
        (Some(requested), _) => requested,
        (None, Some(activity)) => activity,
        (None, None) => {
            return Err(DbError::Message(
                "history score range requires scoreScale for mixed activities".into(),
            ));
        }
    };

    validate_score_range(filter.min_score, filter.max_score, scale)?;
    Ok(Some(scale))
}

fn score_scale_for_activity(activity: Activity) -> ScoreScale {
    match activity {
        Activity::Reading | Activity::Listening | Activity::Vocabulary => ScoreScale::Ratio,
        Activity::Writing => ScoreScale::Band9,
    }
}

fn score_scale_str(scale: ScoreScale) -> &'static str {
    match scale {
        ScoreScale::Ratio => "ratio",
        ScoreScale::Band9 => "band9",
    }
}

fn validate_score_range(min: Option<f64>, max: Option<f64>, scale: ScoreScale) -> DbResult<()> {
    if let (Some(min), Some(max)) = (min, max) {
        if min > max {
            return Err(DbError::Message(
                "history minimum score cannot exceed maximum score".into(),
            ));
        }
    }

    let (lower, upper, label) = match scale {
        ScoreScale::Ratio => (0.0, 1.0, "ratio"),
        ScoreScale::Band9 => (0.0, 9.0, "band9"),
    };
    for value in [min, max].into_iter().flatten() {
        if !value.is_finite() || value < lower || value > upper {
            return Err(DbError::Message(format!(
                "history {label} score must be between {lower} and {upper}"
            )));
        }
    }
    Ok(())
}

/// Normal pages stay bounded. Exports use an independent SQLite cursor.
const LIST_HISTORY_UI_MAX: u32 = 200;
const HISTORY_ORDER: &str = "ORDER BY julianday(COALESCE(h.submitted_at, h.started_at)) DESC, h.id DESC";

/// UI-facing list: hard-caps `limit` at 200 so normal pages stay bounded.
pub fn list_history(conn: &Connection, query: &ListHistoryQuery) -> DbResult<ListHistoryPage> {
    list_history_projection(conn, query, false)
}

/// The learner sees one completed paper. Statistics still read canonical
/// attempts through list_history, so grouping creates no new learning fact.
pub fn list_history_records(conn: &Connection, query: &ListHistoryQuery) -> DbResult<ListHistoryPage> {
    list_history_projection(conn, query, true)
}

/// Count and select with the same filters, grouping and SQLite read snapshot.
fn history_selection(
    conn: &Connection,
    filter: &HistoryFilter,
    grouped: bool,
) -> DbResult<(String, Vec<Box<dyn ToSql>>, u32)> {
    if filter.start_date.is_some() || filter.end_date.is_some() {
        register_history_clock(conn, Local)?;
    }
    let (mut where_sql, binds) = build_where(filter)?;
    if grouped { where_sql = where_sql.replace(RETAINABLE_TERMINAL_STATUS_SQL, RECORD_STATUS_SQL); }
    let source = if grouped { HISTORY_RECORDS_SOURCE } else { TIMED_ATTEMPTS };
    let count_sql = format!("SELECT COUNT(*) FROM {source} {where_sql}");
    let count = conn.query_row(&count_sql, params_from_iter(binds.iter().map(|b| b.as_ref())), |r| r.get(0))?;
    Ok((where_sql, binds, count))
}

fn list_history_projection(conn: &Connection, query: &ListHistoryQuery, grouped: bool) -> DbResult<ListHistoryPage> {
    let _read = conn.is_autocommit().then(|| conn.unchecked_transaction()).transpose()?;
    let (where_sql, binds, total) = history_selection(conn, &HistoryFilter::from(query), grouped)?;
    let limit = query.limit.clamp(1, LIST_HISTORY_UI_MAX);
    let offset = query.offset;

    let mut all_binds = binds;
    all_binds.push(Box::new(limit as i64));
    all_binds.push(Box::new(offset as i64));
    let tail = format!("{where_sql} {HISTORY_ORDER} LIMIT ? OFFSET ?");
    let items = select_items(conn, grouped, &tail, params_from_iter(all_binds.iter().map(|b| b.as_ref())))?
        .into_iter()
        .map(|(item, _)| item)
        .collect();

    let next = offset.saturating_add(limit);
    let next_cursor = (next < total).then(|| next.to_string());
    // The LAN reader has no export command. Track commits by this shared
    // connection and by other connections so it can reject mixed pages.
    static INSTANCE: std::sync::OnceLock<uuid::Uuid> = std::sync::OnceLock::new();
    let host = INSTANCE.get_or_init(uuid::Uuid::new_v4);
    let version: i64 = conn.query_row("PRAGMA data_version", [], |r| r.get(0))?;
    let snapshot_version = Some(format!("{host}:{version}:{}", conn.total_changes()));

    Ok(ListHistoryPage {
        items,
        total,
        limit,
        offset,
        next_cursor,
        snapshot_version,
    })
}

/// List rows with the instant each was first saved. They never carry the
/// essay/prompt bodies (no list consumer reads them; search still filters on
/// them in `tail`). Suite rows take their progress and elapsed time straight
/// from reading_suites, no per-row load.
fn select_items(
    conn: &Connection,
    grouped: bool,
    tail: &str,
    values: impl rusqlite::Params,
) -> DbResult<Vec<(HistoryListItemVm, String)>> {
    let mut items = Vec::new();
    visit_items(conn, grouped, tail, values, |item, started_at| {
        items.push((item, started_at));
        Ok(())
    })?;
    Ok(items)
}

fn visit_items(
    conn: &Connection,
    grouped: bool,
    tail: &str,
    values: impl rusqlite::Params,
    mut visit: impl FnMut(HistoryListItemVm, String) -> DbResult<()>,
) -> DbResult<()> {
    let (source, progress_sql, elapsed_sql) = if grouped {
        (HISTORY_RECORDS_SOURCE, SUITE_PROGRESS_SQL, SUITE_ELAPSED_SQL)
    } else {
        (TIMED_ATTEMPTS, "NULL", "NULL")
    };
    let estimate = writing_estimate_sql();
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id, h.activity, h.asset_id, h.mode, h.suite_id, h.status, h.started_at, h.submitted_at,
                h.completed_at, h.duration_ms, h.score_value, h.score_scale, h.correct_count,
                h.question_count, h.title_snapshot, NULL, NULL, h.schema_version, h.task_type,
                {progress_sql}, {elapsed_sql}, {estimate}
         FROM {source} h {tail}"
    ))?;
    let rows = stmt.query_map(values, |row| {
        Ok((map_attempt_row(row)?, row.get::<_, Option<u32>>(19)?,
            row.get::<_, Option<u64>>(20)?, row.get::<_, bool>(21)?))
    })?;
    for row in rows {
        let (attempt, progress, elapsed_ms, estimate) = row?;
        let mut item = history_item_from_attempt(&attempt);
        item.score_estimate = estimate.then_some(true);
        item.suite_progress = progress;
        item.duration_ms = elapsed_ms.unwrap_or(item.duration_ms);
        visit(item, attempt.started_at)?;
    }
    Ok(())
}

/// For an attempt aliased as h, match the evaluation shown on its result page.
/// Missing legacy providers stay eligible for historical statistics.
pub(crate) fn writing_estimate_sql() -> String {
    format!(
        "CASE WHEN h.activity='writing' AND h.score_value IS NOT NULL THEN COALESCE((
             SELECT lower(trim({EVALUATION_PROVIDER_SQL}))='{DETERMINISTIC_PROVIDER_ID}'
             FROM writing_evaluations e WHERE e.attempt_id=h.id
             ORDER BY {LATEST_EVALUATION_ORDER} LIMIT 1
         ), 0) ELSE 0 END"
    )
}

/// What the records list shows as handed in within `[from, to)`, one row per
/// paper, with the instant each was first saved.
pub(crate) fn finished_between(conn: &Connection, from: &str, to: &str) -> DbResult<Vec<(HistoryListItemVm, String)>> {
    let tail = format!(
        "WHERE mode != 'memorize' AND {RECORD_STATUS_SQL}
         AND julianday(submitted_at) >= julianday(?1) AND julianday(submitted_at) < julianday(?2)"
    );
    select_items(conn, true, &tail, [from, to])
}

/// Suite-row columns of the list query: submitted passages and workflow time.
const SUITE_PROGRESS_SQL: &str = "CASE WHEN h.suite_id = h.id THEN (
    SELECT COUNT(*) FROM reading_suite_items i WHERE i.suite_id = h.id AND i.status = 'submitted') END";
const SUITE_ELAPSED_SQL: &str = "CASE WHEN h.suite_id = h.id THEN (
    SELECT CASE WHEN json_valid(s.workflow_json) THEN json_extract(s.workflow_json, '$.elapsedMs') END FROM reading_suites s WHERE s.id = h.id) END";

/// Subject of the suite row aliased as s, taken from its papers. A suite
/// without items predates listening suites, so it is a reading one.
macro_rules! suite_activity_sql {
    () => {
        "COALESCE((SELECT pa.activity FROM reading_suite_items i JOIN practice_assets pa ON pa.id=i.asset_id
          WHERE i.suite_id=s.id ORDER BY i.item_index LIMIT 1),'reading')"
    };
}

/// A suite is scored once every one of its items has a completed attempt.
const HISTORY_RECORDS_SOURCE: &str = concat!("(
 SELECT a.id, a.activity, a.asset_id, a.mode, a.suite_id, a.status, a.started_at,
   a.submitted_at, a.completed_at, a.duration_ms, a.score_value, a.score_scale,
   a.correct_count, a.question_count, a.title_snapshot, a.prompt_snapshot,
   a.content_text, a.schema_version, a.task_type
 FROM ", timed_attempts!(), " a WHERE NOT EXISTS (SELECT 1 FROM reading_suites s WHERE s.id=a.suite_id)
 UNION ALL
 SELECT s.id, ", suite_activity_sql!(), ", NULL, 'suite', s.id, s.status, ielts_attempt_time(s.created_at),
   COALESCE(s.completed_at,ielts_attempt_time(s.updated_at)), s.completed_at,
   COALESCE(SUM(CASE WHEN a.status='completed' THEN a.duration_ms ELSE 0 END),0),
   CASE WHEN s.status='completed' AND COUNT(a.id)=(SELECT COUNT(*) FROM reading_suite_items i WHERE i.suite_id=s.id)
     AND SUM(a.question_count)>0 THEN SUM(a.correct_count)*1.0/SUM(a.question_count) END,
   'ratio', CASE WHEN s.status='completed' AND COUNT(a.id)=(SELECT COUNT(*) FROM reading_suite_items i WHERE i.suite_id=s.id)
     THEN SUM(a.correct_count) END,
   CASE WHEN s.status='completed' AND COUNT(a.id)=(SELECT COUNT(*) FROM reading_suite_items i WHERE i.suite_id=s.id)
     THEN SUM(a.question_count) END,
   CASE ", suite_activity_sql!(), " WHEN 'listening' THEN '听力套题 · ' ELSE '阅读套题 · ' END || COALESCE((SELECT GROUP_CONCAT(title,' / ') FROM (SELECT COALESCE(CASE WHEN i.status='submitted' THEN a.title_snapshot END, pa.title, i.asset_id) AS title
          FROM reading_suite_items i LEFT JOIN attempts a ON a.id=i.attempt_id
          LEFT JOIN practice_assets pa ON pa.id=i.asset_id WHERE i.suite_id=s.id ORDER BY i.item_index)),s.id),
   NULL, NULL, 1, NULL
 FROM ", timed_suites!(), " s LEFT JOIN attempts a ON a.suite_id=s.id AND a.status='completed'
 GROUP BY s.id
)");

/// Completed practices per local day and activity, in the same grouped view
/// the history list shows (a finished suite is one practice). `start_day` and
/// `end_day` are inclusive `YYYY-MM-DD` local days; `None` leaves that side open.
pub fn history_activity_days(
    conn: &Connection,
    start_day: Option<&str>,
    end_day: Option<&str>,
) -> DbResult<Vec<HistoryActivityDay>> {
    register_history_clock(conn, Local)?;
    activity_days(conn, start_day, end_day)
}

fn activity_days(
    conn: &Connection,
    start_day: Option<&str>,
    end_day: Option<&str>,
) -> DbResult<Vec<HistoryActivityDay>> {
    let sql = format!(
        "SELECT day, activity, COUNT(*) FROM (
           SELECT date(ielts_history_time(submitted_at)) AS day, activity FROM {HISTORY_RECORDS_SOURCE}
           WHERE mode != 'memorize' AND lower(status) = 'completed' AND submitted_at IS NOT NULL
         )
         WHERE day IS NOT NULL AND (?1 IS NULL OR day >= ?1) AND (?2 IS NULL OR day <= ?2)
         GROUP BY day, activity ORDER BY day"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![start_day, end_day], |row| {
        Ok(HistoryActivityDay { day: row.get(0)?, activity: row.get(1)?, count: row.get(2)? })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryActivityDay {
    pub day: String,
    pub activity: String,
    pub count: u32,
}

pub fn get_history_detail(conn: &Connection, attempt_id: &str) -> DbResult<HistoryDetailResponse> {
    let mut attempt = load_attempt(conn, attempt_id)?;
    // Keep the underlying loader byte-faithful for archives and ledger replay.
    for stamp in [Some(&mut attempt.started_at), attempt.submitted_at.as_mut(), attempt.completed_at.as_mut()].into_iter().flatten() {
        crate::attempts::time::for_display(stamp);
    }
    let mut summary = history_item_from_attempt(&attempt);
    let submitted_asset_fingerprint = conn.query_row(
        "SELECT submitted_asset_fingerprint FROM attempts WHERE id = ?1",
        [attempt_id],
        |row| row.get(0),
    )?;
    let (evaluation, evaluation_provider) = if attempt.activity == Activity::Writing {
        crate::writing::load_evaluation_with_provider(conn, attempt_id)?
    } else {
        (None, None)
    };
    summary.score_estimate = (summary.score_value.is_some()
        && is_writing_estimate(evaluation_provider.as_deref())).then_some(true);
    let task_type = attempt
        .task_type
        .or_else(|| evaluation.as_ref().and_then(|result| result.task_type));
    let (chart_facts, chart_image) = if attempt.activity == Activity::Writing
        && task_type == Some(WritingTaskType::Task1)
    {
        conn.query_row(
            "SELECT chart_facts_snapshot, chart_image_snapshot FROM attempts WHERE id = ?1",
            [attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
    } else {
        (None, None)
    };
    let (analysis_signals, single_attempt_analysis) =
        crate::reading::analysis::analyze_reading_attempt(&attempt).unzip();
    Ok(HistoryDetailResponse {
        summary,
        attempt,
        submitted_asset_fingerprint,
        evaluation,
        evaluation_provider,
        chart_facts,
        chart_image: chart_image.map(|s| crate::charts::expand(conn,s)).transpose()?,
        analysis_signals,
        single_attempt_analysis,
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuestionStat {
    pub activity: String,
    pub kind: String,
    pub label: String,
    pub correct: u32,
    pub wrong: u32,
}

/// Count graded questions from completed practices. Canonical attempts contain
/// single passages and listening tests; a grouped reading paper is a history
/// projection and does not introduce another set of answers.
pub fn history_question_statistics(conn: &Connection) -> DbResult<Vec<HistoryQuestionStat>> {
    use crate::reading::analysis::{normalize_question_kind, question_kind_label};

    let mut stmt = conn.prepare(
        "SELECT a.activity, aa.question_kind,
                SUM(CASE WHEN aa.is_correct = 1 THEN 1 ELSE 0 END),
                SUM(CASE WHEN aa.is_correct = 0 THEN 1 ELSE 0 END)
           FROM attempts a
           JOIN attempt_answers aa ON aa.attempt_id = a.id
          WHERE a.activity IN ('reading', 'listening')
            AND a.status = 'completed' AND a.mode != 'memorize'
            AND aa.is_correct IN (0, 1)
          GROUP BY a.activity, aa.question_kind",
    )?;
    let records = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, u32>(2)?,
            row.get::<_, u32>(3)?,
        ))
    })?;
    let mut totals = std::collections::BTreeMap::new();
    for record in records {
        let (activity, stored_kind, correct, wrong) = record?;
        let kind = normalize_question_kind(stored_kind.as_deref());
        let label = match kind.as_str() {
            "map_labelling" => "地图标注".into(),
            "plan_labelling" => "平面图标注".into(),
            "completion" => "填空题".into(),
            "judgement" => "判断题".into(),
            "heading_match" => "标题匹配".into(),
            "paragraph_match" => "段落匹配".into(),
            _ => question_kind_label(&kind),
        };
        let stat = totals.entry((activity.clone(), kind.clone())).or_insert(HistoryQuestionStat {
            activity, kind, label, correct: 0, wrong: 0,
        });
        stat.correct += correct;
        stat.wrong += wrong;
    }
    Ok(totals.into_values().collect())
}

/// Aggregate the actual persisted evaluation rows. The prior Vue implementation
/// scanned a paged history list and returned a different shape than its own
/// page expected, so the four-criterion card could never render truthfully.
pub fn writing_history_statistics(
    conn: &Connection,
    query: &WritingHistoryStatisticsQuery,
) -> DbResult<WritingHistoryStatistics> {
    writing_history_statistics_at(conn, query, Local::now())
}

fn writing_history_statistics_at<Tz: TimeZone + Send + 'static>(
    conn: &Connection,
    query: &WritingHistoryStatisticsQuery,
    now: DateTime<Tz>,
) -> DbResult<WritingHistoryStatistics> {
    // Practice belongs to the submission, even if grading finishes next month.
    let mut today = None;
    let range_clause = match query.range {
        WritingHistoryStatisticsRange::All => "",
        WritingHistoryStatisticsRange::Monthly => {
            register_history_clock(conn, now.timezone())?;
            today = Some(now.date_naive().to_string());
            " AND date(ielts_history_time(COALESCE(a.submitted_at, a.started_at))) >= date(?1, 'start of month')
              AND date(ielts_history_time(COALESCE(a.submitted_at, a.started_at))) < date(?1, 'start of month', '+1 month')"
        }
        WritingHistoryStatisticsRange::Task1 => " AND a.task_type = 'task1'",
        WritingHistoryStatisticsRange::Task2 => " AND a.task_type = 'task2'",
    };
    let sql = format!(
        "WITH latest_evaluation AS (
            SELECT attempt_id, id,
                   ROW_NUMBER() OVER (
                       PARTITION BY attempt_id
                       ORDER BY {LATEST_EVALUATION_ORDER}
                   ) AS row_number
            FROM writing_evaluations
         )
         SELECT a.task_type,
                COALESCE(a.submitted_at, a.started_at),
                CASE WHEN json_valid(e.result_json) THEN json_extract(e.result_json, '$.score') END
         FROM attempts a
         INNER JOIN latest_evaluation
           ON latest_evaluation.attempt_id = a.id
          AND latest_evaluation.row_number = 1
         INNER JOIN writing_evaluations e ON e.id = latest_evaluation.id
         WHERE a.activity = 'writing'
           AND a.mode != 'memorize'
           AND lower(e.status) IN ('completed', 'degraded') AND e.result_json IS NOT NULL
           AND lower(trim(COALESCE({EVALUATION_PROVIDER_SQL}, ''))) <> '{DETERMINISTIC_PROVIDER_ID}'
           AND lower(a.status) IN ('completed', 'cancelled', 'failed', 'interrupted')
           AND a.task_type IS NOT NULL
           {range_clause}
         ORDER BY julianday(COALESCE(a.submitted_at, a.started_at)) DESC, a.id DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(today), |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;

    let mut total = WritingCriterionTotals::default();
    let mut latest = None;
    for row in rows {
        let (task_type, submitted_at, result_json) = row?;
        let Some(task_type) = WritingTaskType::parse_loose(&task_type) else {
            continue;
        };
        let Some(result_json) = result_json else { continue };
        let Ok(score) = serde_json::from_str::<WritingScoreV4>(&result_json) else {
            continue;
        };
        let criteria = WritingCriterionScores {
            task_response: score.task_response,
            coherence: score.coherence,
            lexical: score.lexical,
            grammar: score.grammar,
        };
        if !criteria_are_finite(&criteria) {
            continue;
        }
        if latest.is_none() {
            latest = Some(WritingHistoryLatestScore {
                task_type,
                submitted_at,
                score: criteria.clone(),
            });
        }
        total.add(&criteria);
    }

    Ok(WritingHistoryStatistics {
        count: total.count,
        latest,
        average: total.average(),
    })
}

#[derive(Default)]
struct WritingCriterionTotals {
    task_response: f64,
    coherence: f64,
    lexical: f64,
    grammar: f64,
    count: u32,
}

impl WritingCriterionTotals {
    fn add(&mut self, score: &WritingCriterionScores) {
        self.task_response += score.task_response;
        self.coherence += score.coherence;
        self.lexical += score.lexical;
        self.grammar += score.grammar;
        self.count += 1;
    }

    fn average(&self) -> Option<WritingCriterionScores> {
        let divisor = f64::from(self.count);
        (self.count > 0).then(|| WritingCriterionScores {
            task_response: self.task_response / divisor,
            coherence: self.coherence / divisor,
            lexical: self.lexical / divisor,
            grammar: self.grammar / divisor,
        })
    }
}

fn criteria_are_finite(score: &WritingCriterionScores) -> bool {
    [
        score.task_response,
        score.coherence,
        score.lexical,
        score.grammar,
    ]
    .into_iter()
    .all(f64::is_finite)
}

pub fn export_history(
    conn: &Connection,
    format: HistoryExportFormat,
    query: Option<&ListHistoryQuery>,
) -> DbResult<ExportHistoryResult> {
    let mut bytes = Vec::new();
    let mut report = write_history_export(conn, format, query, &mut bytes)?;
    report.body = String::from_utf8(bytes).map_err(|error| DbError::Message(error.to_string()))?;
    Ok(report)
}

/// Export every matching history record. Limit, cursor and offset belong to
/// the list UI. Keep one statement open and walk its rows exactly once, even
/// when a sync on another connection commits during a long file write.
/// The caller owns the destination, so the returned body is empty.
pub fn write_history_export(
    conn: &Connection,
    format: HistoryExportFormat,
    query: Option<&ListHistoryQuery>,
    mut out: impl Write,
) -> DbResult<ExportHistoryResult> {
    let _read = conn.is_autocommit().then(|| conn.unchecked_transaction()).transpose()?;
    let filter = query.map(HistoryFilter::from).unwrap_or_default();
    let (where_sql, binds, total) = history_selection(conn, &filter, true)?;
    let tail = format!("{where_sql} {HISTORY_ORDER}");
    match format {
        HistoryExportFormat::Csv => writeln!(out, "id,activity,task_type,title,status,mode,submitted_at,duration_ms,score_value,score_scale,score_display")?,
        HistoryExportFormat::Markdown => {
            writeln!(out, "# IELTS EVO History\n")?;
            writeln!(out, "| Activity | Task | Title | Score | Submitted | Duration |")?;
            writeln!(out, "|---|---|---|---|---|---|")?;
        }
        HistoryExportFormat::Json => write!(out, "[")?,
    }
    let mut record_count = 0u32;
    let values = params_from_iter(binds.iter().map(|b| b.as_ref()));
    visit_items(conn, true, &tail, values, |item, _| {
        match format {
            HistoryExportFormat::Csv => write_csv_row(&mut out, &item)?,
            HistoryExportFormat::Markdown => write_markdown_row(&mut out, &item)?,
            HistoryExportFormat::Json => {
                if record_count != 0 { write!(out, ",")?; }
                serde_json::to_writer(&mut out, &item)?;
            }
        }
        record_count += 1;
        Ok(())
    })?;
    if format == HistoryExportFormat::Json {
        write!(out, "]")?;
    }
    out.flush()?;
    if record_count != total {
        return Err(DbError::Message("history export did not cover the entire selection".into()));
    }
    Ok(ExportHistoryResult { format, body: String::new(), record_count, total, truncated: false })
}

pub fn delete_attempt(conn: &Connection, attempt_id: &str) -> DbResult<bool> {
    let suite: Option<String> = conn.query_row("SELECT s.id FROM reading_suites s LEFT JOIN attempts a ON a.suite_id=s.id WHERE (s.id=?1 OR a.id=?1) LIMIT 1", [attempt_id], |r| r.get(0)).optional()?;
    if let Some(id) = suite { return Ok(delete_history_attempts(conn, &[id])? > 0); }
    let tx = conn.unchecked_transaction()?;
    let deleted = delete_attempt_graph_in_transaction(&tx, attempt_id)?;
    if deleted {
        crate::learning_observations::learning_observations_rebuild_in_transaction(&tx)?;
    }
    tx.commit()?;
    Ok(deleted)
}

/// A terminal selection borrows the connection that resolved it. Keep the
/// writer locked until commit, including any pre-delete snapshot.
pub struct HistoryDeletion<'a> {
    conn: &'a Connection,
    attempts: Vec<String>,
    empty_suites: Vec<String>,
}

pub fn prepare_history_deletion<'a>(
    conn: &'a Connection,
    attempt_ids: &[String],
) -> DbResult<HistoryDeletion<'a>> {
    let (ids, suites) = expand_history_targets(conn, attempt_ids)?;
    let mut attempts = Vec::with_capacity(ids.len());
    for id in ids {
        if is_deletable_history_attempt(conn, &id)? {
            attempts.push(id);
        }
    }
    let mut empty_suites = Vec::new();
    for id in suites {
        if orphaned_suite_activity(conn, &id)?.is_some() {
            empty_suites.push(id);
        }
    }
    Ok(HistoryDeletion { conn, attempts, empty_suites })
}

impl HistoryDeletion<'_> {
    pub fn count(&self) -> u32 {
        (self.attempts.len() + self.empty_suites.len()) as u32
    }

    pub fn commit(self) -> DbResult<u32> {
        if self.count() == 0 {
            return Ok(0);
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut deleted = 0;
        for id in self.attempts {
            deleted += u32::from(delete_attempt_graph_in_transaction(&tx, &id)?);
        }
        if deleted > 0 {
            crate::learning_observations::learning_observations_rebuild_in_transaction(&tx)?;
        }
        // Non-empty suites disappear with their last attempt.
        for id in self.empty_suites {
            deleted += u32::from(delete_suite_if_orphaned(&tx, &id)?);
        }
        tx.commit()?;
        Ok(deleted)
    }
}

pub fn count_deletable_history_attempts(conn: &Connection, attempt_ids: &[String]) -> DbResult<u32> {
    Ok(prepare_history_deletion(conn, attempt_ids)?.count())
}

/// Delete a visible history selection atomically. A stale UI must never turn a
/// bulk operation into a half-deleted list. Explicitly selecting an ended
/// suite also selects its remaining drafts.
pub fn delete_history_attempts(conn: &Connection, attempt_ids: &[String]) -> DbResult<u32> {
    prepare_history_deletion(conn, attempt_ids)?.commit()
}

/// Expand a delete request into attempt ids plus the suite ids named directly.
fn expand_history_targets(conn: &Connection, ids: &[String]) -> DbResult<(Vec<String>, Vec<String>)> {
    let mut expanded = std::collections::BTreeSet::new();
    let mut suites = Vec::new();
    for id in normalized_history_ids(ids)? {
        let status: Option<String> = conn.query_row("SELECT status FROM reading_suites WHERE id=?1", [&id], |row| row.get(0)).optional()?;
        if let Some(status) = status {
            if status == "active" { return Err(DbError::Validation("进行中的套题不能从历史删除".into())); }
            suites.push(id.clone());
            let mut stmt = conn.prepare("SELECT id FROM attempts WHERE suite_id=?1")?;
            expanded.extend(stmt.query_map([&id], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?);
        } else {
            let suite: Option<(String,String)> = conn.query_row("SELECT s.id,s.status FROM attempts a JOIN reading_suites s ON s.id=a.suite_id WHERE a.id=?1", [&id], |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
            if let Some((suite_id,status)) = suite {
                if status == "active" { return Err(DbError::Validation("进行中的套题记录不能删除".into())); }
                let mut stmt = conn.prepare("SELECT id FROM attempts WHERE suite_id=?1")?;
                expanded.extend(stmt.query_map([suite_id], |r|r.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?);
            } else { expanded.insert(id); }
        }
    }
    Ok((expanded.into_iter().collect(), suites))
}

fn clearable_attempt_filter() -> String {
    // Keep the entire suite if any part would survive the clear. Otherwise
    // deleting a completed part would leave a submitted item with no result.
    let terminal = format!("mode != 'memorize' AND {RETAINABLE_TERMINAL_STATUS_SQL}");
    format!("{terminal} AND NOT EXISTS (
        SELECT 1 FROM reading_suites s WHERE s.id=attempts.suite_id
          AND (s.status='active' OR EXISTS (
              SELECT 1 FROM attempts part WHERE part.suite_id=s.id AND NOT ({terminal})
          ))
    )")
}

/// Single read-only pass for the overview and the confirmation. Hash the
/// exact IDs of the visible selection, never drafts or unrelated edits.
/// A local suite counts by passage, an online or empty suite by suite ID.
pub fn clearable_by_activity(
    conn: &Connection,
    online_owner: Option<&str>,
) -> DbResult<std::collections::BTreeMap<String, ClearScope>> {
    use sha2::{Digest, Sha256};
    let mut scopes = std::collections::BTreeMap::from(
        ["reading", "writing", "listening", "vocabulary", "all"]
            .map(|name| (name.to_owned(), (0u32, Sha256::new()))),
    );
    let mut add = |activity: &str, source: &str, id: &str| -> DbResult<()> {
        for name in [activity, "all"] {
            let Some((count, digest)) = scopes.get_mut(name) else { continue };
            serde_json::to_writer(digest, &(source, id))?;
            *count += 1;
        }
        Ok(())
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT activity, id FROM attempts WHERE {} ORDER BY id", clearable_attempt_filter()
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        add(&row.get::<_, String>(0)?, "attempt", &row.get::<_, String>(1)?)?;
    }
    for (id, activity) in orphaned_suites(conn, None)? {
        add(&activity, "suite", &id)?;
    }
    if let Some(owner) = online_owner {
        for id in crate::modes::remote_suite::completed_ids(conn, owner)? {
            add("reading", "online", &id)?;
        }
    }
    Ok(scopes.into_iter().map(|(name, (count, digest))| {
        (name, ClearScope { count, digest: digest.finalize().into() })
    }).collect())
}

/// The attempts `clear_history` would erase: terminal history of `activity`
/// (`None` = every activity). Unfinished input is never clearable.
fn clearable_attempt_ids(conn: &Connection, activity: Option<Activity>) -> DbResult<Vec<String>> {
    let mut sql = format!("SELECT id FROM attempts WHERE {}", clearable_attempt_filter());
    let activity = activity.map(|activity| activity_str(activity).to_string());
    if activity.is_some() {
        sql.push_str(" AND activity = ?1");
    }
    let mut stmt = conn.prepare(&sql)?;
    let ids: Result<Vec<String>, rusqlite::Error> = match &activity {
        Some(activity) => stmt.query_map(params![activity], |row| row.get(0))?.collect(),
        None => stmt.query_map([], |row| row.get(0))?.collect(),
    };
    ids.map_err(Into::into)
}

/// How many attempts `clear_history(activity)` would erase right now. Hosts use
/// it to decide whether a pre-destructive snapshot is worth taking.
pub fn count_clearable_history(conn: &Connection, activity: Option<Activity>) -> DbResult<u32> {
    count_clearable_history_with_online(conn, activity, None)
}

pub fn count_clearable_history_with_online(
    conn: &Connection,
    activity: Option<Activity>,
    online_owner: Option<&str>,
) -> DbResult<u32> {
    Ok(clearable_scope(conn, activity, online_owner)?.count)
}

/// Retain only a digest on the short-lived confirmation. Equal counts alone
/// cannot detect a newly synced attempt replacing a previously listed one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ClearScope {
    pub count: u32,
    digest: [u8; 32],
}

impl ClearScope {
    pub fn version(&self) -> String {
        hex::encode(self.digest)
    }
}

pub fn clearable_scope(
    conn: &Connection,
    activity: Option<Activity>,
    online_owner: Option<&str>,
) -> DbResult<ClearScope> {
    let key = activity.map(activity_str).unwrap_or("all");
    Ok(clearable_by_activity(conn, online_owner)?[key])
}

/// Finished suites with no attempts left, as `(id, subject)`. They show in
/// History but have no attempt to select, so `clear_history` removes them
/// directly.
fn orphaned_suites(conn: &Connection, activity: Option<Activity>) -> DbResult<Vec<(String, String)>> {
    let mut stmt = conn.prepare(concat!(
        "SELECT s.id, ", suite_activity_sql!(), " FROM reading_suites s WHERE s.status != 'active'
           AND NOT EXISTS (SELECT 1 FROM attempts a WHERE a.suite_id = s.id)
           AND (?1 IS NULL OR ", suite_activity_sql!(), " = ?1) ORDER BY s.id"
    ))?;
    let suites = stmt
        .query_map(params![activity.map(activity_str)], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(suites)
}

/// Clear terminal history in one transaction. `None` means every activity,
/// matching the Settings wording “all history”; unfinished input is preserved.
pub fn clear_history(conn: &Connection, activity: Option<Activity>) -> DbResult<u32> {
    clear_history_with_online(conn, activity, None)
}

pub fn clear_history_with_online(
    conn: &Connection,
    activity: Option<Activity>,
    online_owner: Option<&str>,
) -> DbResult<u32> {
    let tx = conn.unchecked_transaction()?;
    let mut deleted = 0u32;
    for id in clearable_attempt_ids(&tx, activity)? {
        if delete_attempt_graph_in_transaction(&tx, &id)? {
            deleted += 1;
        }
    }
    if deleted > 0 {
        crate::learning_observations::learning_observations_rebuild_in_transaction(&tx)?;
    }
    for (suite_id, _) in orphaned_suites(&tx, activity)? {
        deleted += u32::from(delete_suite_if_orphaned(&tx, &suite_id)?);
    }
    if let (None | Some(Activity::Reading), Some(owner)) = (activity, online_owner) {
        deleted += crate::modes::remote_suite::clear_completed_in_transaction(&tx, owner)?;
    }
    tx.commit()?;
    Ok(deleted)
}

fn normalized_history_ids(input: &[String]) -> DbResult<Vec<String>> {
    if input.len() > HISTORY_DELETE_MAX_IDS {
        return Err(DbError::Validation(format!(
            "at most {HISTORY_DELETE_MAX_IDS} history records can be deleted in one request"
        )));
    }
    let mut ids = Vec::with_capacity(input.len());
    let mut seen = std::collections::HashSet::new();
    for raw in input {
        let id = raw.trim();
        if id.is_empty() || id.len() > 160 {
            return Err(DbError::Validation("invalid history attempt id".into()));
        }
        if seen.insert(id.to_string()) {
            ids.push(id.to_string());
        }
    }
    Ok(ids)
}

fn is_deletable_history_attempt(conn: &Connection, attempt_id: &str) -> DbResult<bool> {
    let active_suite: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN reading_suites s ON s.id=a.suite_id WHERE a.id=?1 AND s.status='active')", [attempt_id], |r|r.get(0))?;
    if active_suite { return Err(DbError::Validation("进行中的套题记录不能删除".into())); }
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT mode, status FROM attempts WHERE id = ?1",
            params![attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((mode, status)) = row else {
        // Missing IDs are harmless replays: the final observable result is
        // still “not in history”, while all existing IDs remain atomic.
        return Ok(false);
    };
    let is_terminal = matches!(
        status.as_str(),
        "completed" | "cancelled" | "failed" | "interrupted"
    );
    // A draft left in a suite that has ended can never be resumed; it goes with
    // the suite. An active suite was refused above.
    let ended_suite_part: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN reading_suites s ON s.id=a.suite_id WHERE a.id=?1)", [attempt_id], |r|r.get(0))?;
    if mode == "memorize" || !(is_terminal || ended_suite_part) {
        return Err(DbError::Validation(
            "only terminal history attempts may be deleted".into(),
        ));
    }
    Ok(true)
}

/// Delete an attempt together with every non-FK logical edge that would
/// otherwise make a backup or idempotent replay lie about an erased record.
/// The caller owns the transaction. This is the one place raw attempts are
/// erased: explicit history deletion and clearing both use this delete gate.
pub(crate) fn delete_attempt_graph_in_transaction(conn: &Connection, attempt_id: &str) -> DbResult<bool> {
    with_delete_gate(conn, || delete_attempt_graph_gated(conn, attempt_id))
}

fn delete_attempt_graph_gated(conn: &Connection, attempt_id: &str) -> DbResult<bool> {
    conn.execute(
        "UPDATE endless_sessions SET current_attempt_id = NULL WHERE current_attempt_id = ?1",
        params![attempt_id],
    )?;
    redact_coach_requests_for_attempt(conn, attempt_id)?;
    conn.execute(
        "UPDATE coach_threads SET attempt_id = NULL WHERE attempt_id = ?1",
        params![attempt_id],
    )?;
    crate::listening::attempt::finish_listening_draft(conn, attempt_id, None)?;
    // Jiufen provider records (plug/jiufen `scoped_key`: "{prefix}-{attempt}").
    conn.execute(
        "DELETE FROM settings WHERE namespace='jiufen.online' AND key IN (?1,?2,?3)",
        params![
            format!("receipt-v2-{attempt_id}"),
            format!("submit-v1-{attempt_id}"),
            format!("suite-submit-v1-{attempt_id}")
        ],
    )?;
    // The ledger rows of this attempt go with it, deliberately: 0028 made the
    // foreign key RESTRICT, so nothing else can erase them as a side effect.
    // Deleting them cascades into the observation evidence they back; the
    // caller re-projects the observations afterwards.
    conn.execute(
        "DELETE FROM learning_events WHERE attempt_id = ?1",
        params![attempt_id],
    )?;
    let suite_id: Option<String> = conn
        .query_row("SELECT suite_id FROM attempts WHERE id = ?1", params![attempt_id], |row| row.get(0))
        .optional()?
        .flatten();
    // mode_idempotency rows that replay this attempt go with it (ON DELETE CASCADE).
    let deleted = conn.execute("DELETE FROM attempts WHERE id = ?1", params![attempt_id])?;
    if let Some(suite_id) = suite_id {
        delete_suite_if_orphaned(conn, &suite_id)?;
    }
    Ok(deleted > 0)
}

fn orphaned_suite_activity(conn: &Connection, suite_id: &str) -> DbResult<Option<Activity>> {
    Ok(conn.query_row(
        concat!("SELECT ", suite_activity_sql!(), " FROM reading_suites s
                WHERE s.id = ?1 AND s.status != 'active'
                  AND NOT EXISTS (SELECT 1 FROM attempts a WHERE a.suite_id = s.id)"),
        params![suite_id],
        |row| parse_activity(&row.get::<_, String>(0)?),
    ).optional()?)
}

/// A finished suite whose last attempt is gone has nothing left to show. Only
/// the given suite is considered; other suites are untouched. Returns whether
/// the suite was removed.
fn delete_suite_if_orphaned(conn: &Connection, suite_id: &str) -> DbResult<bool> {
    let Some(activity) = orphaned_suite_activity(conn, suite_id)? else {
        return Ok(false);
    };
    conn.execute("DELETE FROM mode_idempotency WHERE entity_id = ?1", params![suite_id])?;
    // Blank parts can have a pending request without an attempt row. Imported
    // suite IDs can be suffixes of other IDs or contain glob characters.
    let mut delete_request = conn.prepare_cached(
        "DELETE FROM settings WHERE namespace='jiufen.online' AND key = ?1",
    )?;
    for index in 0..suite_parts(activity) {
        let attempt = suite_attempt_id(activity, suite_id, index);
        delete_request.execute(params![format!("submit-v1-{attempt}")])?;
    }
    conn.execute("DELETE FROM reading_suites WHERE id = ?1", params![suite_id])?;
    Ok(true)
}

/// A Coach request snapshot contains the exact submitted answers. Keep the
/// thread transcript and audit rows, but erase request bodies before the
/// attempt-to-thread edge is removed. The caller's transaction covers both.
fn redact_coach_requests_for_attempt(conn: &Connection, attempt_id: &str) -> DbResult<()> {
    let thread_ids = {
        let mut statement = conn.prepare("SELECT id FROM coach_threads WHERE attempt_id = ?1")?;
        let rows = statement.query_map(params![attempt_id], |row| row.get::<_, String>(0))?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row?);
        }
        ids
    };
    for thread_id in thread_ids {
        redact_coach_thread_requests(conn, &thread_id)?;
    }
    Ok(())
}

fn redact_coach_thread_requests(conn: &Connection, thread_id: &str) -> DbResult<()> {
    // Both links are needed: scope survives a run deletion (snapshot.run_id
    // becomes NULL), while the run receipt identifies its other snapshots.
    let snapshot_ids = {
        let mut statement = conn.prepare(
            "SELECT id FROM agent_context_snapshots
             WHERE scope = ?1 OR run_id IN (
               SELECT id FROM agent_runs
               WHERE json_extract(CASE WHEN json_valid(result_json) THEN result_json ELSE '{}' END,
                                  '$.runKind') = 'coach'
                 AND json_extract(CASE WHEN json_valid(result_json) THEN result_json ELSE '{}' END,
                                  '$.threadId') = ?2
             )",
        )?;
        let rows = statement
            .query_map(params![format!("coach:{thread_id}"), thread_id], |row| {
                row.get::<_, String>(0)
            })?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row?);
        }
        ids
    };
    for snapshot_id in snapshot_ids {
        conn.execute(
            "UPDATE agent_context_snapshots
             SET rendered_context = '[redacted: deleted attempt]', content_hash = 'redacted',
                 query_plan_json = '{\"redacted\":true}'
             WHERE id = ?1",
            params![snapshot_id],
        )?;
    }
    conn.execute(
        "UPDATE llm_invocations SET request_hash = 'redacted'
         WHERE run_id IN (
           SELECT id FROM agent_runs
           WHERE json_extract(CASE WHEN json_valid(result_json) THEN result_json ELSE '{}' END,
                              '$.runKind') = 'coach'
             AND json_extract(CASE WHEN json_valid(result_json) THEN result_json ELSE '{}' END,
                              '$.threadId') = ?1
         )",
        params![thread_id],
    )?;
    Ok(())
}

fn exported_score(item: &HistoryListItemVm) -> String {
    match item.score_estimate {
        Some(true) => format!("{} (offline estimate)", item.score_display),
        _ => item.score_display.clone(),
    }
}

fn write_csv_row(out: &mut impl Write, item: &HistoryListItemVm) -> std::io::Result<()> {
    writeln!(
        out, "{},{},{},{},{},{},{},{},{},{},{}",
        csv_escape(&item.id),
        activity_str(item.activity),
        item.task_type.map(writing_task_type_str).unwrap_or(""),
        csv_escape(&item.title),
        format!("{:?}", item.status).to_ascii_lowercase(),
        mode_str(item.mode),
        csv_escape(item.submitted_at.as_deref().unwrap_or("")),
        item.duration_ms,
        item.score_value.map(|v| v.to_string()).unwrap_or_default(),
        item.score_scale.map(score_scale_str).unwrap_or(""),
        csv_escape(&exported_score(item)),
    )
}

fn write_markdown_row(out: &mut impl Write, item: &HistoryListItemVm) -> std::io::Result<()> {
    writeln!(
        out, "| {} | {} | {} | {} | {} | {} ms |",
        activity_str(item.activity),
        item.task_type.map(writing_task_type_str).unwrap_or("未标注"),
        md_escape(&item.title),
        exported_score(item),
        item.submitted_at.as_deref().unwrap_or("—"),
        item.duration_ms
    )
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn map_attempt_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AttemptRecord> {
    Ok(AttemptRecord {
        schema_version: row.get::<_, i64>(17)? as u32,
        id: row.get(0)?,
        activity: parse_activity(&row.get::<_, String>(1)?)?,
        asset_id: row.get(2)?,
        mode: parse_mode(&row.get::<_, String>(3)?),
        suite_id: row.get(4)?,
        status: parse_status(&row.get::<_, String>(5)?),
        started_at: row.get(6)?,
        submitted_at: row.get(7)?,
        completed_at: row.get(8)?,
        duration_ms: row.get::<_, i64>(9)? as u64,
        score_value: row.get(10)?,
        score_scale: row
            .get::<_, Option<String>>(11)?
            .and_then(|s| match s.as_str() {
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
}

pub(crate) fn load_attempt(conn: &Connection, id: &str) -> DbResult<AttemptRecord> {
    let mut attempt = conn.query_row(
        "SELECT id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, completed_at,
                duration_ms, score_value, score_scale, correct_count, question_count, title_snapshot,
                prompt_snapshot, content_text, schema_version, task_type
         FROM attempts WHERE id = ?1",
        params![id],
        map_attempt_row,
    )?;

    if attempt.activity == Activity::Writing && matches!(attempt.status, ielts_domain::AttemptStatus::Draft | ielts_domain::AttemptStatus::Active) {
        if let Some((body,prompt)) = conn.query_row(
            "SELECT content_text,prompt_snapshot FROM writing_drafts WHERE attempt_id=?1", [id],
            |r| Ok((r.get(0)?,r.get(1)?))).optional()? {
            attempt.content_text = Some(body);
            attempt.prompt_snapshot = prompt;
        }
    }
    let mut stmt = conn.prepare(
        "SELECT question_id, answer_json, is_correct, weight, question_kind, change_count, visit_count,
                elapsed_ms, marked, answered_at
         FROM attempt_answers WHERE attempt_id = ?1 ORDER BY question_id",
    )?;
    let answers = stmt.query_map(params![id], |row| {
        let answer_json: String = row.get(1)?;
        let answer = serde_json::from_str(&answer_json).unwrap_or(serde_json::Value::Null);
        Ok(ielts_domain::AttemptAnswer {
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
    for a in answers {
        attempt.answers.push(a?);
    }

    let mut ann_stmt = conn.prepare(
        "SELECT id, attempt_id, asset_id, scope, question_id, kind, anchor_json, note_text
         FROM attempt_annotations WHERE attempt_id = ?1",
    )?;
    let anns = ann_stmt.query_map(params![id], |row| {
        let anchor_json: String = row.get(6)?;
        let anchor = serde_json::from_str(&anchor_json).unwrap_or(serde_json::json!({}));
        Ok(ielts_domain::AttemptAnnotationDto {
            id: row.get(0)?,
            attempt_id: row.get::<_, Option<String>>(1)?,
            asset_id: row.get(2)?,
            scope: row.get(3)?,
            question_id: row.get(4)?,
            kind: row.get(5)?,
            anchor,
            note_text: row.get(7)?,
        })
    })?;
    for a in anns {
        attempt.annotations.push(a?);
    }

    Ok(attempt)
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

fn parse_activity(raw: &str) -> rusqlite::Result<Activity> {
    match raw {
        "reading" => Ok(Activity::Reading),
        "writing" => Ok(Activity::Writing),
        "listening" => Ok(Activity::Listening),
        "vocabulary" => Ok(Activity::Vocabulary),
        value => Err(crate::sqlite::invalid_column_value(1, value, "activity")),
    }
}

fn parse_mode(raw: &str) -> AttemptMode {
    match raw {
        "suite" => AttemptMode::Suite,
        "endless" => AttemptMode::Endless,
        "memorize" => AttemptMode::Memorize,
        "freeform" => AttemptMode::Freeform,
        "bank" => AttemptMode::Bank,
        _ => AttemptMode::Single,
    }
}

fn parse_status(raw: &str) -> AttemptStatus {
    use AttemptStatus::*;
    match raw {
        "draft" => Draft,
        "active" => Active,
        "submitted" => Submitted,
        "reviewing" => Reviewing,
        "cancelled" => Cancelled,
        "failed" => Failed,
        "interrupted" => Interrupted,
        _ => Completed,
    }
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/history_export.rs"]
mod export_tests;

#[cfg(test)]
#[path = "../../../../developer/tests/rust/history_days.rs"]
mod day_tests;

#[cfg(test)]
#[path = "../../../../developer/tests/rust/listening_suite_history.rs"]
mod listening_suite_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_activity_accepts_known_values_and_rejects_unknown() {
        for (raw, expected) in [
            ("reading", Activity::Reading),
            ("writing", Activity::Writing),
            ("listening", Activity::Listening),
            ("vocabulary", Activity::Vocabulary),
        ] {
            assert_eq!(parse_activity(raw).unwrap(), expected);
        }
        assert!(parse_activity("speaking").is_err());
        assert!(parse_activity("").is_err());
    }
}
