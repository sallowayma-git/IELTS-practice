//! Input estimates for advisory warnings when a provider reports its window.
use ielts_application::{AgentMessage, AgentToolDefinition, ChatMessage, ReasoningEcho};
use ielts_domain::estimate_tokens;
use serde_json::Value;

/// Framing cost per message (role and separators). Small on purpose: the
/// estimator is a chars/4 approximation and already covers the text itself.
const PER_MESSAGE_OVERHEAD: u32 = 4;
/// Flat cost of one image, whatever its size: about one page scan.
const IMAGE_TOKENS: u32 = 1600;

pub(crate) fn completion_input_tokens(messages: &[ChatMessage]) -> u32 {
    messages.iter().fold(0u32, |total, message| {
        total
            .saturating_add(PER_MESSAGE_OVERHEAD)
            .saturating_add(estimate_tokens(&message.content))
            .saturating_add(message.images.iter().fold(0u32, |sum, image| {
                sum.saturating_add(IMAGE_TOKENS)
                    .saturating_add(estimate_tokens(&image.label))
            }))
    })
}

/// Input estimate for a serialized wire body: image parts count as
/// [`IMAGE_TOKENS`] each, never as the text of their base64.
pub(crate) fn wire_body_tokens(body: &Value) -> u32 {
    let mut text = body.clone();
    let images = blank_images(&mut text);
    estimate_tokens(&text.to_string()).saturating_add(images.saturating_mul(IMAGE_TOKENS))
}

/// Replaces every image part, in any wire format, with null and counts them.
fn blank_images(value: &mut Value) -> u32 {
    let image = matches!(value["type"].as_str(), Some("image_url" | "input_image" | "image"))
        || value.get("inlineData").is_some();
    if image {
        *value = Value::Null;
        return 1;
    }
    match value {
        Value::Array(items) => items.iter_mut().map(blank_images).sum(),
        Value::Object(fields) => fields.values_mut().map(blank_images).sum(),
        _ => 0,
    }
}

/// Input estimate for an agent request: every message (text, tool-call names and
/// arguments, tool results, and any reasoning echo that is sent back), plus the
/// tool definitions, which are also sent as input.
pub(crate) fn agent_input_tokens(messages: &[AgentMessage], tools: &[AgentToolDefinition]) -> u32 {
    let messages_total = messages.iter().fold(0u32, |total, message| {
        total
            .saturating_add(PER_MESSAGE_OVERHEAD)
            .saturating_add(agent_message_tokens(message))
    });
    let tools_total = tools.iter().fold(0u32, |total, tool| {
        total
            .saturating_add(PER_MESSAGE_OVERHEAD)
            .saturating_add(estimate_tokens(&tool.name))
            .saturating_add(estimate_tokens(&tool.description))
            .saturating_add(estimate_tokens(&tool.parameters.to_string()))
    });
    messages_total.saturating_add(tools_total)
}

fn agent_message_tokens(message: &AgentMessage) -> u32 {
    match message {
        AgentMessage::System { content } | AgentMessage::User { content } => estimate_tokens(content),
        AgentMessage::ToolResult { content, .. } => estimate_tokens(content),
        AgentMessage::Assistant { content, tool_calls, reasoning } => {
            if let Some(ReasoningEcho::Anthropic(items) | ReasoningEcho::Responses(items) | ReasoningEcho::Gemini(items)) = reasoning {
                return items.iter().fold(0u32, |total, item| {
                    total.saturating_add(estimate_tokens(&item.to_string()))
                });
            }
            let mut total = content.as_deref().map_or(0, estimate_tokens);
            for call in tool_calls {
                total = total
                    .saturating_add(estimate_tokens(&call.name))
                    .saturating_add(estimate_tokens(&call.arguments_json));
            }
            if let Some(ReasoningEcho::Chat(fields)) = reasoning {
                for value in fields.values() {
                    total = total.saturating_add(estimate_tokens(&value.to_string()));
                }
            }
            total
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_application::AgentToolCall;
    use serde_json::json;

    #[test]
    fn cjk_input_estimate_includes_message_framing() {
        let messages = vec![ChatMessage::new("user", "阅读训练".repeat(250))];
        assert_eq!(completion_input_tokens(&messages), 1000 + PER_MESSAGE_OVERHEAD);
    }

    #[test]
    fn agent_estimate_counts_tools_tool_calls_and_echoed_reasoning() {
        let messages = vec![
            AgentMessage::System { content: "abcd".into() },
            AgentMessage::Assistant {
                content: None,
                tool_calls: vec![AgentToolCall {
                    id: "c1".into(),
                    name: "read".into(),
                    arguments_json: "{}".into(),
                }],
                reasoning: Some(ReasoningEcho::Chat(
                    [("reasoning_content".to_string(), json!("abcdefgh"))].into_iter().collect(),
                )),
            },
            AgentMessage::ToolResult { tool_call_id: "c1".into(), content: "abcd".into(), is_error: false },
        ];
        let tools = vec![AgentToolDefinition {
            name: "read".into(),
            description: "abcd".into(),
            parameters: json!({}),
        }];
        let with_tools = agent_input_tokens(&messages, &tools);
        let without_tools = agent_input_tokens(&messages, &[]);
        assert!(with_tools > without_tools);
        // 3 messages x 4 overhead, plus: system (1), call name (1), call args (1),
        // echo JSON "\"abcdefgh\"" (10 chars, 3 tokens), tool result (1).
        assert_eq!(without_tools, 12 + 1 + 1 + 1 + 3 + 1);
    }
}
