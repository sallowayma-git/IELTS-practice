#[test]
fn anthropic_echoes_signed_blocks_only_in_the_live_tool_round() {
    let signed = json!({"type":"thinking","thinking":"internal","signature":"sig"});
    let text = json!({"type":"text","text":"visible"});
    let empty = json!({"type":"thinking","thinking":"","signature":"opaque"});
    let redacted = json!({"type":"redacted_thinking","data":"opaque"});
    let tool = json!({"type":"tool_use","id":"a","name":"lookup","input":{}});
    let json_events = AnthropicAdapter.decode_json(&json!({
        "stop_reason":"tool_use","content":[signed,text,empty,redacted,tool]
    })).unwrap();
    let mut decoder = AnthropicDecoder::default();
    let mut stream_events = Vec::new();
    for frame in [
        json!({"type":"message_start","message":{}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"internal"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":"vis"}}),
        json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"ible"}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":empty}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"content_block_start","index":3,"content_block":redacted}),
        json!({"type":"content_block_stop","index":3}),
        json!({"type":"content_block_start","index":4,"content_block":tool}),
        json!({"type":"content_block_stop","index":4}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
        json!({"type":"message_stop"}),
    ] {
        stream_events.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
    }
    for events in [json_events, stream_events] {
        let visible: String = events.iter().filter_map(|e| match e {
            CanonicalEvent::TextDelta(s) => Some(s.as_str()), _ => None,
        }).collect();
        assert_eq!(visible, "visible");
        let mut calls = Vec::new();
        let mut echo = None;
        for event in events {
            match event {
                CanonicalEvent::ToolCall(call) => calls.push(call),
                CanonicalEvent::ReasoningEcho(data) => echo = Some(data),
                _ => {}
            }
        }
        assert!(!format!("{echo:?}").contains("internal"));
        let body = turns(&[
            Message::Assistant { content: None, tool_calls: calls, reasoning: echo },
            Message::ToolResult { id: "a".into(), content: "evidence".into(), is_error: false },
        ]);
        assert_eq!(body[0].content, vec![signed.clone(), text.clone(), empty.clone(), redacted.clone(), tool.clone()]);
        assert_eq!(body[1].content[0]["tool_use_id"], "a");
    }
    let final_events = AnthropicAdapter.decode_json(&json!({
        "stop_reason":"end_turn","content":[signed,redacted,{"type":"text","text":"answer"}]
    })).unwrap();
    assert!(!final_events.iter().any(|e| matches!(e, CanonicalEvent::ReasoningEcho(_))));
}

#[test]
fn anthropic_end_turn_replays_tools_and_only_signed_thinking_on_both_paths() {
    let signed = json!({"type":"thinking","thinking":"","signature":"keep"});
    let text = json!({"type":"text","text":"checking"});
    let redacted = json!({"type":"redacted_thinking","data":"opaque"});
    let tool = json!({"type":"tool_use","id":"one","name":"lookup","input":{"n":1}});
    let blocks = [
        json!({"type":"thinking","thinking":"unsigned"}),
        text.clone(), json!({"type":"text","text":""}), signed.clone(),
        json!({"type":"thinking","thinking":"also unsigned","signature":""}),
        redacted.clone(), tool.clone(),
    ];
    let plain = AnthropicAdapter.decode_json(&json!({"stop_reason":"end_turn","content":blocks})).unwrap();
    let mut decoder = AnthropicDecoder::default();
    let mut stream = Vec::new();
    let mut send = |frame: Value| stream.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
    send(json!({"type":"message_start","message":{}}));
    for (index, block) in blocks.iter().enumerate() {
        send(json!({"type":"content_block_start","index":index,"content_block":block}));
        send(json!({"type":"content_block_stop","index":index}));
    }
    send(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}));
    send(json!({"type":"message_stop"}));
    for events in [plain, stream] {
        let mut calls = Vec::new();
        let mut reasoning = None;
        for event in events {
            match event {
                CanonicalEvent::ToolCall(call) => calls.push(call),
                CanonicalEvent::ReasoningEcho(echo) => reasoning = Some(echo),
                _ => {}
            }
        }
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "one");
        let request = turns(&[
            Message::Assistant { content: None, tool_calls: calls, reasoning },
            Message::ToolResult { id:"one".into(), content:"ok".into(), is_error:false },
        ]);
        assert_eq!(request[0].content, [text.clone(), signed.clone(), redacted.clone(), tool.clone()]);
    }
}
