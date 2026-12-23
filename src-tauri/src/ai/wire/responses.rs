// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2
// Protocol reference: vercel/ai (Apache-2.0), 98d8322c7394946f01e5ad718896f9ce4bd139b3.

use ielts_application::{AgentToolCall, ReasoningEcho, TokenUsage};
use serde_json::{json, Value};
use std::collections::HashMap;

use super::chat::{supports_temperature, read_string, stream_failure};
use super::ir::{content_parts, data_url, CanonicalEvent, CanonicalRequest, Message};
use super::{is_direct_https, StreamDecoder, WireAdapter};

pub(in crate::ai) struct ResponsesAdapter;

impl WireAdapter for ResponsesAdapter {
    fn endpoint(&self, base_url: &str, _model: &str, _stream: bool) -> String {
        format!("{}/responses", base_url.trim_end_matches('/'))
    }

    fn separates_stream_reasoning(&self, url: &reqwest::Url) -> bool {
        is_direct_https(url)
            && matches!(
                (url.host_str(), url.path()),
                (Some("api.openai.com"), "/v1/responses")
                    | (Some("chatgpt.com"), "/backend-api/codex/responses")
            )
    }

    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value {
        let mut body = json!({
            "model": request.model,
            "input": input_messages(&request.messages),
            "store": false,
        });
        if let Some(system) = request.system() {
            body["instructions"] = json!(system);
        }
        // Closing round: omit tools entirely; history replays without definitions.
        if !request.tools.is_empty() && !request.tool_choice_none {
            body["tools"] = json!(request
                .tools
                .iter()
                .map(|tool| json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.parameters,
                    "strict": false,
                }))
                .collect::<Vec<_>>());
        }
        if request.json_output {
            body["text"] = json!({"format": {"type": "json_object"}});
        }
        if supports_temperature(&request.model) {
            body["temperature"] = json!(request.temperature);
        }
        super::apply_routing(&mut body, base_url, super::WireProtocol::OpenAiResponses, request.cache_key.as_deref());
        if request.stream {
            self.enable_stream(&mut body);
        }
        body
    }

    fn decode_json(&self, body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let mut events = vec![metadata(body)];
        events.extend(read_usage(body).map(CanonicalEvent::Usage));
        let reason = match finish_reason(body, None) {
            Ok(reason) => reason,
            Err(message) => {
                events.push(CanonicalEvent::Rejected(message));
                return Ok(events);
            }
        };
        let items = match body["output"].as_array() {
            Some(items) => items.as_slice(),
            None if reason != "stop" && body["output"].is_null() => &[],
            None => {
                events.push(CanonicalEvent::Rejected("AI Responses envelope has no output array".into()));
                return Ok(events);
            }
        };
        for item in items {
            match item["type"].as_str() {
                Some("message") => {
                    events.extend(message_text(item).map(|text| CanonicalEvent::TextDelta(text.to_owned())));
                }
                Some("function_call") if reason == "stop" => {
                    events.push(tool_call(item, None)
                        .map(CanonicalEvent::ToolCall)
                        .unwrap_or_else(CanonicalEvent::Rejected));
                }
                _ => {}
            }
        }
        if reason == "stop" {
            events.extend(replay(items.to_vec()));
        }
        events.push(CanonicalEvent::Finish(reason.into()));
        events.push(CanonicalEvent::Done);
        Ok(events)
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(ResponsesDecoder::default())
    }
}

#[derive(Default)]
struct ResponsesDecoder {
    arguments: HashMap<String, String>,
    done: Vec<(Option<u64>, Value)>,
    reasoning_count: usize,
    phases: HashMap<String, String>,
    emitted_text: String,
}

fn same_item(a: &Value, b: &Value) -> bool {
    a["id"].is_string() && a["id"] == b["id"]
        || a["call_id"].is_string() && a["call_id"] == b["call_id"]
}

