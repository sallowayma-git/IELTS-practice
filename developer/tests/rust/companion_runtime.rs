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
