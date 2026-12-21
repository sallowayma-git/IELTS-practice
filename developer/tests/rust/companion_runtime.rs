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

#[tokio::test]
async fn a_prepared_plain_history_request_is_revoked_even_without_memory_ids_on_the_wire() {
    use ielts_db::coach::companion as store;
    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let replay = ielts_db::CoachReplay::default();
    let (runtime, server) = http_fixture(vec![]);
    server.join().unwrap();
    let runtime = runtime.with_coach_memory_guard(db.shared_connection(), replay.clone());
    db.with_conn(|conn| {
        let turn = store::start_turn(conn, None, "question", None)?;
        let thread = turn.thread.id.clone();
        store::finish_turn(conn, turn, "old answer", "completed", json!({"memoryIdsUsed":["mem-old"]}))?;
        store::prompt_history(conn, &thread, u32::MAX, &replay)?;
        conn.execute(
            "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                content,source_class,created_by,content_hash,created_at,updated_at,status)
             VALUES('mem-old','preference','global','redacted','redacted','[deleted]',
                    'user_explicit','local','h','2026-12-10','2026-12-10','deleted')", [],
        )?;
        Ok(())
    }).unwrap();
    let mut request = fixture_agent_request();
    request.messages.insert(0, AgentMessage::Assistant {
        content: Some("old answer".into()), tool_calls: vec![], reasoning: None,
    });
    let failure = runtime.respond(request).await.unwrap_err();
    assert_eq!(failure.error.class, "interrupted");
    assert_eq!(failure.retry_count, 0);
}

#[tokio::test]
async fn responses_conflict_discards_the_whole_batch_before_returning_to_the_agent() {
    let call = json!({"type":"function_call","id":"item","call_id":"c1","name":"edit_schedule","arguments":"{}"});
    let done = json!({"type":"response.output_item.done","item":call}).to_string();
    for conflict in [false, true] {
        let mut replay = call.clone();
        if conflict {
            replay["arguments"] = json!(r#"{"change":[]}"#);
        }
        let terminal = json!({"type":"response.completed","response":{"output":[replay]}}).to_string();
        let body = Box::leak(sse(&[&done, &terminal]).into_boxed_str());
        let (runtime, server) = scripted_wire_fixture(
            WireProtocol::OpenAiResponses, "configured-model", vec![(200, "text/event-stream", body)],
        );
        let result = runtime.respond(fixture_agent_request()).await;
        assert_eq!(server.join().unwrap().len(), 1);
        if conflict {
            let failure = result.unwrap_err();
            assert_eq!(failure.error.class, "stream_error");
            assert!(!failure.error.retryable);
        } else {
            let calls = result.unwrap().tool_calls;
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].id, "c1");
        }
    }
}

