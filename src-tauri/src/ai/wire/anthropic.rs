// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::collections::{BTreeMap, HashSet};

use ielts_application::{AgentToolCall, ReasoningEcho, TokenUsage};
use reqwest::{redirect::Policy, ClientBuilder, RequestBuilder};
use serde::Serialize;
use serde_json::{json, Value};

use super::chat::{read_string, stream_failure, supports_temperature};
use super::ir::{CanonicalEvent, CanonicalRequest, Message};
use super::{is_direct_https, StreamDecoder, WireAdapter};

pub(in crate::ai) struct AnthropicAdapter;
const THINKING_BLOCKS: &str = "anthropic_thinking_blocks";

// Only the current tool loop may reuse signed blocks. Never turn their
// contents into answer text, or include them in a later conversation turn.
fn thinking_echo(reason: &str, blocks: impl Iterator<Item = Value>) -> Option<CanonicalEvent> {
    if reason != "tool_use" { return None; }
    let signed: Vec<_> = blocks.filter(|block| match block["type"].as_str() {
        Some("thinking") => block["signature"].as_str().is_some_and(|s| !s.is_empty()),
        Some("redacted_thinking") => block["data"].is_string(),
        _ => false,
    }).collect();
    if signed.is_empty() { return None; }
    let mut echo = ReasoningEcho::default();
    echo.0.insert(THINKING_BLOCKS.into(), Value::Array(signed));
    Some(CanonicalEvent::ReasoningEcho(echo))
}

// Messages requires max_tokens even on gateways without model metadata.
// Keep the conservative default for original Claude 3 models and unknown IDs.
fn fallback_max_tokens(model: &str) -> u32 {
    let name = model.trim().rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    let mut parts = name.split(['-', '.', ':']);
    match (parts.next(), parts.next(), parts.next()) {
        (Some("claude"), Some("opus" | "sonnet" | "haiku"), Some("5")) => 128_000,
        (Some("claude"), Some("opus" | "sonnet" | "haiku"), Some("4"))
        | (Some("claude"), Some("3"), Some("5" | "7")) => 8_192,
        _ => 4_096,
    }
}

impl WireAdapter for AnthropicAdapter {
    fn endpoint(&self, base_url: &str) -> String {
        format!("{}/v1/messages", base_url.trim_end_matches('/'))
    }

    fn separates_stream_reasoning(&self, url: &reqwest::Url) -> bool {
        is_direct_https(url)
            && url.host_str() == Some("api.anthropic.com")
            && url.path() == "/v1/messages"
    }

    fn client_builder(&self, builder: ClientBuilder) -> ClientBuilder {
        // reqwest only strips standard authentication headers on redirects.
        builder.redirect(Policy::custom(|attempt| {
            if attempt
                .previous()
                .last()
                .is_some_and(|url| url.origin() != attempt.url().origin())
            {
                return attempt.stop();
            }
            Policy::limited(10).redirect(attempt)
        }))
    }

    fn authenticate(&self, request: RequestBuilder, api_key: &str) -> RequestBuilder {
        let request = request.header("anthropic-version", "2023-06-01");
        let Ok(mut key) = reqwest::header::HeaderValue::from_str(api_key) else {
            return request.header("x-api-key", api_key);
        };
        key.set_sensitive(true);
        request.header("x-api-key", key)
    }

    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value {
        let mut body = json!({
            "model": request.model,
            "messages": turns(&request.messages),
            "max_tokens": fallback_max_tokens(&request.model),
        });
        if supports_temperature(&request.model) {
            body["temperature"] = json!(request.temperature.clamp(0.0, 1.0));
        }
        let mut system = request.system().unwrap_or_default();
        if request.json_output {
            if !system.is_empty() {
                system.push_str("\n\n");
            }
            system.push_str("Return only one valid JSON object, with no markdown or commentary.");
        }
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if !request.tools.is_empty() {
            body["tools"] = json!(request
                .tools
                .iter()
                .map(|tool| json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.parameters,
                }))
                .collect::<Vec<_>>());
            if request.tool_choice_none {
                body["tool_choice"] = json!({"type": "none"});
            }
        }
        super::apply_routing(&mut body, base_url, super::WireProtocol::AnthropicMessages, request.cache_key.as_deref());
        if request.stream {
            self.enable_stream(&mut body);
        }
        body
    }

    fn decode_json(&self, body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        if body["type"] == "error" {
            return Err(stream_failure(&body.to_string()));
        }
        let mut events = message_events(body);
        let reason = read_string(body, "stop_reason");
        if let Some(message) = stop_rejection(reason.as_deref()) {
            events.push(CanonicalEvent::Rejected(message.into()));
            return Ok(events);
        }
        let Some(blocks) = body["content"].as_array() else {
            events.push(CanonicalEvent::Rejected("AI Messages envelope has no content array".into()));
            return Ok(events);
        };
        for block in blocks {
            match decode_block(block) {
                Ok(decoded) => events.extend(decoded),
                Err(message) => {
                    events.push(CanonicalEvent::Rejected(message));
                    return Ok(events);
                }
            }
        }
        if let Some(reason) = reason {
            events.extend(thinking_echo(&reason, blocks.iter().cloned()));
            events.push(CanonicalEvent::Finish(reason));
        }
        events.push(CanonicalEvent::Done);
        Ok(events)
    }

    fn decoder(&self) -> Box<dyn StreamDecoder> {
        Box::new(AnthropicDecoder::default())
    }
}

