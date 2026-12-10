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
}