#[tokio::test]
async fn gemini_nonfinal_rejected_and_malformed_batches_never_reach_the_agent() {
    let first = r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"find","args":{}}}]}}]}"#;
    for (tail, class, detail) in [
        ("", "stream_error", "ended before"),
        (r#"{"candidates":[{"finishReason":"MAX_TOKENS"}]}"#, "truncated", ""),
        (r#"{"candidates":[{"finishReason":"CONTINUATION"}]}"#, "truncated", ""),
        (r#"{"candidates":[{"finishReason":"SAFETY"}]}"#, "stream_error", "refused"),
        (r#"{"promptFeedback":{"blockReason":"BLOCKLIST"}}"#, "stream_error", "BLOCKLIST"),
        (r#"{"candidates":[{"finishReason":"MALFORMED_FUNCTION_CALL"}]}"#, "stream_error", "MALFORMED_FUNCTION_CALL"),
        (r#"{"candidates":[{"finishReason":"MISSING_THOUGHT_SIGNATURE"}]}"#, "stream_error", "MISSING_THOUGHT_SIGNATURE"),
        (r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"bad","args":[]}}]},"finishReason":"STOP"}]}"#, "stream_error", "object"),
        (r#"[{"error":{"message":"bad argument"}}]"#, "stream_error", "bad argument"),
    ] {
        let frames = if tail.is_empty() { vec![first] } else { vec![first, tail] };
        let body: &'static str = Box::leak(sse(&frames).into_boxed_str());
        let (runtime, server) = scripted_wire_fixture(WireProtocol::Gemini, "gemini-4-neon",
            vec![(200, "text/event-stream", body)]);
        let result = runtime.send_agent_streaming(&json!({}), &mut |_: &str| panic!("unexpected text"))
            .await.and_then(AgentReply::into_result);
        let failure = result.err().expect("failed round returned tools");
        assert_eq!(failure.error.class, class);
        assert!(failure.error.message.contains(detail), "{}", failure.error.message);
        assert_eq!(server.join().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn gemini_custom_stream_buffers_only_visible_text_and_uses_last_counts() {
    let body = Box::leak(sse(&[
        r#"{"candidates":[{"content":{"parts":[{"text":"private","thought":true},{"text":"first"}]}}],"usageMetadata":{"promptTokenCount":1}}"#,
        r#"{"candidates":[{"content":{"parts":[{"text":" second"},{"text":"","thoughtSignature":"secret"}]},"finishReason":"STOP"}]}"#,
        r#"{"usageMetadata":{"promptTokenCount":20,"toolUsePromptTokenCount":3,"candidatesTokenCount":5,"thoughtsTokenCount":2}}"#,
    ]).into_boxed_str());
    let (runtime, server) = scripted_wire_fixture(WireProtocol::Gemini, "gemini-4-neon",
        vec![(200, "text/event-stream", body)]);
    let mut visible = vec![];
    let reply = runtime.respond_streaming(fixture_agent_request(), &mut |s| visible.push(s.to_string())).await.unwrap();
    assert_eq!(visible, ["first second"]);
    assert_eq!(reply.content.as_deref(), Some("first second"));
    let usage = reply.usage.unwrap();
    assert_eq!((usage.input_tokens, usage.output_tokens), (23, 7));
    assert_eq!(server.join().unwrap().len(), 1);
}

#[tokio::test]
async fn gemini_http_error_keeps_provider_detail_but_removes_the_key() {
    let (runtime, server) = http_fixture_for_protocol(WireProtocol::Gemini, vec![
        (400, r#"[{"error":{"message":"API key not valid: fixture-key"}}]"#, false),
    ]);
    let error = crate::commands::ai::test_runtime(runtime).await.error.unwrap();
    assert!(error.message.contains("API key not valid"));
    assert!(!error.message.contains("fixture-key"));
    server.join().unwrap();
}

#[tokio::test]
async fn native_probes_require_an_actual_tool_round_trip() {
    for (protocol, text, call, answer) in [
        (WireProtocol::Gemini,
            r#"{"candidates":[{"content":{"parts":[{"text":"{\"ok\":true}"}]},"finishReason":"STOP"}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"connection_probe","args":{}},"thoughtSignature":"opaque"}]},"finishReason":"STOP"}]}"#,
            r#"{"candidates":[{"content":{"parts":[{"text":"atlas-ready"}]},"finishReason":"STOP"}]}"#),
        (WireProtocol::OpenAiResponses,
            r#"{"output":[{"type":"message","content":[{"type":"output_text","text":"{\"ok\":true}"}]}]}"#,
            r#"{"output":[{"type":"function_call","call_id":"a","name":"connection_probe","arguments":"{}"}]}"#,
            r#"{"output":[{"type":"message","content":[{"type":"output_text","text":"atlas-ready"}]}]}"#),
        (WireProtocol::AnthropicMessages,
            r#"{"content":[{"type":"text","text":"{\"ok\":true}"}],"stop_reason":"end_turn"}"#,
            r#"{"content":[{"type":"tool_use","id":"a","name":"connection_probe","input":{}}],"stop_reason":"tool_use"}"#,
            r#"{"content":[{"type":"text","text":"atlas-ready"}],"stop_reason":"end_turn"}"#),
    ] {
        let script = [text, call, answer].map(|s| (200, "application/json", s)).to_vec();
        let (runtime, server) = scripted_wire_fixture(protocol, "model", script);
        let result = crate::commands::ai::test_runtime(runtime).await;
        assert!(result.ok, "{:?}", result.error);
        let bodies = server.join().unwrap();
        assert_eq!(bodies.len(), 3);
        assert!(bodies[2].to_string().contains("atlas-ready"));
        if protocol == WireProtocol::Gemini {
            assert_eq!(bodies[2]["contents"][1]["parts"][0]["thoughtSignature"], "opaque");
            assert!(!bodies[2].to_string().contains("r1-0"));
        }
        let (runtime, server) = scripted_wire_fixture(protocol, "model",
            vec![(200, "application/json", text), (200, "application/json", answer)]);
        let error = crate::commands::ai::test_runtime(runtime).await.error.unwrap();
        assert_eq!(error.code, "ai.invalid_tool_probe");
        assert_eq!(server.join().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn gemini_two_tool_rounds_preserve_each_signature_and_pair_results_once() {
    let first = r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"list","args":{}},"thoughtSignature":"sig1"},{"functionCall":{"id":"b","name":"find","args":{}}}]},"finishReason":"STOP"}]}"#;
    let second = r#"{"candidates":[{"content":{"parts":[{"text":"","thoughtSignature":"sig2"},{"functionCall":{"id":"b","name":"read","args":{}}}]},"finishReason":"STOP"}]}"#;
    let last = r#"{"candidates":[{"content":{"parts":[{"text":"finished"}]},"finishReason":"STOP"}]}"#;
    let script = [first, second, last].map(|chunk| {
        let body: &'static str = Box::leak(sse(&[chunk]).into_boxed_str());
        (200, "text/event-stream", body)
    });
    let (runtime, server) = scripted_wire_fixture(WireProtocol::Gemini, "gemini-4-neon", script.to_vec());
    let mut request = fixture_agent_request();
    let mut seen = std::collections::HashSet::new();
    for round in 1..=2 {
        let mut reply = runtime.respond_streaming(request.clone(), &mut |_: &str| {}).await.unwrap();
        reply.normalize_tool_call_ids(round, &seen);
        request.messages.push(AgentMessage::Assistant {
            content: reply.content, tool_calls: reply.tool_calls.clone(), reasoning: reply.reasoning,
        });
        for call in reply.tool_calls {
            assert!(seen.insert(call.id.clone()));
            request.messages.push(AgentMessage::ToolResult {
                tool_call_id: call.id, content: call.name, is_error: false,
            });
        }
    }
    assert_eq!(seen.len(), 3);
    let reply = runtime.respond_streaming(request, &mut |_: &str| {}).await.unwrap();
    assert_eq!(reply.content.as_deref(), Some("finished"));
    let bodies = server.join().unwrap();
    let turns = &bodies[2]["contents"];
    assert_eq!(turns.as_array().unwrap().len(), 5);
    assert_eq!(turns[1]["parts"][0]["thoughtSignature"], "sig1");
    assert_eq!(turns[2]["parts"].as_array().unwrap().len(), 2);
    assert!(turns[2]["parts"][0]["functionResponse"].get("id").is_none());
    assert_eq!(turns[2]["parts"][1]["functionResponse"]["name"], "find");
    assert_eq!(turns[3]["parts"][0]["thoughtSignature"], "sig2");
    assert_eq!(turns[3]["parts"][1]["functionCall"]["id"], "b");
    assert_eq!(turns[4]["parts"][0]["functionResponse"]["id"], "b");
    assert_eq!(turns[4]["parts"][0]["functionResponse"]["name"], "read");
}
