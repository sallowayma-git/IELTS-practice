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
                reasoning: Some(ReasoningEcho::Chat(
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
        .any(|event| matches!(event,CanonicalEvent::ReasoningEcho(ReasoningEcho::Chat(fields))
        if fields["reasoning_content"]=="internal echo")));
}

#[test]
fn missing_index_routes_by_id_then_name_then_last_fragment() {
    let sig = json!({"google":{"thought_signature":"AQ+/=="},"opaque":[1,2]});
    let mut decoder = ChatDecoder::default();
    let mut send = |entries: Value| decoder.tools(&json!({"tool_calls":entries}));
    send(json!([{"id":"a","extra_content":sig,"function":{"name":"first","arguments":"{"}}])).unwrap();
    send(json!([
        {"id":"b","function":{"name":"second","arguments":"{}"}},
        {"id":"a","function":{"name":"first","arguments":"\"n\":"}},
        {"function":{"arguments":"1}"}},
        {"id":"","function":{"name":"third","arguments":"{}"}},
        {"id":"","extra_content":{"google":{"thought_signature":"last"}},"function":{"name":"third","arguments":"{}"}}
    ])).unwrap();
    let mut calls = Vec::new();
    let mut reasoning = None;
    for event in decoder.finish_calls() {
        match event {
            CanonicalEvent::ToolCall(call) => calls.push(call),
            CanonicalEvent::ReasoningEcho(echo) => reasoning = Some(echo),
            _ => unreachable!(),
        }
    }
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0].id, "a");
    assert_eq!(calls[0].name, "first");
    assert_eq!(calls[0].arguments_json, r#"{"n":1}"#);
    assert_eq!(calls[1].id, "b");
    calls[2].id = "r1-2".into();
    calls[3].id = "r1-3".into();
    let message = message_json(&Message::Assistant { content: None, tool_calls: calls, reasoning });
    let calls = &message["tool_calls"];
    assert_eq!(calls[0]["extra_content"], sig);
    assert!(calls[1].get("extra_content").is_none());
    assert!(calls[2].get("extra_content").is_none());
    assert_eq!(calls[3]["extra_content"]["google"]["thought_signature"], "last");
}

#[test]
fn indexless_fragments_still_require_an_anchor_and_obey_limits() {
    let mut decoder = ChatDecoder::default();
    assert!(decoder.fragment(&json!({"function":{"arguments":"{}"}})).is_err());
    assert!(decoder.fragment(&json!({"index":128})).is_err());
    for i in 0..128 {
        decoder.fragment(&json!({"id":i.to_string(),"function":{"name":"find"}})).unwrap();
    }
    assert!(decoder.fragment(&json!({"function":{"name":"extra"}})).is_err());
    assert!(decoder.fragment(&json!({"function":{"arguments":"x".repeat(65537)}})).is_err());
}

#[test]
fn chat_signatures_follow_reply_positions_across_repeated_finish_markers() {
    let mut decoder = ChatDecoder::default();
    let mut events = Vec::new();
    for (id, signature) in [("a", None), ("b", Some("first")), ("c", None), ("d", Some("last"))] {
        let mut call = json!({"index":0,"id":id,"function":{"name":"find","arguments":"{}"}});
        if let Some(sig) = signature {
            call["extra_content"] = json!({"google":{"thought_signature":sig}});
        }
        let frame = json!({"choices":[{"delta":{"tool_calls":[call]},"finish_reason":"tool_calls"}]});
        events.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
    }
    let mut tool_calls = Vec::new();
    let mut reasoning = None;
    for event in events {
        match event {
            CanonicalEvent::ToolCall(call) => tool_calls.push(call),
            CanonicalEvent::ReasoningEcho(echo) => reasoning = Some(echo),
            _ => {}
        }
    }
    let message = message_json(&Message::Assistant { content: None, tool_calls, reasoning });
    let calls = message["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 4);
    assert!(calls[0].get("extra_content").is_none());
    assert_eq!(calls[1]["extra_content"]["google"]["thought_signature"], "first");
    assert!(calls[2].get("extra_content").is_none());
    assert_eq!(calls[3]["extra_content"]["google"]["thought_signature"], "last");
}

#[test]
fn chat_finish_markers_do_not_reset_the_call_limit() {
    let mut decoder = ChatDecoder::default();
    let entry = json!({"index":0,"function":{"name":"lookup","arguments":"{}"}});
    for _ in 0..128 {
        decoder.fragment(&entry).unwrap();
        assert_eq!(decoder.finish_calls().len(), 1);
    }
    assert!(decoder.fragment(&entry).is_err());
}
