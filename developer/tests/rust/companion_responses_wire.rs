#[test]
fn companion_responses_accumulates_arguments_before_done() {
    let mut decoder = ResponsesDecoder::default();
    for delta in ["{\"limit\":", "2}"] {
        let events=decoder.decode_sse(None,&json!({"type":"response.function_call_arguments.delta","item_id":"item","delta":delta}).to_string()).unwrap();
        assert!(events.is_empty());
    }
    let events = decoder
        .decode_sse(
            None,
            &json!({"type":"response.output_item.done","item":{
                "type":"function_call","id":"item","call_id":"call_1","name":"list_recent_practice"
            }})
            .to_string(),
        )
        .unwrap();
    assert!(matches!(&events[0],CanonicalEvent::ToolCall(call)
        if call.id=="call_1" && call.arguments_json==r#"{"limit":2}"#));
}

#[test]
fn companion_responses_echoes_encrypted_reasoning_only_to_the_next_wire_request() {
    let mut decoder = ResponsesDecoder::default();
    let reason = json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"opaque"});
    let frame = json!({"type":"response.output_item.done","item":reason});
    assert!(decoder
        .decode_sse(None, &frame.to_string())
        .unwrap()
        .is_empty());
    let events = decoder
        .decode_sse(
            None,
            &json!({"type":"response.completed","response":{"status":"completed"}}).to_string(),
        )
        .unwrap();
    let echo = events
        .into_iter()
        .find_map(|event| match event {
            CanonicalEvent::ReasoningEcho(echo) => Some(echo),
            _ => None,
        })
        .unwrap();
    let request = input_messages(&[Message::Assistant {
        content: None,
        tool_calls: vec![AgentToolCall {
            id: "call_1".into(),
            name: "search_recall".into(),
            arguments_json: "{}".into(),
        }],
        reasoning: Some(echo),
    }]);
    assert_eq!(request[0], reason);
    assert_eq!(request[1]["type"], "function_call");
}
