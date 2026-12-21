#[test]
fn chat_content_blocks_contribute_only_answer_text_for_stream_and_json() {
    let blocks = json!([
        {"type":"thinking","text":"private"},
        {"type":"text","text":"hello"},
        {"type":"output_text","text":" world"},
    ]);
    let frame = json!({"choices":[{"delta":{"content":blocks},"finish_reason":"stop"}]});
    let body = json!({"choices":[{"message":{"content":blocks,"tool_calls":null},"finish_reason":"stop"}]});
    for events in [
        ChatDecoder::default().decode_sse(None, &frame.to_string()).unwrap(),
        ChatAdapter.decode_json(&body).unwrap(),
    ] {
        let visible: String = events.into_iter().filter_map(|event| match event {
            CanonicalEvent::TextDelta(text) => Some(text),
            _ => None,
        }).collect();
        assert_eq!(visible, "hello world");
    }
}

#[test]
fn chat_history_omits_empty_calls_but_keeps_live_tool_pairs() {
    use ielts_application::{AgentMessage, AgentModelRequest};
    let request = AgentModelRequest {
        messages: vec![
            AgentMessage::System { content: "coach".into() },
            AgentMessage::System { content: "profile".into() },
            AgentMessage::User { content: "first".into() },
            AgentMessage::Assistant {
                content: Some("answer".into()), tool_calls: vec![], reasoning: None,
            },
            AgentMessage::User { content: "follow-up".into() },
            AgentMessage::Assistant {
                content: None,
                tool_calls: vec![AgentToolCall {
                    id: "c1".into(), name: "lookup".into(), arguments_json: "{}".into(),
                }],
                reasoning: Some(ReasoningEcho(
                    [("reasoning_content".into(), json!("echo"))].into_iter().collect()
                )),
            },
            AgentMessage::ToolResult {
                tool_call_id: "c1".into(), content: "result".into(), is_error: false,
            },
        ],
        tools: vec![],
        temperature: 0.3,
        cache_key: Some("coach-test".into()),
        tool_choice_none: false,
    };
    let canonical = CanonicalRequest::agent("model", &request);
    for (url, field) in [
        ("https://api.deepseek.com/v1", None),
        ("https://openrouter.ai/api/v1", Some("session_id")),
        ("https://api.openai.com/v1", Some("prompt_cache_key")),
    ] {
        let mut body = ChatAdapter.build(&canonical, url);
        for stream in [false, true] {
            if stream { ChatAdapter.enable_stream(&mut body); }
            for name in ["session_id", "prompt_cache_key"] {
                let expected = (field == Some(name)).then_some("coach-test");
                assert_eq!(body.get(name).and_then(Value::as_str), expected);
            }
            let messages = &body["messages"];
            assert_eq!(messages[2], json!({"role":"assistant","content":"answer"}));
            assert_eq!(messages[3]["content"], "follow-up");
            assert_eq!(messages[4], json!({
                "role":"assistant", "content":null, "reasoning_content":"echo",
                "tool_calls":[{"id":"c1","type":"function","function":{"name":"lookup","arguments":"{}"}}]
            }));
            assert_eq!(messages[5], json!({"role":"tool","tool_call_id":"c1","content":"result"}));
        }
    }
}

#[test]
fn companion_chat_collects_split_tool_arguments_and_reasoning() {
    let mut decoder = ChatDecoder::default();
    for delta in [
        json!({"content":"我先查一下。","reasoning_content":"internal ", "tool_calls":[
            {"index":0,"id":"call","function":{"name":"search_","arguments":"{\"query\":"}}]}),
        json!({"reasoning_content":"echo","tool_calls":[
            {"index":0,"id":"_1","function":{"name":"recall","arguments":"\"阅读\"}"}}]}),
    ] {
        let events = decoder
            .decode_sse(None, &json!({"choices":[{"delta":delta}]}).to_string())
            .unwrap();
        assert!(!events
            .iter()
            .any(|event| matches!(event, CanonicalEvent::ToolCall(_))));
    }
    let events = decoder
        .decode_sse(
            None,
            &json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]}).to_string(),
        )
        .unwrap();
    assert!(events.iter().any(|event|matches!(event,CanonicalEvent::ToolCall(call)
        if call.id=="call_1" && call.name=="search_recall" && call.arguments_json==r#"{"query":"阅读"}"#)));
    assert!(events
        .iter()
        .any(|event| matches!(event,CanonicalEvent::ReasoningEcho(echo)
        if echo.0["reasoning_content"]=="internal echo")));
}
