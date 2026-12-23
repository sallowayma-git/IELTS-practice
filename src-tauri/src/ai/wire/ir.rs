// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use ielts_application::{
    AgentMessage, AgentModelRequest, AgentToolCall, AgentToolDefinition, ChatImage,
    CompletionRequest, ReasoningEcho, TokenUsage,
};
use serde_json::Value;

pub(in crate::ai) struct CanonicalRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<AgentToolDefinition>,
    pub json_output: bool,
    pub temperature: f32,
    pub cache_key: Option<String>,
    pub stream: bool,
    /// Tools stay defined but may not be called (a closing round).
    pub tool_choice_none: bool,
}

pub(in crate::ai) enum Message {
    Text {
        role: String,
        content: String,
        /// Only user turns carry images.
        images: Vec<ChatImage>,
    },
    Assistant {
        content: Option<String>,
        tool_calls: Vec<AgentToolCall>,
        reasoning: Option<ReasoningEcho>,
    },
    ToolResult {
        id: String,
        content: String,
        is_error: bool,
    },
}

pub(in crate::ai) enum CanonicalEvent {
    Metadata {
        model: Option<String>,
        id: Option<String>,
    },
    TextDelta(String),
    ToolCall(AgentToolCall),
    ReasoningEcho(ReasoningEcho),
    Usage(TokenUsage),
    Finish(String),
    Rejected(String),
    Done,
}

/// A user turn with images: its text, then each image's label and the image.
pub(super) fn content_parts(
    content: &str,
    images: &[ChatImage],
    text: impl Fn(&str) -> Value,
    image: impl Fn(&ChatImage) -> Value,
) -> Vec<Value> {
    let mut parts = vec![text(content)];
    for item in images {
        parts.push(text(&item.label));
        parts.push(image(item));
    }
    parts
}

pub(super) fn data_url(image: &ChatImage) -> String {
    format!("data:{};base64,{}", image.media_type, image.data)
}

impl CanonicalRequest {
    pub fn system(&self) -> Option<String> {
        let system = self
            .messages
            .iter()
            .filter_map(|message| match message {
                Message::Text { role, content, .. } if role == "system" => Some(content.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        (!system.is_empty()).then(|| system.join("\n\n"))
    }

    pub fn completion(model: &str, request: &CompletionRequest) -> Self {
        Self {
            model: model.into(),
            messages: request
                .messages
                .iter()
                .map(|message| Message::Text {
                    role: message.role.clone(),
                    content: message.content.clone(),
                    images: if message.role == "user" { message.images.clone() } else { Vec::new() },
                })
                .collect(),
            tools: Vec::new(),
            json_output: true,
            temperature: request.temperature,
            cache_key: request.cache_key.clone(),
            stream: false,
            tool_choice_none: false,
        }
    }

    pub fn agent(model: &str, request: &AgentModelRequest) -> Self {
        Self {
            model: model.into(),
            messages: request.messages.iter().map(Message::from).collect(),
            tools: request.tools.clone(),
            json_output: false,
            temperature: request.temperature,
            cache_key: request.cache_key.clone(),
            stream: false,
            tool_choice_none: request.tool_choice_none,
        }
    }
}

impl From<&AgentMessage> for Message {
    fn from(message: &AgentMessage) -> Self {
        match message {
            AgentMessage::System { content } => Self::Text {
                role: "system".into(),
                content: content.clone(),
                images: Vec::new(),
            },
            AgentMessage::User { content } => Self::Text {
                role: "user".into(),
                content: content.clone(),
                images: Vec::new(),
            },
            AgentMessage::Assistant {
                content,
                tool_calls,
                reasoning,
            } => Self::Assistant {
                content: content.clone(),
                tool_calls: tool_calls.clone(),
                reasoning: reasoning.clone(),
            },
            AgentMessage::ToolResult {
                tool_call_id,
                content,
                is_error,
            } => Self::ToolResult {
                id: tool_call_id.clone(),
                content: content.clone(),
                is_error: *is_error,
            },
        }
    }
}
