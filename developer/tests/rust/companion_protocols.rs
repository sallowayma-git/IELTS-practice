mod conversation_tests {
    use super::*;
    use super::ir::Message;
    use ielts_application::{AgentToolCall, AgentToolDefinition, ReasoningEcho};
    use serde_json::json;
    use WireProtocol::*;

    fn dialogue() -> CanonicalRequest {
        let user = |value: &str| Message::Text { role: "user".into(), content: value.into(), images: Vec::new() };
        let echo = ReasoningEcho::Chat(
            [("reasoning_content".into(), json!("live echo"))].into_iter().collect()
        );
        CanonicalRequest {
            model: "model".into(),
            messages: vec![
                Message::Text { role: "system".into(), content: "policy".into(), images: Vec::new() },
                user("first"),
                Message::Assistant { content: Some("answer".into()), tool_calls: vec![], reasoning: None },
                user("follow-up"),
                Message::Assistant {
                    content: None, reasoning: Some(echo),
                    tool_calls: vec![AgentToolCall {
                        id: "c1".into(), name: "lookup".into(), arguments_json: "{}".into(),
                    }],
                },
                Message::ToolResult { id: "c1".into(), content: "result".into(), is_error: false },
            ],
            tools: vec![AgentToolDefinition {
                name: "lookup".into(), description: "Find evidence".into(), parameters: json!({"type":"object"}),
            }],
            json_output: false,
            temperature: 0.2,
            cache_key: Some("coach-test".into()),
            stream: true,
            tool_choice_none: false,
        }
    }

    #[test]
    fn every_protocol_replays_history_and_pairs_tools_even_without_routing_support() {
        for (protocol, base, field) in [
            (OpenAiChat, "https://api.openai.com/v1", Some("prompt_cache_key")),
            (OpenAiResponses, "https://api.openai.com/v1", Some("prompt_cache_key")),
            (OpenAiResponses, "https://chatgpt.com/backend-api/codex", Some("prompt_cache_key")),
            (AnthropicMessages, "https://api.anthropic.com", None),
            (Gemini, "https://generativelanguage.googleapis.com/v1beta", None),
            (OpenAiChat, "https://openrouter.ai/api/v1", Some("session_id")),
            (OpenAiResponses, "https://openrouter.ai/api/v1", Some("session_id")),
            (AnthropicMessages, "https://openrouter.ai/api", Some("session_id")),
            (OpenAiChat, "https://gateway.example/v1", None),
            (OpenAiResponses, "https://gateway.example/v1", None),
            (AnthropicMessages, "https://gateway.example", None),
        ] {
            let body = adapter(protocol).build(&dialogue(), base);
            for name in ["prompt_cache_key", "session_id"] {
                assert_eq!(body.get(name).and_then(Value::as_str), (field == Some(name)).then_some("coach-test"), "{base}");
            }
            let items = match protocol {
                OpenAiChat => &body["messages"].as_array().unwrap()[1..],
                OpenAiResponses => &body["input"].as_array().unwrap()[..],
                AnthropicMessages => &body["messages"].as_array().unwrap()[..],
                Gemini => &body["contents"].as_array().unwrap()[..],
            };
            assert_eq!(items.len(), 5);
            for (item, (role, answer)) in items.iter().zip([("user","first"), ("assistant","answer"), ("user","follow-up")]) {
                let role = if protocol == Gemini && role == "assistant" { "model" } else { role };
                assert_eq!(item["role"], role);
                let text = match protocol {
                    OpenAiChat => &item["content"],
                    Gemini => &item["parts"][0]["text"],
                    _ => &item["content"][0]["text"],
                };
                assert_eq!(text, answer);
                assert!(item.get("tool_calls").is_none());
            }
            match protocol {
                OpenAiChat => {
                    assert_eq!(items[3]["tool_calls"][0]["id"], "c1");
                    assert_eq!(items[4]["tool_call_id"], "c1");
                }
                OpenAiResponses => {
                    assert_eq!(items[3]["call_id"], "c1");
                    assert_eq!(items[4]["call_id"], "c1");
                    assert_eq!(items[4]["type"], "function_call_output");
                }
                Gemini => {
                    assert_eq!(items[3]["parts"][0]["functionCall"]["id"], "c1");
                    assert_eq!(items[4]["parts"][0]["functionResponse"]["id"], "c1");
                    assert_eq!(items[4]["parts"][0]["functionResponse"]["name"], "lookup");
                }
                AnthropicMessages => {
                    assert_eq!(items[3]["content"][0]["id"], "c1");
                    assert_eq!(items[4]["content"][0]["tool_use_id"], "c1");
                }
            }
        }
    }

    #[test]
    fn deepseek_tool_history_preserves_roles_as_data_and_only_echoes_live_reasoning() {
        let mut request = dialogue();
        request.model = "deepseek-flash".into();
        let body = adapter(OpenAiChat).build(&request, "https://api.deepseek.com/v1");
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 5);
        let (_, data) = messages[1]["content"].as_str().unwrap().split_once('\n').unwrap();
        let history: Value = serde_json::from_str(data).unwrap();
        assert_eq!(history, json!([{"role":"user","content":"first"},{"role":"assistant","content":"answer"}]));
        assert_eq!(messages[2]["content"], "follow-up");
        assert_eq!(messages[3]["reasoning_content"], "live echo");
        assert_eq!(messages[3]["tool_calls"][0]["id"], "c1");
        assert_eq!(messages[4]["tool_call_id"], "c1");
        assert!(body.get("session_id").is_none() && body.get("prompt_cache_key").is_none());
        // Model names alone do not change an unrelated gateway's request format.
        let gateway = adapter(OpenAiChat).build(&request, "https://gateway.example/v1");
        assert_eq!(gateway["messages"][2], history[1]);
    }
}
