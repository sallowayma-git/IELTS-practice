// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use ielts_application::{AgentToolCall, ReasoningEcho, TokenUsage};
use std::collections::BTreeMap;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ir::{CanonicalEvent, CanonicalRequest, Message};
use super::{StreamDecoder, WireAdapter};
use crate::ai::runtime::extract_provider_error_detail;

pub(in crate::ai) struct ChatAdapter;

impl WireAdapter for ChatAdapter {
    fn endpoint(&self, base_url: &str) -> String {
        format!("{}/chat/completions", base_url.trim_end_matches('/'))
    }

    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value {
        let model = &request.model;
        // One system message, however many the request carries: some chat
        // gateways reject or drop all but one.
        let system = request.system().map(|content| json!({"role": "system", "content": content}));
        let messages: Vec<_> = system
            .into_iter()
            .chain(
                request
                    .messages
                    .iter()
                    .filter(|message| !matches!(message, Message::Text { role, .. } if role == "system"))
                    .map(message_json),
            )
            .collect();
        let mut body = if request.json_output {
            json!({
                "model": model,
                "response_format": { "type": "json_object" },
                "messages": messages,
            })
        } else {
            json!({ "model": model, "messages": messages })
        };
        if !request.tools.is_empty() {
            body["tools"] = json!(request
                .tools
                .iter()
                .map(|tool| json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.parameters,
                    }
                }))
                .collect::<Vec<_>>());
            body["tool_choice"] = json!("auto");
        }
        apply_output_controls(
            &mut body,
            model,
            request.temperature,
            request.max_output_tokens,
        );
        apply_cache_key(&mut body, base_url, request.cache_key.as_deref());
        if request.stream {
            self.enable_stream(&mut body);
        }
        body
    }

    fn enable_stream(&self, body: &mut Value) {
        body["stream"] = json!(true);
        body["stream_options"] = json!({"include_usage": true});
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(ChatDecoder::default())
    }

    fn decode_json(&self, body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let mut frame = body.clone();
        let choice = frame.pointer_mut("/choices/0").ok_or("AI agent response contained no choices")?;
        choice["delta"] = choice["message"].take();
        if let Some(calls) = choice["delta"]["tool_calls"].as_array_mut() {
            for (index, call) in calls.iter_mut().enumerate() {
                call["index"] = json!(index);
            }
        }
        let mut decoder = ChatDecoder::default();
        let mut events = decoder.decode_sse(None, &frame.to_string())?;
        events.extend(decoder.decode_sse(None, "[DONE]")?);
        Ok(events)
    }
}

#[derive(Default)]
struct ChatDecoder {
    calls: BTreeMap<u64, AgentToolCall>,
    reasoning: ReasoningEcho,
}

impl ChatDecoder {
    fn tools(&mut self, delta: &Value) -> Result<(), String> {
        for entry in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = entry["index"].as_u64().filter(|index| *index < 128)
                .ok_or("AI tool call fragment has no valid index")?;
            let call = self.calls.entry(index).or_insert_with(|| AgentToolCall {
                id: String::new(), name: String::new(), arguments_json: String::new(),
            });
            append_field(&mut call.id, &entry["id"], 512)?;
            append_field(&mut call.name, &entry["function"]["name"], 256)?;
            append_field(&mut call.arguments_json, &entry["function"]["arguments"], 65536)?;
        }
        for key in ["reasoning_content", "reasoning", "reasoning_details"] {
            if let Some(text) = delta[key].as_str() {
                let previous = self.reasoning.0.entry(key).or_insert_with(|| json!(""));
                let mut value = previous.as_str().unwrap_or_default().to_owned();
                append_field(&mut value, &json!(text), 65536)?;
                *previous = json!(value);
            } else if let Some(parts) = delta[key].as_array() {
                let previous = self.reasoning.0.entry(key).or_insert_with(|| json!([]));
                if let Some(items) = previous.as_array_mut() {
                    if items.len() + parts.len() > 1024 { return Err("AI reasoning echo is too large".into()); }
                    items.extend(parts.iter().cloned());
                }
            }
        }
        Ok(())
    }

    fn finish_calls(&mut self) -> Vec<CanonicalEvent> {
        let mut events = std::mem::take(&mut self.calls).into_values().map(CanonicalEvent::ToolCall).collect::<Vec<_>>();
        if !events.is_empty() && !self.reasoning.is_empty() {
            events.push(CanonicalEvent::ReasoningEcho(std::mem::take(&mut self.reasoning)));
        }
        events
    }
}

fn append_field(target: &mut String, value: &Value, limit: usize) -> Result<(), String> {
    if let Some(fragment) = value.as_str() {
        if target.len() + fragment.len() > limit { return Err("AI stream fragment is too large".into()); }
        target.push_str(fragment);
    }
    Ok(())
}

