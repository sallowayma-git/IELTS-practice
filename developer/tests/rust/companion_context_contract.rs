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

    #[test]
    fn the_system_prompt_is_fixed_text_that_ends_with_the_playbook_index() {
        let first = builtin_prompt("Nina");
        let later = context("Nina", None, &json!({"nickname":"小林"}), vec![turn("目标 7", "已设置")], 1, "怎么开始", 2000);
        assert_eq!(first, later.system);
        let index = playbook::index();
        assert!(first.ends_with(&index));
        assert!(first.find(TOOL_RULES).unwrap() < first.find(&index).unwrap());
        assert!(index.contains("open_playbook") && index.contains("onboarding_kickoff——"));
    }

    #[test]
    fn goal_quotes_bind_complete_values_in_the_original_message() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let check = |message, quote, band, date| quote_states_goal(message, quote, band, date, today);
        let both = "我的目标是总分 7 分，考试在明年 3 月 20 号";
        assert!(check(both, both, Some(7.0), Some("2027-03-20")));
        let written = "明年三月二十号考试";
        assert!(check(written, written, None, Some("2027-03-20")));
        assert!(!check(both, both, Some(7.0), Some("2028-03-20")));
        assert!(!check(both, "7 分", Some(7.0), Some("2027-03-20")));
        assert!(!check(both, "3 月 20 号", None, Some("2027-03-20")));
        assert!(check("目标７．５分", "７．５分", Some(7.5), None));
        assert!(check("目标 7.0", "7.0", Some(7.0), None));
        assert!(!check("目标 7.5", "7", Some(7.0), None));
        assert!(!check("17 次", "7", Some(7.0), None));
        assert!(!check("我上次考了 7 分", "7 分", Some(7.0), None));
        assert!(!check("还有 7 分钟", "7 分", Some(7.0), None));
        assert!(!check("7月20号考试", "7", Some(7.0), None));
        assert!(!check("2099-07-07考试", "2099-07-07", Some(7.0), None));
        assert!(!check("目标 6.5 分", "6.5 分", None, Some("2027-06-05")));
        assert!(!check("2099-03-20", "2099-03-20", None, Some("2099-03-21")));
    }

    #[test]
    fn playbooks_are_few_small_and_found_by_name() {
        assert!(PLAYBOOKS.len() <= 8);
        for book in PLAYBOOKS {
            let tokens = estimate_tokens(book.body);
            println!("PLAYBOOK {}: {tokens} tokens", book.name);
            assert!(tokens <= 600, "{}: {tokens}", book.name);
            assert_eq!(find_playbook(book.name).map(|found| found.body), Some(book.body));
        }
        assert!(find_playbook("no_such_book").is_none());
    }
}
