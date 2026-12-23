// generateContent protocol references (independent implementation):
// jeremychone/rust-genai (MIT), 30334a2a173d53707563d903c42177adc84b1bde
// yetone/magpie (MIT), 757c20deefb6a63d4462174c5f91a192145c65c5
// vercel/ai (Apache-2.0), 98d8322c7394946f01e5ad718896f9ce4bd139b3
// https://aistudio.google.com/api-reference/generate-content

use ielts_application::{AgentToolCall, ReasoningEcho, TokenUsage};
use reqwest::{ClientBuilder, RequestBuilder, Url};
use serde_json::{json, Value};

use super::chat::{read_string, stream_failure};
use super::ir::{content_parts, CanonicalEvent, CanonicalRequest, Message};
use super::{StreamDecoder, WireAdapter};

pub(super) struct GeminiAdapter;

impl WireAdapter for GeminiAdapter {
    fn endpoint(&self, base_url: &str, model: &str, stream: bool) -> String {
        let Ok(mut url) = Url::parse(base_url) else { return String::new() };
        let model = model.trim().trim_start_matches("models/");
        let method = if stream { "streamGenerateContent" } else { "generateContent" };
        url.set_query(stream.then_some("alt=sse"));
        url.set_fragment(None);
        let Ok(mut path) = url.path_segments_mut() else { return String::new() };
        path.pop_if_empty().push("models").push(&format!("{model}:{method}"));
        drop(path);
        url.to_string()
    }

    fn separates_stream_reasoning(&self, url: &Url) -> bool {
        let Some(model) = url.path().strip_prefix("/v1beta/models/")
            .and_then(|p| p.strip_suffix(":streamGenerateContent")) else { return false };
        if model.is_empty() || model.contains('/') || url.query() != Some("alt=sse") {
            return false;
        }
        let mut origin = url.clone();
        origin.set_query(None);
        super::is_direct_https(&origin) && origin.host_str() == Some("generativelanguage.googleapis.com")
    }

    fn client_builder(&self, builder: ClientBuilder) -> ClientBuilder {
        super::same_origin(builder)
    }

    fn authenticate(&self, request: RequestBuilder, api_key: &str) -> RequestBuilder {
        super::api_key_header(request, "x-goog-api-key", api_key)
    }

    // Streaming is selected by the URL alone. Read through EOF for final
    // usage, but the fold can only succeed after a validated finishReason.
    fn enable_stream(&self, _body: &mut Value) {}
    fn requires_terminal_event(&self) -> bool { false }

    fn build(&self, request: &CanonicalRequest, _base_url: &str) -> Value {
        let mut body = json!({"contents": contents(&request.messages)});
        if let Some(system) = request.system() {
            body["systemInstruction"] = json!({"parts":[{"text":system}]});
        }
        if request.json_output {
            body["generationConfig"] = json!({"responseMimeType":"application/json"});
        }
        if !request.tools.is_empty() {
            let declarations: Vec<_> = request.tools.iter().map(|tool| json!({
                "name":tool.name, "description":tool.description,
                "parametersJsonSchema":tool.parameters,
            })).collect();
            body["tools"] = json!([{"functionDeclarations":declarations}]);
            if request.tool_choice_none {
                body["toolConfig"] = json!({"functionCallingConfig":{"mode":"NONE"}});
            }
        }
        body
    }

    fn decode_json(&self, body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let mut decoder = GeminiDecoder::default();
        let mut events = decoder.frame(body)?;
        if !decoder.finished {
            return Err("Gemini response is missing finishReason".into());
        }
        events.push(CanonicalEvent::Done);
        Ok(events)
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(GeminiDecoder::default())
    }
}

