mod schedule_tests {
    use super::*;
    use chrono::{Local, NaiveDateTime, TimeZone};
    use ielts_domain::companion::ScheduleEdit;

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = crate::open_connection(&crate::DbOpenOptions::create(dir.path().join("list.db"))).unwrap();
        crate::migrate(&mut conn).unwrap();
        (dir, conn)
    }

    fn add(conn: &Connection, task: Value) -> String {
        let action = serde_json::from_value(json!({"kind": "add", "task": task})).unwrap();
        apply(conn, action).unwrap()["createdId"].as_str().unwrap().into()
    }

    fn day(offset: i64) -> String {
        day_text(date(&local_day(&Utc::now())).unwrap() + Duration::days(offset))
    }

    /// The local `minute` of the day `offset` days from today.
    fn at(offset: i64, minute: u32) -> DateTime<Utc> {
        let day = date(&day(offset)).unwrap();
        let local = NaiveDateTime::new(day, chrono::NaiveTime::from_hms_opt(minute / 60, minute % 60, 0).unwrap());
        Local.from_local_datetime(&local).earliest().unwrap().with_timezone(&Utc)
    }

    const MORNING: u32 = 8 * 60;

    fn edit(conn: &Connection, request: Value, used: usize) -> DbResult<Edited> {
        let tx = conn.unchecked_transaction()?;
        let done = edit_schedule(&tx, &request, used, &at(0, MORNING))?;
        tx.commit()?;
        Ok(done)
    }

    fn task(conn: &Connection, id: &str) -> Value {
        let tasks = snapshot(conn, &Utc::now()).unwrap();
        tasks["tasks"].as_array().unwrap().iter().find(|task| task["id"] == id).cloned().unwrap_or(Value::Null)
    }

    fn all_titles(conn: &Connection) -> Vec<String> {
        let mut stmt = conn.prepare("SELECT title FROM checklist_tasks WHERE title <> '' ORDER BY title").unwrap();
        stmt.query_map([], |row| row.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn free_time_skips_overlaps_short_gaps_and_the_end_of_the_day() {
        use super::nina::free_slots;
        assert_eq!(free_slots(vec![(540, 600), (570, 660)], 420), [(420, 540), (660, 1380)]);
        assert_eq!(free_slots(vec![(435, 600)], 420), [(600, 1380)], "a 15 minute gap is no slot");
        assert_eq!(free_slots(vec![(1300, 1440)], 420), [(420, 1300)], "a task into midnight ends the day");
        assert_eq!(free_slots(vec![(0, 1440)], 420), []);
        assert_eq!(free_slots(vec![], 1400), [], "after the window nothing is free");
        assert_eq!(free_slots(vec![], 1320), [(1320, 1380)]);
    }

    #[test]
    fn the_plan_has_the_clock_busy_hours_and_the_free_ones() {
        let (_dir, conn) = db();
        let timed = add(&conn, json!({"title": "读", "dueDate": day(0), "startMinute": 16 * 60, "minutes": 60}));
        add(&conn, json!({"title": "每天", "dueDate": day(0), "startMinute": 9 * 60, "minutes": 30, "repeat": "1234567"}));
        add(&conn, json!({"title": "无日期"}));
        let (midnight, _) = crate::local_day::day_bounds(&day(0)).unwrap();
        let ten = (instant(&midnight).unwrap() + Duration::minutes(600)).to_rfc3339();
        conn.execute("INSERT INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at) VALUES('p','reading','builtin','t',1,'p',?1,?1)", [&ten]).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,submitted_at,duration_ms,title_snapshot,schema_version,created_at,updated_at)
            VALUES('a','reading','p','practice','completed',?1,?1,1200000,'Passage 1',1,?1,?1)", [&ten]).unwrap();
        let now = at(0, 8 * 60 + 3);
        let plan = agenda(&conn, None, None, &now).unwrap();
        assert_eq!(plan["today"], day(0));
        assert_eq!(plan["time"], "08:03");
        assert_eq!(plan["tasks"].as_array().unwrap().len(), 3);
        let row = plan["tasks"].as_array().unwrap().iter().find(|row| row["id"] == timed).unwrap();
        assert_eq!((row["start"].as_str(), row["end"].as_str(), row["list"].as_str()), (Some("16:00"), Some("17:00"), Some("收集箱")));
        assert_eq!(plan["sessions"][0]["start"], "09:40");
        assert_eq!(plan["sessions"][0]["title"], "Passage 1");
        let free = |n: usize| -> Vec<String> { plan["free"][n]["free"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().into()).collect() };
        // From the next five minutes on; the repeat, the practice and a 10 minute gap are out.
        assert_eq!(free(0), ["08:05-09:00", "10:00-16:00", "17:00-23:00"]);
        assert_eq!(free(1), ["07:00-09:00", "09:30-23:00"]);
        assert_eq!(plan["free"].as_array().unwrap().len(), 7);
        assert!(agenda(&conn, Some(&day(0)), Some(&day(14)), &now).is_err());
        assert!(agenda(&conn, Some(&day(3)), Some(&day(2)), &now).is_err());
        assert_eq!(agenda(&conn, Some(&day(0)), Some(&day(13)), &now).unwrap()["free"].as_array().unwrap().len(), 14);
    }

    #[test]
    fn a_long_plan_says_how_much_it_left_out() {
        let (_dir, conn) = db();
        for n in 0..32 {
            add(&conn, json!({"title": format!("t{n}"), "dueDate": day(1)}));
        }
        let plan = agenda(&conn, None, None, &at(0, MORNING)).unwrap();
        assert_eq!(plan["tasks"].as_array().unwrap().len(), 30);
        assert_eq!(plan["omittedTasks"], 2);
    }

    #[test]
    fn adding_changing_and_abandoning_in_one_go() {
        let (_dir, conn) = db();
        let old = add(&conn, json!({"title": "旧计划", "dueDate": day(1), "startMinute": 14 * 60, "minutes": 60}));
        let drop = add(&conn, json!({"title": "不做了", "dueDate": day(2)}));
        let done = edit(&conn, json!({
            "add": [{"title": "做一篇阅读", "list": "阅读", "date": day(0), "start": "14:00", "minutes": 60, "autoCheck": true}],
            "change": [{"id": old, "start": "16:00", "minutes": 45}, {"id": drop, "abandon": true}],
        }), 0).unwrap();
        let kinds: Vec<_> = done.edits.iter().map(|edit| edit.kind.as_str()).collect();
        assert_eq!(kinds, ["added", "changed", "abandoned"]);
        assert_eq!(done.edits[0].after["dueDate"], day(0));
        assert_eq!(done.edits[0].after["startMinute"], 840);
        assert_eq!(done.edits[1].before, json!({"dueDate": day(1), "startMinute": 840, "minutes": 60}));
        assert_eq!(done.edits[1].after, json!({"dueDate": day(1), "startMinute": 960, "minutes": 45}));
        assert_eq!(done.edits[2].before, json!({"status": "open"}));
        assert_eq!(done.reply["remaining"], 5);
        assert_eq!(done.reply["done"][1]["end"], "16:45");
        assert_eq!(task(&conn, &old)["startMinute"], 960);
        assert_eq!(task(&conn, &drop)["status"], "abandoned");
        let added = task(&conn, &done.edits[0].task_id);
        assert_eq!((added["origin"].as_str(), added["autoCheck"].as_bool(), added["listId"].as_str()), (Some("nina"), Some(true), Some("reading")));
    }

    #[test]
    fn one_bad_item_changes_nothing() {
        let (_dir, conn) = db();
        let old = add(&conn, json!({"title": "旧计划", "dueDate": day(1)}));
        let before = all_titles(&conn);
        for request in [
            json!({"add": [{"title": "新的", "list": "阅读"}], "change": [{"id": "task-nope", "title": "x"}]}),
            json!({"add": [{"title": "新的", "list": "阅读"}, {"title": "错的", "list": "数学"}]}),
            json!({"add": [{"title": "新的", "list": "阅读"}], "change": [{"id": old, "title": "改了"}, {"id": old, "minutes": 5}]}),
            json!({"add": [{"title": "新的", "list": "阅读", "start": "25:00"}]}),
            json!({"change": [{"id": old}]}),
            json!({"change": [{"id": old, "abandon": true, "title": "x"}]}),
            json!({"add": [{"title": "新的", "list": "阅读", "colour": "red"}]}),
        ] {
            let error = edit(&conn, request.clone(), 0).err().unwrap_or_else(|| panic!("accepted {request}")).to_string();
            assert!(!error.is_empty());
            assert_eq!(all_titles(&conn), before, "{request}");
        }
        let error = edit(&conn, json!({"add": [{"title": "x", "list": "数学"}]}), 0).err().unwrap().to_string();
        assert!(error.contains("add 第 1 项") && error.contains("阅读"), "{error}");
        assert_eq!(task(&conn, &old)["title"], "旧计划");
    }

    #[test]
    fn nothing_lands_in_the_past_and_only_open_tasks_change() {
        let (_dir, conn) = db();
        let open = add(&conn, json!({"title": "待办", "dueDate": day(1)}));
        let closed = add(&conn, json!({"title": "做完了", "dueDate": day(1)}));
        apply(&conn, serde_json::from_value(json!({"kind": "complete", "id": closed})).unwrap()).unwrap();
        let rejected = |request: Value| edit(&conn, request, 0).err().unwrap().to_string();
        assert!(rejected(json!({"add": [{"title": "x", "list": "阅读", "date": day(-1)}]})).contains("不能早于今天"));
        assert!(rejected(json!({"add": [{"title": "x", "list": "阅读", "start": "07:30"}]})).contains("已过"));
        assert!(rejected(json!({"change": [{"id": open, "date": day(-1)}]})).contains("不能早于今天"));
        assert!(rejected(json!({"change": [{"id": open, "date": day(0), "start": "07:00"}]})).contains("已过"));
        assert!(rejected(json!({"change": [{"id": closed, "title": "x"}]})).contains("未完成"));
        assert!(rejected(json!({"change": [{"id": closed, "abandon": true}]})).contains("未完成"));
        assert!(rejected(json!({"add": [{"title": "x", "list": "阅读", "date": "明天"}]})).contains("YYYY-MM-DD"));
        assert!(rejected(json!({"add": [{"title": "x", "list": "阅读", "date": day(0), "start": "23:30", "minutes": 60}]})).contains("24:00"));
        // Later today is fine, and so is a task that was already overdue when only its text changes.
        edit(&conn, json!({"add": [{"title": "x", "list": "阅读", "start": "08:00"}]}), 0).unwrap();
        conn.execute("UPDATE checklist_tasks SET due_date=?1 WHERE id=?2", params![day(-3), open]).unwrap();
        edit(&conn, json!({"change": [{"id": open, "title": "还没做"}]}), 0).unwrap();
    }

    #[test]
    fn eight_items_a_turn_across_calls() {
        let (_dir, conn) = db();
        let items = |n: usize| -> Vec<Value> { (0..n).map(|i| json!({"title": format!("任务{i}"), "list": "收集箱"})).collect() };
        assert!(edit(&conn, json!({"add": items(9)}), 0).is_err());
        assert!(edit(&conn, json!({"add": items(0)}), 0).is_err());
        let first = edit(&conn, json!({"add": items(5)}), 0).unwrap();
        let rejected = edit(&conn, json!({"add": items(4)}), first.edits.len()).err().unwrap().to_string();
        assert!(rejected.contains("最多 8 项"), "{rejected}");
        assert_eq!(edit(&conn, json!({"add": [{"title": "最后三项之一", "list": "收集箱"}]}), 7).unwrap().reply["remaining"], 0);
        assert_eq!(all_titles(&conn).len(), 6);
    }

    #[test]
    fn a_retried_add_plans_nothing_twice() {
        let (_dir, conn) = db();
        let request = json!({"add": [{"title": "背单词", "list": "词汇", "date": day(1)}]});
        let first = edit(&conn, request.clone(), 0).unwrap();
        let again = edit(&conn, request, 1).unwrap();
        assert!(again.edits.is_empty());
        assert_eq!(again.reply["done"][0]["id"], first.edits[0].task_id);
        assert_eq!(all_titles(&conn), ["背单词"]);
    }

    #[test]
    fn overlaps_are_written_and_reported() {
        let (_dir, conn) = db();
        add(&conn, json!({"title": "已有的", "dueDate": day(1), "startMinute": 10 * 60 + 30, "minutes": 60}));
        add(&conn, json!({"title": "每天晨读", "dueDate": day(0), "startMinute": 9 * 60, "minutes": 30, "repeat": "1234567"}));
        let done = edit(&conn, json!({"add": [
            {"title": "冲突的", "list": "阅读", "date": day(1), "start": "10:00", "minutes": 60},
            {"title": "紧挨着", "list": "阅读", "date": day(1), "start": "11:30", "minutes": 30},
            {"title": "撞晨读", "list": "阅读", "date": day(3), "start": "09:15", "minutes": 30},
        ]}), 0).unwrap();
        let conflicts = done.reply["conflicts"].as_array().unwrap();
        let pairs: Vec<_> = conflicts.iter().map(|c| (c["task"].as_str().unwrap(), c["with"].as_str().unwrap(), c["time"].as_str().unwrap())).collect();
        assert_eq!(pairs, [("冲突的", "已有的", "10:30-11:30"), ("撞晨读", "每天晨读", "09:00-09:30")]);
        assert_eq!(done.edits.len(), 3, "all three are written");
    }

    #[test]
    fn moving_a_repeating_task_follows_the_checklist() {
        let (_dir, conn) = db();
        let monday = (1..=7).map(day).find(|day| date(day).unwrap().weekday().number_from_monday() == 1).unwrap();
        let sunday = day_text(date(&monday).unwrap() - Duration::days(1));
        let weekly = add(&conn, json!({"title": "周日复盘", "dueDate": sunday, "repeat": "7", "repeatUntil": day_text(date(&sunday).unwrap() + Duration::days(60))}));
        let every_day = add(&conn, json!({"title": "每天", "dueDate": day(1), "repeat": "1234567"}));
        let done = edit(&conn, json!({"change": [{"id": weekly, "date": monday}, {"id": every_day, "date": day(2)}]}), 0).unwrap();
        let moved = task(&conn, &weekly);
        assert_eq!((moved["dueDate"].as_str(), moved["repeat"].as_str()), (Some(monday.as_str()), Some("1")), "every Sunday became every Monday");
        assert_eq!(moved["repeatUntil"], json!(day_text(date(&sunday).unwrap() + Duration::days(60))));
        assert_eq!(task(&conn, &every_day)["repeat"], "1234567");
        assert_eq!(done.edits[0].before["repeat"], "7");
        undo_edits(&conn, &done.edits, &Utc::now()).unwrap();
        let back = task(&conn, &weekly);
        assert_eq!((back["dueDate"].as_str(), back["repeat"].as_str()), (Some(sunday.as_str()), Some("7")));
    }

    fn outcomes(conn: &Connection, edits: &[ScheduleEdit]) -> Vec<&'static str> {
        undo_edits(conn, edits, &Utc::now()).unwrap()
    }

    #[test]
    fn undo_leaves_a_finished_task_alone() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title": "写作", "dueDate": day(1), "startMinute": 600}));
        let done = edit(&conn, json!({"change": [{"id": id, "start": "11:00"}]}), 0).unwrap();
        assert_eq!(done.edits[0].after, json!({"dueDate": day(1), "startMinute": 660}));
        apply(&conn, serde_json::from_value(json!({"kind": "complete", "id": id})).unwrap()).unwrap();
        assert_eq!(outcomes(&conn, &done.edits), ["skipped"]);
        assert_eq!(task(&conn, &id)["startMinute"], 660);
    }

    #[test]
    fn a_suggestion_keeps_its_evidence_and_a_shared_name_means_the_built_in_list() {
        let (_dir, conn) = db();
        let id = add(&conn, json!({"title": "判断题"}));
        conn.execute("UPDATE checklist_tasks SET origin='rule', why_text='证据' WHERE id=?1", [&id]).unwrap();
        assert!(edit(&conn, json!({"change": [{"id": id, "title": "改名"}]}), 0).is_err());
        edit(&conn, json!({"change": [{"id": id, "date": day(1)}]}), 0).unwrap();
        assert_eq!(task(&conn, &id)["why"], "证据");
        conn.execute("INSERT INTO checklist_lists(id,name,color,builtin,position,created_at,updated_at)
            SELECT 'list-1','阅读',color,0,99,created_at,updated_at FROM checklist_lists WHERE id='reading'", []).unwrap();
        for n in 0..5 {
            let done = edit(&conn, json!({"add": [{"title": format!("{n}"), "list": "阅读"}]}), 0).unwrap();
            assert_eq!(done.edits[0].after["listId"], "reading");
        }
    }

    #[test]
    fn a_long_plan_stays_below_what_the_tool_channel_cuts() {
        let (_dir, conn) = db();
        for n in 0..40 {
            add(&conn, json!({"title": "很长的标题".repeat(30), "dueDate": day(n % 14), "startMinute": 600 + n}));
        }
        let plan = agenda(&conn, None, Some(&day(13)), &at(0, MORNING)).unwrap();
        assert!(plan.to_string().len() < 8192);
        let shown = plan["tasks"].as_array().unwrap().len();
        assert!(shown > 3);
        assert_eq!(plan["omittedTasks"], 40 - shown);
        assert_eq!(plan["free"].as_array().unwrap().len(), 14);
    }

    #[test]
    fn undo_keeps_a_new_task_the_learner_has_worked_on() {
        let (_dir, conn) = db();
        let done = edit(&conn, json!({"add": [{"title": "写了备注", "list": "写作"}, {"title": "加了子任务", "list": "写作"}]}), 0).unwrap();
        let [noted, parent] = [&done.edits[0].task_id, &done.edits[1].task_id];
        let note = json!({"kind": "update", "id": noted, "patch": {"note": "先列提纲"}});
        apply(&conn, serde_json::from_value(note).unwrap()).unwrap();
        add(&conn, json!({"title": "子任务", "parentId": parent}));
        assert_eq!(outcomes(&conn, &done.edits), ["skipped", "skipped"]);
        assert_eq!(task(&conn, noted)["note"], "先列提纲");
        assert_eq!(task(&conn, parent)["status"], "open");
    }

    #[test]
    fn undo_restores_what_was_there_and_never_overwrites_the_learner() {
        let (_dir, conn) = db();
        let moved = add(&conn, json!({"title": "要改的", "dueDate": day(1), "startMinute": 840, "minutes": 60}));
        let kept = add(&conn, json!({"title": "学生又改的", "dueDate": day(1), "startMinute": 600}));
        let dropped = add(&conn, json!({"title": "要放弃的", "dueDate": day(2)}));
        let child = add(&conn, json!({"title": "子任务", "parentId": dropped}));
        let done = edit(&conn, json!({
            "add": [{"title": "新增的", "list": "写作", "date": day(1), "start": "09:00"}, {"title": "学生会勾掉", "list": "写作"}],
            "change": [{"id": moved, "start": "16:00"}, {"id": kept, "start": "11:00"}, {"id": dropped, "abandon": true}],
        }), 0).unwrap();
        assert_eq!(task(&conn, &child)["status"], "abandoned");
        // The learner moves one task and finishes another before undoing.
        patch_start(&conn, &kept, 720);
        apply(&conn, serde_json::from_value(json!({"kind": "complete", "id": done.edits[1].task_id})).unwrap()).unwrap();
        let result = outcomes(&conn, &done.edits);
        assert_eq!(result, ["undone", "skipped", "undone", "skipped", "undone"]);
        assert_eq!(task(&conn, &done.edits[0].task_id), Value::Null, "the added task is gone");
        assert_eq!(task(&conn, &moved)["startMinute"], 840);
        assert_eq!(task(&conn, &kept)["startMinute"], 720, "the learner's own change stays");
        assert_eq!((task(&conn, &dropped)["status"].as_str(), task(&conn, &child)["status"].as_str()), (Some("open"), Some("open")));
        assert_eq!(task(&conn, &done.edits[1].task_id)["status"], "done");
        assert_eq!(outcomes(&conn, &done.edits), ["skipped"; 5], "a second pass finds nothing to undo");
    }

    fn patch_start(conn: &Connection, id: &str, minute: u32) {
        let action = json!({"kind": "update", "id": id, "patch": {"startMinute": minute}});
        apply(conn, serde_json::from_value(action).unwrap()).unwrap();
    }

    #[test]
    fn edits_made_in_a_chain_are_undone_newest_first() {
        let (_dir, conn) = db();
        let first = edit(&conn, json!({"add": [{"title": "先加", "list": "阅读", "date": day(1), "start": "10:00"}]}), 0).unwrap();
        let id = first.edits[0].task_id.clone();
        let second = edit(&conn, json!({"change": [{"id": id, "start": "12:00"}]}), 1).unwrap();
        let third = edit(&conn, json!({"change": [{"id": id, "title": "再改"}]}), 2).unwrap();
        let chain: Vec<_> = first.edits.into_iter().chain(second.edits).chain(third.edits).collect();
        assert_eq!(outcomes(&conn, &chain), ["undone", "undone", "undone"]);
        assert_eq!(task(&conn, &id), Value::Null);
    }
}