impl ResponsesDecoder {
    fn remember_phase(&mut self, item: &Value) -> Result<(), String> {
        let (Some(id), Some(phase)) = (read_string(item, "id"), read_string(item, "phase")) else {
            return Ok(());
        };
        if self.phases.len() >= 1024 {
            return Err("AI Responses sent too many messages".into());
        }
        self.phases.insert(id, phase);
        Ok(())
    }

    fn save_item(&mut self, frame: &Value) -> Result<(), String> {
        let mut item = frame["item"].clone();
        let index = frame["output_index"].as_u64();
        if item["type"] == "reasoning" {
            self.reasoning_count += 1;
            if self.reasoning_count > 32 {
                return Err("AI Responses sent too many reasoning items".into());
            }
        }
        if self.done.len() >= 1024 || self.done.iter().any(|(i, other)| {
            index.is_some() && *i == index || same_item(other, &item)
        }) {
            return Err("AI Responses duplicate or excessive output items".into());
        }
        if item["type"] == "function_call" {
            let buffered = item["id"].as_str().and_then(|id| self.arguments.remove(id));
            let call = tool_call(&item, buffered.as_deref())?;
            item["arguments"] = Value::String(call.arguments_json);
        }
        self.done.push((index, item));
        Ok(())
    }

    // A gateway may supply only the terminal array, only done events, or
    // both. Merge before emitting calls so IDs and replay slots always agree.
    fn output(&mut self, response: &Value) -> Result<Vec<Value>, String> {
        let mut output = response["output"].as_array().cloned().unwrap_or_default();
        self.done.sort_by_key(|(index, _)| *index);
        for (slot, (index, item)) in std::mem::take(&mut self.done).into_iter().enumerate() {
            let pos = index.and_then(|i| usize::try_from(i).ok()).unwrap_or(slot);
            let matched = output.iter().position(|other| same_item(&item, other))
                .or_else(|| output.get(pos).filter(|other| {
                    other["type"] == item["type"] && (index.is_some() ||
                        (item["type"] != "function_call" && other["id"].is_null() && item["id"].is_null()))
                }).map(|_| pos));
            if let Some(i) = matched {
                merge_item(&mut output[i], item)?;
            } else if index.is_some() {
                output.insert(pos.min(output.len()), item);
            } else {
                output.push(item);
            }
        }
        Ok(output)
    }

    fn remaining_output(&mut self, response: &Value, events: &mut Vec<CanonicalEvent>) -> Result<(), String> {
        let mut output = self.output(response)?;
        let mut prefix = self.emitted_text.as_str();
        let mut calls = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for item in &mut output {
            if item["type"] == "message" {
                let phase = item["id"].as_str().and_then(|id| self.phases.remove(id));
                if item["phase"].is_null() && phase.is_some() {
                    item["phase"] = json!(phase);
                }
                append_remaining_text(item, &mut prefix, events)?;
                continue;
            }
            if item["type"] != "function_call" { continue; }
            let buffered = item["id"].as_str().and_then(|id| self.arguments.remove(id));
            let call = tool_call(item, buffered.as_deref())?;
            if calls.len() >= 128 || !calls.insert(call.id.clone())
                || read_string(item, "id").is_some_and(|id| !ids.insert(id))
            {
                return Err("AI Responses duplicate or excessive tool calls".into());
            }
            item["arguments"] = json!(call.arguments_json);
            events.push(CanonicalEvent::ToolCall(call));
        }
        // A gateway may drop the item ID on a complete call. Such a call
        // cannot consume its keyed deltas, but its final arguments suffice.
        // Excess unmatched streams still indicate a missing call.
        let unkeyed = calls.len() - ids.len();
        if self.arguments.len() > unkeyed {
            return Err("AI Responses tool call is incomplete".into());
        }
        events.extend(replay(output));
        Ok(())
    }
}

