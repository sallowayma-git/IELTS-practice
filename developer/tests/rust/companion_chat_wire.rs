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
