#[test]
fn responses_terminal_output_fills_missing_events_without_replaying_calls_or_text() {
    let call = json!({"type":"function_call","id":"item","call_id":"c1","name":"lookup","arguments":"{}"});
    let message = json!({"type":"message","content":[{"type":"output_text","text":"answer"}]});
    let completed = json!({"type":"response.completed","response":{
        "status":"completed","output":[message,call]
    }}).to_string();
    for streamed in [true, false] {
        let mut decoder = ResponsesDecoder::default();
        let mut events = Vec::new();
        if streamed {
            events.extend(decoder.decode_sse(None, r#"{"type":"response.output_text.delta","delta":"answer"}"#).unwrap());
            events.extend(decoder.decode_sse(None, &json!({"type":"response.output_item.done","item":call}).to_string()).unwrap());
        }
        events.extend(decoder.decode_sse(None, &completed).unwrap());
        assert_eq!(events.iter().filter(|e| matches!(e, CanonicalEvent::ToolCall(c) if c.id == "c1")).count(), 1);
        assert_eq!(events.iter().filter(|e| matches!(e, CanonicalEvent::TextDelta(t) if t == "answer")).count(), 1);
    }
    let incomplete = json!({"type":"response.incomplete","response":{
        "status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":[call]
    }});
    let events = ResponsesDecoder::default().decode_sse(None, &incomplete.to_string()).unwrap();
    assert!(!events.iter().any(|e| matches!(e, CanonicalEvent::ToolCall(_))));
}

#[test]
fn responses_rejects_duplicate_calls_within_either_batch_and_conflicting_replays() {
    let call = json!({"type":"function_call","id":"item","call_id":"c1","name":"lookup","arguments":"{}"});
    let done = |item: &Value| json!({"type":"response.output_item.done","item":item}).to_string();
    let completed = |output: Value| json!({"type":"response.completed","response":{"output":output}}).to_string();
    for (field, replacement) in [
        ("id", "other-item"),
        ("call_id", "other-call"),
        ("name", "edit_schedule"),
        ("arguments", r#"{"limit":2}"#),
    ] {
        let mut other = call.clone();
        other[field] = json!(replacement);
        let mut decoder = ResponsesDecoder::default();
        decoder.decode_sse(None, &done(&call)).unwrap();
        assert!(decoder.decode_sse(None, &done(&other)).is_err(), "{field}");

        let mut decoder = ResponsesDecoder::default();
        decoder.decode_sse(None, &done(&call)).unwrap();
        assert!(decoder.decode_sse(None, &completed(json!([other]))).is_err(), "{field}");
        assert!(ResponsesDecoder::default()
            .decode_sse(None, &completed(json!([call, other]))).is_err(), "{field}");
    }

    let mut decoder = ResponsesDecoder::default();
    decoder.decode_sse(None, &done(&call)).unwrap();
    assert!(decoder.decode_sse(None, &done(&call)).is_err());
    let mut decoder = ResponsesDecoder::default();
    decoder.decode_sse(None, &done(&call)).unwrap();
    assert!(decoder.decode_sse(None, &completed(json!([call, call]))).is_err());
}

#[test]
fn responses_terminal_text_completes_streamed_prefix_across_messages_and_parts() {
    let completed = json!({"type":"response.completed","response":{"output":[
        {"type":"message","id":"a","content":[
            {"type":"output_text","text":"一"},
            {"type":"reasoning","text":"private"},
            {"type":"output_text","text":"二三"}
        ]},
        {"type":"message","id":"b","content":[{"type":"output_text","text":"四五"}]},
        {"type":"message","id":"c","content":[{"type":"output_text","text":"四五"}]}
    ]}}).to_string();
    for streamed in ["", "一二", "一二三", "一二三四", "一二三四五四五"] {
        let mut decoder = ResponsesDecoder::default();
        let mut events = Vec::new();
        for delta in streamed.chars() {
            let frame = json!({"type":"response.output_text.delta","delta":delta});
            events.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
        }
        events.extend(decoder.decode_sse(None, &completed).unwrap());
        let visible: String = events.into_iter().filter_map(|event| match event {
            CanonicalEvent::TextDelta(text) => Some(text),
            _ => None,
        }).collect();
        assert_eq!(visible, "一二三四五四五", "{streamed}");
    }
    let mut decoder = ResponsesDecoder::default();
    decoder.decode_sse(None, r#"{"type":"response.output_text.delta","delta":"不一致"}"#).unwrap();
    assert!(decoder.decode_sse(None, &completed).is_err());
}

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
    assert!(events.is_empty());
    let terminal = json!({"type":"response.completed","response":{"output":[
        {"type":"function_call","id":"item","call_id":"call_1","name":"list_recent_practice","arguments":r#"{"limit":2}"#},
        {"type":"function_call","id":"second","call_id":"call_2","name":"lookup","arguments":"{}"}
    ]}});
    let events = decoder.decode_sse(None, &terminal.to_string()).unwrap();
    let ids: Vec<_> = events.into_iter().filter_map(|event| match event {
        CanonicalEvent::ToolCall(call) => Some(call.id),
        _ => None,
    }).collect();
    assert_eq!(ids, ["call_1", "call_2"]);
}

#[test]
fn companion_responses_echoes_encrypted_reasoning_only_to_the_next_wire_request() {
    let mut decoder = ResponsesDecoder::default();
    let reason = json!({"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"opaque"});
    let frame = json!({"type":"response.output_item.done","output_index":0,"item":reason});
    assert!(decoder
        .decode_sse(None, &frame.to_string())
        .unwrap()
        .is_empty());
    let events = decoder
        .decode_sse(
            None,
            &json!({"type":"response.completed","response":{"status":"completed","output":[
                {"type":"reasoning","id":"rs_1","summary":[]},
                {"type":"function_call","call_id":"call_1","name":"search_recall","arguments":"{}"}
            ]}}).to_string(),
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

#[test]
fn responses_replays_ordered_output_phase_and_done_ciphertext() {
    let items = vec![
        json!({"type":"reasoning","id":"r1","encrypted_content":"opaque","summary":[]}),
        json!({"type":"message","id":"m1","phase":"commentary","role":"assistant",
            "content":[{"type":"output_text","text":"checking","annotations":[]}]}),
        json!({"type":"reasoning","id":"r2","summary":[]}),
        json!({"type":"function_call","id":"fc1","call_id":"a","name":"lookup","arguments":"{}"}),
        json!({"type":"message","id":"m2","phase":"final_answer","role":"assistant",
            "content":[{"type":"output_text","text":"more"}]}),
        json!({"type":"function_call","id":"fc2","call_id":"b","name":"find","arguments":"{}"}),
    ];
    let mut decoder = ResponsesDecoder::default();
    let added = json!({"type":"response.output_item.added","item":items[1]});
    decoder.decode_sse(None, &added.to_string()).unwrap();
    for (i, item) in items.iter().enumerate() {
        let mut frame = json!({"type":"response.output_item.done","output_index":i,"item":item});
        if i == 1 { frame["item"].as_object_mut().unwrap().remove("phase"); }
        decoder.decode_sse(None, &frame.to_string()).unwrap();
    }
    let mut terminal = json!({"type":"response.completed","response":{"output":items}});
    terminal["response"]["output"][0]["encrypted_content"] = Value::Null;
    terminal["response"]["output"][1].as_object_mut().unwrap().remove("phase");
    let mut expected = items.clone();
    expected.remove(2);
    for events in [
        ResponsesAdapter.decode_json(&json!({"output":items})).unwrap(),
        decoder.decode_sse(None, &terminal.to_string()).unwrap(),
    ] {
        let reasoning = events.into_iter().find_map(|e| match e {
            CanonicalEvent::ReasoningEcho(echo) => Some(echo),
            _ => None,
        });
        let input = input_messages(&[Message::Assistant {
            content: Some("must not be appended".into()), tool_calls: vec![], reasoning,
        }]);
        assert_eq!(input, expected);
    }
}

#[test]
fn responses_complete_calls_without_item_ids_supersede_argument_fragments() {
    let delta = json!({"type":"response.function_call_arguments.delta","item_id":"item","delta":"{\"n\":"});
    let call = json!({"type":"function_call","call_id":"call","name":"lookup","arguments":"{\"n\":2}"});
    for (done_id, terminal_id) in [(false, false), (true, false), (false, true)] {
        let mut decoder = ResponsesDecoder::default();
        decoder.decode_sse(None, &delta.to_string()).unwrap();
        let mut done = json!({"type":"response.output_item.done","item":call});
        if done_id { done["item"]["id"] = json!("item"); }
        decoder.decode_sse(None, &done.to_string()).unwrap();
        let mut completed = json!({"type":"response.completed","response":{"output":[call]}});
        if terminal_id { completed["response"]["output"][0]["id"] = json!("item"); }
        let events = decoder.decode_sse(None, &completed.to_string()).unwrap();
        let calls: Vec<_> = events.into_iter().filter_map(|e| match e {
            CanonicalEvent::ToolCall(call) => Some(call), _ => None,
        }).collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].arguments_json, r#"{"n":2}"#);
    }

    let mut decoder = ResponsesDecoder::default();
    decoder.decode_sse(None, &delta.to_string()).unwrap();
    let missing = json!({"type":"response.completed","response":{"output":[
        {"type":"function_call","call_id":"call","name":"lookup"}
    ]}});
    assert!(decoder.decode_sse(None, &missing.to_string()).is_err());
}

#[test]
fn responses_keeps_empty_arguments_for_the_agent_and_refuses_absent_ones() {
    let call = json!({"type":"function_call","id":"item","call_id":"c1","name":"lookup","arguments":""});
    let done = |item: &Value| json!({"type":"response.output_item.done","item":item}).to_string();
    let completed = |output: Value| json!({"type":"response.completed","response":{"output":output}}).to_string();
    let arguments = |events: &[CanonicalEvent]| -> Vec<String> {
        assert!(!events.iter().any(|e| matches!(e, CanonicalEvent::Rejected(_))));
        events.iter().filter_map(|e| match e {
            CanonicalEvent::ToolCall(call) => Some(call.arguments_json.clone()),
            _ => None,
        }).collect()
    };
    for (streamed, output) in [(true, json!([call])), (true, json!([])), (false, json!([call]))] {
        let mut decoder = ResponsesDecoder::default();
        if streamed {
            assert!(decoder.decode_sse(None, &done(&call)).unwrap().is_empty());
        }
        let events = decoder.decode_sse(None, &completed(output)).unwrap();
        assert_eq!(arguments(&events), [""]);
    }
    assert_eq!(arguments(&ResponsesAdapter.decode_json(&json!({"output":[call]})).unwrap()), [""]);

    let mut absent = call.clone();
    absent["arguments"] = Value::Null;
    assert!(ResponsesDecoder::default().decode_sse(None, &done(&absent)).is_err());
    assert!(ResponsesDecoder::default().decode_sse(None, &completed(json!([absent]))).is_err());
}

#[test]
fn responses_full_arguments_win_over_empty_ones_in_either_item() {
    let call = |arguments: Value| json!({
        "type":"function_call","id":"item","call_id":"c1","name":"lookup","arguments":arguments
    });
    let merge = |done: &Value, terminal: &Value| {
        let mut decoder = ResponsesDecoder::default();
        let done = json!({"type":"response.output_item.done","item":done});
        decoder.decode_sse(None, &done.to_string()).unwrap();
        let completed = json!({"type":"response.completed","response":{"output":[terminal]}});
        decoder.decode_sse(None, &completed.to_string())
    };
    let (empty, full) = (call(json!("")), call(json!(r#"{"q":1}"#)));
    let absent = call(Value::Null);
    for (done, terminal, expected) in [
        (&empty, &full, &full),
        (&full, &empty, &full),
        (&full, &absent, &full),
        (&empty, &absent, &empty),
    ] {
        let events = merge(done, terminal).unwrap();
        let calls: Vec<_> = events.iter().filter_map(|e| match e {
            CanonicalEvent::ToolCall(call) => Some(json!(call.arguments_json)),
            _ => None,
        }).collect();
        assert_eq!(calls, [expected["arguments"].clone()]);
        // The replayed item must carry the same arguments as the call.
        assert!(events.iter().any(|e| matches!(e,
            CanonicalEvent::ReasoningEcho(ReasoningEcho::Responses(items)) if items[0] == *expected)));
    }

    assert!(merge(&full, &call(json!(r#"{"q":2}"#))).is_err());
    for field in ["name", "call_id"] {
        let mut other = full.clone();
        other[field] = json!("other");
        assert!(merge(&empty, &other).is_err(), "{field}");
    }
}

#[test]
fn responses_one_complete_anonymous_item_cannot_cover_two_unfinished_calls() {
    let mut decoder = ResponsesDecoder::default();
    for id in ["one", "two"] {
        let delta = json!({"type":"response.function_call_arguments.delta","item_id":id,"delta":"{"});
        decoder.decode_sse(None, &delta.to_string()).unwrap();
    }
    let completed = json!({"type":"response.completed","response":{"output":[
        {"type":"function_call","call_id":"call","name":"lookup","arguments":"{}"}
    ]}});
    assert!(decoder.decode_sse(None, &completed.to_string()).is_err());
}
