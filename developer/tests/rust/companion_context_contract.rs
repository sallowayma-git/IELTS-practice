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
            TurnNotes::default(),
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
            TurnNotes::default(),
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
            TurnNotes::default(),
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
    fn an_interrupted_previous_question_is_noted_clipped_after_the_history() {
        let long = format!("{}?", "q".repeat(300));
        let result = context("Nina", None, &json!({}), vec![], 0, TurnNotes { interrupted: Some(&long), ..Default::default() }, "换个问法", 0);
        let AgentMessage::User { content } = result.history.last().unwrap() else { panic!() };
        let note = serde_json::from_str::<Value>(content).unwrap()["hostContext"].as_str().unwrap().to_owned();
        assert!(note.contains("被中断") && note.ends_with(&format!("{}…", "q".repeat(120))), "{note}");
        let none = context("Nina", None, &json!({}), vec![], 0, TurnNotes::default(), "换个问法", 0);
        assert_eq!(none.history.len(), 1);
    }

    #[test]
    fn long_history_leaves_room_for_every_host_note() {
        let huge = "文".repeat(20_000);
        let goals = json!({"soul.targetBand":7,"soul.examDate":"2099-03-20"});
        let corrections = vec!["改".repeat(120); 5];
        let notes = TurnNotes { interrupted: Some(&huge), goals: goals.as_object(), corrections: &corrections };
        let result = context("Nina", None, &json!({}), vec![turn(&huge, &huge)], 2, notes, "继续", 2000);
        let mut cost = estimate_tokens(&result.system) + estimate_tokens("继续") + 2000;
        let mut host_notes = 0;
        for message in &result.history {
            let text = match message {
                AgentMessage::System { content } | AgentMessage::User { content } => content,
                AgentMessage::Assistant { content: Some(content), .. } => content,
                _ => panic!("unexpected history"),
            };
            if text.contains("hostContext") { host_notes += 1; }
            cost += estimate_tokens(text) + 12;
        }
        assert_eq!(host_notes, 4);
        assert!(cost <= PROMPT_TOKEN_BUDGET, "spent {cost} tokens");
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
        let later = context("Nina", None, &json!({"nickname":"小林"}), vec![turn("目标 7", "已设置")], 1, TurnNotes::default(), "怎么开始", 2000);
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
    fn a_goal_changed_since_the_freeze_is_told_once_per_turn_and_only_then() {
        let frozen = json!({"soul_snapshot":{"soul.targetBand":6.5,"soul.nickname":"同学"}});
        let now = |profile: Value| match profile { Value::Object(map) => map, _ => unreachable!() };
        let text = |note: Option<AgentMessage>| match note {
            Some(AgentMessage::User { content }) => content,
            other => panic!("{other:?}"),
        };
        assert!(goal_note(&frozen, &now(json!({"soul.targetBand":6.5,"soul.nickname":"别名"}))).is_none());
        let raised = text(goal_note(&frozen, &now(json!({"soul.targetBand":7.0,"soul.examDate":"2099-03-20"}))));
        assert!(raised.contains("hostContext") && raised.contains("目标分 7；") && raised.contains("考试日期 2099-03-20"));
        let cleared = text(goal_note(&frozen, &now(json!({}))));
        assert!(cleared.contains("目标分未设置") && !cleared.contains("考试日期"));
        assert!(goal_note(&json!({}), &now(json!({}))).is_none());
        // The UI writes 7, Nina's tool writes 7.0: the same goal, no note.
        let whole = json!({"soul_snapshot":{"soul.targetBand":7,"soul.examDate":"2099-03-20"}});
        assert!(goal_note(&whole, &now(json!({"soul.targetBand":7.0,"soul.examDate":" 2099-03-20 "}))).is_none());
        let half = text(goal_note(&whole, &now(json!({"soul.targetBand":6.5,"soul.examDate":"2099-03-20"}))));
        assert!(half.contains("目标分 6.5") && !half.contains("考试日期"));
    }

    #[test]
    fn a_correction_made_after_the_freeze_is_told_as_a_trailing_note_only_when_there_is_one() {
        assert!(correction_note(&[]).is_none());
        let note = correction_note(&["我其实会看限定词".to_owned(), "x".repeat(500)]);
        let Some(AgentMessage::User { content }) = note else { panic!("no note") };
        assert!(content.contains("hostContext") && content.contains("我其实会看限定词"));
        assert!(!content.contains(&"x".repeat(CORRECTION_CHARS + 1)));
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