#[derive(Serialize)]
struct Turn {
    role: &'static str,
    content: Vec<Value>,
}

fn turns(messages: &[Message]) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    for message in messages {
        let (role, blocks) = turn_block(message);
        if blocks.is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some(last) if last.role == role => last.content.extend(blocks),
            _ => turns.push(Turn {
                role,
                content: blocks,
            }),
        }
    }
    pair_tools(&mut turns);
    turns.retain(|turn| !turn.content.is_empty());
    turns
}

fn turn_block(message: &Message) -> (&'static str, Vec<Value>) {
    match message {
        Message::Text { role, content } if role == "assistant" => {
            ("assistant", vec![text_block(content)])
        }
        Message::Text { role, content } if role != "system" => ("user", vec![text_block(content)]),
        Message::Assistant {
            content,
            tool_calls,
            reasoning,
        } => {
            let mut blocks = Vec::new();
            if !tool_calls.is_empty() {
                blocks.extend(reasoning.as_ref().and_then(|echo| echo.0.get(THINKING_BLOCKS))
                    .and_then(Value::as_array).into_iter().flatten().cloned());
            }
            blocks.extend(content.iter().map(|text| text_block(text)));
            blocks.extend(tool_calls.iter().filter_map(|call| {
                let input: serde_json::Map<String, Value> =
                    serde_json::from_str(&call.arguments_json).ok()?;
                Some(json!({"type":"tool_use","id":call.id,"name":call.name,"input":input}))
            }));
            ("assistant", blocks)
        }
        Message::ToolResult {
            id,
            content,
            is_error,
        } => (
            "user",
            vec![
                json!({"type":"tool_result","tool_use_id":id,"content":content,"is_error":is_error}),
            ],
        ),
        Message::Text { .. } => ("user", Vec::new()),
    }
}

fn text_block(content: &str) -> Value {
    json!({"type": "text", "text": content})
}

fn pair_tools(turns: &mut [Turn]) {
    let mut pending: Option<&mut Turn> = None;
    for turn in turns {
        if turn.role == "assistant" {
            pending = Some(turn);
            continue;
        }
        let ids: HashSet<String> = turn
            .content
            .iter()
            .filter_map(|block| read_string(block, "tool_use_id"))
            .collect();
        let calls = pending
            .take()
            .map(|previous| matching_calls(previous, &ids))
            .unwrap_or_default();
        let mut used = HashSet::new();
        turn.content
            .retain(|block| match read_string(block, "tool_use_id") {
                Some(id) => calls.contains(&id) && used.insert(id),
                None => true,
            });
        turn.content
            .sort_by_key(|block| block["type"] != "tool_result");
    }
    if let Some(turn) = pending {
        matching_calls(turn, &HashSet::new());
    }
}

fn matching_calls(turn: &mut Turn, result_ids: &HashSet<String>) -> HashSet<String> {
    let mut matched = HashSet::new();
    turn.content.retain(|block| match read_string(block, "id") {
        Some(id) => result_ids.contains(&id) && matched.insert(id),
        None => true,
    });
    matched
}

#[derive(Default)]
struct AnthropicDecoder {
    started: bool,
    blocks: BTreeMap<u64, StreamBlock>,
    thinking: BTreeMap<u64, Value>,
    thinking_bytes: usize,
    stop_reason: Option<String>,
    usage: AnthropicUsage,
}

