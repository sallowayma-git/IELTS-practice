#[tokio::test]
async fn workspace_followup_uses_the_same_thread_across_runs_and_tool_calls() {
    let store = FakeStore::default();
    let model = model(&store, vec![
        Ok(response(None, vec![call("c1", "read_file")])),
        Ok(response(Some("first answer"), vec![])),
        Ok(response(Some("other answer"), vec![])),
        Ok(response(Some("last answer"), vec![])),
    ]);
    let tools = FakeTools::default();
    for (run, thread, prompt, history) in [
        ("run-1", "thread-one", "first", vec![]),
        ("run-2", "thread-two", "other", vec![]),
        ("run-3", "thread-one", "follow-up", vec![CompletedTurn {
            question: "first".into(), answer: "first answer".into(),
        }]),
    ] {
        let mut cmd = command();
        cmd.run_id = run.into();
        cmd.user_prompt = prompt.into();
        AgentService::run_workspace_turn(
            &store, &model, &tools, cmd, &AgentCancelToken::new(), thread, history,
        ).await.unwrap();
    }
    let requests = model.requests.lock().unwrap();
    let key = requests[0].cache_key.as_ref().unwrap();
    assert_eq!(requests[1].cache_key.as_ref(), Some(key));
    assert_ne!(requests[2].cache_key.as_ref(), Some(key));
    assert_eq!(requests[3].cache_key.as_ref(), Some(key));
    assert_eq!(requests[2].messages.len(), 2);
    assert!(matches!(&requests[3].messages[..], [
        AgentMessage::System { .. },
        AgentMessage::User { content: q },
        AgentMessage::Assistant { content: Some(a), tool_calls, reasoning: None },
        AgentMessage::User { content: follow },
    ] if q == "first" && a == "first answer" && tool_calls.is_empty() && follow == "follow-up"));
}