impl StreamDecoder for ChatDecoder {
    fn decode_sse(
        &mut self,
        event: Option<&str>,
        data: &str,
    ) -> Result<Vec<CanonicalEvent>, String> {
        if event == Some("error") {
            return Err(stream_failure(data));
        }
        if data.trim() == "[DONE]" {
            let mut events = self.finish_calls();
            events.push(CanonicalEvent::Done);
            return Ok(events);
        }
        let value: Value =
            serde_json::from_str(data).map_err(|_| "AI stream chunk invalid".to_string())?;
        if value.get("error").is_some_and(|error| !error.is_null()) {
            return Err(stream_failure(data));
        }
        let mut events = vec![CanonicalEvent::Metadata {
            model: value
                .get("model")
                .and_then(Value::as_str)
                .map(str::to_owned),
            id: value.get("id").and_then(Value::as_str).map(str::to_owned),
        }];
        if let Some(usage) = value.get("usage").and_then(read_usage) {
            events.push(CanonicalEvent::Usage(usage));
        }
        let Some(choice) = value.pointer("/choices/0") else {
            return Ok(events);
        };
        self.tools(&choice["delta"])?;
        if let Some(text) = choice
            .pointer("/delta/content")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            events.push(CanonicalEvent::TextDelta(text.to_owned()));
        }
        if let Some(reason) =
            finish_reason_of(choice.get("finish_reason"), value.get("stop_reason"))
        {
            events.extend(self.finish_calls());
            events.push(CanonicalEvent::Finish(reason));
        }
        Ok(events)
    }
}

pub(super) fn stream_failure(data: &str) -> String {
    match extract_provider_error_detail(data) {
        Some(detail) => format!("AI provider stream failed: {detail}"),
        None => "AI provider stream failed".to_owned(),
    }
}

pub(super) fn read_string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

pub(in crate::ai) fn read_usage(value: &Value) -> Option<TokenUsage> {
    if value.is_null() {
        return None;
    }
    serde_json::from_value::<ChatUsage>(value.clone())
        .ok()
        .map(token_usage)
}

/// Output-limit rules by model-name prefix: (prefix, request field, floor).
/// OpenAI reasoning models (o-series, gpt-5) reject `max_tokens`, expect
/// `max_completion_tokens`, and spend part of it on hidden reasoning, so a short
/// ceiling (the 16-token probe) would come back empty: they get a floor.
/// Every other OpenAI-compatible endpoint (DeepSeek, OpenRouter, gateways) keeps
/// the universally supported `max_tokens` with the ceiling as asked.
const OUTPUT_LIMIT_RULES: &[(&str, &str, u32)] = &[
    ("o1", "max_completion_tokens", 1024),
    ("o3", "max_completion_tokens", 1024),
    ("o4", "max_completion_tokens", 1024),
    ("gpt-5", "max_completion_tokens", 1024),
];

/// The request field and floor of the first rule matching `model`, matched on the
/// name after any `vendor/` routing prefix (e.g. `openai/o3-mini`).
fn output_limit_rule(model: &str) -> Option<(&'static str, u32)> {
    let name = model
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    OUTPUT_LIMIT_RULES
        .iter()
        .find(|(prefix, _, _)| name.starts_with(prefix))
        .map(|(_, field, floor)| (*field, *floor))
}

/// `(field, value)` for the output ceiling of `model`.
pub(in crate::ai) fn output_limit(model: &str, requested: u32) -> (&'static str, u32) {
    match output_limit_rule(model) {
        Some((field, floor)) => (field, requested.max(floor)),
        None => ("max_tokens", requested),
    }
}

/// The smallest output ceiling `model` is ever sent with: the floor from
/// `OUTPUT_LIMIT_RULES`, or zero when no rule applies. The pre-send guard keeps at
/// least this much room, so a clamp is never raised back past the room left.
pub(in crate::ai) fn output_floor(model: &str) -> u32 {
    output_limit_rule(model).map_or(0, |(_, floor)| floor)
}

/// Sampling + output ceiling. The models that need `max_completion_tokens`
/// (o-series, gpt-5) also reject any non-default `temperature` with HTTP 400,
/// so they get none; every other model keeps the requested temperature.
fn apply_output_controls(body: &mut Value, model: &str, temperature: f32, max_tokens: u32) {
    let (field, value) = output_limit(model, max_tokens);
    body[field] = json!(value);
    if field == "max_tokens" {
        body["temperature"] = json!(temperature);
    }
}

/// Prompt-cache routing by endpoint host: (host suffix, request body field that
/// takes the caller's stable cache key). One lookup, no scattered provider ifs;
/// an endpoint that is not listed gets nothing extra. Checked 2026-10-05:
/// - OpenAI https://developers.openai.com/api/docs/guides/prompt-caching
///   documents `prompt_cache_key` ("use a stable prompt_cache_key for requests
///   that share a reusable prefix to help route related requests to the same
///   cache"; optional on GPT-5.6+, where routing is automatic).
/// - OpenRouter https://openrouter.ai/docs/features/prompt-caching documents
///   provider sticky routing keyed by `session_id` (body field or `x-session-id`
///   header, at most 256 characters); without it the key is derived from message
///   hashing. It passes the upstream provider's automatic caching through.
/// - DeepSeek https://api-docs.deepseek.com/guides/kv_cache caches automatically
///   by prefix matching and documents no routing parameter, so it has no row.
const CACHE_ROUTING_RULES: &[(&str, &str)] = &[
    ("api.openai.com", "prompt_cache_key"),
    ("openrouter.ai", "session_id"),
];

