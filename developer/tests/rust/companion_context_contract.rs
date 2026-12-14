mod tests {
    use super::*;

    #[test]
    fn soul_and_frozen_snapshot_precede_history() {
        let result = context(
            "小林",
            Some("先举例"),
            &json!({"soul_snapshot":{"soul.nickname":"同学"},"global_memories":["先例后理"]}),
            &json!([{"id":"c1","title":"历史索引"}]),
            vec![("user".into(), "前文".into())],
            2,
            "本轮",
            0,
        );
        assert!(result.system.starts_with(&SOUL.replace("{{name}}", "小林")));
        assert!(result.system.find(POLICY).unwrap() < result.system.find(TOOL_RULES).unwrap());
        assert!(result.system.find(TOOL_RULES).unwrap() < result.system.find("先举例").unwrap());
        assert!(
            matches!(&result.history[0],AgentMessage::System{content} if content.contains("soul_snapshot") && content.contains("先例后理"))
        );
        assert!(
            matches!(&result.history[1],AgentMessage::System{content} if content.contains("历史索引"))
        );
        assert!(matches!(&result.history[2],AgentMessage::User{content} if content=="前文"));
        assert!(
            matches!(&result.history[3],AgentMessage::User{content} if content.contains("更早还有 1 条"))
        );
    }

    #[test]
    fn token_budget_retains_newest_messages_and_never_exceeds_sixteen() {
        let mut previous = vec![("user".into(), "旧".repeat(20_000))];
        previous.extend((0..18).map(|i| ("user".into(), format!("消息{i}"))));
        let result = context(
            "Nina",
            None,
            &json!({}),
            &json!([]),
            previous,
            19,
            "当前问题",
            0,
        );
        assert_eq!(result.history.len(), 19);
        assert!(matches!(&result.history[2],AgentMessage::User{content} if content=="消息2"));
        assert!(matches!(&result.history[17],AgentMessage::User{content} if content=="消息17"));
    }

    #[test]
    fn context_drops_old_over_budget_text_before_new_messages() {
        let result = context(
            "Nina",
            None,
            &json!({"soul_snapshot":{"soul.nickname":"同学"}}),
            &json!([]),
            vec![
                ("user".into(), "旧".repeat(30_000)),
                ("assistant".into(), "较近的回复".into()),
                ("user".into(), "最近的问题".into()),
            ],
            3,
            "当前问题",
            0,
        );
        assert_eq!(result.history.len(), 5);
        assert!(
            matches!(&result.history[2],AgentMessage::Assistant{content:Some(text),..} if text=="较近的回复")
        );
        assert!(matches!(&result.history[3],AgentMessage::User{content} if content=="最近的问题"));
        assert!(
            matches!(&result.history[4],AgentMessage::User{content} if content.contains("更早还有 1 条"))
        );
    }
}