enum StreamBlock {
    Text,
    Thinking { block: Value, text: String, signature: String },
    Tool {
        call: AgentToolCall,
        complete_input: bool,
    },
    Other,
}

impl StreamDecoder for AnthropicDecoder {
    fn decode_sse(
        &mut self,
        event: Option<&str>,
        data: &str,
    ) -> Result<Vec<CanonicalEvent>, String> {
        let value: Value =
            serde_json::from_str(data).map_err(|_| "AI stream chunk invalid".to_owned())?;
        match value["type"].as_str().or(event) {
            Some("message_start") if !self.started && value["message"].is_object() => {
                self.started = true;
                self.usage.update(&value["message"]["usage"]);
                Ok(message_events(&value["message"]))
            }
            Some("message_start") => Err("AI Messages stream has an invalid message start".into()),
            Some("content_block_start" | "content_block_delta" | "content_block_stop")
                if !self.started || self.stop_reason.is_some() =>
            {
                Err("AI Messages content block outside the message body".into())
            }
            Some("content_block_start") => self.start_block(&value),
            Some("content_block_delta") => self.delta(&value),
            Some("content_block_stop") => self.finish_block(&value),
            Some("message_delta") => Ok(self.message_delta(&value)),
            Some("message_stop") => self.finish_message(),
            Some("error") => Err(stream_failure(data)),
            _ => Ok(Vec::new()),
        }
    }
}

impl AnthropicDecoder {
    fn start_block(&mut self, value: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let index = block_index(value)?;
        if self.blocks.contains_key(&index) {
            return Err("AI Messages block index is already open".into());
        }
        let block = &value["content_block"];
        let (state, events) = match block["type"].as_str() {
            Some("text") => (StreamBlock::Text, decode_block(block)?),
            Some("thinking" | "redacted_thinking") => {
                self.thinking_bytes += block.to_string().len();
                if self.thinking_bytes > 1 << 20 {
                    return Err("AI Messages thinking blocks are too large".into());
                }
                let state = StreamBlock::Thinking {
                    block: block.clone(),
                    text: read_string(block, "thinking").unwrap_or_default(),
                    signature: read_string(block, "signature").unwrap_or_default(),
                };
                (state, Vec::new())
            }
            Some("tool_use") => {
                let mut call = parse_tool(block)?;
                let complete_input = block["input"]
                    .as_object()
                    .is_some_and(|object| !object.is_empty());
                if !complete_input {
                    call.arguments_json.clear();
                }
                (
                    StreamBlock::Tool { call, complete_input },
                    Vec::new(),
                )
            }
            Some(_) => (StreamBlock::Other, Vec::new()),
            None => return Err("AI Messages content block type is missing".into()),
        };
        self.blocks.insert(index, state);
        Ok(events)
    }

    fn delta(&mut self, value: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let delta = &value["delta"];
        let state = self
            .blocks
            .get_mut(&block_index(value)?)
            .ok_or("AI Messages delta has no open content block")?;
        match (state, delta["type"].as_str()) {
            (StreamBlock::Text, Some("text_delta")) => {
                let text = read_string(delta, "text").ok_or("AI Messages text delta is missing")?;
                return Ok(vec![CanonicalEvent::TextDelta(text)]);
            }
            (StreamBlock::Thinking { text, signature, .. }, Some(kind @ ("thinking_delta" | "signature_delta"))) => {
                let (key, target) = if kind == "thinking_delta" { ("thinking", text) } else { ("signature", signature) };
                let part = delta[key].as_str().ok_or("AI Messages thinking delta is missing")?;
                self.thinking_bytes += part.len();
                if self.thinking_bytes > 1 << 20 {
                    return Err("AI Messages thinking blocks are too large".into());
                }
                target.push_str(part);
            }
            (StreamBlock::Tool { call, complete_input: false }, Some("input_json_delta")) => {
                let part = delta["partial_json"].as_str().ok_or("AI Messages tool delta is missing")?;
                if call.arguments_json.len() + part.len() > 1 << 20 {
                    return Err("AI tool input too large".into());
                }
                call.arguments_json.push_str(part);
            }
            (_, None) => return Err("AI Messages content delta type is missing".into()),
            _ => {}
        }
        Ok(Vec::new())
    }

