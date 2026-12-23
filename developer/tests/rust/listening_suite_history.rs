//! Listening suites reuse the local reading suite tables: four items, one per
//! Part, and the papers say which subject a suite is.
use super::*;
use chrono::{DateTime, FixedOffset, Utc};
use ielts_domain::domain::Activity;

const AT: &str = "2026-01-03T10:00:00Z";

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

/// A suite of `parts` items of which the first `done` were handed in.
fn suite(conn: &Connection, id: &str, activity: Activity, status: &str, parts: u32, done: u32) {
    let completed_at = (status == "completed").then_some(AT);
    conn.execute(
        "INSERT INTO reading_suites(id,flow_mode,status,completed_at,created_at,updated_at)
         VALUES(?1,'classic',?2,?3,?4,?4)",
        params![id, status, completed_at, AT],
    )
    .unwrap();
    for index in 0..parts {
        let asset = format!("{id}-asset{index}");
        crate::ensure_asset_stub(conn, &asset, activity, &format!("{id} part {}", index + 1), None).unwrap();
        let attempt = (index < done).then(|| format!("{id}-{index}"));
        if let Some(attempt) = &attempt {
            conn.execute(
                "INSERT INTO attempts(schema_version,id,activity,asset_id,mode,suite_id,status,started_at,
                     submitted_at,completed_at,duration_ms,correct_count,question_count,score_scale,
                     score_value,created_at,updated_at)
                 VALUES(1,?1,?2,?3,'suite',?4,'completed',?5,?5,?5,1000,8,10,'ratio',0.8,?5,?5)",
                params![attempt, activity_str(activity), asset, id, AT],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO reading_suite_items(suite_id,item_index,asset_id,attempt_id,status)
             VALUES(?1,?2,?3,?4,?5)",
            params![id, index, asset, attempt, if attempt.is_some() { "submitted" } else { "pending" }],
        )
        .unwrap();
    }
}

fn records(conn: &Connection, activity: &str) -> Vec<HistoryListItemVm> {
    let query: ListHistoryQuery = serde_json::from_value(serde_json::json!({ "activity": activity })).unwrap();
    list_history_records(conn, &query).unwrap().items
}

