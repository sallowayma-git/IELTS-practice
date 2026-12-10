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