    fn finish_block(&mut self, value: &Value) -> Result<Vec<CanonicalEvent>, String> {
        let index = block_index(value)?;
        let state = self
            .blocks
            .remove(&index)
            .ok_or("AI Messages stop has no open content block")?;
        if let StreamBlock::Thinking { mut block, text, signature } = state {
            if block["type"] == "thinking" {
                block["thinking"] = Value::String(text);
                block["signature"] = Value::String(signature);
            }
            self.thinking.insert(index, block);
            return Ok(Vec::new());
        }
        let StreamBlock::Tool { mut call, .. } = state else {
            return Ok(Vec::new());
        };
        if call.arguments_json.is_empty() {
            call.arguments_json = "{}".into();
        }
        Ok(vec![CanonicalEvent::ToolCall(call)])
    }

    fn message_delta(&mut self, value: &Value) -> Vec<CanonicalEvent> {
        self.usage.update(&value["usage"]);
        let mut events: Vec<_> = self
            .usage
            .counts()
            .map(CanonicalEvent::Usage)
            .into_iter()
            .collect();
        if !self.started || !self.blocks.is_empty() {
            events.push(CanonicalEvent::Rejected(
                "AI Messages summary outside the message or before all content blocks closed".into(),
            ));
            return events;
        }
        let reason = &value["delta"]["stop_reason"];
        if !reason.is_null() {
            match reason.as_str() {
                Some(reason) if !reason.trim().is_empty() && self.stop_reason.is_none() => {
                    self.stop_reason = Some(reason.into());
                }
                _ => events.push(CanonicalEvent::Rejected(
                    "AI Messages stop reason is invalid".into(),
                )),
            }
        }
        events
    }

    fn finish_message(&mut self) -> Result<Vec<CanonicalEvent>, String> {
        if !self.blocks.is_empty() {
            return Err("AI Messages stopped before all content blocks closed".into());
        }
        let reason = self
            .stop_reason
            .take()
            .ok_or("AI Messages stopped without a final stop reason")?;
        if let Some(message) = stop_rejection(Some(&reason)) {
            return Ok(vec![CanonicalEvent::Rejected(message.into())]);
        }
        let mut events = Vec::new();
        events.extend(thinking_echo(&reason, std::mem::take(&mut self.thinking).into_values()));
        events.extend([CanonicalEvent::Finish(reason), CanonicalEvent::Done]);
        Ok(events)
    }
}

fn stop_rejection(reason: Option<&str>) -> Option<&'static str> {
    match reason {
        Some("refusal") => Some("AI Messages refused to complete the reply"),
        Some("pause_turn") => Some("AI Messages paused before completing the reply"),
        _ => None,
    }
}

fn block_index(value: &Value) -> Result<u64, String> {
    value["index"]
        .as_u64()
        .ok_or_else(|| "AI Messages block index is missing".into())
}

fn decode_block(block: &Value) -> Result<Vec<CanonicalEvent>, String> {
    match block["type"].as_str() {
        Some("text") => Ok(read_string(block, "text")
            .filter(|text| !text.is_empty())
            .map(CanonicalEvent::TextDelta)
            .into_iter()
            .collect()),
        Some("tool_use") => Ok(vec![CanonicalEvent::ToolCall(parse_tool(block)?)]),
        _ => Ok(Vec::new()),
    }
}

fn parse_tool(block: &Value) -> Result<AgentToolCall, String> {
    let id = read_string(block, "id").ok_or("AI Messages tool call ID is missing")?;
    let name = read_string(block, "name").ok_or("AI Messages tool name is missing")?;
    let input = block["input"]
        .as_object()
        .ok_or("AI Messages tool input is invalid")?;
    Ok(AgentToolCall {
        id,
        name,
        arguments_json: json!(input).to_string(),
    })
}

fn message_events(message: &Value) -> Vec<CanonicalEvent> {
    let mut events = vec![CanonicalEvent::Metadata {
        id: read_string(message, "id"),
        model: read_string(message, "model"),
    }];
    let mut usage = AnthropicUsage::default();
    usage.update(&message["usage"]);
    events.extend(usage.counts().map(CanonicalEvent::Usage));
    events
}

#[derive(Default)]
struct AnthropicUsage {
    input: Option<u64>,
    output: Option<u64>,
    cache_reads: Option<u64>,
    cache_writes: Option<u64>,
}