fn ids(items: &[HistoryListItemVm]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn each_subject_filter_lists_only_its_own_suites() {
    let conn = database();
    suite(&conn, "r", Activity::Reading, "completed", 3, 3);
    suite(&conn, "l", Activity::Listening, "completed", 4, 4);

    for (activity, id, prefix) in [("reading", "r", "阅读套题 · "), ("listening", "l", "听力套题 · ")] {
        let items = records(&conn, activity);
        assert_eq!(ids(&items), [id]);
        assert_eq!(activity_str(items[0].activity), activity);
        assert!(items[0].title.starts_with(prefix), "{}", items[0].title);
    }
    assert!(records(&conn, "listening")[0].title.ends_with("l part 1 / l part 2 / l part 3 / l part 4"));
    let days = history_activity_days(&conn, None, None).unwrap();
    let mut counted: Vec<_> = days.iter().map(|day| (day.activity.as_str(), day.count)).collect();
    counted.sort_unstable();
    assert_eq!(counted, [("listening", 1), ("reading", 1)]);
}

#[test]
fn a_listening_suite_is_scored_only_when_all_four_parts_are_done() {
    let conn = database();
    suite(&conn, "three", Activity::Listening, "completed", 4, 3);
    let partial = records(&conn, "listening").remove(0);
    assert_eq!((partial.score_value, partial.correct_count, partial.question_count), (None, None, None));
    assert_eq!(partial.suite_progress, Some(3));

    suite(&conn, "four", Activity::Listening, "completed", 4, 4);
    let full = records(&conn, "listening").into_iter().find(|item| item.id == "four").unwrap();
    assert_eq!(full.score_value, Some(0.8));
    assert_eq!((full.correct_count, full.question_count), (Some(32.0), Some(40)));
}

#[test]
fn clearing_one_subject_leaves_the_other_alone() {
    for (cleared, kept, activity) in [("l", "r", Activity::Listening), ("r", "l", Activity::Reading)] {
        let conn = database();
        suite(&conn, "r", Activity::Reading, "completed", 3, 3);
        suite(&conn, "l", Activity::Listening, "completed", 4, 4);
        // Finished without any attempt: it has no row to select, only to clear.
        suite(&conn, "r-empty", Activity::Reading, "cancelled", 3, 0);
        suite(&conn, "l-empty", Activity::Listening, "cancelled", 4, 0);
        let scopes = clearable_by_activity(&conn, None).unwrap();
        assert_eq!((scopes["reading"].count, scopes["listening"].count, scopes["all"].count), (4, 5, 9));

        clear_history(&conn, Some(activity)).unwrap();

        assert!(records(&conn, activity_str(activity)).is_empty(), "{cleared}");
        let other = if activity == Activity::Reading { "listening" } else { "reading" };
        let left = records(&conn, other);
        let mut left = ids(&left);
        left.sort_unstable();
        assert_eq!(left, [kept.to_owned(), format!("{kept}-empty")]);
    }
}

#[test]
fn clear_skips_an_ended_suite_with_a_draft_but_explicit_deletion_removes_it_all() {
    for (activity, parts, scope) in [
        (Activity::Reading, 3, Some(Activity::Reading)),
        (Activity::Listening, 4, None),
    ] {
        let conn = database();
        suite(&conn, "clear", activity, "completed", parts, parts);
        let before = clearable_by_activity(&conn, None).unwrap();
        suite(&conn, "keep", activity, "cancelled", parts, 1);
        conn.execute(
            "INSERT INTO attempts(schema_version,id,activity,asset_id,mode,suite_id,status,
                                  started_at,created_at,updated_at)
             VALUES(1,'keep-1',?1,'keep-asset1','suite','keep','draft',?2,?2,?2)",
            params![activity_str(activity), AT],
        )
        .unwrap();
        conn.execute(
            "UPDATE reading_suite_items SET attempt_id='keep-1',status='active'
             WHERE suite_id='keep' AND item_index=1",
            [],
        )
        .unwrap();

        // The draft protects even the completed part from both the count and
        // the confirmation digest, whether clearing one subject or all.
        let preview = clearable_by_activity(&conn, None).unwrap();
        assert_eq!(preview, before);
        assert_eq!(preview[activity_str(activity)].count, parts);
        assert_eq!(preview["all"].count, parts);
        assert_eq!(clear_history(&conn, scope).unwrap(), parts);
        assert_eq!(ids(&records(&conn, activity_str(activity))), ["keep"]);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reading_suite_items i
            JOIN attempts a ON a.id=i.attempt_id WHERE i.suite_id='keep'"), 2);
        assert_eq!(count_clearable_history(&conn, None).unwrap(), 0);

        let selection = ["keep".to_owned()];
        assert_eq!(count_deletable_history_attempts(&conn, &selection).unwrap(), 2);
        assert_eq!(delete_history_attempts(&conn, &selection).unwrap(), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM attempts"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reading_suites"), 0);
    }
}

#[test]
fn clearing_an_empty_suite_removes_only_its_exact_pending_request_keys() {
    for (activity, parts, cleared, kept) in [
        (Activity::Reading, 3, "paper", "prefix-paper"),
        (Activity::Listening, 4, "pap?r", "paper"),
    ] {
        let conn = database();
        suite(&conn, cleared, activity, "cancelled", parts, 0);
        suite(&conn, kept, activity, "active", parts, 0);
        let key = |id: &str, part| format!("submit-v1-{}-{id}-p{part}", activity_str(activity));
        for id in [cleared, kept] {
            for part in 1..=parts {
                conn.execute(
                    "INSERT INTO settings(namespace,key,value_json,updated_at)
                     VALUES('jiufen.online',?1,'{}',?2)",
                    params![key(id, part), AT],
                )
                .unwrap();
            }
        }

        assert_eq!(clear_history(&conn, None).unwrap(), 1);
        let remaining = conn
            .prepare("SELECT key FROM settings WHERE namespace='jiufen.online' ORDER BY key")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(remaining, (1..=parts).map(|part| key(kept, part)).collect::<Vec<_>>());
    }
}

