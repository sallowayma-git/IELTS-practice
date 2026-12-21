mod tests {
    use super::*;
    use ielts_domain::{CoachFeedbackKind, RecordCoachFeedbackCommand};

    #[test]
    fn goal_retry_cannot_replace_a_newer_choice_or_revive_an_undo() {
        for undo in [false, true] {
            let mut conn = Connection::open_in_memory().unwrap();
            crate::migrate(&mut conn).unwrap();
            let turn = start_turn(&conn, None, "目标 7 分", None).unwrap();
            let id = turn.assistant_id.clone();
            edit_goal(&conn, &id, Some(7.0), None).unwrap();
            let failed = finish_turn(&conn, turn, "", "failed", json!({})).unwrap();
            if undo {
                undo_goal(&conn, &id).unwrap();
            } else {
                crate::soul::soul_update(&conn, "local", &json!({"soul.targetBand":8})).unwrap();
            }
            let retry = start_turn(&conn, Some(&failed.thread.id), "目标 7 分", Some(&failed.user_message.id)).unwrap();
            assert!(edit_goal(&conn, &id, Some(7.0), None).is_err());
            let saved = finish_turn(&conn, retry, "好了", "completed", json!({})).unwrap();
            assert_eq!(saved.assistant_message.goal_edit.unwrap().undo.is_some(), undo);
            let profile = crate::soul::soul_profile(&conn, "local").unwrap();
            assert_eq!(profile.get("soul.targetBand").and_then(Value::as_f64), (!undo).then_some(8.0));
        }
    }

    #[test]
    fn goal_write_and_undo_check_only_the_fields_they_touch() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_turn(&conn, None, "目标 7 分", None).unwrap();
        let id = turn.assistant_id.clone();
        let update = |values| crate::soul::soul_update(&conn, "local", &values).unwrap();
        update(json!({"soul.examDate":"2099-01-01"}));
        edit_goal(&conn, &id, Some(7.0), None).unwrap();
        assert!(edit_goal(&conn, &id, None, Some("2099-02-02")).is_err());
        finish_turn(&conn, turn, "好了", "completed", json!({})).unwrap();
        update(json!({"soul.targetBand":8}));
        update(json!({"soul.targetBand":7}));
        assert!(undo_goal(&conn, &id).unwrap_err().to_string().contains(GOAL_CONFLICT));
        let profile = crate::soul::soul_profile(&conn, "local").unwrap();
        assert_eq!(profile["soul.targetBand"], 7);
        assert_eq!(profile["soul.examDate"], "2099-01-01");
    }

    #[test]
    fn replacing_an_expired_date_preserves_the_original_on_the_card() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        crate::soul::soul_update(&conn, "local", &json!({"soul.examDate":"2099-01-01"})).unwrap();
        conn.execute("UPDATE explicit_user_preferences SET value_json=json_quote('2020-01-01')
                      WHERE preference_key='soul.examDate'", []).unwrap();
        let turn = start_turn(&conn, None, "2099-02-02 考试", None).unwrap();
        let id = turn.assistant_id.clone();
        let edit = edit_goal(&conn, &id, None, Some("2099-02-02")).unwrap().unwrap();
        assert_eq!(edit.before["examDate"], "2020-01-01");
        finish_turn(&conn, turn, "好了", "completed", json!({})).unwrap();
        assert!(undo_goal(&conn, &id).unwrap_err().to_string().contains(GOAL_EXPIRED));
        assert_eq!(crate::soul::soul_profile(&conn, "local").unwrap()["soul.examDate"], "2099-02-02");
    }

    #[test]
    fn history_includes_only_completed_pairs_in_the_requested_thread_before_the_current_turn() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let first = start_turn(&conn, None, "one", None).unwrap();
        let id = first.thread.id.clone();
        finish_turn(&conn, first, "answer", "completed", json!({})).unwrap();
        let other = start_turn(&conn, None, "other", None).unwrap();
        finish_turn(&conn, other, "not here", "completed", json!({})).unwrap();
        for status in ["failed", "cancelled"] {
            let bad = start_turn(&conn, Some(&id), status, None).unwrap();
            finish_turn(&conn, bad, "partial", status, json!({})).unwrap();
        }
        let next = start_turn(&conn, Some(&id), "next", None).unwrap();
        let (turns, count) = prompt_history(&conn, &id, next.user.sequence, &CoachReplay::default()).unwrap();
        assert_eq!((turns.len(), count), (1, 1));
        assert_eq!(turns[0].question, "one");
        assert_eq!(turns[0].answer, "answer");
        let detail = conversation_for_tool(&conn, &id, None, 12).unwrap();
        assert_eq!(detail.messages.iter().map(|m| m.content.as_str()).collect::<Vec<_>>(), ["one", "answer"]);
        let ui = get_detail(&conn, &id, None, None).unwrap();
        assert_eq!(ui.messages.iter().filter(|m| m.content == "partial").count(), 2);
    }

    #[test]
    fn failed_turn_reopens_and_retry_replaces_only_the_assistant() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_turn(&conn, None, "只看练习记录", None).unwrap();
        let error = ErrorEnvelope::new("companion.provider_failed", "provider timeout", true);
        let failed = finish_turn(&conn, turn, "", "failed", json!({ "error": error })).unwrap();
        let id = failed.thread.id;
        let reopened = get_detail(&conn, &id, None, None).unwrap();
        assert_eq!(reopened.messages[1].role, "assistant");
        assert_eq!(reopened.messages[1].status, "failed");
        assert!(json!(reopened.messages[1]).get("clientRequestId").is_none());
        assert_eq!(
            reopened.messages[1].error.as_ref().unwrap().code,
            error.code
        );

        let retry = start_turn(
            &conn,
            Some(&id),
            "keep the original user message",
            Some(&failed.user_message.id),
        )
        .unwrap();
        let done = finish_turn(
            &conn,
            retry,
            "# 标题\n> **判断题**与 *False* 的 `区别`",
            "completed",
            json!({}),
        )
        .unwrap();
        assert_eq!(done.user_message.id, failed.user_message.id);
        assert_eq!(
            done.assistant_message.sequence,
            failed.assistant_message.sequence
        );
        assert_eq!(done.thread.preview, "标题 判断题与 False 的 区别");
        let assistant_id = &done.assistant_message.id;
        crate::record_coach_feedback(
            &conn,
            &RecordCoachFeedbackCommand {
                user_id: "local".into(),
                coach_message_id: assistant_id.clone(),
                feedback_kind: CoachFeedbackKind::ThumbsUp,
                payload: None,
            },
        )
        .unwrap();
        let reopened = get_detail(&conn, &id, None, None).unwrap();
        assert_eq!(reopened.messages.len(), 2);
        assert_eq!(reopened.messages[1].feedback.as_deref(), Some("thumbs_up"));
        let results = list_threads(
            &conn,
            ThreadQuery {
                query: Some("判断题".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            results.items[0].match_snippet.as_deref(),
            Some("标题 判断题与 False 的 区别")
        );
    }

    #[test]
    fn attempt_references_supply_activity_and_asset_id() {
        let reference =
            attempt_reference("a1".into(), "阅读".into(), Activity::Reading, "p1".into());
        assert_eq!((json!(reference))["activity"], "reading");
        assert_eq!((json!(reference))["assetId"], "p1");
    }

    #[test]
    fn pinned_cursor_has_three_complete_pages() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        for (index, pinned) in [false, true, true, true, false, true, false, false, true]
            .into_iter()
            .enumerate()
        {
            let turn = start_turn(&conn, None, &format!("主题{index}"), None).unwrap();
            let id = turn.thread.id.clone();
            finish_turn(&conn, turn, "回复", "completed", json!({})).unwrap();
            conn.execute("UPDATE coach_threads SET pinned=?2,last_message_at=printf('2026-12-%02d',?3) WHERE id=?1",
            params![id,pinned,index+1]).unwrap();
        }
        let expected = list_threads(&conn, ThreadQuery::default())
            .unwrap()
            .items
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>();
        let mut actual = Vec::new();
        let mut cursor = None;
        for _ in 0..3 {
            let page = list_threads(
                &conn,
                ThreadQuery {
                    cursor,
                    limit: Some(3),
                    ..Default::default()
                },
            )
            .unwrap();
            actual.extend(page.items.into_iter().map(|item| item.id));
            cursor = page.next_cursor;
        }
        assert_eq!(actual, expected);
        assert!(cursor.is_none());
    }

    #[test]
    fn recall_matches_cross_source_short_terms_and_removes_deleted_thread_hits() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_turn(&conn, None, "课堂判断判断 evidence", None).unwrap();
        let result = finish_turn(&conn, turn, "reading evidence", "completed", json!({})).unwrap();
        let id = result.thread.id;
        let at = "2026-12-10T09:00:00Z";
        conn.execute(
            "INSERT INTO daily_journals
      (id,journal_date,status,facts_json,source_hash,rendered_markdown,created_at,updated_at)
      VALUES('j1','2026-12-10','published','{}','j','判断题的札记',?1,?1)",
            [at],
        )
        .unwrap();
        conn.execute("INSERT INTO attempts(id,activity,mode,status,started_at,schema_version,created_at,updated_at)
      VALUES('a1','writing','practice','completed',?1,1,?1,?1)",[at]).unwrap();
        conn.execute(
            "INSERT INTO writing_feedback_entries(id,attempt_id,kind,body,created_at,updated_at)
      VALUES('w1','a1','note','论证判断与反馈',?1,?1)",
            [at],
        )
        .unwrap();
        conn.execute("INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,content,source_class,created_by,content_hash,created_at,updated_at)
      VALUES('mem-1','strategy','global','strategy.judge','策略','判断时核对原文','user_explicit','local','m',?1,?1)",[at]).unwrap();

        let find = |q: &str| crate::recall::search_recall(&conn, q, &[], 20).unwrap();
        let sources = find("判断")
            .into_iter()
            .map(|hit| hit.source)
            .collect::<std::collections::BTreeSet<_>>();
        for source in ["message", "journal", "writing", "memory"] {
            assert!(sources.contains(source), "{source}: {sources:?}");
        }
        assert!(!find("课堂判").is_empty());
        assert!(!find("evidence").is_empty());
        assert!(!find("判断 evidence").is_empty());
        conn.execute(
            "UPDATE writing_feedback_entries SET body='改成对照' WHERE id='w1'",
            [],
        )
        .unwrap();
        assert!(!find("判断").iter().any(|hit| hit.source == "writing"));
        assert_eq!(find("对照")[0].ref_id, "w1");
        conn.execute("UPDATE memory_items SET valid_to='2000-01-01T00:00:00Z' WHERE id='mem-1'", []).unwrap();
        assert!(!find("判断").iter().any(|hit| hit.source == "memory"));
        conn.execute("UPDATE daily_journals SET status='superseded' WHERE id='j1'", []).unwrap();
        conn.execute(
            "INSERT INTO daily_journals
             (id,journal_date,version,status,facts_json,source_hash,created_at,updated_at)
             VALUES ('j2','2026-12-10',2,'published',?1,'new',?2,?2)",
            rusqlite::params![json!({"attemptsCount": 3}).to_string(), at],
        ).unwrap();
        crate::recall::rebuild_recall_index(&conn).unwrap();
        assert!(find("判断题的札记").is_empty());
        let facts = find("2026-12-10");
        assert_eq!(facts[0].ref_id, "j2");
        assert!(facts[0].snippet.contains("练习记录 3"));
        assert!(crate::recall::search_recall(&conn, "2026-12-10", &["memory".into()], 1).unwrap().is_empty());
        conn.execute("UPDATE daily_journals SET rendered_markdown='判断题的新发现' WHERE id='j2'", []).unwrap();
        assert_eq!(find("判断题")[0].ref_id, "j2");
        delete_thread(&conn, &id).unwrap();
        assert!(find("evidence").is_empty());
        crate::recall::rebuild_recall_index(&conn).unwrap();
        assert_eq!(find("对照")[0].ref_id, "w1");
    }

    #[test]
    fn startup_recovery_and_retry_keep_the_same_assistant_and_replay_the_request() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_request(
            &conn,
            None,
            "一轮",
            None,
            Some(TurnRequest {
                client_request_id: "first",
                run_id: "first-run",
                references: &[],
                soul_version: "nina-v1",
            }),
        )
        .unwrap();
        let (thread, user, assistant) = (turn.thread.id, turn.user.id, turn.assistant_id);
        assert_eq!(
            get_detail(&conn, &thread, None, None)
                .unwrap()
                .messages
                .len(),
            1
        );
        assert_eq!(recover_interrupted(&conn).unwrap(), 1);
        let stamp: (String,String) = conn.query_row(
            "SELECT structured_payload->>'$.runId',structured_payload->>'$.soulVersion' FROM coach_messages WHERE id=?1",
            [&assistant],|row|Ok((row.get(0)?,row.get(1)?))
        ).unwrap();
        assert_eq!(stamp, ("first-run".into(), "nina-v1".into()));
        assert!(replay_request(&conn, "another-thread", "first").unwrap().is_none());
        let failed = replay_request(&conn, &thread, "first")
            .unwrap()
            .unwrap()
            .assistant_message;
        assert_eq!(failed.client_request_id.as_deref(), Some("first"));
        assert_eq!(failed.error.unwrap().code, "companion.interrupted");
        let retry = start_request(
            &conn,
            Some(&thread),
            "一轮",
            Some(&user),
            Some(TurnRequest {
                client_request_id: "second",
                run_id: "second-run",
                references: &[],
                soul_version: "nina-v1",
            }),
        )
        .unwrap();
        assert_eq!(retry.assistant_id, assistant);
        let done = finish_turn(&conn, retry, "完成", "completed", json!({})).unwrap();
        assert_eq!(done.assistant_message.id, assistant);
        assert_eq!(done.assistant_message.client_request_id.as_deref(), Some("second"));
        assert!(json!(done.user_message).get("clientRequestId").is_none());
        assert_eq!(
            replay_request(&conn, &thread, "second")
                .unwrap()
                .unwrap()
                .assistant_message
                .id,
            assistant
        );
        let detail = get_detail(&conn, &thread, None, None).unwrap();
        assert_eq!(detail.messages.len(), 2);
        assert!(json!(detail.messages[0]).get("clientRequestId").is_none());
        assert_eq!(json!(detail.messages[1])["clientRequestId"], "second");
    }

    #[test]
    fn filters_preserve_the_practice_source_and_companion_snapshot_is_frozen() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let at = "2026-12-10";
        conn.execute("INSERT INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at)
        VALUES('p1','listening','imported','听力样本',1,'fp',?1,?1)",[at]).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,schema_version,created_at,updated_at)
        VALUES('a1','listening','p1','practice','completed',?1,1,?1,?1)",[at]).unwrap();
        let practice = ensure_coach_thread(
            &conn,
            &EnsureCoachThreadCommand {
                thread_id: None,
                attempt_id: Some("a1".into()),
                asset_id: Some("p1".into()),
                kind: "chat".into(),
            },
        )
        .unwrap();
        super::super::append_coach_message(
            &conn,
            &AppendCoachMessageCommand {
                thread_id: practice.id.clone(),
                role: "user".into(),
                content: "练习".into(),
                structured_payload: None,
                status: "completed".into(),
            },
        )
        .unwrap();
        let new_user = |kind| {
            list_threads(
                &conn,
                ThreadQuery {
                    filter: Some(kind),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let response = new_user(ThreadFilter::Practice);
        let source = response.items[0]
            .source
            .as_ref()
            .unwrap()
            .reference
            .as_ref()
            .unwrap();
        assert_eq!(source.activity, Some(Activity::Listening));
        assert_eq!(source.asset_id.as_deref(), Some("p1"));
        let matching = list_threads(
            &conn,
            ThreadQuery {
                query: Some("听力样本".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(matching.items[0].id, practice.id);

        for (id, scope, subject, statement) in [
            ("mem-global", "global", None, "优先用例子讲题"),
            (
                "mem-specific",
                "activity:reading",
                Some("reading.tfng"),
                "只给判断题的规则",
            ),
        ] {
            conn.execute(
              "INSERT INTO memory_items(id,namespace,scope,subject_key,canonical_key,normalized_label,content,source_class,created_by,content_hash,created_at,updated_at)
               VALUES(?1,'strategy',?2,?3,?1,?4,?4,'user_explicit','local',?1,?5,?5)",
              params![id,scope,subject,statement,at],
            ).unwrap();
        }
        crate::soul::soul_update(&conn, "local", &json!({"soul.nickname":"老称呼"})).unwrap();
        let turn = start_turn(&conn, None, "独立对话", None).unwrap();
        let id = turn.thread.id.clone();
        finish_turn(&conn, turn, "旧回答", "completed", json!({})).unwrap();
        assert_eq!(new_user(ThreadFilter::All).items.len(), 2);
        assert_eq!(new_user(ThreadFilter::Companion).items.len(), 1);
        let error = start_turn(&conn, Some(&practice.id), "只读", None)
            .err()
            .unwrap();
        assert!(error.to_string().contains("companion.read_only_thread"));
        crate::soul::soul_update(&conn, "local", &json!({"soul.nickname":"新称呼"})).unwrap();
        assert_eq!(
            load_frozen_profile(&conn, &id).unwrap()["soul_snapshot"]["soul.nickname"],
            "老称呼"
        );
        let frozen = load_frozen_profile(&conn, &id).unwrap().to_string();
        assert!(frozen.contains("优先用例子讲题"));
        assert!(!frozen.contains("只给判断题的规则"));
        let next = start_turn(&conn, None, "再建一段", None).unwrap();
        assert_eq!(
            load_frozen_profile(&conn, &next.thread.id).unwrap()["soul_snapshot"]["soul.nickname"],
            "新称呼"
        );
        assert!(set_name(&conn, "\nNina").is_err());
        assert!(set_name(&conn, &"字".repeat(17)).is_err());
        set_name(&conn, " 小林 ").unwrap();
        assert_eq!(name(&conn).unwrap(), "小林");
    }

    #[test]
    fn forgetting_memory_scrubs_frozen_profiles_and_filters_an_old_copy() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let deleted = "mem-forget";
        let retained = "mem-keep";
        let original_text = "已经永久遗忘的偏好";
        for (id, content) in [(deleted, original_text), (retained, "仍然保留的偏好")] {
            conn.execute(
                "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                 content,source_class,created_by,content_hash,created_at,updated_at)
                 VALUES(?1,'preference','global',?1,?2,?2,'user_explicit','local',?1,'2026-12-10','2026-12-10')",
                params![id, content],
            )
            .unwrap();
        }
        let turn = start_turn(&conn, None, "开始复习", None).unwrap();
        let id = &turn.thread.id;
        let raw_profile = || {
            conn.query_row(
                "SELECT learner_profile_json FROM coach_threads WHERE id=?1",
                [id],
                |row| row.get::<_, String>(0),
            )
            .unwrap()
        };
        let old = raw_profile();
        assert!(old.contains(original_text));

        crate::memory::forget_memory(
            &conn,
            &ielts_domain::MemoryForgetCommand {
                memory_id: deleted.into(),
                expected_version: 1,
                actor_type: "user".into(),
                actor_id: Some("local".into()),
                reason: "test forget".into(),
            },
        )
        .unwrap();

        let remaining = json!([{"id":retained,"statement":"仍然保留的偏好"}]);
        let scrubbed: Value = serde_json::from_str(&raw_profile()).unwrap();
        assert_eq!(scrubbed["global_memories"], remaining);
        assert!(!raw_profile().contains(original_text));

        conn.execute(
            "UPDATE coach_threads SET learner_profile_json=?2 WHERE id=?1",
            params![id, old],
        )
        .unwrap();
        let filtered = load_frozen_profile(&conn, id).unwrap();
        assert_eq!(filtered["global_memories"], remaining);
        assert!(!filtered.to_string().contains(original_text));
    }

    #[test]
    fn frozen_profile_preserves_text_and_order_for_active_unexpired_memories() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        for (id, statement) in [
            ("mem-active-a", "先讲例子"),
            ("mem-active-z", "再讲规则"),
            ("mem-archive", "由学习者归档"),
            ("mem-dependent", "失去支持后归档"),
            ("mem-expired", "已过期"),
            ("mem-superseded", "已被替换"),
        ] {
            conn.execute(
                "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                 content,source_class,created_by,content_hash,created_at,updated_at)
                 VALUES(?1,'preference','global',?1,?2,?2,'user_explicit','local',?1,'2026-12-10','2026-12-10')",
                params![id, statement],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO memory_relations(id,source_memory_id,target_memory_id,relation_kind,created_at)
             VALUES('mrel-fixture','mem-archive','mem-dependent','supports_consolidation','2026-12-10')",
            [],
        )
        .unwrap();
        let turn = start_turn(&conn, None, "开始复习", None).unwrap();
        let id = &turn.thread.id;
        let frozen = load_frozen_profile(&conn, id).unwrap();
        assert_eq!(frozen["global_memories"].as_array().unwrap().len(), 6);

        crate::memory::archive_memory(
            &conn,
            &ielts_domain::MemoryArchiveCommand {
                memory_id: "mem-archive".into(),
                expected_version: 1,
                actor_type: "user".into(),
                actor_id: Some("local".into()),
                reason: "Archive this preference".into(),
            },
        )
        .unwrap();
        conn.execute_batch(
            "UPDATE memory_items SET valid_to='2000-01-01T00:00:00+00:00' WHERE id='mem-expired';
             UPDATE memory_items SET status='superseded' WHERE id='mem-superseded';
             UPDATE memory_items SET content='更新后的文案', confidence=0.99,
                 valid_to='2999-01-01T00:00:00+00:00' WHERE id='mem-active-z';",
        )
        .unwrap();

        let filtered = load_frozen_profile(&conn, id).unwrap();
        assert_eq!(
            filtered["global_memories"],
            json!([
                {"id":"mem-active-a","statement":"先讲例子"},
                {"id":"mem-active-z","statement":"再讲规则"}
            ])
        );
        let raw: String = conn
            .query_row(
                "SELECT learner_profile_json FROM coach_threads WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&raw).unwrap(), frozen);
    }

    #[test]
    fn weekly_pack_reads_only_student_companion_words() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_turn(&conn, None, "我想先看例子", None).unwrap();
        finish_turn(
            &conn,
            turn,
            "助手编写的回复",
            "completed",
            card_payload("助手编写的偏好"),
        )
        .unwrap();
        let now = chrono::Utc::now();
        let pack = crate::weekly_pack::weekly_pack(
            &conn,
            "local",
            now - chrono::Duration::days(7),
            now + chrono::Duration::seconds(1),
        )
        .unwrap();
        assert!(pack
            .lines
            .iter()
            .any(|line| line.kind == "companion_learner" && line.text == "我想先看例子"));
        assert!(!pack
            .lines
            .iter()
            .any(|line| line.text.contains("助手编写的回复")));
        assert_eq!(pack.observation_count, 0);
        assert!(pack.signals.is_empty());
    }

    #[test]
    fn companion_mistake_tool_resolves_canonical_judgement_kind_aliases() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn.execute("INSERT INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at)
        VALUES('p1','reading','imported','Reading',1,'fp','2026-12-10','2026-12-10')",[]).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
        VALUES('a1','reading','p1','practice','completed','2026-12-10','2026-12-10',1,'2026-12-10','2026-12-10')",[]).unwrap();
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind)
        VALUES('a1','q1',json_quote('FALSE'),0,'true_false_not_given'),
              ('a1','q2',json_quote('NO'),0,'yes_no_not_given')",[]).unwrap();
        for (kind, id) in [("tfng", "q1"), ("ynng", "q2")] {
            let results =
                crate::mistake_book::recent_for_companion(&conn, Some("reading"), Some(kind), 4)
                    .unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].question_id, id);
        }
    }

    #[test]
    fn frozen_memories_are_capped_by_rank_without_touching_the_stored_copy() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        for n in 0..20 {
            let (id, text) = (format!("mem-{n:02}"), format!("偏好{n:02}：{}", "先讲例子再讲规则".repeat(6)));
            conn.execute(
                "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                 content,source_class,created_by,content_hash,created_at,updated_at)
                 VALUES(?1,'preference','global',?1,?2,?2,'user_explicit','local',?1,'2026-12-10','2026-12-10')",
                params![id, text],
            )
            .unwrap();
        }
        let turn = start_turn(&conn, None, "开始", None).unwrap();
        let stored: Value = conn
            .query_row("SELECT learner_profile_json FROM coach_threads WHERE id=?1", [&turn.thread.id], |row| {
                serde_json::from_str(&row.get::<_, String>(0)?).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
            })
            .unwrap();
        assert_eq!(stored["global_memories"].as_array().unwrap().len(), 20);
        let sent = load_frozen_profile(&conn, &turn.thread.id).unwrap();
        let kept = sent["global_memories"].as_array().unwrap();
        let tokens: u32 = kept.iter().map(|memory| ielts_domain::estimate_tokens(&memory.to_string())).sum();
        assert!(tokens <= MEMORY_TOKEN_BUDGET && (4..20).contains(&kept.len()), "{tokens} tokens, {} kept", kept.len());
        let ids: Vec<_> = kept.iter().map(|memory| memory["id"].as_str().unwrap().to_owned()).collect();
        let best: Vec<_> = stored["global_memories"].as_array().unwrap().iter().take(kept.len()).map(|m| m["id"].as_str().unwrap().to_owned()).collect();
        assert_eq!(ids, best, "the lowest ranked go first");
    }

    #[test]
    fn schedule_edits_outlive_a_crash_and_a_retry() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let add = |id: &str, title: &str| edit_schedule(&conn, id, &json!({"add": [{"title": title, "list": "阅读"}]})).unwrap();
        let turn = start_turn(&conn, None, "帮我安排", None).unwrap();
        let (thread, user, id) = (turn.thread.id.clone(), turn.user.id.clone(), turn.assistant_id.clone());
        add(&id, "第一次");
        // The process dies here; the next start marks the answer failed.
        recover_interrupted(&conn).unwrap();
        let retry = start_turn(&conn, Some(&thread), "", Some(&user)).unwrap();
        assert_eq!(retry.assistant_id, id);
        assert_eq!(add(&id, "第二次").edits.len(), 2);
        let saved = finish_turn(&conn, retry, "", "failed", json!({})).unwrap();
        assert_eq!(saved.assistant_message.schedule_edits.unwrap().len(), 2);
        assert!(undo_schedule(&conn, &id).unwrap().iter().all(|edit| edit.undo.as_deref() == Some("undone")));
        // What was taken back is settled; another retry starts clean.
        let again = start_turn(&conn, Some(&thread), "", Some(&user)).unwrap();
        assert!(finish_turn(&conn, again, "好", "completed", json!({})).unwrap().assistant_message.schedule_edits.is_none());
    }

    #[test]
    fn schedule_undo_preserves_new_task_after_auto_check_changes() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_turn(&conn, None, "安排阅读", None).unwrap();
        edit_schedule(&conn, &turn.assistant_id, &json!({"add":[{"title":"阅读","list":"阅读"}]})).unwrap();
        let saved = finish_turn(&conn, turn, "好了", "completed", json!({})).unwrap();
        assert_eq!(conn.execute("UPDATE checklist_tasks SET armed_at=created_at WHERE armed_at IS NULL", []).unwrap(), 1);
        let result = undo_schedule(&conn, &saved.assistant_message.id).unwrap();
        assert_eq!(result[0].undo.as_deref(), Some("skipped"));
        assert_eq!(conn.query_row("SELECT count(*) FROM checklist_tasks WHERE armed_at IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn schedule_undo_is_stored_once_and_old_task_ids_still_load() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let tomorrow = (chrono::Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let turn = start_turn(&conn, None, "帮我安排", None).unwrap();
        let thread = turn.thread.id.clone();
        let request = json!({"add": [{"title": "撤销我", "list": "阅读", "date": tomorrow}, {"title": "我会被改", "list": "写作", "date": tomorrow}]});
        edit_schedule(&conn, &turn.assistant_id, &request).unwrap();
        assert!(undo_schedule(&conn, &turn.assistant_id).is_err(), "not while the answer is being written");
        let saved = finish_turn(&conn, turn, "好了", "completed", json!({})).unwrap();
        assert!(edit_schedule(&conn, &saved.assistant_message.id, &request).is_err(), "a finished answer changes nothing more");
        let id = saved.assistant_message.id.clone();
        assert!(saved.assistant_message.schedule_edits.as_ref().unwrap().iter().all(|edit| edit.undo.is_none()));
        let titles = || -> Vec<String> {
            conn.prepare("SELECT title FROM checklist_tasks ORDER BY title").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        conn.execute("UPDATE checklist_tasks SET title='学生改了名' WHERE title='我会被改'", []).unwrap();
        let undone = undo_schedule(&conn, &id).unwrap();
        assert_eq!(undone.iter().map(|edit| edit.undo.as_deref()).collect::<Vec<_>>(), [Some("undone"), Some("skipped")]);
        assert_eq!(titles(), ["学生改了名"]);
        // After a reload the card still says so, and a second undo does nothing.
        let reloaded = get_detail(&conn, &thread, None, None).unwrap().messages.remove(1);
        assert_eq!(reloaded.schedule_edits.unwrap()[1].undo.as_deref(), Some("skipped"));
        conn.execute("UPDATE checklist_tasks SET title='我会被改'", []).unwrap();
        assert_eq!(undo_schedule(&conn, &id).unwrap()[1].undo.as_deref(), Some("skipped"));
        assert_eq!(titles(), ["我会被改"], "the second undo wrote nothing");

        let next = start_turn(&conn, Some(&thread), "再来", None).unwrap();
        let old = finish_turn(&conn, next, "旧消息", "completed", json!({"taskIds": ["task-1", "task-2"]})).unwrap();
        assert_eq!(old.assistant_message.task_ids, Some(vec!["task-1".into(), "task-2".into()]));
        assert!(old.assistant_message.schedule_edits.is_none());
        assert!(undo_schedule(&conn, &old.assistant_message.id).is_err());
        assert!(undo_schedule(&conn, &old.user_message.id).is_err());
    }
}
