//! Bounded projections for both history surfaces. Never return answers or essay bodies.
use super::*;
use serde_json::{json, Value};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetQuery {
    projection: Projection,
    filters: ListHistoryQuery,
    threshold: Option<u32>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum Projection { Summary, Rhythm, Scores, Questions, Radar, Revisions, Passages, Stability, Hours }

pub fn widget_metrics(conn: &Connection, query: WidgetQuery) -> DbResult<Value> {
    let filter = HistoryFilter::from(&query.filters);
    if filter.start_date.is_some() || filter.end_date.is_some()
        || matches!(query.projection, Projection::Rhythm | Projection::Hours)
    {
        register_history_clock(conn, Local)?;
    }
    let (scope, mut binds) = build_where(&filter)?;
    let completed = format!("{scope} AND status='completed'");
    let source = HISTORY_RECORDS_SOURCE;
    let estimate = writing_estimate_sql();
    let scored = format!("{completed} AND score_value IS NOT NULL AND NOT ({estimate})");
    let sql = match query.projection {
        Projection::Summary => format!(
            "WITH practice AS MATERIALIZED (
               SELECT id,activity,suite_id,correct_count,question_count,
                      CASE WHEN NOT ({estimate}) THEN score_value END AS score_value
               FROM {source} h {completed}
             )
             SELECT json_object('activity',activity,'count',COUNT(*),'suites',SUM(CASE WHEN id=suite_id THEN 1 ELSE 0 END),
                'sum',TOTAL(score_value),'scored',COUNT(score_value),
                'marks',TOTAL(CASE WHEN score_value IS NOT NULL AND correct_count IS NOT NULL THEN question_count END),
                'correct',TOTAL(CASE WHEN score_value IS NOT NULL AND question_count>0 THEN correct_count END),
                'covered',COUNT(CASE WHEN score_value IS NOT NULL AND question_count>0 THEN correct_count END))
             FROM practice GROUP BY activity"),
        Projection::Rhythm => {
            let today = Local::now().date_naive();
            binds.push(Box::new((today - chrono::Duration::days(6)).to_string()));
            binds.push(Box::new(today.to_string()));
            format!(
                "SELECT json_object('day',day,'count',COUNT(*),'seconds',TOTAL(elapsed)/1000)
                 FROM (
                   SELECT date(ielts_history_time(COALESCE(submitted_at,started_at))) AS day,
                          COALESCE({SUITE_ELAPSED_SQL},duration_ms) AS elapsed
                   FROM {source} h {completed}
                 ) WHERE day BETWEEN ? AND ? GROUP BY day")
        }
        Projection::Scores => format!(
            "WITH ranked AS (
               SELECT activity, id=suite_id AS suite, score_value, COALESCE(submitted_at,started_at) AS at_time,
                 ROW_NUMBER() OVER (PARTITION BY activity ORDER BY julianday(COALESCE(submitted_at,started_at)) DESC,id DESC) AS position,
                 COUNT(*) OVER (PARTITION BY activity) AS n
               FROM {source} h {scored})
             SELECT json_object('activity',activity,'suite',suite,'value',score_value,'at',at_time,'total',n)
             FROM ranked WHERE position<=30 ORDER BY position DESC"),
        Projection::Stability => format!(
            "WITH ranked AS (
              SELECT activity,score_value,ROW_NUMBER() OVER (PARTITION BY activity ORDER BY score_value) AS pos,
                 COUNT(*) OVER (PARTITION BY activity) AS n FROM {source} h {scored})
             SELECT json_object('activity',activity,'n',n,'low',MIN(score_value),'high',MAX(score_value),
               'q1',MAX(CASE WHEN pos=1+(n-1)/4 THEN score_value END),
               'median',AVG(CASE WHEN pos IN ((n+1)/2,(n+2)/2) THEN score_value END),
               'q3',MAX(CASE WHEN pos=1+3*(n-1)/4 THEN score_value END))
             FROM ranked GROUP BY activity,n"),
        Projection::Hours => format!(
            "SELECT json_object('day',weekday,'hour',block,'n',COUNT(*),'value',AVG(score_value))
             FROM (
               SELECT strftime('%w',ielts_history_time(COALESCE(submitted_at,started_at))) AS weekday,
                      CAST(strftime('%H',ielts_history_time(COALESCE(submitted_at,started_at))) AS INTEGER)/4 AS block,
                      score_value
               FROM {source} h {scored}
             ) WHERE weekday IS NOT NULL GROUP BY weekday,block"),
        Projection::Passages => format!(
            "SELECT json_object('passage',upper(p.category),'kind',q.question_kind,'correct',SUM(q.is_correct),'n',COUNT(*))
             FROM (SELECT id,asset_id FROM {TIMED_ATTEMPTS} {completed} AND activity='reading') a
             JOIN practice_assets p ON p.id=a.asset_id JOIN attempt_answers q ON q.attempt_id=a.id
             WHERE upper(p.category) IN ('P1','P2','P3') AND q.is_correct IN (0,1)
             GROUP BY upper(p.category), q.question_kind"),
        Projection::Revisions => {
            let ms = query.threshold.unwrap_or(90).clamp(1, 3600) * 1000;
            format!(
                "WITH changes AS (
                    SELECT json_extract(j.value,'$.kind') AS kind,json_extract(j.value,'$.initial') AS initial_ok,
                      json_extract(j.value,'$.final') AS final_ok,json_extract(j.value,'$.elapsed') AS elapsed,
                      json_extract(j.value,'$.edit') AS edit
                    FROM (SELECT id FROM {TIMED_ATTEMPTS} {completed} AND activity='reading') a
                    JOIN attempt_idempotency r ON r.attempt_id=a.id AND r.scope='reading.submit'
                    JOIN json_each(CASE WHEN json_valid(r.response_json) THEN r.response_json END,'$.revisions') j)
                 SELECT json_object('kind',kind,'changed',COUNT(*),'gained',SUM(NOT initial_ok AND final_ok),
                   'lost',SUM(initial_ok AND NOT final_ok),'stillWrong',SUM(NOT initial_ok AND NOT final_ok),
                   'slowChanged',SUM(elapsed>={ms}),'slowGained',SUM(elapsed>={ms} AND NOT initial_ok AND final_ok),
                   'slowLost',SUM(elapsed>={ms} AND initial_ok AND NOT final_ok),
                   'edited',SUM(edit>0),'editMs',TOTAL(edit)) FROM changes GROUP BY kind")
        }
        Projection::Questions => {
            let ms = query.threshold.unwrap_or(90).clamp(1, 3600) * 1000;
            format!(
                "SELECT json_object('kind',q.question_kind,'correct',SUM(q.is_correct),'wrong',SUM(1-q.is_correct),
                   'timed',SUM(q.elapsed_ms>0),'elapsed',TOTAL(CASE WHEN q.elapsed_ms>0 THEN q.elapsed_ms END),
                   'timedCorrect',SUM(q.is_correct*(q.elapsed_ms>0)),'slow',SUM(q.elapsed_ms>={ms}))
                 FROM (SELECT id FROM {TIMED_ATTEMPTS} {completed} AND activity IN ('reading','listening')) a
                 JOIN attempt_answers q ON q.attempt_id=a.id WHERE q.is_correct IN (0,1)
                 GROUP BY q.question_kind")
        }
        // Collapse aliases within each attempt before ranking. A paper with both
        // TFNG and YNNG contributes one judgement sample, even when stored separately.
        Projection::Radar => format!(
            "WITH answers AS (
                SELECT a.id,a.at_time,a.activity,q.is_correct AS ok,
                  lower(replace(replace(trim(q.question_kind),'-','_'),' ','_')) AS tag
                FROM (SELECT id,activity,COALESCE(submitted_at,started_at) AS at_time
                      FROM {TIMED_ATTEMPTS} {completed} AND activity IN ('reading','listening')) a
                JOIN attempt_answers q ON q.attempt_id=a.id WHERE q.is_correct IN (0,1)
             ), grouped AS (
                SELECT id,at_time,SUM(ok) AS correct,COUNT(*) AS n,
                  CASE WHEN tag IN ('mcq','multiple_choice') THEN 'multi_choice'
                    WHEN activity='listening' THEN CASE tag WHEN 'note_completion' THEN 'notes_completion'
                      WHEN 'diagram_label_completion' THEN 'diagram_completion' ELSE tag END
                    WHEN tag IN ('tfng','yng','ynng','true_false_not_given','yes_no_not_given') THEN 'judgement'
                    WHEN tag='matching_headings' THEN 'heading_match'
                    WHEN tag='matching_information' THEN 'paragraph_match'
                    WHEN tag IN ('classification','matching_features','matching_sentence_endings') THEN 'matching'
                    WHEN tag='short_answer' OR substr(tag,-11)='_completion' THEN 'completion'
                    ELSE tag END AS kind
                FROM answers GROUP BY id,kind
             ), ranked AS (
                SELECT *,ROW_NUMBER() OVER (PARTITION BY kind ORDER BY julianday(at_time) DESC,id DESC) AS recency FROM grouped
             )
             SELECT json_object('kind',kind,'correct',SUM(correct),'wrong',SUM(n-correct),'attempts',COUNT(*),
                 'latestCorrect',SUM(correct*(recency=1)),'latestCount',SUM(n*(recency=1))) FROM ranked GROUP BY kind"),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(binds.iter().map(|b| b.as_ref())), |row| row.get::<_, String>(0))?;
    if matches!(query.projection, Projection::Passages) {
        return aggregate_passages(rows);
    }
    let mut result = Vec::new();
    for row in rows {
        let mut value: Value = serde_json::from_str(&row?).map_err(|e| DbError::Validation(e.to_string()))?;
        if matches!(query.projection, Projection::Questions | Projection::Revisions) {
            let kind = crate::reading::analysis::normalize_question_kind(value["kind"].as_str());
            value["kind"] = json!(kind);
        }
        result.push(value);
    }
    Ok(Value::Array(result))
}

fn aggregate_passages<'a>(
    rows: impl Iterator<Item = rusqlite::Result<String>>,
) -> DbResult<Value> {
    let mut by_passage: std::collections::BTreeMap<String, std::collections::BTreeMap<String, (i64, i64)>> =
        std::collections::BTreeMap::new();
    for row in rows {
        let value: Value = serde_json::from_str(&row?).map_err(|e| DbError::Validation(e.to_string()))?;
        let Some(passage) = value["passage"].as_str() else {
            continue;
        };
        let kind = crate::reading::analysis::normalize_question_kind(value["kind"].as_str());
        let correct = value["correct"].as_i64().unwrap_or(0);
        let n = value["n"].as_i64().unwrap_or(0);
        let entry = by_passage.entry(passage.to_owned()).or_default().entry(kind).or_insert((0, 0));
        entry.0 += correct;
        entry.1 += n;
    }
    let passages = by_passage
        .into_iter()
        .map(|(passage, kinds)| {
            let mut total_correct = 0_i64;
            let mut total_n = 0_i64;
            let mut types: Vec<(String, i64, i64)> = kinds
                .into_iter()
                .map(|(kind, (correct, n))| {
                    total_correct += correct;
                    total_n += n;
                    (kind, correct, n)
                })
                .collect();
            types.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
            let types_json: Vec<Value> = types
                .into_iter()
                .map(|(kind, correct, n)| json!({ "kind": kind, "correct": correct, "n": n }))
                .collect();
            json!({
                "kind": passage,
                "correct": total_correct,
                "n": total_n,
                "types": types_json,
            })
        })
        .collect();
    Ok(Value::Array(passages))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate;

    #[test]
    fn passages_projection_includes_normalized_question_type_breakdown() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
        migrate::migrate(&mut conn).unwrap();

        conn.execute(
            "INSERT INTO practice_assets (id, activity, source_kind, title, category, schema_version, fingerprint, created_at, updated_at)
             VALUES ('p1-asset', 'reading', 'builtin', 'Passage 1', 'P1', 1, 'fp1', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z'),
                    ('p2-asset', 'reading', 'builtin', 'Passage 2', 'p2', 1, 'fp2', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at, submitted_at, schema_version, created_at, updated_at)
             VALUES ('a1', 'reading', 'p1-asset', 'practice', 'completed', '2026-12-01T10:00:00Z', '2026-12-01T10:10:00Z', 1, '2026-12-01T10:00:00Z', '2026-12-01T10:10:00Z'),
                    ('a2', 'reading', 'p2-asset', 'practice', 'completed', '2026-12-02T10:00:00Z', '2026-12-02T10:10:00Z', 1, '2026-12-02T10:00:00Z', '2026-12-02T10:10:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO attempt_answers (attempt_id, question_id, answer_json, is_correct, question_kind)
             VALUES ('a1', 'q1', '\"TRUE\"', 1, 'tfng'),
                    ('a1', 'q2', '\"FALSE\"', 0, 'true_false_not_given'),
                    ('a1', 'q3', '\"A\"', 1, 'summary_completion'),
                    ('a2', 'q1', '\"ii\"', 1, 'matching_headings'),
                    ('a2', 'q2', '\"iii\"', 0, 'matching_headings')",
            [],
        )
        .unwrap();

        let result = widget_metrics(
            &conn,
            WidgetQuery {
                projection: Projection::Passages,
                filters: serde_json::from_str("{}").unwrap(),
                threshold: None,
            },
        )
        .unwrap();
        let passages = result.as_array().unwrap();
        assert_eq!(passages.len(), 2);
        assert_eq!(passages[0]["kind"], json!("P1"));
        assert_eq!(passages[0]["correct"], json!(2));
        assert_eq!(passages[0]["n"], json!(3));
        let p1_types = passages[0]["types"].as_array().unwrap();
        assert_eq!(p1_types.len(), 2);
        assert_eq!(passages[1]["kind"], json!("P2"));
        assert_eq!(passages[1]["correct"], json!(1));
        assert_eq!(passages[1]["n"], json!(2));
    }
}
