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
fn legacy_jiufen_day_and_week_are_selected_by_instant_without_rewriting_history() {
    use crate::learning_observations::{LEARNING_OBSERVATION_PROJECTOR_KEY, LEARNING_OBSERVATION_PROJECTOR_VERSION};
    let conn = fixture();
    let wall = "2026-12-24 00:10:57";
    let local = Local.with_ymd_and_hms(2026, 12, 24, 0, 10, 57).earliest().unwrap();
    let expected = local.to_rfc3339();
    let from = (local - chrono::Duration::seconds(1)).to_utc().to_rfc3339();
    let to = (local + chrono::Duration::seconds(1)).to_utc().to_rfc3339();
    crate::ensure_asset_stub(&conn, "jiufen-native-r1", Activity::Reading, "Passage 1", None).unwrap();
    conn.execute(
        "INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,submitted_at,completed_at,
            duration_ms,schema_version,created_at,updated_at)
         VALUES('a','reading','jiufen-native-r1','single','completed',?1,?2,?2,140000,1,?1,?3)",
        params![from, wall, to],
    ).unwrap();
    conn.execute(
        "INSERT INTO learner_observations(id,observation_type,namespace,scope_kind,scope_key,payload_json,
            observed_at,projector_key,projector_version,source_fingerprint,created_at)
         VALUES('score','reading.attempt.score','reading','attempt','a',?1,?2,?3,?4,'old',?5)",
        params![json!({"assetId":"jiufen-native-r1","attemptId":"a"}).to_string(), wall,
            LEARNING_OBSERVATION_PROJECTOR_KEY, LEARNING_OBSERVATION_PROJECTOR_VERSION, to],
    ).unwrap();
    conn.pragma_update(None, "query_only", true).unwrap();
    register_history_clock(&conn, Local).unwrap();
    let days = activity_days(&conn, None, None).unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].day, "2026-12-24");
    let rows = finished_between(&conn, &from, &to).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.submitted_at.as_deref(), Some(expected.as_str()));
    let times = crate::practice_facts::practice_times(&conn, &from, &to, 10).unwrap();
    assert_eq!(times, [local.to_utc()]);
    let observations = crate::weekly_pack::window_observations(&conn, "local", &from, &to).unwrap();
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0].at, expected);
    let at = local.to_utc();
    let facts = crate::weekly_report::facts::facts_of_window(
        &conn, "local", &observations, &mut crate::weekly_pack::AssetBook::new(&conn),
        (at - chrono::Duration::seconds(1), at + chrono::Duration::seconds(1)), None,
    ).unwrap();
    assert_eq!(facts.days, [local.date_naive()]);
    assert_eq!(facts.practice_days, [local.date_naive()]);
    assert_eq!(facts.reading[0].day, local.date_naive());
    assert_eq!(load_attempt(&conn, "a").unwrap().submitted_at.as_deref(), Some(wall));
    assert_eq!(get_history_detail(&conn, "a").unwrap().attempt.completed_at.as_deref(), Some(expected.as_str()));
}

#[test]
fn bare_clocks_follow_the_desktop_zone_for_every_source() {
    let conn = fixture();
    let read_time = |stamp: &str| {
        conn.query_row("SELECT ielts_attempt_time(?1)", [stamp], |r| r.get::<_, String>(0)).unwrap()
    };
    for (seconds, offset, utc) in [
        (-7 * 3600, "-07:00", "2026-12-24T07:10:57.123Z"),
        (0, "+00:00", "2026-12-24T00:10:57.123Z"),
        (20700, "+05:45", "2026-12-23T18:25:57.123Z"),
    ] {
        let zone = chrono::FixedOffset::east_opt(seconds).unwrap();
        crate::attempts::time::register_in(&conn, zone).unwrap();
        for wall in ["2026-12-24 00:10:57.123", "2026-12-24T00:10:57.123"] {
            assert_eq!(read_time(wall), format!("2026-12-24T00:10:57.123{offset}"));
            assert_eq!(crate::local_day::practice_instant_in(wall, &zone).unwrap(),
                       DateTime::parse_from_rfc3339(utc).unwrap());
        }
        for stamp in ["2026-12-24", "2026-12-24T00:10:57-07:00", "2026-12-24T00:10:57Z", ""] {
            assert_eq!(read_time(stamp), stamp);
        }
    }
    assert!(crate::local_day::practice_instant("2026-12-24").is_none());
    assert!(crate::local_day::practice_instant("2026-12-24 25:30:00").is_none());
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
