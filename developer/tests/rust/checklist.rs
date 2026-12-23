mod tests {
    use super::*;
    use crate::WeeklyWindow;

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let mut conn =
            crate::open_connection(&crate::DbOpenOptions::create(dir.path().join("list.db")))
                .unwrap();
        crate::migrate(&mut conn).unwrap();
        (dir, conn)
    }

    /// Run an action exactly as the frontend sends it.
    fn act(conn: &Connection, action: Value) -> DbResult<Value> {
        apply(conn, serde_json::from_value(action).unwrap())
    }

    fn add(conn: &Connection, task: Value) -> String {
        let result = act(conn, json!({"kind": "add", "task": task})).unwrap();
        result["createdId"].as_str().unwrap().into()
    }

    fn patch(conn: &Connection, id: &str, patch: Value) -> DbResult<Value> {
        act(conn, json!({"kind": "update", "id": id, "patch": patch}))
    }

    fn row(result: &Value, id: &str) -> Value {
        let tasks = result["tasks"].as_array().unwrap();
        tasks.iter().find(|task| task["id"] == id).cloned().unwrap_or(Value::Null)
    }

    fn read(conn: &Connection, id: &str) -> Value {
        row(&snapshot(conn, &Utc::now()).unwrap(), id)
    }

    fn current_action(conn: &Connection, kind: &str, id: &str) -> Value {
        json!({"kind":kind,"id":id,"occurrence":read(conn, id)["occurrence"]})
    }

    fn today() -> NaiveDate {
        date(&local_day(&Utc::now())).unwrap()
    }

    fn day(offset: i64) -> String {
        day_text(today() + Duration::days(offset))
    }

    fn submit(conn: &Connection, id: &str, asset: &str, at: &str, answer: &str, kind: &str) {
        conn.execute("INSERT OR IGNORE INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at) VALUES(?1,'reading','builtin','test',1,?1,?2,?2)",params![asset,at]).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,submitted_at,schema_version,created_at,updated_at) VALUES(?1,'reading',?2,'practice','completed',?3,?3,1,?3,?3)",params![id,asset,at]).unwrap();
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind) VALUES(?1,'q1',?2,1,?3)",params![id,json!(answer).to_string(),kind]).unwrap();
    }

    fn delete_attempt(conn: &Connection, id: &str) {
        crate::safety::with_delete_gate(conn, || {
            conn.execute("DELETE FROM attempts WHERE id=?1", [id])?;
            Ok(())
        })
        .unwrap();
    }

    fn insert_rule(conn: &Connection, id: &str, due: &str, created: &str) {
        let probe = json!({"skillKey":"reading.tfng","probeKind":"novel_item","avoidAssetIds":["avoid"]});
        conn.execute("INSERT INTO checklist_tasks(id,list_id,title,due_date,estimated_minutes,origin,skill_probe,why_text,armed_at,created_at,updated_at)
            VALUES(?1,'reading','',?2,15,'rule',?3,'private reason',?4,?4,?4)",
            params![id, due, probe.to_string(), created]).unwrap();
    }

    #[test]
    fn opening_checklist_counts_legacy_jiufen_once_and_ignores_incomplete_dates() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title":"听力","listId":"listening","autoCheck":true}));
        let end = Utc::now() - Duration::minutes(1);
        let wall = end.with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S").to_string();
        let armed = (end - Duration::days(2)).to_rfc3339();
        conn.execute("UPDATE checklist_tasks SET armed_at=?1 WHERE id=?2", params![armed,id]).unwrap();
        submit(&conn, "partial", "local", &day(-1), "A", "tfng");
        crate::ensure_asset_stub(&conn, "jiufen-native-l1", ielts_domain::domain::Activity::Listening, "Part 1", None).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,submitted_at,completed_at,duration_ms,schema_version,created_at,updated_at)
                      VALUES('old','listening','jiufen-native-l1','single','completed',?1,?2,?2,140000,1,?1,?1)",
                     params![armed,wall]).unwrap();
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind)
                      VALUES('old','q1','\"answer\"',1,'completion')", []).unwrap();
        for _ in 0..2 {
            let task = row(&act(&conn, json!({"kind":"read"})).unwrap(), &id);
            assert_eq!(task["automatic"], true);
            assert_eq!(instant(task["closedAt"].as_str().unwrap()).unwrap().timestamp(), end.timestamp());
        }
        let date = local_day(&end);
        let range = act(&conn, json!({"kind":"range","from":date,"to":date})).unwrap();
        let sessions = range["sessions"].as_array().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(instant(sessions[0]["end"].as_str().unwrap()).unwrap().timestamp(), end.timestamp());
        let unchanged: bool = conn.query_row(
            "SELECT submitted_at=?1 AND completed_at=?1 FROM attempts WHERE id='old'", [&wall], |r| r.get(0),
        ).unwrap();
        assert!(unchanged);
    }

    #[test]
    fn a_task_can_be_edited_closed_reopened_and_removed() {
        let (_dir, conn) = db();
        assert!(act(&conn, json!({"kind":"add","task":{"title":"  "}})).is_err());
        assert!(act(&conn, json!({"kind":"add","task":{"title":"x","dueDate":"2026-2-1"}})).is_err());
        assert!(act(&conn, json!({"kind":"add","task":{"title":"x","listId":"nope"}})).is_err());
        let id = add(&conn, json!({"title": " 整理错题 ", "dueDate": day(0)}));
        let task = read(&conn, &id);
        assert_eq!((&task["title"], &task["listId"], &task["autoCheck"]), (&json!("整理错题"), &json!("inbox"), &json!(false)));

        patch(&conn, &id, json!({"priority": 3, "pinned": true, "note": "第 3 章", "listId": "speaking", "minutes": 20})).unwrap();
        patch(&conn, &id, json!({"dueDate": null, "minutes": null})).unwrap();
        let task = read(&conn, &id);
        assert_eq!(task["priority"], 3);
        assert_eq!(task["listId"], "speaking");
        assert_eq!(task["note"], "第 3 章");
        assert!(task["dueDate"].is_null() && task["minutes"].is_null());
        assert!(patch(&conn, &id, json!({"priority": 4})).is_err());

        let done = act(&conn, json!({"kind":"complete","id":id})).unwrap();
        assert_eq!(row(&done, &id)["status"], "done");
        assert!(act(&conn, json!({"kind":"complete","id":id})).is_err());
        let open = act(&conn, json!({"kind":"reopen","id":id})).unwrap();
        assert!(row(&open, &id)["closedAt"].is_null());
        assert_eq!(row(&act(&conn, json!({"kind":"abandon","id":id})).unwrap(), &id)["status"], "abandoned");
        assert_eq!(row(&act(&conn, json!({"kind":"remove","id":id})).unwrap(), &id), Value::Null);
        assert!(act(&conn, json!({"kind":"remove","id":id})).is_err());
    }

    #[test]
    fn a_dragged_task_keeps_its_place_day_and_parent() {
        let (_dir, conn) = db();
        let [a, b, c] = ["a", "b", "c"].map(|title| add(&conn, json!({"title": title, "listId": "reading"})));
        let order = |result: &Value| {
            let mut tasks = result["tasks"].as_array().unwrap().clone();
            tasks.sort_by_key(|task| task["position"].as_i64());
            tasks.iter().map(|task| task["title"].as_str().unwrap().to_string()).collect::<String>()
        };
        let drag = |id: &str, patch: Value, anchor: Value| {
            act(&conn, json!({"kind": "move", "id": id, "patch": patch, "anchor": anchor}))
        };
        assert_eq!(order(&drag(&c, json!({}), json!({"id": a, "after": false})).unwrap()), "cab");
        assert_eq!(order(&drag(&c, json!({}), json!({"id": a, "after": true})).unwrap()), "acb");
        let d = add(&conn, json!({"title": "d"}));
        let moved = drag(&d, json!({"parentId": a, "dueDate": day(1)}), json!({"id": a, "after": true})).unwrap();
        assert_eq!(order(&moved), "adcb");
        let task = row(&moved, &d);
        assert_eq!((&task["parentId"], &task["listId"], &task["dueDate"]), (&json!(a), &json!("reading"), &json!(day(1))));
        // A refused move changes neither the parent nor the order.
        assert!(drag(&a, json!({"parentId": b}), json!({"id": b, "after": true})).is_err());
        assert!(drag(&b, json!({"dueDate": day(1)}), json!({"id": "gone", "after": true})).is_err());
        let result = act(&conn, json!({"kind": "read"})).unwrap();
        assert_eq!(order(&result), "adcb");
        assert!(row(&result, &b)["dueDate"].is_null());
    }

    #[test]
    fn a_start_time_needs_a_day_and_ends_by_midnight() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title": "精读", "startMinute": 540, "minutes": 60}));
        let task = read(&conn, &id);
        assert_eq!((&task["dueDate"], &task["startMinute"], &task["minutes"]), (&json!(day(0)), &json!(540), &json!(60)));
        assert!(patch(&conn, &id, json!({"startMinute": 1410})).is_err(), "would run past midnight");
        assert!(patch(&conn, &id, json!({"startMinute": 1440, "minutes": null})).is_err());
        patch(&conn, &id, json!({"startMinute": 1380})).unwrap();
        assert!(patch(&conn, &id, json!({"minutes": 61})).is_err());
        patch(&conn, &id, json!({"dueDate": null})).unwrap();
        assert!(read(&conn, &id)["startMinute"].is_null(), "no day, no time");

        patch(&conn, &id, json!({"dueDate": day(0), "startMinute": 600, "repeat": "1234567"})).unwrap();
        let done = act(&conn, current_action(&conn, "complete", &id)).unwrap();
        for task in done["tasks"].as_array().unwrap() {
            assert_eq!(task["startMinute"], 600, "the record and the next round keep the time");
        }
    }

    #[test]
    fn calendar_includes_overlapping_attempts_without_leaking_next_day_points() {
        let (_dir, conn) = db();
        let (midnight, _) = crate::local_day::day_bounds(&day(0)).unwrap();
        let at = |minutes| (instant(&midnight).unwrap() + Duration::minutes(minutes)).to_rfc3339();
        for (id, end, minutes) in [
            ("overnight", 20, 50), ("at-midnight", 0, 10), ("next-day", 30, 30),
            ("point", 1, 0), ("too-long", 40, 300),
        ] {
            submit(&conn, id, id, &at(end), "T", "tfng");
            conn.execute("UPDATE attempts SET duration_ms=?1 WHERE id=?2", params![minutes * 60_000, id]).unwrap();
        }
        submit(&conn, "first-save", "p1", &at(10), "T", "tfng");
        conn.execute("UPDATE attempts SET started_at=?1 WHERE id='first-save'", [at(-15)]).unwrap();
        let range = |n| act(&conn, json!({"kind":"range", "from":day(n), "to":day(n)})).unwrap();
        let yesterday = range(-1);
        let ids = |result: &Value| result["sessions"].as_array().unwrap().iter()
            .map(|item| item["record"]["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(ids(&yesterday), ["at-midnight", "first-save", "overnight"]);
        assert_eq!(yesterday["sessions"][2]["start"], at(-30));
        assert_eq!(yesterday["sessions"][2]["end"], at(20));
        assert_eq!(ids(&range(0)), ["point", "first-save", "overnight", "next-day", "too-long"]);
    }

    #[test]
    fn overnight_dictation_has_the_same_local_scores_in_day_week_and_month_views() {
        let (_dir, conn) = db();
        let (midnight, _) = crate::local_day::day_bounds("2026-12-16").unwrap();
        let at = |minutes| instant(&midnight).unwrap() + Duration::minutes(minutes);
        conn.execute("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at)
            VALUES('word','a','a','x','x')", []).unwrap();
        for (id, minute, grade) in [("tue", -5, 3), ("wed", 5, 1)] {
            let timestamp = at(minute).with_timezone(&chrono::FixedOffset::east_opt(3600).unwrap());
            conn.execute("INSERT INTO vocabulary_answer_log(id,item_id,session_id,answered_at,recognition,grade,answer_mode,practice_mode)
                VALUES(?1,'word','night',?2,3,?3,'dictation','dictation')", params![id, timestamp.to_rfc3339(), grade]).unwrap();
        }
        let sessions = |from: &str, to: &str| {
            act(&conn, json!({"kind":"range", "from":from, "to":to})).unwrap()["sessions"].clone()
        };
        let tue = sessions("2026-12-15", "2026-12-15");
        let wed = sessions("2026-12-16", "2026-12-16");
        assert_eq!(tue[0]["words"], json!({"mode":"dictation", "count":1, "correct":1}));
        assert_eq!(wed[0]["words"], json!({"mode":"dictation", "count":1, "correct":0}));
        let expected = json!([tue[0], wed[0]]);
        assert_eq!(sessions("2026-12-14", "2026-12-20"), expected);
        assert_eq!(sessions("2026-11-30", "2027-01-10"), expected);
    }

    #[test]
    fn a_range_holds_its_tasks_and_the_practice_done_in_it() {
        let (_dir, conn) = db();
        let range = |from: i64, to: i64| act(&conn, json!({"kind": "range", "from": day(from), "to": day(to)}));
        let titles = |result: &Value| {
            let mut titles: Vec<_> = result["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect();
            titles.sort();
            titles.join(",")
        };
        add(&conn, json!({"title": "a", "dueDate": day(1)}));
        add(&conn, json!({"title": "b", "dueDate": day(9)}));
        add(&conn, json!({"title": "c", "dueDate": day(0), "repeat": "1234567"}));
        add(&conn, json!({"title": "someday"}));
        let finished = add(&conn, json!({"title": "d"}));
        act(&conn, json!({"kind": "complete", "id": finished})).unwrap();
        assert_eq!(titles(&range(0, 6).unwrap()), "a,c,d");
        assert_eq!(titles(&range(7, 13).unwrap()), "b,c", "a repeating task reaches later weeks");
        assert!(range(1, 0).is_err());
        assert!(range(0, 42).is_err());

        let (midnight, _) = crate::local_day::day_bounds(&day(-1)).unwrap();
        let at = |minutes: i64| (instant(&midnight).unwrap() + Duration::minutes(minutes)).to_rfc3339();
        submit(&conn, "timed", "p1", &at(600), "T", "tfng");
        submit(&conn, "untimed", "p2", &at(700), "T", "tfng");
        submit(&conn, "left-open", "p3", &at(1200), "T", "tfng");
        submit(&conn, "instant", "p5", &at(1300), "T", "tfng");
        submit(&conn, "before", "p4", &at(-1), "T", "tfng");
        conn.execute("UPDATE attempts SET duration_ms=1200000 WHERE id='timed'", []).unwrap();
        conn.execute("UPDATE attempts SET started_at=?1 WHERE id='untimed'", [at(660)]).unwrap();
        conn.execute("UPDATE attempts SET started_at=?1 WHERE id='instant'", [(instant(&at(1300)).unwrap() - Duration::seconds(1)).to_rfc3339()]).unwrap();
        conn.execute("UPDATE attempts SET started_at=?1 WHERE id='left-open'", [at(60)]).unwrap();
        conn.execute("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('w','a','a','x','x')", []).unwrap();
        for (id, minutes, grade) in [("1", 800, 3), ("2", 805, 1), ("3", 900, 3)] {
            conn.execute("INSERT INTO vocabulary_answer_log(id,item_id,answered_at,recognition,grade,answer_mode,practice_mode)
                VALUES(?1,'w',?2,3,?3,'dictation','dictation')", params![id, at(minutes), grade]).unwrap();
        }
        let result = range(-1, -1).unwrap();
        let seen: Vec<_> = result["sessions"].as_array().unwrap().iter()
            .map(|s| (s["record"]["id"].as_str().map(str::to_owned), s["start"].as_str().map(|raw| instant(raw).unwrap().to_rfc3339())))
            .collect();
        assert_eq!(seen, [
            (Some("timed".into()), Some(at(580))),
            (Some("untimed".into()), Some(at(660))),
            (None, Some(at(800))),
            (None, None),
            (Some("left-open".into()), None),
            (Some("instant".into()), None),
        ]);
        assert_eq!(result["sessions"][2]["words"], json!({"mode": "dictation", "count": 2, "correct": 1}));
    }

    #[test]
    fn subtasks_are_one_level_and_follow_their_parent() {
        let (_dir, conn) = db();
        let parent = add(&conn, json!({"title": "套题", "listId": "reading"}));
        let child = add(&conn, json!({"title": "第一篇", "parentId": parent, "listId": "writing"}));
        assert_eq!(read(&conn, &child)["listId"], "reading");
        assert!(act(&conn, json!({"kind":"add","task":{"title":"x","parentId":child}})).is_err());
        let other = add(&conn, json!({"title": "另一个"}));
        assert!(patch(&conn, &parent, json!({"parentId": other})).is_err(), "a parent cannot become a child");
        assert!(patch(&conn, &other, json!({"parentId": other})).is_err());
        assert!(patch(&conn, &child, json!({"repeat": "1234567"})).is_err());
        patch(&conn, &other, json!({"parentId": parent})).unwrap();
        patch(&conn, &parent, json!({"listId": "listening"})).unwrap();
        assert_eq!(read(&conn, &other)["listId"], "listening");
        patch(&conn, &other, json!({"listId": "writing"})).unwrap();
        assert!(read(&conn, &other)["parentId"].is_null(), "moving a subtask alone detaches it");

        act(&conn, json!({"kind":"complete","id":parent})).unwrap();
        assert_eq!(read(&conn, &child)["status"], "done");
        let gone = act(&conn, json!({"kind":"remove","id":parent})).unwrap();
        assert_eq!(row(&gone, &child), Value::Null);
        assert_ne!(row(&gone, &other), Value::Null);
    }

    #[test]
    fn repeating_dates_skip_the_past_and_the_weekend() {
        let next = |days: &str, due: &str, today: &str| day_text(Repeat::try_from(days.to_string()).unwrap().next(date(due).unwrap(), date(today).unwrap()));
        assert_eq!(next("1234567", "2026-12-13", "2026-12-13"), "2026-12-14");
        assert_eq!(next("1234567", "2026-12-08", "2026-12-13"), "2026-12-14");
        assert_eq!(next("1234567", "2026-12-20", "2026-12-13"), "2026-12-21");
        // 2026-12-11 is a Friday.
        assert_eq!(next("12345", "2026-12-11", "2026-12-11"), "2026-12-14");
        assert_eq!(next("2", "2026-12-01", "2026-12-13"), "2026-12-15");
        assert_eq!(next("7", "2026-12-13", "2026-12-13"), "2026-12-20");
        assert_eq!(next("135", "2026-12-14", "2026-12-14"), "2026-12-16");
        assert_eq!(Repeat::try_from("5315".to_string()).unwrap().text(), "135");
        for bad in ["", "0", "18", "daily"] {
            assert!(Repeat::try_from(bad.to_string()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_repeat_ends_after_its_last_day() {
        let (_dir, conn) = db();
        let new = |until: i64| json!({"kind": "add", "task": {"title": "听写", "dueDate": day(0), "repeat": "1234567", "repeatUntil": day(until)}});
        assert!(act(&conn, new(-1)).is_err(), "cannot end before it starts");
        assert_eq!(act(&conn, json!({"kind": "read"})).unwrap()["tasks"], json!([]));
        let id = act(&conn, new(1)).unwrap()["createdId"].as_str().unwrap().to_string();
        assert_eq!((&read(&conn, &id)["repeat"], &read(&conn, &id)["repeatUntil"]), (&json!("1234567"), &json!(day(1))));
        act(&conn, current_action(&conn, "complete", &id)).unwrap();
        assert_eq!((&read(&conn, &id)["status"], &read(&conn, &id)["dueDate"]), (&json!("open"), &json!(day(1))));
        assert!(act(&conn, current_action(&conn, "skipCycle", &id)).is_err(), "there is no next one");
        let last = act(&conn, current_action(&conn, "complete", &id)).unwrap();
        assert_eq!(row(&last, &id)["status"], "done");
        assert_eq!(last["tasks"].as_array().unwrap().len(), 2);
        act(&conn, json!({"kind": "reopen", "id": id})).unwrap();
        patch(&conn, &id, json!({"repeat": null})).unwrap();
        assert!(read(&conn, &id)["repeatUntil"].is_null());
    }

    #[test]
    fn completing_a_repeating_task_keeps_a_record_and_moves_on() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title": "背单词", "listId": "vocabulary"}));
        patch(&conn, &id, json!({"repeat": "1234567"})).unwrap();
        assert_eq!(read(&conn, &id)["dueDate"], day(0), "a repeating task needs a date");
        let child = add(&conn, json!({"title": "第一组", "parentId": id}));
        act(&conn, current_action(&conn, "complete", &child)).unwrap();
        act(&conn, json!({"kind":"focus","id":id,"occurrence":read(&conn, &id)["occurrence"],"seconds":60})).unwrap();

        let result = act(&conn, current_action(&conn, "complete", &id)).unwrap();
        let current = row(&result, &id);
        assert_eq!((&current["status"], &current["dueDate"], &current["focusSeconds"]), (&json!("open"), &json!(day(1)), &json!(0)));
        assert_eq!(row(&result, &child)["status"], "open", "subtasks start over");
        let copies: Vec<_> = result["tasks"].as_array().unwrap().iter().filter(|task| task["status"] == "done").collect();
        assert_eq!(copies.len(), 1);
        assert_eq!((&copies[0]["dueDate"], &copies[0]["focusSeconds"]), (&json!(day(0)), &json!(60)));
        assert!(copies[0]["repeat"].is_null());

        let skipped = act(&conn, current_action(&conn, "skipCycle", &id)).unwrap();
        assert_eq!(row(&skipped, &id)["dueDate"], day(2));
        assert_eq!(skipped["tasks"].as_array().unwrap().iter().filter(|task| task["status"] == "done").count(), 1);
        patch(&conn, &id, json!({"dueDate": null})).unwrap();
        assert!(read(&conn, &id)["repeat"].is_null());
        assert!(act(&conn, json!({"kind":"skipCycle","id":id})).is_err());
    }

    #[test]
    fn repeated_clicks_and_late_focus_segments_never_reach_the_next_occurrence() {
        for kind in ["complete", "skipCycle"] {
            let (_dir, conn) = db();
            let parent = add(&conn, json!({"title":"daily","repeat":"1234567"}));
            let child = add(&conn, json!({"title":"part","parentId":parent,"dueDate":day(3)}));
            let action = current_action(&conn, kind, &parent);
            let occurrence = &action["occurrence"];
            assert!(occurrence.is_string());
            assert_eq!(read(&conn, &child)["occurrence"], *occurrence);
            assert!(act(&conn, json!({"kind":kind,"id":parent})).is_err(), "a reused id is ambiguous");
            let minute = |id: &str| json!({"kind":"focus","id":id,"occurrence":occurrence,"seconds":60});
            act(&conn, minute(&parent)).unwrap();
            act(&conn, minute(&parent)).unwrap();
            act(&conn, minute(&child)).unwrap();
            let result = act(&conn, action.clone()).unwrap();
            assert!(act(&conn, action.clone()).is_err(), "the same click was delivered twice");
            assert!(act(&conn, minute(&parent)).is_err());
            assert!(act(&conn, minute(&child)).is_err());
            assert!(act(&conn, json!({"kind":"complete","id":child,"occurrence":occurrence})).is_err());
            assert_eq!(read(&conn, &parent)["dueDate"], day(1));
            for id in [&parent, &child] {
                let task = read(&conn, id);
                assert_eq!(task["status"], "open");
                assert_ne!(task["occurrence"], *occurrence);
                assert_eq!(task["focusSeconds"], 0);
            }
            let closed = result["tasks"].as_array().unwrap().iter().filter(|t| t["status"] != "open").collect::<Vec<_>>();
            assert_eq!(closed.len(), 2);
            for task in closed {
                assert_eq!(task["status"], if kind == "complete" { "done" } else { "abandoned" });
                let id = task["id"].as_str().unwrap();
                let seconds: i64 = conn.query_row("SELECT sum(seconds) FROM sync_focus WHERE task_id=?1", [id], |row| row.get(0)).unwrap();
                assert_eq!(seconds, if task["title"] == "daily" { 120 } else { 60 });
                assert_eq!(task["focusSeconds"], seconds);
            }
        }
    }

    #[test]
    fn an_old_client_can_refresh_without_losing_unsegmented_focus_time() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title":"existing","repeat":"1234567"}));
        // Before sync, saved minutes had only a total on the task.
        conn.execute("UPDATE checklist_tasks SET focus_seconds=180 WHERE id=?1", [&id]).unwrap();
        for request in [
            json!({"kind":"complete","id":id}),
            json!({"kind":"focus","id":id,"seconds":60}),
            json!({"kind":"skipCycle","id":id}),
        ] {
            assert!(matches!(act(&conn, request), Err(DbError::Validation(code)) if code == STALE_OCCURRENCE));
        }
        let refreshed = row(&act(&conn, json!({"kind":"read"})).unwrap(), &id);
        assert_eq!(refreshed["focusSeconds"], 180);
        let occurrence = &refreshed["occurrence"];
        act(&conn, json!({"kind":"focus","id":id,"seconds":60,"occurrence":occurrence})).unwrap();
        let next = act(&conn, json!({"kind":"skipCycle","id":id,"occurrence":occurrence})).unwrap();
        assert_eq!(row(&next, &id)["focusSeconds"], 0);
        let old = next["tasks"].as_array().unwrap().iter().find(|t| t["status"] == "abandoned").unwrap();
        assert_eq!(old["focusSeconds"], 240);
        let segment: (String, i64) = conn.query_row("SELECT task_id,seconds FROM sync_focus", [],
            |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        assert_eq!(old["id"], segment.0);
        assert_eq!(segment.1, 60);
    }

    #[test]
    fn focus_rejects_a_closed_single_task_and_a_recurrence_changed_by_an_edit() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title":"one"}));
        let focus = json!({"kind":"focus","id":id,"seconds":60});
        act(&conn, focus.clone()).unwrap();
        act(&conn, json!({"kind":"complete","id":id})).unwrap();
        assert!(act(&conn, focus).is_err());
        assert_eq!(read(&conn, &id)["focusSeconds"], 60);
        let daily = add(&conn, json!({"title":"daily","repeat":"1234567"}));
        let complete = current_action(&conn, "complete", &daily);
        patch(&conn, &daily, json!({"dueDate":day(3)})).unwrap();
        assert!(act(&conn, complete).is_err());
        assert_eq!(read(&conn, &daily)["dueDate"], day(3));
    }

    #[test]
    fn advancing_a_parent_preserves_consumed_work_and_waits_for_the_next_cycle() {
        for action in ["complete", "skipCycle"] {
            let (_dir, conn) = db();
            let parent = add(&conn, json!({"title":"daily","listId":"reading","repeat":"1234567"}));
            let child = add(&conn, json!({"title":"first","parentId":parent,"autoCheck":true}));
            let other = add(&conn, json!({"title":"other","listId":"reading","autoCheck":true}));
            submit(&conn, "previous", "one", &Utc::now().to_rfc3339(), "x", "tfng");
            assert_eq!(read_after(&conn, &child)["receipt"]["attemptId"], "previous");
            let result = act(&conn, current_action(&conn, action, &parent)).unwrap();
            assert_eq!(row(&result, &child)["status"], "open");
            assert_eq!(row(&result, &other)["status"], "open", "the old receipt remains taken");
            let copies: Vec<_> = result["tasks"].as_array().unwrap().iter()
                .filter(|t| t["receipt"]["attemptId"] == "previous").collect();
            assert_eq!(copies.len(), 1);
            assert_ne!(copies[0]["id"], child);
            act(&conn, json!({"kind":"remove","id":other})).unwrap();
            submit(&conn, "today", "two", &Utc::now().to_rfc3339(), "x", "tfng");
            assert_eq!(read_after(&conn, &child)["status"], "open");
            let (next, _) = crate::local_day::day_bounds(&day(1)).unwrap();
            submit(&conn, "next", "three", &next, "x", "tfng");
            evidence::reconcile(&conn, &instant(&next).unwrap()).unwrap();
            assert_eq!(read(&conn, &child)["receipt"]["attemptId"], "next");
        }
    }

    #[test]
    fn automatic_parent_advancement_rearms_open_children_before_the_next_submission() {
        let (_dir, conn) = db();
        let parent = add(&conn, json!({"title":"daily","listId":"reading","repeat":"1234567","autoCheck":true}));
        let child = add(&conn, json!({"title":"child","parentId":parent,"autoCheck":true}));
        let stamp = Utc::now().to_rfc3339();
        submit(&conn, "one", "one", &stamp, "x", "tfng");
        submit(&conn, "two", "two", &stamp, "x", "tfng");
        assert_eq!(read_after(&conn, &child)["status"], "open");
        assert_eq!(read(&conn, &parent)["dueDate"], day(1));
    }

    #[test]
    fn overdue_work_stays_until_postponed_but_unused_suggestions_expire() {
        let (_dir, conn) = db();
        let late = add(&conn, json!({"title": "听力", "dueDate": day(-5)}));
        let later = add(&conn, json!({"title": "以后", "dueDate": day(3)}));
        let stamp = (Utc::now() - Duration::days(1)).to_rfc3339();
        insert_rule(&conn, "old-rule", &day(-1), &stamp);
        insert_rule(&conn, "new-rule", &day(0), &stamp);
        assert_eq!(read(&conn, &late)["dueDate"], day(-5));
        assert_eq!(read(&conn, "old-rule"), Value::Null);
        assert_eq!(read(&conn, "new-rule")["title"], skill_label("reading.tfng"));
        let moved = act(&conn, json!({"kind":"postponeOverdue"})).unwrap();
        assert_eq!(row(&moved, &late)["dueDate"], day(0));
        assert_eq!(row(&moved, &later)["dueDate"], day(3));
        assert_eq!(row(&moved, "old-rule"), Value::Null);
        // The day it belonged to still shows it.
        let past = act(&conn, json!({"kind":"range","from":day(-1),"to":day(-1)})).unwrap();
        assert_eq!(row(&past, "old-rule")["status"], "open");
    }

    #[test]
    fn changing_a_suggestions_goal_makes_it_the_learners_own() {
        let (_dir, conn) = db();
        let stamp = (Utc::now() - Duration::hours(1)).to_rfc3339();
        insert_rule(&conn, "rule", &day(0), &stamp);
        let label = skill_label("reading.tfng");
        patch(&conn, "rule", json!({"title": label, "priority": 2, "dueDate": day(1)})).unwrap();
        assert_eq!(read(&conn, "rule")["origin"], "rule", "rescheduling keeps the hypothesis");
        patch(&conn, "rule", json!({"listId": "writing"})).unwrap();
        let task = read(&conn, "rule");
        assert_eq!((&task["origin"], &task["title"], &task["skill"]), (&json!("user"), &json!(label), &json!("")));
        assert!(task["why"].is_null());
    }

    #[test]
    fn lists_are_editable_except_the_built_in_ones() {
        let (_dir, conn) = db();
        let result = act(&conn, json!({"kind":"addList","name":"考前冲刺","color":"sky"})).unwrap();
        let list = result["createdId"].as_str().unwrap().to_string();
        let ids: Vec<_> = result["lists"].as_array().unwrap().iter().map(|list| list["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["inbox", "reading", "listening", "writing", "speaking", "vocabulary", list.as_str()]);
        assert!(act(&conn, json!({"kind":"addList","name":"x","color":"neon"})).is_err());
        act(&conn, json!({"kind":"updateList","id":list,"name":"冲刺","color":"olive"})).unwrap();
        assert!(act(&conn, json!({"kind":"updateList","id":"reading","name":"x","color":"olive"})).is_err());
        assert!(act(&conn, json!({"kind":"removeList","id":"reading"})).is_err());
        let task = add(&conn, json!({"title": "模考", "listId": list}));
        let removed = act(&conn, json!({"kind":"removeList","id":list})).unwrap();
        assert_eq!(row(&removed, &task)["listId"], "inbox");
        assert_eq!(removed["lists"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn only_tasks_bound_to_practice_close_by_themselves() {
        let (_dir, conn) = db();
        let chore = add(&conn, json!({"title": "整理错题", "listId": "reading", "dueDate": day(0)}));
        let future = add(&conn, json!({"title": "明天的", "listId": "reading", "dueDate": day(1), "autoCheck": true}));
        let practice = add(&conn, json!({"title": "练一篇", "listId": "reading"}));
        let launched = act(&conn, json!({"kind":"launch","id":practice})).unwrap();
        assert!(launched.get("assetId").is_some_and(Value::is_null), "no unseen passage in an empty library");
        assert_eq!(row(&launched, &practice)["autoCheck"], true);

        submit(&conn, "first", "p1", &Utc::now().to_rfc3339(), "TRUE", "tfng");
        let task = read_after(&conn, &practice);
        assert_eq!(task["status"], "done");
        assert_eq!(task["receipt"]["attemptId"], "first");
        assert_eq!((&task["receipt"]["correct"], &task["receipt"]["total"]), (&json!(1), &json!(1)));
        assert_eq!(read(&conn, &chore)["status"], "open");
        assert_eq!(read(&conn, &future)["status"], "open");

        // Undoing an automatic check-in must not be undone by the same submission.
        act(&conn, json!({"kind":"reopen","id":practice})).unwrap();
        assert_eq!(read_after(&conn, &practice)["status"], "open");
        submit(&conn, "second", "p2", &Utc::now().to_rfc3339(), "TRUE", "tfng");
        assert_eq!(read_after(&conn, &practice)["receipt"]["attemptId"], "second");

        // Clearing history keeps finished work finished, without a score.
        delete_attempt(&conn, "second");
        let task = read_after(&conn, &practice);
        assert_eq!((&task["status"], &task["automatic"]), (&json!("done"), &json!(true)));
        assert!(task["receipt"].is_null());
    }

    fn read_after(conn: &Connection, id: &str) -> Value {
        row(&act(conn, json!({"kind": "read"})).unwrap(), id)
    }

    #[test]
    fn a_daily_practice_task_collects_one_submission_per_day() {
        let (_dir, conn) = db();
        let noon = |offset: i64| {
            let (start, _) = crate::local_day::day_bounds(&day(offset)).unwrap();
            instant(&start).unwrap() + Duration::hours(12)
        };
        let id = add(&conn, json!({"title": "每天一篇", "listId": "reading", "dueDate": day(-3), "autoCheck": true}));
        conn.execute("UPDATE checklist_tasks SET repeat_days='1234567', armed_at=?1 WHERE id=?2", params![noon(-4).to_rfc3339(), id]).unwrap();
        submit(&conn, "d3", "a", &noon(-3).to_rfc3339(), "x", "tfng");
        submit(&conn, "d3-again", "b", &(noon(-3) + Duration::hours(1)).to_rfc3339(), "x", "tfng");
        submit(&conn, "d1", "c", &noon(-1).to_rfc3339(), "x", "tfng");
        assert_eq!(read_after(&conn, &id)["dueDate"], day(0));
        let receipts: Vec<String> = conn
            .prepare("SELECT receipt_id FROM checklist_tasks WHERE receipt_id IS NOT NULL ORDER BY closed_at")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(receipts, ["d3", "d1"]);
    }

    #[test]
    fn only_one_new_matching_submission_validates_a_probe() {
        let (_dir, conn) = db();
        let day = day(-2);
        let (from, to) = crate::local_day::day_bounds(&day).unwrap();
        let start = instant(&from).unwrap();
        let stamp = |minute| (start + Duration::minutes(minute)).to_rfc3339();
        let window = WeeklyWindow::new("week", start, instant(&to).unwrap());
        insert_rule(&conn, "probe", &day, &stamp(2));
        submit(&conn, "early", "seen", &stamp(1), "TRUE", "tfng");
        submit(&conn, "repeat", "seen", &stamp(3), "TRUE", "tfng");
        submit(&conn, "excluded", "avoid", &stamp(4), "TRUE", "tfng");
        submit(&conn, "wrong", "another", &stamp(5), "TRUE", "matching");
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind)
            VALUES('wrong','q2','null',0,'tfng')", []).unwrap();
        submit(&conn, "blank", "blank", &stamp(6), "", "tfng");
        assert_eq!(weekly_checks(&conn, &window).unwrap()[0]["execution"], "unknown");
        conn.execute("INSERT INTO checklist_tasks(id,list_id,title,due_date,origin,armed_at,created_at,updated_at)
            VALUES('custom','reading','generic',?1,'user',?2,?2,?2)", params![day, stamp(7)]).unwrap();
        submit(&conn, "fresh", "unseen", &stamp(8), "TRUE", "true_false_not_given");
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind,weight)
            VALUES ('fresh','q2','null',0,'tfng',1),
                   ('fresh','q3','[]',0,'tfng',1),
                   ('fresh','q4','null',0,'matching',1),
                   ('fresh','q5','null',NULL,'tfng',1),
                   ('fresh','q6','null',0,'tfng',0)", []).unwrap();
        let view = act(&conn, json!({"kind":"range","from":day,"to":day})).unwrap();
        let probe = row(&view, "probe");
        assert_eq!(probe["receipt"]["attemptId"], "fresh");
        assert_eq!((&probe["receipt"]["correct"], &probe["receipt"]["total"]), (&json!(1), &json!(3)));
        assert_eq!(row(&view, "custom")["status"], "open", "one submission closes one task");

        let package = crate::create_backup_package(&conn, "test").unwrap();
        let (_restored_dir, restored) = db();
        let report = crate::import_backup(&restored, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(act(&restored, json!({"kind":"range","from":day,"to":day})).unwrap(), view);
        delete_attempt(&restored, "fresh");
        let unproven = weekly_checks(&restored, &window).unwrap();
        assert_eq!(unproven[0]["execution"], "unknown", "a deleted attempt is no evidence");
        assert!(unproven[0].get("result").is_none());

        let checks = weekly_checks(&conn, &window).unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0]["execution"], "submitted");
        assert_eq!(checks[0]["day"], day);
        assert_eq!(checks[0]["result"], json!({"correct":1,"total":3}));
        assert!(!checks[0].to_string().contains("private reason"));
        conn.execute("UPDATE checklist_tasks SET receipt_id=NULL WHERE id='probe'", []).unwrap();
        let manual = weekly_checks(&conn, &window).unwrap();
        assert_eq!(manual[0]["execution"], "manual");
        assert!(manual[0].get("result").is_none());
    }

    #[test]
    fn a_shipped_daily_plan_still_gets_its_automatic_check_in() {
        let (_dir, conn) = db();
        let day = day(-1);
        let (from, _) = crate::local_day::day_bounds(&day).unwrap();
        let stamp = |minute| (instant(&from).unwrap() + Duration::minutes(minute)).to_rfc3339();
        conn.execute("INSERT INTO study_plans(id,user_id,goal,available_minutes,created_at,updated_at) VALUES(?1,'local','x',15,?2,?2)", params![format!("daily:{day}"), stamp(1)]).unwrap();
        conn.execute("INSERT INTO study_plan_items(id,plan_id,skill_probe,why_text,estimated_minutes,created_at) VALUES('old',?1,'reading','读一篇',15,?2)", params![format!("daily:{day}"), stamp(1)]).unwrap();
        crate::safety::with_delete_gate(&conn, || {
            conn.execute("DELETE FROM checklist_lists", [])?;
            Ok(())
        })
        .unwrap();
        submit(&conn, "attempt", "asset", &stamp(9), "TRUE", "tfng");
        crate::migrate::carry_rows_from(&conn, 9).unwrap();
        let task = read_after(&conn, "old");
        assert_eq!((&task["status"], &task["receipt"]["attemptId"]), (&json!("done"), &json!("attempt")));
        assert!(crate::load_latest_study_plan(&conn, "local").unwrap().is_none());
    }

    #[test]
    fn ungraded_writing_and_dictation_session_have_distinct_receipts() {
        let (_dir, conn) = db();
        let essay = add(&conn, json!({"title": "写一篇", "listId": "writing", "autoCheck": true}));
        let words = add(&conn, json!({"title": "听写", "listId": "vocabulary", "autoCheck": true}));
        let more = add(&conn, json!({"title": "再听写", "listId": "vocabulary", "autoCheck": true}));
        let at = Utc::now().to_rfc3339();
        conn.execute("INSERT INTO attempts(id,activity,mode,status,started_at,submitted_at,content_text,schema_version,created_at,updated_at) VALUES('essay','writing','practice','submitted',?1,?1,'content',1,?1,?1)",[&at]).unwrap();
        conn.execute("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('word','word','word',?1,?1)",[&at]).unwrap();
        for grade in [1, 3] {
            conn.execute("INSERT INTO vocabulary_answer_log(id,item_id,session_id,answered_at,recognition,grade,answer_mode,practice_mode) VALUES(?1,'word','session',?2,1,?1,'dictation','dictation')",params![grade,at]).unwrap();
        }
        let result = act(&conn, json!({"kind": "read"})).unwrap();
        assert_eq!(row(&result, &essay)["status"], "done");
        assert!(row(&result, &essay)["receipt"]["band"].is_null());
        assert_eq!(row(&result, &words)["receipt"]["correct"], 1);
        assert_eq!(row(&result, &words)["receipt"]["total"], 2);
        assert_eq!(row(&result, &more)["status"], "open");
    }

    fn seed_review_need(conn: &Connection) {
        let now = Utc::now();
        for index in 0..4 {
            let id = format!("ev-{index}");
            let stamp = (now - Duration::minutes(10 - index)).to_rfc3339();
            let payload = json!({"attemptId":id,"assetId":id,"questionId":"q1","attemptOrdinal":1,
                "isCorrect":false,"questionKind":"tfng","changeCount":0,"visitCount":1,"elapsedMs":900,"firstTryCorrect":false});
            conn.execute("INSERT INTO learning_events (id,user_id,event_type,source_kind,source_id,idempotency_key,
                activity,asset_id,question_id,occurred_at,payload_json,schema_version,consolidation_state,sensitivity,created_at,updated_at)
                VALUES (?1,'local','reading_question_outcome','test',?1,?1,'reading',?1,'q1',?2,?3,1,'pending','normal',?2,?2)",
                params![id,stamp,payload.to_string()]).unwrap();
        }
    }

    #[test]
    fn expired_suggestions_take_no_slots_and_full_checklists_still_load() {
        let (_dir, conn) = db();
        seed_review_need(&conn);
        let now = Utc::now();
        conn.execute(
            "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<500)
             INSERT INTO checklist_tasks(id,list_id,title,due_date,origin,created_at,updated_at)
             SELECT x,'reading','old',?1,'rule',?2,?2 FROM n",
            params![day(-1), now.to_rfc3339()],
        ).unwrap();
        assert_eq!(tasks::available_slots(&conn, &day(0)).unwrap(), 500);
        add(&conn, json!({"title":"mine"}));
        conn.execute("UPDATE checklist_tasks SET due_date=?1 WHERE origin='rule' AND id<>'1'", [day(0)]).unwrap();
        assert_eq!(tasks::available_slots(&conn, &day(0)).unwrap(), 0);
        let result = act(&conn, json!({"kind":"read"})).unwrap();
        assert_eq!(result["tasks"].as_array().unwrap().len(), 500);
        assert!(act(&conn, json!({"kind":"add","task":{"title":"overflow"}})).is_err());
        act(&conn, json!({"kind":"remove","id":"2"})).unwrap();
        let suggestion = |skill: &str| NewTask {
            list_id: Some("reading".into()),
            probe: Some(json!({"skillKey":skill})),
            ..NewTask::default()
        };
        suggest::plant(&conn, vec![suggestion("reading.tfng"), suggestion("reading.matching")], &now).unwrap();
        assert_eq!(tasks::available_slots(&conn, &day(0)).unwrap(), 0);
    }

    #[test]
    fn learning_events_seed_once_even_after_removing_every_suggestion() {
        let (_dir, conn) = db();
        seed_review_need(&conn);
        let result = act(&conn, json!({"kind": "read"})).unwrap();
        let task = &result["tasks"][0];
        assert_eq!((&task["skill"], &task["listId"], &task["origin"]), (&json!("reading.tfng"), &json!("reading"), &json!("rule")), "{result}");
        assert_eq!(task["dueDate"], day(0));
        assert_eq!(result, act(&conn, json!({"kind": "read"})).unwrap());
        let listed = agenda(&conn, None, None, &Utc::now()).unwrap();
        assert_eq!(listed["tasks"][0]["list"], "阅读");
        for task in result["tasks"].as_array().unwrap() {
            act(&conn, json!({"kind": "remove", "id": task["id"]})).unwrap();
        }
        assert_eq!(act(&conn, json!({"kind": "read"})).unwrap()["tasks"], json!([]));
    }
}