/// The body field the endpoint documents for a cache routing key, if any.
fn cache_routing_field(base_url: &str) -> Option<&'static str> {
    let host = base_url
        .split("://")
        .nth(1)
        .unwrap_or(base_url)
        .split(['/', ':'])
        .next()
        .unwrap_or("");
    let host = host.to_ascii_lowercase();
    CACHE_ROUTING_RULES
        .iter()
        .find(|(suffix, _)| host == *suffix || host.ends_with(&format!(".{suffix}")))
        .map(|(_, field)| *field)
}

/// Writes the caller's stable routing key into the field this endpoint documents.
fn apply_cache_key(body: &mut Value, base_url: &str, cache_key: Option<&str>) {
    if let (Some(key), Some(field)) = (cache_key, cache_routing_field(base_url)) {
        body[field] = json!(key);
    }
}

fn message_json(message: &Message) -> Value {
    match message {
        Message::Text { role, content } => json!({"role":role,"content":content}),
        Message::Assistant {
            content,
            tool_calls,
            reasoning,
        } => {
            let mut message = json!({
                "role": "assistant",
                "content": content,
            });
            if !tool_calls.is_empty() {
                message["tool_calls"] = json!(tool_calls.iter().map(|call| json!({
                    "id": call.id,
                    "type": "function",
                    "function": {
                        "name": call.name,
                        "arguments": call.arguments_json,
                    }
                })).collect::<Vec<_>>());
            }
            // Provider-required echo, within this tool loop only.
            for (name, value) in reasoning.iter().flat_map(|echo| echo.0.iter()) {
                message[name] = value.clone();
            }
            message
        }
        Message::ToolResult { id, content, .. } => json!({
            "role": "tool",
            "tool_call_id": id,
            "content": content,
        }),
    }
}

#[derive(Clone, Deserialize)]
pub(in crate::ai) struct ChatUsage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    // `{"reasoning_tokens": n}` (OpenAI, DeepSeek, OpenRouter). Kept as a Value
    // so an odd shape here can never discard the main counts.
    #[serde(default)]
    completion_tokens_details: Option<Value>,
    // OpenAI / OpenRouter: `{"cached_tokens": n}`. Same `Value` rationale.
    #[serde(default)]
    prompt_tokens_details: Option<Value>,
    // DeepSeek reports the cached share at the top level.
    #[serde(default)]
    prompt_cache_hit_tokens: Option<Value>,
    // Anthropic-style gateways: cache reads at the top level.
    #[serde(default)]
    cache_read_input_tokens: Option<Value>,
}

/// `output_tokens` stays the provider's completion total (it already includes
/// reasoning); `reasoning_tokens` is the reasoning share when reported.
pub(in crate::ai) fn token_usage(usage: ChatUsage) -> TokenUsage {
    TokenUsage {
        input_tokens: usage.prompt_tokens,
        output_tokens: usage.completion_tokens,
        reasoning_tokens: usage
            .completion_tokens_details
            .as_ref()
            .and_then(|details| details.get("reasoning_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        cached_input_tokens: usage
            .prompt_tokens_details
            .as_ref()
            .and_then(|details| details.get("cached_tokens"))
            .or(usage.prompt_cache_hit_tokens.as_ref())
            .or(usage.cache_read_input_tokens.as_ref())
            .and_then(Value::as_u64)
            .unwrap_or(0),
    }
}

/// OpenAI-style `choices[0].finish_reason`, else Anthropic-style `stop_reason`.
/// A non-string value counts as absent.
pub(in crate::ai) fn finish_reason_of(
    choice_reason: Option<&Value>,
    stop_reason: Option<&Value>,
) -> Option<String> {
    choice_reason
        .and_then(Value::as_str)
        .or_else(|| stop_reason.and_then(Value::as_str))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(role: &str, content: &str) -> Message {
        Message::Text { role: role.into(), content: content.into() }
    }

    #[test]
    fn several_system_messages_become_one_joined_system_message_first() {
        let request = CanonicalRequest {
            model: "m".into(),
            messages: vec![
                text("user", "hello"),
                text("system", "built-in"),
                text("assistant", "hi"),
                text("system", "guidance"),
            ],
            tools: Vec::new(),
            json_output: false,
            temperature: 0.5,
            max_output_tokens: 100,
            cache_key: None,
            stream: false,
        };
        let body = ChatAdapter.build(&request, "https://example.test/v1");
        let messages = body["messages"].as_array().unwrap();
        let systems: Vec<_> = messages.iter().filter(|m| m["role"] == "system").collect();
        assert_eq!(systems.len(), 1);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[0]["content"], "built-in\n\nguidance");
        assert_eq!(messages.len(), 3);
    }
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_chat_wire.rs");