fn contents(messages: &[Message]) -> Vec<Value> {
    let mut turns = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        match message {
            Message::Text { role, content, images } if role != "system" => {
                let role = if role == "assistant" { "model" } else { "user" };
                let parts = content_parts(content, images, |text| json!({"text":text}), |image| {
                    json!({"inlineData":{"mimeType":image.media_type,"data":image.data}})
                });
                turns.push(json!({"role":role,"parts":parts}));
            }
            Message::Assistant { content, tool_calls, reasoning } => {
                let parts = match reasoning {
                    Some(ReasoningEcho::Gemini(parts)) => parts.clone(),
                    _ => rebuild_parts(content.as_deref(), tool_calls),
                };
                let results = responses(tool_calls, &parts, &messages[index + 1..]);
                turns.push(json!({"role":"model","parts":parts}));
                if !results.is_empty() {
                    turns.push(json!({"role":"user","parts":results}));
                }
            }
            _ => {}
        }
    }
    turns
}

fn rebuild_parts(content: Option<&str>, calls: &[AgentToolCall]) -> Vec<Value> {
    let mut parts: Vec<_> = content.into_iter().map(|text| json!({"text":text})).collect();
    for call in calls {
        let args = serde_json::from_str::<Value>(&call.arguments_json).unwrap_or_else(|_| json!({}));
        let mut function = json!({"name":call.name,"args":args});
        if !call.id.is_empty() {
            function["id"] = json!(call.id);
        }
        parts.push(json!({"functionCall":function}));
    }
    parts
}

// Match by the local ID, then recover the original optional wire ID by
// position. Even two anonymous calls to the same function remain distinct.
fn responses(calls: &[AgentToolCall], parts: &[Value], following: &[Message]) -> Vec<Value> {
    let results: std::collections::HashMap<_, _> = following.iter().map_while(|m| match m {
        Message::ToolResult { id, content, is_error } => Some((id.as_str(), (content, *is_error))),
        _ => None,
    }).collect();
    let functions = parts.iter().filter_map(|part| part.get("functionCall"));
    calls.iter().zip(functions).filter_map(|(call, function)| {
        let &(content, error) = results.get(call.id.as_str())?;
        let value = serde_json::from_str::<Value>(content).unwrap_or_else(|_| json!(content));
        let response = match (error, value) {
            (true, value) => json!({"error":value}),
            (false, value @ Value::Object(_)) => value,
            (false, value) => json!({"output":value}),
        };
        let mut result = json!({"name":call.name,"response":response});
        if let Some(id) = function["id"].as_str().filter(|s| !s.is_empty()) {
            result["id"] = json!(id);
        }
        Some(json!({"functionResponse":result}))
    }).collect()
}

#[derive(Default)]
struct GeminiDecoder {
    parts: Vec<Value>,
    bytes: usize,
    calls: usize,
    ids: std::collections::HashSet<String>,
    finished: bool,
}

impl StreamDecoder for GeminiDecoder {
    fn decode_sse(&mut self, event: Option<&str>, data: &str) -> Result<Vec<CanonicalEvent>, String> {
        if event == Some("error") {
            return Err(stream_failure(data));
        }
        let value: Value = serde_json::from_str(data).map_err(|_| "Gemini stream chunk invalid")?;
        self.frame(&value)
    }
}

impl GeminiDecoder {
    fn frame(&mut self, body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        if body.get(0).unwrap_or(body).get("error").is_some_and(|e| !e.is_null()) {
            return Err(stream_failure(&body.to_string()));
        }
        let mut events = vec![CanonicalEvent::Metadata {
            model: read_string(body, "modelVersion"), id: read_string(body, "responseId"),
        }];
        events.extend(usage(&body["usageMetadata"]).map(CanonicalEvent::Usage));
        let Some(candidate) = body.pointer("/candidates/0") else {
            if let Some(reason) = body["promptFeedback"]["blockReason"].as_str()
                .filter(|r| !matches!(*r, "" | "BLOCK_REASON_UNSPECIFIED" | "UNSPECIFIED"))
            {
                return Err(format!("Gemini refused the prompt ({reason})"));
            }
            return Ok(events);
        };
        if self.finished {
            return Err("Gemini sent another candidate after finishReason".into());
        }
        let reason = candidate["finishReason"].as_str()
            .filter(|r| !matches!(*r, "" | "FINISH_REASON_UNSPECIFIED"));
        let finish = reason.map(finish_reason).transpose()?;
        let parts = match candidate["content"].get("parts") {
            None => &[][..],
            Some(Value::Array(parts)) => parts.as_slice(),
            _ => return Err("Gemini candidate parts must be an array".into()),
        };
        for part in parts {
            self.part(part, &mut events)?;
        }
        if let Some(reason) = finish {
            self.finished = true;
            if reason == "stop" && self.calls > 0 {
                events.push(CanonicalEvent::ReasoningEcho(ReasoningEcho::Gemini(std::mem::take(&mut self.parts))));
            }
            events.push(CanonicalEvent::Finish(reason.into()));
        }
        Ok(events)
    }