impl AnthropicUsage {
    fn update(&mut self, value: &Value) {
        self.input = value["input_tokens"].as_u64().or(self.input);
        self.output = value["output_tokens"].as_u64().or(self.output);
        self.cache_reads = value["cache_read_input_tokens"]
            .as_u64()
            .or(self.cache_reads);
        self.cache_writes = value["cache_creation_input_tokens"]
            .as_u64()
            .or(self.cache_writes);
    }

    fn counts(&self) -> Option<TokenUsage> {
        if [self.input, self.output, self.cache_reads, self.cache_writes]
            .iter().all(Option::is_none)
        {
            return None;
        }
        Some(TokenUsage {
            input_tokens: self
                .input
                .unwrap_or_default()
                .saturating_add(self.cache_reads.unwrap_or_default())
                .saturating_add(self.cache_writes.unwrap_or_default()),
            output_tokens: self.output.unwrap_or_default(),
            cached_input_tokens: self.cache_reads.unwrap_or_default(),
            reasoning_tokens: 0,
        })
    }
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_anthropic_wire.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_application::{AgentMessage, AgentModelRequest, ChatMessage, CompletionRequest};


    fn closing_request(tool_choice_none: bool) -> CanonicalRequest {
        CanonicalRequest {
            model: "m".into(),
            messages: vec![Message::Text { role: "user".into(), content: "answer now".into() }],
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
    fn closing_round_keeps_tools_and_sets_choice_none() {
        let body = AnthropicAdapter.build(&closing_request(true), "https://api.openai.com/v1");
        assert_eq!(body["tools"].as_array().unwrap().len(), 1);
        assert_eq!(body["tool_choice"], json!({"type": "none"}));
        let open = AnthropicAdapter.build(&closing_request(false), "https://api.openai.com/v1");
        assert!(open.get("tool_choice").is_none());
    }

    #[test]
    fn anthropic_keeps_parallel_tool_results_together_before_user_text() {
        let call = |id: &str| AgentToolCall {
            id: id.into(),
            name: "find".into(),
            arguments_json: "{}".into(),
        };
        let result = |id: &str| AgentMessage::ToolResult {
            tool_call_id: id.into(),
            content: id.into(),
            is_error: false,
        };
        let request = CanonicalRequest::agent(
            "claude-sonnet-4",
            &AgentModelRequest {
                messages: vec![
                    AgentMessage::System {
                        content: "systems".into(),
                    },
                    AgentMessage::User {
                        content: "one".into(),
                    },
                    AgentMessage::User {
                        content: "two".into(),
                    },
                    AgentMessage::Assistant {
                        content: None,
                        tool_calls: vec![call("a"), call("b"), call("unanswered")],
                        reasoning: None,
                    },
                    result("a"),
                    result("other"),
                    result("b"),
                    result("b"),
                    AgentMessage::User {
                        content: "finish".into(),
                    },
                ],
                tools: vec![],
                temperature: 0.1,
                cache_key: None,
                tool_choice_none: false,
            },
        );
        let body = AnthropicAdapter.build(&request, "");
        assert_eq!(body["system"], "systems");
        assert_eq!(body["messages"][0]["content"].as_array().unwrap().len(), 2);
        assert_eq!(body["messages"][1]["content"].as_array().unwrap().len(), 2);
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "a");
        assert_eq!(body["messages"][2]["content"][1]["tool_use_id"], "b");
        assert_eq!(body["messages"][2]["content"][2]["text"], "finish");
        assert_eq!(body["max_tokens"], 8_192);
    }

    #[test]
    fn messages_gateway_uses_model_specific_limits_and_sampling() {
        let request = CompletionRequest {
            messages: vec![ChatMessage::new("user", "Hello")],
            temperature: 0.0,
            cache_key: None,
        };
        for (model, expected, temperature) in [
            ("unknown", 4_096, true),
            ("claude-3-haiku-20240307", 4_096, true),
            ("claude-3-sonnet-20240229", 4_096, true),
            ("anthropic/claude-3-opus-20240229:beta", 4_096, true),
            ("claude-3-5-sonnet-20241022", 8_192, true),
            ("anthropic/claude-3.5-haiku", 8_192, true),
            ("claude-opus-5-5", 128_000, false),
            ("anthropic/claude-sonnet-5.5", 128_000, false),
            ("claude-haiku-5-5", 128_000, false),
        ] {
            let body = AnthropicAdapter.build(
                &CanonicalRequest::completion(model, &request),
                "https://gateway.example",
            );
            assert_eq!(body["max_tokens"], expected, "{model}");
            assert_eq!(body.get("temperature").is_some(), temperature, "{model}");
        }
    }

    #[test]
    fn anthropic_applies_the_json_instruction_ceiling_and_api_headers() {
        let request = CanonicalRequest::completion(
            "claude-sonnet-4",
            &CompletionRequest {
                messages: vec![ChatMessage::new("user", "Return JSON.")],
                temperature: 0.2,
                cache_key: None,
            },
        );
        let body = AnthropicAdapter.build(&request, "");
        assert_eq!(body["max_tokens"], 8_192);
        assert!(body["system"]
            .as_str()
            .unwrap()
            .contains("one valid JSON object"));
        let endpoint = AnthropicAdapter.endpoint("http://127.0.0.1:4242/proxy");
        let request = AnthropicAdapter
            .authenticate(reqwest::Client::new().post(endpoint), "fixture-key")
            .build()
            .unwrap();
        assert_eq!(request.url().path(), "/proxy/v1/messages");
        assert_eq!(request.headers()["x-api-key"], "fixture-key");
        assert_eq!(request.headers()["anthropic-version"], "2023-06-01");
        assert!(!request.headers().contains_key("authorization"));
    }

    #[test]
    fn anthropic_sse_folds_text_parallel_arguments_usage_and_error() {
        let mut decoder = AnthropicDecoder::default();
        let mut send = |data| decoder.decode_sse(None, data);
        send(r#"{"type":"message_start","message":{"id":"id","usage":{"input_tokens":7,"cache_creation_input_tokens":3,"cache_read_input_tokens":10}}}"#).unwrap();
        send(r#"{"type":"content_block_start","index":0,"content_block":{"type":"future_block"}}"#).unwrap();
        assert!(send(r#"{"type":"content_block_delta","index":0,"delta":{"type":"future_delta"}}"#).unwrap().is_empty());
        send(r#"{"type":"content_block_stop","index":0}"#).unwrap();
        send(r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#).unwrap();
        let text =
            send(r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"answer"}}"#)
                .unwrap();
        assert!(matches!(&text[..], [CanonicalEvent::TextDelta(text)] if text == "answer"));
        send(r#"{"type":"content_block_stop","index":1}"#).unwrap();
        send(r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"a","name":"find","input":{}}}"#).unwrap();
        send(r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"x\":"}}"#).unwrap();
        send(r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"1}"}}"#).unwrap();
        let tool = send(r#"{"type":"content_block_stop","index":2}"#).unwrap();
        assert!(
            matches!(&tool[..], [CanonicalEvent::ToolCall(call)] if call.arguments_json == r#"{"x":1}"#)
        );
        let usage = send(r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":5}}"#).unwrap();
        assert!(matches!(&usage[..], [
            CanonicalEvent::Usage(TokenUsage { input_tokens: 20, output_tokens: 5, cached_input_tokens: 10, .. }),
        ]));
        assert!(matches!(
            &send(r#"{"type":"message_stop"}"#).unwrap()[..],
            [CanonicalEvent::Finish(reason), CanonicalEvent::Done] if reason == "tool_use"
        ));
        assert!(send(r#"{"type":"error","error":{"message":"overloaded"}}"#)
            .err()
            .unwrap()
            .contains("overloaded"));
    }
}
#[tokio::test]
async fn anthropic_never_redirects_its_key_to_a_different_origin() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    let initial = TcpListener::bind("127.0.0.1:0").unwrap();
    let initial_url = format!("http://{}", initial.local_addr().unwrap());
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    other.set_nonblocking(true).unwrap();
    let other_url = format!("http://{}", other.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = initial.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = [0u8; 4096];
        let bytes = socket.read(&mut request).unwrap();
        assert!(String::from_utf8_lossy(&request[..bytes]).contains("x-api-key: fixture-key"));
        write!(socket,
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: {other_url}/sink\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            ).unwrap();
    });
    let client = AnthropicAdapter
        .client_builder(reqwest::Client::builder())
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let result = AnthropicAdapter
        .authenticate(client.post(initial_url), "fixture-key")
        .send()
        .await
        .unwrap();
    assert_eq!(result.status(), 307);
    assert_eq!(
        other.accept().err().unwrap().kind(),
        std::io::ErrorKind::WouldBlock
    );
    server.join().unwrap();
}
