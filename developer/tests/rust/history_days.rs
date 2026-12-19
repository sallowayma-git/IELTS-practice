use super::*;
use serde_json::json;

fn fixture() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn essay(conn: &Connection, id: &str, submitted: &str, graded: &str) {
    conn.execute(
        "INSERT INTO attempts (id, activity, mode, status, started_at, submitted_at, completed_at,
              schema_version, created_at, updated_at, task_type, score_scale, score_value)
         VALUES (?1, 'writing', 'freeform', 'completed', ?2, ?2, ?3, 1, ?2, ?3, 'task2', 'band9', 6.5)",
        params![id, submitted, graded],
    ).unwrap();
    let score = json!({"score":{"overall":6.5,"taskResponse":6.5,"coherence":6.5,"lexical":6.5,"grammar":6.5}});
    conn.execute(
        "INSERT INTO writing_evaluations (id, attempt_id, status, stage, provider_id, rubric_version,
             prompt_version, result_json, started_at, updated_at, completed_at)
         VALUES (?1, ?1, 'completed', 'completed', 'model', '1', '1', ?2, ?3, ?3, ?3)",
        params![id, score.to_string(), graded],
    ).unwrap();
}

#[test]
fn writing_month_filters_and_heatmap_use_submission_in_the_same_zone() {
    for (clock, before, first, last, next) in [
        ("2026-03-01T09:00:00+08:00", "2026-02-28T15:59:59.999Z", "2026-02-28T16:30:00Z",
         "2026-03-31T15:59:59.999Z", "2026-03-31T16:00:00Z"),
        ("2026-03-31T23:55:00-07:00", "2026-03-01T06:59:59.999Z", "2026-03-01T07:00:00Z",
         "2026-04-01T06:30:00Z", "2026-04-01T07:00:00Z"),
    ] {
        let conn = fixture();
        essay(&conn, "before", before, first);
        essay(&conn, "first", first, first);
        essay(&conn, "last", last, next);
        essay(&conn, "next", next, next);
        let stats = writing_history_statistics_at(
            &conn,
            &WritingHistoryStatisticsQuery { range: WritingHistoryStatisticsRange::Monthly },
            DateTime::parse_from_rfc3339(clock).unwrap(),
        ).unwrap();
        assert_eq!(stats.count, 2);
        assert_eq!(stats.latest.unwrap().submitted_at, last);
        let days = activity_days(&conn, Some("2026-03-01"), Some("2026-03-31")).unwrap();
        assert_eq!(days.iter().map(|row| (row.day.as_str(), row.count)).collect::<Vec<_>>(),
                   [("2026-03-01", 1), ("2026-03-31", 1)]);
        let (condition, binds) = build_where(&HistoryFilter {
            start_date: Some("2026-03-01".into()), end_date: Some("2026-03-31".into()),
            ..Default::default()
        }).unwrap();
        let rows = select_items(&conn, true, &format!("{condition} {HISTORY_ORDER}"),
                                params_from_iter(binds.iter().map(|v| v.as_ref()))).unwrap();
        assert_eq!(rows.iter().map(|(item, _)| item.id.as_str()).collect::<Vec<_>>(), ["last", "first"]);
    }
}

#[test]
fn trends_list_and_export_agree_on_both_sides_of_local_midnight() {
    let conn = fixture();
    let (start, end) = crate::local_day::day_bounds("2026-03-01").unwrap();
    let start = DateTime::parse_from_rfc3339(&start).unwrap();
    let before = (start - chrono::Duration::milliseconds(1)).to_rfc3339();
    let same = start.with_timezone(&chrono::FixedOffset::west_opt(7 * 3600).unwrap()).to_rfc3339();
    for (id, at) in [("before", &before), ("same", &same), ("end", &end)] {
        essay(&conn, id, at, &end);
    }
    let filters = json!({"startDate":"2026-03-01","endDate":"2026-03-01","activity":"writing"});
    let query: ListHistoryQuery = serde_json::from_value(filters.clone()).unwrap();
    let page = list_history_records(&conn, &query).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].id, "same");
    let export = export_history(&conn, HistoryExportFormat::Json, Some(&query)).unwrap();
    assert_eq!(serde_json::from_str::<Vec<HistoryListItemVm>>(&export.body).unwrap(), page.items);
    let widget = |projection| {
        let request = json!({"projection":projection,"filters":filters});
        widget_metrics(&conn, serde_json::from_value(request).unwrap()).unwrap()
    };
    assert_eq!(widget("scores")[0]["at"], same);
    assert_eq!(widget("hours")[0]["hour"], 0);
    assert_eq!(widget("summary")[0]["count"], 1);
}