    fn part(&mut self, part: &Value, events: &mut Vec<CanonicalEvent>) -> Result<(), String> {
        self.bytes += part.to_string().len();
        if self.bytes > 8 << 20 || self.parts.len() >= 65536 || !part.is_object() {
            return Err("Gemini returned invalid or excessive content".into());
        }
        if part.get("thought").is_some_and(|flag| !flag.is_boolean()) {
            return Err("Gemini returned an invalid thought flag".into());
        }
        if let Some(function) = part.get("functionCall") {
            if part["thought"] == true {
                return Err("Gemini emitted a function call inside a thought".into());
            }
            self.calls += 1;
            if self.calls > 128 {
                return Err("Gemini returned too many tool calls".into());
            }
            let call = tool_call(function)?;
            if !call.id.is_empty() && !self.ids.insert(call.id.clone()) {
                return Err("Gemini returned a duplicate function call ID".into());
            }
            events.push(CanonicalEvent::ToolCall(call));
        } else if part["thought"] != true {
            if let Some(text) = read_string(part, "text").filter(|s| !s.is_empty()) {
                events.push(CanonicalEvent::TextDelta(text));
            }
        }
        // Empty text can carry a standalone signature. A function call
        // is also meaningful even if a gateway adds an empty text field.
        if part["text"] == ""
            && part.get("functionCall").is_none()
            && part.get("thoughtSignature").is_none()
        {
            return Ok(());
        }
        self.parts.push(part.clone());
        Ok(())
    }
}

fn tool_call(function: &Value) -> Result<AgentToolCall, String> {
    let name = read_string(function, "name").filter(|s| !s.trim().is_empty())
        .ok_or("Gemini function call has no name")?;
    let arguments_json = match function.get("args") {
        None => "{}".to_string(),
        Some(args @ Value::Object(_)) => args.to_string(),
        _ => return Err("Gemini tool arguments must be an object".into()),
    };
    if arguments_json.len() > 65536 || function.get("partialArgs").is_some() || function["willContinue"] == true {
        return Err("Gemini tool arguments are incomplete or too large".into());
    }
    let id = match function.get("id") {
        Some(Value::String(id)) => id.clone(),
        None => String::new(),
        _ => return Err("Gemini function call ID is invalid".into()),
    };
    Ok(AgentToolCall { id, name, arguments_json })
}

fn finish_reason(reason: &str) -> Result<&'static str, String> {
    match reason {
        "STOP" => Ok("stop"),
        "MAX_TOKENS" | "CONTINUATION" => Ok("max_tokens"),
        "SAFETY" | "RECITATION" | "LANGUAGE" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII"
        | "IMAGE_SAFETY" | "IMAGE_PROHIBITED_CONTENT" | "IMAGE_RECITATION" =>
            Err(format!("Gemini refused the response ({reason})")),
        _ => Err(format!("Gemini failed to complete the response ({reason})")),
    }
}

fn usage(value: &Value) -> Option<TokenUsage> {
    let count = |field: &str| value[field].as_u64().unwrap_or_default();
    let thoughts = count("thoughtsTokenCount");
    value.as_object().filter(|v| !v.is_empty()).map(|_| TokenUsage {
        input_tokens: count("promptTokenCount").saturating_add(count("toolUsePromptTokenCount")),
        output_tokens: count("candidatesTokenCount").saturating_add(thoughts),
        cached_input_tokens: count("cachedContentTokenCount"),
        reasoning_tokens: thoughts,
    })
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_gemini_wire.rs");
