#[test]
fn agent_accepts_plain_chat_answers_with_null_or_empty_calls_without_an_echo() {
    for calls in [json!(null), json!([])] {
        let reply = agent_response(json!({
            "content":"answer", "tool_calls":calls, "reasoning_content":"internal"
        }));
        assert_eq!(reply.content.as_deref(), Some("answer"));
        assert!(reply.tool_calls.is_empty() && reply.reasoning.is_none());
    }
}