#[test]
fn deleting_one_part_removes_the_whole_suite_like_reading() {
    for (activity, parts) in [(Activity::Reading, 3), (Activity::Listening, 4)] {
        let conn = database();
        suite(&conn, "paper", activity, "completed", parts, parts);
        assert_eq!(count_deletable_history_attempts(&conn, &["paper-1".into()]).unwrap(), parts);
        assert!(delete_attempt(&conn, "paper-1").unwrap());
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM attempts"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reading_suites"), 0);
    }
}

#[test]
fn a_listening_part_of_a_running_suite_cannot_be_deleted() {
    let conn = database();
    suite(&conn, "running", Activity::Listening, "active", 4, 1);
    assert!(delete_attempt(&conn, "running-0").is_err());
    clear_history(&conn, Some(Activity::Listening)).unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM attempts"), 1);
}

#[test]
fn legacy_mixed_suite_uses_last_real_submission_for_history_and_weekly_volume() {
    let conn = database();
    suite(&conn, "mixed", Activity::Reading, "completed", 3, 3);
    crate::attempts::time::register_in(&conn, FixedOffset::west_opt(7 * 3600).unwrap()).unwrap();
    crate::ensure_asset_stub(&conn, "jiufen-native-r3", Activity::Reading, "Passage 3", None).unwrap();
    conn.execute("UPDATE reading_suite_items SET asset_id='jiufen-native-r3' WHERE attempt_id='mixed-2'", []).unwrap();
    conn.execute("UPDATE attempts SET asset_id='jiufen-native-r3', submitted_at=?1, completed_at=?1 WHERE id='mixed-2'",
                 ["2026-01-05 00:01:00"]).unwrap();
    conn.pragma_update(None, "query_only", true).unwrap();
    let items = records(&conn, "reading");
    assert_eq!(items[0].submitted_at.as_deref(), Some("2026-01-05T00:01:00-07:00"));
    let utc = |text: &str| DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc);
    let (start, end) = (utc("2026-01-05T07:00:00Z"), utc("2026-01-05T07:02:00Z"));
    let mut data = serde_json::json!({});
    crate::weekly_report::add_suite_volume(&conn, &mut data, &Default::default(), start, end).unwrap();
    assert_eq!(data["readingSuites"], 1);
    let raw: String = conn.query_row("SELECT completed_at FROM reading_suites WHERE id='mixed'", [], |r| r.get(0)).unwrap();
    assert_eq!(raw, AT);
}

#[test]
fn the_weekly_suite_count_is_reading_only() {
    let conn = database();
    suite(&conn, "r", Activity::Reading, "completed", 3, 3);
    suite(&conn, "l", Activity::Listening, "completed", 4, 4);
    let utc = |text: &str| DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc);
    let (start, end) = (utc("2026-01-01T00:00:00Z"), utc("2026-01-08T00:00:00Z"));
    let facts = crate::week_facts(&conn, "local", start, end, FixedOffset::east_opt(0).unwrap()).unwrap();
    let mut data = serde_json::json!({});
    crate::weekly_report::add_suite_volume(&conn, &mut data, &facts, start, end).unwrap();
    assert_eq!(data["readingSuites"], 1);
}

#[test]
fn provider_suite_parts_stay_on_this_device_and_local_suites_still_sync() {
    use crate::device_sync::{export, Catalog};
    let conn = database();
    // Triggers only record changes on a bound device.
    conn.execute("INSERT INTO sync_binding VALUES(1,'test',1)", []).unwrap();
    suite(&conn, "local", Activity::Reading, "completed", 3, 3);
    suite(&conn, "provider-reading", Activity::Reading, "completed", 3, 3);
    suite(&conn, "provider-listening", Activity::Listening, "completed", 4, 4);
    conn.execute(
        "UPDATE practice_assets SET metadata_json=json_object('jiufenOwner','owner') WHERE id LIKE 'provider-%'",
        [],
    )
    .unwrap();

    let mut catalog = Catalog::default();
    catalog.refresh(&conn, "test").unwrap();
    let keys: Vec<_> = catalog
        .index
        .keys()
        .filter(|key| key.starts_with("v:suite:") || key.starts_with("a:"))
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["v:suite:local"]);
    // A part never travels on its own, so a peer cannot receive one without its suite.
    for key in ["a:provider-reading-0", "a:provider-listening-0", "a:local-0"] {
        assert!(export(&conn, key).unwrap().is_none(), "{key}");
    }
}
