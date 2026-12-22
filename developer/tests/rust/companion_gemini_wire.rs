#[test]
fn gemini_authentication_path_and_trust_are_scoped_to_the_official_endpoint() {
    let base = "https://generativelanguage.googleapis.com/v1beta";
    let plain = GeminiAdapter.endpoint(base, "models/models/gemini-3.1-pro", false);
    assert_eq!(plain, format!("{base}/models/gemini-3.1-pro:generateContent"));
    let encoded = GeminiAdapter.endpoint(base, "custom/a b?#", false);
    assert_eq!(encoded, format!("{base}/models/custom%2Fa%20b%3F%23:generateContent"));
    let url = GeminiAdapter.endpoint(base, "gemini-4-neon", true);
    assert_eq!(url, format!("{base}/models/gemini-4-neon:streamGenerateContent?alt=sse"));
    let request = GeminiAdapter.authenticate(reqwest::Client::new().post(&url), "private-key")
        .build().unwrap();
    assert_eq!(request.headers()["x-goog-api-key"], "private-key");
    assert!(request.headers()["x-goog-api-key"].is_sensitive());
    assert!(!request.headers().contains_key("authorization"));
    assert!(!format!("{request:?}").contains("private-key"));
    assert!(GeminiAdapter.separates_stream_reasoning(request.url()));
    for custom in [
        url.replace("https:", "http:"), url.replace("googleapis.com", "googleapis.com.example"),
        url.replace("/v1beta/", "/proxy/v1beta/"), format!("{url}&other=true"),
    ] {
        assert!(!GeminiAdapter.separates_stream_reasoning(&Url::parse(&custom).unwrap()));
    }
}

#[test]
fn gemini_parallel_results_follow_original_calls_and_preserve_anonymous_parts() {
    let schema = json!({"type":"object","additionalProperties":false,"properties":{"term":{"type":"string"}}});
    let parts = json!([
        {"text":"", "thoughtSignature":"opaque+/=="},
        {"functionCall":{"name":"search","args":{"term":"a"}},"thoughtSignature":"one"},
        {"thoughtSignature":"standalone"},
        {"functionCall":{"id":"upstream","name":"find","args":{}}}
    ]);
    let mut received = parts.clone();
    received.as_array_mut().unwrap().push(json!({"text":""}));
    let events = GeminiAdapter.decode_json(&json!({
        "candidates":[{"content":{"parts":received},"finishReason":"STOP"}]
    })).unwrap();
    let mut reasoning = None;
    let mut calls = Vec::new();
    for event in events {
        match event {
            CanonicalEvent::ToolCall(call) => calls.push(call),
            CanonicalEvent::ReasoningEcho(echo) => reasoning = Some(echo),
            _ => {}
        }
    }
    assert!(!format!("{reasoning:?}").contains("opaque"));
    assert_eq!(calls[0].id, "");
    calls[0].id = "local-a".into();
    calls[1].id = "local-b".into();
    let mut request = CanonicalRequest {
        model:"gemini-4-neon".into(), stream:true, temperature:0.4,
        cache_key:None, json_output:false, tool_choice_none:true,
        messages:vec![
            Message::Text { role:"system".into(), content:"policy".into(), images:Vec::new() },
            Message::Text { role:"user".into(), content:"ask".into(), images:Vec::new() },
            Message::Assistant { content:None, tool_calls:calls, reasoning },
            Message::ToolResult { id:"local-b".into(), content:r#"{"hit":42}"#.into(), is_error:false },
            Message::ToolResult { id:"local-a".into(), content:"plain text".into(), is_error:false },
        ],
        tools:vec![ielts_application::AgentToolDefinition {
            name:"search".into(), description:"lookup".into(), parameters:schema.clone(),
        }],
    };
    let body = GeminiAdapter.build(&request, "");
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], "policy");
    assert_eq!(body["contents"].as_array().unwrap().len(), 3);
    assert_eq!(body["contents"][1], json!({"role":"model","parts":parts}));
    assert_eq!(body["contents"][2], json!({"role":"user","parts":[
        {"functionResponse":{"name":"search","response":{"output":"plain text"}}},
        {"functionResponse":{"name":"find","id":"upstream","response":{"hit":42}}}
    ]}));
    assert_eq!(body["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"], schema);
    assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "NONE");
    assert!(body.get("stream").is_none() && body.get("model").is_none());
    assert!(body.get("generationConfig").is_none());
    request.tools.clear();
    request.json_output = true;
    let body = GeminiAdapter.build(&request, "");
    assert_eq!(body["generationConfig"], json!({"responseMimeType":"application/json"}));
}