fn merge_item(terminal: &mut Value, mut done: Value) -> Result<(), String> {
    if terminal["type"] != done["type"]
        || (terminal["id"].is_string() && done["id"].is_string() && terminal["id"] != done["id"])
    {
        return Err("AI Responses output item type changed".into());
    }
    if done["type"] == "function_call" {
        // An empty done value is only a placeholder when the terminal has one.
        if done["arguments"] == "" && terminal["arguments"].is_string() {
            done["arguments"] = terminal["arguments"].clone();
        }
        let call = tool_call(&done, None)?;
        if tool_call(terminal, Some(&call.arguments_json))? != call {
            return Err("AI Responses returned conflicting tool calls".into());
        }
    }
    // Keep fields only present at completion, with done authoritative
    // for opaque encrypted content, phase and accumulated arguments.
    let fields = terminal.as_object_mut().ok_or("AI Responses invalid output item")?;
    let Value::Object(done) = done else { return Err("AI Responses invalid done item".into()) };
    fields.extend(done.into_iter().filter(|(key, v)| key != "phase" || !v.is_null()));
    Ok(())
}

impl StreamDecoder for ResponsesDecoder {
    fn decode_sse(
        &mut self,
        event: Option<&str>,
        data: &str,
    ) -> Result<Vec<CanonicalEvent>, String> {
        if data.trim() == "[DONE]" {
            return Ok(Vec::new());
        }
        let value: Value =
            serde_json::from_str(data).map_err(|_| "AI stream chunk invalid".to_owned())?;
        let kind = value["type"].as_str().or(event);
        match kind {
            Some("response.created" | "response.in_progress") => {
                Ok(vec![metadata(&value["response"])])
            }
            Some("response.output_text.delta") => {
                let text = read_string(&value, "delta").filter(|text| !text.is_empty());
                if let Some(delta) = &text {
                    self.emitted_text.push_str(delta);
                }
                Ok(text.map(CanonicalEvent::TextDelta).into_iter().collect())
            }
            Some("response.function_call_arguments.delta") => {
                let id = value["item_id"].as_str().ok_or("AI Responses argument fragment has no item ID")?;
                let fragment = value["delta"].as_str().ok_or("AI Responses argument fragment is invalid")?;
                if !self.arguments.contains_key(id) && self.arguments.len() >= 128 {
                    return Err("AI Responses returned too many tool calls".into());
                }
                let arguments = self.arguments.entry(id.to_owned()).or_default();
                if arguments.len()+fragment.len()>65536 {
                    return Err("AI Responses tool arguments are too large".into());
                }
                arguments.push_str(fragment);
                Ok(Vec::new())
            }
            Some("response.output_item.added") if value["item"]["type"] == "message" => {
                self.remember_phase(&value["item"])?;
                Ok(Vec::new())
            }
            Some("response.output_item.done") => {
                self.save_item(&value)?;
                Ok(Vec::new())
            }
            Some("response.completed" | "response.incomplete" | "response.failed" | "response.cancelled") => {
                let response = &value["response"];
                if !response.is_object() {
                    return Err("AI Responses terminal event has no response object".into());
                }
                let mut events = vec![metadata(response)];
                events.extend(read_usage(response).map(CanonicalEvent::Usage));
                match finish_reason(response, kind.and_then(|kind| kind.strip_prefix("response."))) {
                    Ok(reason) => {
                        if reason == "stop" {
                            self.remaining_output(response, &mut events)?;
                        }
                        events.push(CanonicalEvent::Finish(reason.into()));
                        events.push(CanonicalEvent::Done);
                    }
                    Err(message) => events.push(CanonicalEvent::Rejected(message)),
                }
                Ok(events)
            }
            Some("error") => Err(stream_failure(data)),
            _ => Ok(Vec::new()),
        }
    }
}

