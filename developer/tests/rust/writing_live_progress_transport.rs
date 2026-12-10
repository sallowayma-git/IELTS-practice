#[tokio::test]
async fn writing_sse_reports_output_before_the_stream_completes() {
    for protocol in [WireProtocol::OpenAiChat, WireProtocol::OpenAiResponses] {
        let (runtime, listener) =
            loopback_endpoint(protocol, "configured-model", Duration::from_secs(2));
        let (pulse_tx, pulse_rx) = std::sync::mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            assert_eq!(read_chat_request(&mut stream)["stream"], true);

            let (control, first, second, terminal) = match protocol {
                WireProtocol::OpenAiChat => (
                    r#"{"choices":[{"delta":{"reasoning_content":"private"}}]}"#,
                    r#"{"choices":[{"delta":{"content":"first"}}]}"#,
                    r#"{"choices":[{"delta":{"content":" second"}}]}"#,
                    "[DONE]",
                ),
                WireProtocol::OpenAiResponses => (
                    r#"{"type":"response.reasoning_summary_text.delta","delta":"private"}"#,
                    r#"{"type":"response.output_text.delta","delta":"first"}"#,
                    r#"{"type":"response.output_text.delta","delta":" second"}"#,
                    r#"{"type":"response.completed","response":{"status":"completed"}}"#,
                ),
                _ => unreachable!(),
            };
            let warmup = format!(": keep-alive\n\n{}", sse(&[control]));
            let parts = [sse(&[first]), sse(&[second]), sse(&[terminal])];
            let length = warmup.len() + parts.iter().map(String::len).sum::<usize>();
            let content_type = if protocol == WireProtocol::OpenAiResponses {
                ""
            } else {
                "Content-Type: text/event-stream\r\n"
            };
            write!(stream,
                "HTTP/1.1 200 Fixture\r\n{content_type}Content-Length: {length}\r\nConnection: close\r\n\r\n{warmup}",
            ).unwrap();
            assert!(matches!(
                pulse_rx.recv_timeout(Duration::from_millis(80)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ));
            for part in &parts[..2] {
                stream.write_all(part.as_bytes()).unwrap();
                pulse_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            stream.write_all(parts[2].as_bytes()).unwrap();
        });
        let (sink, rows) = ledger_rows();
        let runtime = runtime.with_transport_retries(0).with_ledger(sink);
        let mut pulses = 0;
        let response = runtime
            .complete_with_activity(
                fixture_completion_request(),
                Duration::from_secs(5),
                &mut || {
                    pulses += 1;
                    pulse_tx.send(()).unwrap();
                },
            )
            .await
            .unwrap();
        server.join().unwrap();
        assert_eq!(response.content, "first second");
        assert_eq!(pulses, 2);
        assert_eq!(rows.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn writing_sse_reads_headerless_json_on_the_same_call_and_ledgers_malformed_envelopes() {
    let (runtime, listener) = loopback_endpoint(
        WireProtocol::OpenAiChat,
        "configured-model",
        Duration::from_secs(3),
    );
    let server = thread::spawn(move || {
        for body in [
            r#"{"id":"answer","model":"actual","choices":[{"message":{"content":"fallback answer"},"finish_reason":"stop"}]}"#,
            r#"{"id":"malformed","model":"actual","usage":{"prompt_tokens":9,"completion_tokens":2},"choices":false}"#,
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            assert_eq!(read_chat_request(&mut stream)["stream"], true);
            write!(
                stream,
                "HTTP/1.1 200 Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n {body}",
                body.len() + 1
            )
            .unwrap();
        }
        listener.set_nonblocking(true).unwrap();
        listener
    });
    let (sink, rows) = ledger_rows();
    let runtime = runtime.with_transport_retries(0).with_ledger(sink);
    let mut no_activity = || panic!("plain JSON does not send incremental output");
    let answer = runtime
        .complete_with_activity(
            fixture_completion_request(),
            Duration::ZERO,
            &mut no_activity,
        )
        .await
        .unwrap();
    assert_eq!(answer.content, "fallback answer");
    let error = runtime
        .complete_with_activity(
            fixture_completion_request(),
            Duration::ZERO,
            &mut no_activity,
        )
        .await
        .unwrap_err();
    assert_eq!(error.class, "invalid_response");
    assert!(no_request_reached(&server.join().unwrap()));
    let rows = rows.lock().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].provider_request_id.as_deref(), Some("malformed"));
    let usage: Value = serde_json::from_str(rows[1].usage_json.as_deref().unwrap()).unwrap();
    assert_eq!(usage["completionTokens"], 2);
    assert_eq!(usage["promptTokens"], 9);
}

#[tokio::test]
async fn writing_sse_usage_flag_refusal_falls_back_without_changing_coach_streaming() {
    const REPLY: &str = r#"{"choices":[{"message":{"content":"{}"},"finish_reason":"stop"}]}"#;
    let (runtime, server) = scripted_fixture_for(
        "gpt-4o",
        vec![
            (
                400,
                "application/json",
                r#"{"error":{"message":"Unknown argument include_usage"}}"#,
            ),
            (200, "application/json", REPLY),
            (200, "application/json", REPLY),
            (200, "application/json", REPLY),
        ],
    );
    let mut no_activity = || panic!("fallback is a plain JSON response");
    for _ in 0..2 {
        runtime
            .complete_with_activity(
                fixture_completion_request(),
                Duration::ZERO,
                &mut no_activity,
            )
            .await
            .unwrap();
    }
    runtime
        .complete_with_trace_streaming(fixture_completion_request(), &mut |_: &str| {})
        .await
        .unwrap();
    let requests = server.join().unwrap();
    assert_eq!(requests[0]["stream"], true);
    assert_eq!(requests[0]["stream_options"]["include_usage"], true);
    assert_ne!(requests[1]["stream"], true);
    assert_ne!(requests[2]["stream"], true);
    assert_eq!(requests[3]["stream"], true);
}
