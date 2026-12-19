mod tests {
    use super::*;

    fn turn(question: &str, answer: &str) -> CompletedTurn {
        CompletedTurn { question: question.into(), answer: answer.into() }
    }

    #[test]
    fn soul_and_frozen_snapshot_precede_history() {
        let result = context(
            "小林",
            Some("先举例"),
            &json!({"soul_snapshot":{"soul.nickname":"同学"},"global_memories":["先例后理"]}),
            vec![turn("前文", "回复")],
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
        assert_eq!(result.history.len(), 4);
        assert!(matches!(&result.history[1],AgentMessage::User{content} if content=="前文"));
        assert!(matches!(&result.history[2],AgentMessage::Assistant{content:Some(text), ..} if text=="回复"));
        assert!(
            matches!(&result.history[3],AgentMessage::User{content} if content.contains("更早还有 1 轮"))
        );
    }

    #[test]
    fn token_budget_retains_newest_messages_and_never_exceeds_sixteen() {
        let previous = (0..9).map(|i| turn(&format!("提问{i}"), &format!("回答{i}"))).collect();
        let result = context(
            "Nina",
            None,
            &json!({}),
            previous,
            9,
            "当前问题",
            0,
        );
        assert_eq!(result.history.len(), 18);
        assert!(matches!(&result.history[1],AgentMessage::User{content} if content=="提问1"));
        assert!(matches!(&result.history[16],AgentMessage::Assistant{content:Some(text), ..} if text=="回答8"));
    }

    #[test]
    fn context_drops_old_over_budget_text_before_new_messages() {
        let result = context(
            "Nina",
            None,
            &json!({"soul_snapshot":{"soul.nickname":"同学"}}),
            vec![
                turn(&"旧".repeat(30_000), "旧回答"),
                turn("最近的问题", "较近的回复"),
            ],
            2,
            "当前问题",
            0,
        );
        assert_eq!(result.history.len(), 4);
        assert!(
            matches!(&result.history[2],AgentMessage::Assistant{content:Some(text),..} if text=="较近的回复")
        );
        assert!(matches!(&result.history[1],AgentMessage::User{content} if content=="最近的问题"));
        assert!(
            matches!(&result.history[3],AgentMessage::User{content} if content.contains("更早还有 1 轮"))
        );
    }

    #[test]
    fn oversized_last_exchange_keeps_both_sides() {
        let huge = format!("开头{}末尾", "文".repeat(20_000));
        let history = crate::agent::dialogue_history(vec![turn(&huge, &huge)], 500);
        assert!(matches!(&history[..], [
            AgentMessage::User{content:q}, AgentMessage::Assistant{content:Some(a), ..}
        ] if q.starts_with("开头") && a.ends_with("末尾") && estimate_tokens(q) + estimate_tokens(a) <= 500));
    }
}
