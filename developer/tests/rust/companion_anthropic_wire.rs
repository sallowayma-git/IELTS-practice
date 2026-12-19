#[test]
fn anthropic_echoes_signed_blocks_only_in_the_live_tool_round() {
    let signed = json!({"type":"thinking","thinking":"internal","signature":"sig"});
    let redacted = json!({"type":"redacted_thinking","data":"opaque"});
    let tool = json!({"type":"tool_use","id":"a","name":"lookup","input":{}});
    let json_events = AnthropicAdapter.decode_json(&json!({
        "stop_reason":"tool_use","content":[signed,redacted,tool]
    })).unwrap();
    let mut decoder = AnthropicDecoder::default();
    let mut stream_events = Vec::new();
    for frame in [
        json!({"type":"message_start","message":{}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"internal"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":redacted}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":tool}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
        json!({"type":"message_stop"}),
    ] {
        stream_events.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
    }
    for events in [json_events, stream_events] {
        assert!(!events.iter().any(|e| matches!(e, CanonicalEvent::TextDelta(_))));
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
        assert_eq!(body[0].content, vec![signed.clone(), redacted.clone(), tool.clone()]);
        assert_eq!(body[1].content[0]["tool_use_id"], "a");
    }
    let final_events = AnthropicAdapter.decode_json(&json!({
        "stop_reason":"end_turn","content":[signed,redacted,{"type":"text","text":"answer"}]
    })).unwrap();
    assert!(!final_events.iter().any(|e| matches!(e, CanonicalEvent::ReasoningEcho(_))));
}