fn replay(mut items: Vec<Value>) -> Option<CanonicalEvent> {
    if !items.iter().any(|item| item["type"] == "function_call") {
        return None;
    }
    items.retain(|item| match item["type"].as_str() {
        Some("reasoning") => item["encrypted_content"].as_str().is_some_and(|s| !s.is_empty()),
        Some("message" | "function_call") => true,
        _ => false,
    });
    Some(CanonicalEvent::ReasoningEcho(ReasoningEcho::Responses(items)))
}

fn input_messages(messages: &[Message]) -> Vec<Value> {
    let mut items = Vec::new();
    for message in messages {
        match message {
            Message::Text { role, content, images } if role != "system" => {
                items.push(if images.is_empty() {
                    text_message(role, content)
                } else {
                    json!({"type": "message", "role": role, "content": content_parts(
                        content,
                        images,
                        |text| json!({"type": "input_text", "text": text}),
                        |image| json!({"type": "input_image", "image_url": data_url(image)}),
                    )})
                });
            }
            Message::Assistant {
                content,
                tool_calls,
                reasoning,
            } => {
                if let Some(ReasoningEcho::Responses(output)) = reasoning {
                    items.extend(output.iter().cloned());
                    continue;
                }
                items.extend(content.as_ref().map(|text| text_message("assistant", text)));
                items.extend(tool_calls.iter().map(|call| {
                    json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": call.name,
                        "arguments": call.arguments_json,
                    })
                }));
            }
            Message::ToolResult { id, content, .. } => items.push(json!({
                "type": "function_call_output",
                "call_id": id,
                "output": content,
            })),
            Message::Text { .. } => {}
        }
    }
    items
}

fn text_message(role: &str, text: &str) -> Value {
    let kind = if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    };
    json!({"type": "message", "role": role, "content": [{"type": kind, "text": text}]})
}

fn tool_call(item: &Value, fallback: Option<&str>) -> Result<AgentToolCall, String> {
    let arguments = match item["arguments"].as_str() {
        None if item["arguments"].is_null() => fallback,
        // Kept as is: the agent refuses the batch and the model can correct it.
        Some("") => fallback.or(Some("")),
        other => other,
    };
    let call = (|| {
        Some(AgentToolCall {
            id: read_string(item, "call_id")?,
            name: read_string(item, "name")?,
            arguments_json: arguments?.to_owned(),
        })
    })();
    call.ok_or_else(|| "AI Responses tool call is incomplete".into())
}

fn message_text(item: &Value) -> impl Iterator<Item = &str> {
    item["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == "output_text")
        .filter_map(|part| part["text"].as_str())
}

// A stream may stop sending deltas partway through one of several messages.
// Compare only visible text and keep the original order and block boundaries.
fn append_remaining_text(
    item: &Value,
    prefix: &mut &str,
    events: &mut Vec<CanonicalEvent>,
) -> Result<(), String> {
    for text in message_text(item) {
        if let Some(rest) = (*prefix).strip_prefix(text) {
            *prefix = rest;
            continue;
        }
        let suffix = text.strip_prefix(*prefix).ok_or("AI Responses text did not match the stream")?;
        *prefix = "";
        events.push(CanonicalEvent::TextDelta(suffix.to_owned()));
    }
    Ok(())
}

fn metadata(response: &Value) -> CanonicalEvent {
    CanonicalEvent::Metadata {
        id: read_string(response, "id"),
        model: read_string(response, "model"),
    }
}

fn finish_reason(response: &Value, event_status: Option<&str>) -> Result<&'static str, String> {
    if response.get("error").is_some_and(|error| !error.is_null()) {
        return Err(stream_failure(&response.to_string()));
    }
    let reported = response
        .get("status")
        .map(|status| status.as_str().ok_or("AI Responses terminal status is invalid"))
        .transpose()?;
    if event_status.zip(reported).is_some_and(|(event, reported)| event != reported) {
        return Err("AI Responses terminal status did not match the event".into());
    }
    let reason = response
        .pointer("/incomplete_details/reason")
        .and_then(Value::as_str);
    match (event_status.or(reported), reason) {
        (None | Some("completed"), None) => Ok("stop"),
        (None | Some("incomplete"), Some("max_output_tokens")) => Ok("length"),
        (None | Some("incomplete"), Some("model_context_window_exceeded")) => {
            Ok("model_context_window_exceeded")
        }
        (_, Some("content_filter")) => Err("AI Responses output was filtered".into()),
        _ => Err("AI Responses did not complete successfully".into()),
    }
}

