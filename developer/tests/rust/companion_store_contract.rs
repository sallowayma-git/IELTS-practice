mod tests {
    use super::*;
    use ielts_domain::{CoachFeedbackKind, RecordCoachFeedbackCommand};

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
        delete_thread(&conn, &id).unwrap();
        assert!(find("evidence").is_empty());
        crate::recall::rebuild_recall_index(&conn).unwrap();
        assert_eq!(find("对照")[0].ref_id, "w1");
    }

    #[test]
    fn startup_recovery_and_retry_keep_the_same_assistant_and_replay_the_request() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let turn = start_request(&conn, None, "一轮", None, Some("first")).unwrap();
        let (thread, user, assistant) = (turn.thread.id, turn.user.id, turn.assistant_id);
        assert_eq!(
            get_detail(&conn, &thread, None, None)
                .unwrap()
                .messages
                .len(),
            1
        );
        assert_eq!(recover_interrupted(&conn).unwrap(), 1);
        let failed = replay_request(&conn, "first")
            .unwrap()
            .unwrap()
            .assistant_message;
        assert_eq!(failed.error.unwrap().code, "companion.interrupted");
        let retry =
            start_request(&conn, Some(&thread), "一轮", Some(&user), Some("second")).unwrap();
        assert_eq!(retry.assistant_id, assistant);
        let done = finish_turn(&conn, retry, "完成", "completed", json!({})).unwrap();
        assert_eq!(done.assistant_message.id, assistant);
        assert_eq!(
            replay_request(&conn, "second")
                .unwrap()
                .unwrap()
                .assistant_message
                .id,
            assistant
        );
        assert_eq!(
            get_detail(&conn, &thread, None, None)
                .unwrap()
                .messages
                .len(),
            2
        );
    }
}