#[test]
fn gemini_preserves_stream_order_and_opaque_parts_without_displaying_thoughts() {
    let mut decoder = GeminiDecoder::default();
    let first = json!([{"thought":true,"text":"secret"},{"text":"a"}]);
    let second = json!([
        {"text":"b"},{"functionCall":{"id":"a","name":"find","args":{}}},
        {"text":"c"},{"functionCall":{"name":"search"}},{"text":"","thoughtSignature":"sig"}
    ]);
    let mut received = second.clone();
    received.as_array_mut().unwrap().push(json!({"text":""}));
    let mut events = Vec::new();
    for frame in [
        json!({"candidates":[{"content":{"parts":first}}],"usageMetadata":{"promptTokenCount":1}}),
        json!({"candidates":[{"content":{"parts":received},"finishReason":"STOP"}]}),
        json!({"usageMetadata":{"promptTokenCount":5,"cachedContentTokenCount":2,
            "toolUsePromptTokenCount":3,"candidatesTokenCount":7,"thoughtsTokenCount":4}}),
    ] {
        events.extend(decoder.decode_sse(None, &frame.to_string()).unwrap());
    }
    let mut sequence = Vec::new();
    let mut usage = None;
    let mut replay = None;
    for event in events {
        match event {
            CanonicalEvent::TextDelta(text) => sequence.push(text),
            CanonicalEvent::ToolCall(call) => sequence.push(call.name),
            CanonicalEvent::Usage(counts) => usage = Some(counts),
            CanonicalEvent::ReasoningEcho(ReasoningEcho::Gemini(parts)) => replay = Some(parts),
            _ => {}
        }
    }
    assert_eq!(sequence, ["a","b","find","c","search"]);
    let mut expected = first.as_array().unwrap().clone();
    expected.extend(second.as_array().unwrap().iter().cloned());
    assert_eq!(replay.unwrap(), expected);
    let usage = usage.unwrap();
    assert_eq!((usage.input_tokens, usage.cached_input_tokens), (8, 2));
    assert_eq!((usage.output_tokens, usage.reasoning_tokens), (11, 4));
}

#[test]
fn gemini_rejects_repeated_ids_but_allows_parallel_anonymous_calls() {
    let anonymous = json!({"functionCall":{"name":"lookup","args":{}}});
    let named = json!({"functionCall":{"id":"same","name":"lookup","args":{}}});
    let decode = |call: Value| GeminiAdapter.decode_json(&json!({
        "candidates":[{"content":{"parts":[call,call]},"finishReason":"STOP"}]
    }));
    assert!(decode(named).is_err());
    let events = decode(anonymous).unwrap();
    assert_eq!(events.iter().filter(|e| matches!(e, CanonicalEvent::ToolCall(_))).count(), 2);
}

#[test]
fn gemini_sends_user_images_inline_and_keeps_text_only_turns() {
    let image = ielts_application::ChatImage {
        label: "Page 1".into(), media_type: "image/jpeg".into(), data: "QUJD".into(),
    };
    let request = ielts_application::CompletionRequest {
        messages: vec![
            ielts_application::ChatMessage::new("user", "plain"),
            ielts_application::ChatMessage::new("user", "read").with_images(vec![image]),
        ],
        temperature: 0.0,
        cache_key: None,
    };
    let body = GeminiAdapter.build(&CanonicalRequest::completion("m", &request), "");
    assert_eq!(body["contents"][0], json!({"role":"user","parts":[{"text":"plain"}]}));
    assert_eq!(body["contents"][1], json!({"role":"user","parts":[
        {"text":"read"},
        {"text":"Page 1"},
        {"inlineData":{"mimeType":"image/jpeg","data":"QUJD"}},
    ]}));
}