fn read_usage(response: &Value) -> Option<TokenUsage> {
    let usage = &response["usage"];
    Some(TokenUsage {
            input_tokens: usage["input_tokens"].as_u64()?,
            output_tokens: usage["output_tokens"].as_u64()?,
            cached_input_tokens: usage
                .pointer("/input_tokens_details/cached_tokens")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
            reasoning_tokens: usage
                .pointer("/output_tokens_details/reasoning_tokens")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_application::{
        AgentMessage, AgentModelRequest, AgentToolDefinition, ChatMessage, CompletionRequest,
    };


    fn closing_request(tool_choice_none: bool) -> CanonicalRequest {
        CanonicalRequest {
            model: "m".into(),
            messages: vec![Message::Text { role: "user".into(), content: "answer now".into(), images: Vec::new() }],
            tools: vec![ielts_application::AgentToolDefinition {
                name: "find".into(),
                description: "Find".into(),
                parameters: json!({"type": "object"}),
            }],
            json_output: false,
            temperature: 0.1,
            cache_key: None,
            stream: false,
            tool_choice_none,
        }
    }

    #[test]
    fn closing_round_omits_tools_and_tool_choice() {
        let body = ResponsesAdapter.build(&closing_request(true), "https://api.openai.com/v1");
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
        let open = ResponsesAdapter.build(&closing_request(false), "https://api.openai.com/v1");
        assert!(open.get("tool_choice").is_none());
    }

    #[test]
    fn responses_builds_text_tool_pairs_and_json_mode() {
        let messages = vec![
            AgentMessage::System {
                content: "instructions".into(),
            },
            AgentMessage::User {
                content: "user text".into(),
            },
            AgentMessage::Assistant {
                content: Some("assistant text".into()),
                tool_calls: vec![AgentToolCall {
                    id: "call_1".into(),
                    name: "find".into(),
                    arguments_json: "{}".into(),
                }],
                reasoning: None,
            },
            AgentMessage::ToolResult {
                tool_call_id: "call_1".into(),
                content: "result".into(),
                is_error: false,
            },
        ];
        let request = AgentModelRequest {
            messages,
            tools: vec![AgentToolDefinition {
                name: "find".into(),
                description: "Find".into(),
                parameters: json!({"type": "object"}),
            }],
            temperature: 0.0,
            cache_key: Some("session".into()),
            tool_choice_none: false,
        };
        let body = ResponsesAdapter.build(&CanonicalRequest::agent("gpt-4o", &request), "https://api.openai.com/v1");
        assert_eq!(body["instructions"], "instructions");
        assert_eq!(body["input"][0]["content"][0]["type"], "input_text");
        assert_eq!(body["input"][1]["content"][0]["type"], "output_text");
        assert_eq!(
            body["input"][2],
            json!({"type":"function_call","call_id":"call_1","name":"find","arguments":"{}"})
        );
        assert_eq!(
            body["input"][3],
            json!({"type":"function_call_output","call_id":"call_1","output":"result"})
        );
        assert_eq!(body["tools"][0]["name"], "find");
        assert_eq!(body["prompt_cache_key"], "session");
        assert!(body.get("max_output_tokens").is_none());
        assert_eq!(body["store"], false);

        let request = CompletionRequest {
            messages: vec![ChatMessage::new("user", "Write JSON")],
            temperature: 0.2,
            cache_key: None,
        };
        for model in ["o3", "gpt-6-luna", "gpt-6.2-sol", "gpt-6-terra"] {
            let body = ResponsesAdapter.build(&CanonicalRequest::completion(model, &request), "");
            assert_eq!(body["text"]["format"]["type"], "json_object");
            assert!(body.get("max_output_tokens").is_none());
            assert!(body.get("temperature").is_none());
        }
    }

    #[test]
    fn user_images_become_input_image_parts_and_text_only_messages_are_unchanged() {
        let image = ielts_application::ChatImage {
            label: "Page 1".into(), media_type: "image/jpeg".into(), data: "QUJD".into(),
        };
        let request = CompletionRequest {
            messages: vec![
                ChatMessage::new("user", "plain"),
                ChatMessage::new("user", "read").with_images(vec![image]),
            ],
            temperature: 0.0,
            cache_key: None,
        };
        let body = ResponsesAdapter.build(&CanonicalRequest::completion("m", &request), "");
        assert_eq!(body["input"][0], json!({"type":"message","role":"user","content":[
            {"type":"input_text","text":"plain"},
        ]}));
        assert_eq!(body["input"][1]["content"], json!([
            {"type":"input_text","text":"read"},
            {"type":"input_text","text":"Page 1"},
            {"type":"input_image","image_url":"data:image/jpeg;base64,QUJD"},
        ]));
    }

    #[test]
    fn responses_sse_decodes_text_tool_usage_and_error() {
        let mut decoder = ResponsesAdapter.decoder();
        let text = decoder
            .decode_sse(
                None,
                r#"{"type":"response.output_text.delta","delta":"hello"}"#,
            )
            .unwrap();
        assert!(matches!(&text[..], [CanonicalEvent::TextDelta(value)] if value == "hello"));
        let tool = decoder.decode_sse(None, r#"{"type":"response.output_item.done","item":{"type":"function_call","id":"item","call_id":"call","name":"find","arguments":"{}"}}"#).unwrap();
        assert!(tool.is_empty());
        let end = decoder.decode_sse(None, r#"{"type":"response.completed","response":{"model":"model","usage":{"input_tokens":10,"output_tokens":4,"input_tokens_details":{"cached_tokens":9},"output_tokens_details":{"reasoning_tokens":2}}}}"#).unwrap();
        assert!(matches!(
            &end[..],
            [
                CanonicalEvent::Metadata { .. },
                CanonicalEvent::Usage(TokenUsage {
                    input_tokens: 10,
                    output_tokens: 4,
                    cached_input_tokens: 9,
                    reasoning_tokens: 2
                }),
                CanonicalEvent::ToolCall(_),
                CanonicalEvent::ReasoningEcho(_),
                CanonicalEvent::Finish(_),
                CanonicalEvent::Done,
            ]
        ));
        let error = decoder.decode_sse(
            None,
            r#"{"type":"response.failed","response":{"error":{"message":"fixture error"}}}"#,
        ).unwrap();
        assert!(matches!(&error[..], [CanonicalEvent::Metadata { .. }, CanonicalEvent::Rejected(message)]
            if message.contains("fixture error")));
    }

    #[test]
    fn responses_json_reads_only_answer_blocks_and_marks_truncation() {
        let output = json!({
            "output": [{
                "type": "message",
                "content": [{"type": "reasoning", "text": "hidden"}, {"type": "output_text", "text": "answer"}],
            }],
            "incomplete_details": {"reason": "max_output_tokens"}
        });
        let events = ResponsesAdapter.decode_json(&output).unwrap();
        assert!(matches!(&events[..], [
            CanonicalEvent::Metadata { .. },
            CanonicalEvent::TextDelta(text),
            CanonicalEvent::Finish(reason),
            CanonicalEvent::Done,
        ] if text == "answer" && reason == "length"));
    }
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_responses_wire.rs");
