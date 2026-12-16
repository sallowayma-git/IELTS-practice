//! Model specifications for advisory input warnings and the required
//! Anthropic Messages output parameter. Estimates never block a request.
use ielts_application::{AgentMessage, AgentToolDefinition, ChatMessage};
use ielts_domain::estimate_tokens;

/// Framing cost per message (role and separators). Small on purpose: the
/// estimator is a chars/4 approximation and already covers the text itself.
const PER_MESSAGE_OVERHEAD: u32 = 4;

/// Used for model ids the table does not recognise. Smaller than most current
/// models on purpose, so an unknown model is never over-trusted. Advisory only.
const DEFAULT_WINDOW: u32 = 32_768;
const DEFAULT_MAX_OUTPUT: u32 = 4_096;

/// One table row: a name pattern and its published figures, in tokens.
#[derive(Debug, Clone, Copy)]
struct Rule {
    pattern: &'static str,
    window: u32,
    max_output: u32,
    /// False when the figure varies by release, tier or was not checked. Such a
    /// row never refuses or clamps; it only warns.
    confident: bool,
}

const fn sure(pattern: &'static str, window: u32, max_output: u32) -> Rule {
    Rule { pattern, window, max_output, confident: true }
}

const fn unsure(pattern: &'static str, window: u32, max_output: u32) -> Rule {
    Rule { pattern, window, max_output, confident: false }
}

/// Matching is on the model name after `model_name` (last `/` segment, no
/// `:variant` suffix, lowercase). A pattern matches the whole name or a prefix
/// that ends at a non-alphanumeric boundary, so `o1` matches `o1-mini` but not
/// `o1x`. The longest matching pattern wins, so specific rows sit under broad
/// fallbacks such as `qwen` or `gemini`.
const WINDOW_RULES: &[Rule] = &[
    // OpenAI. gpt-4o and gpt-4o-mini: 128k context, 16,384 output.
    sure("gpt-4o", 128_000, 16_384),
    // chatgpt-4o-latest tracks the gpt-4o chat model: 128k context.
    sure("chatgpt-4o", 128_000, 16_384),
    // gpt-4-turbo: 128k context, 4,096 output.
    sure("gpt-4-turbo", 128_000, 4_096),
    // gpt-4.1 family: 1,047,576 context, rounded down; 32,768 output.
    sure("gpt-4.1", 1_000_000, 32_768),
    // gpt-5: published 400k total, of which 272k is input. The input figure is
    // used as the whole window. UNSURE, verify against the current model card.
    unsure("gpt-5", 272_000, 128_000),
    // GPT-6 Luna, Terra and Sol reserve 128k of the 1,050k window for output.
    unsure("gpt-6", 922_000, 128_000),
    // o1 is 200k, but o1-mini and o1-preview are 128k. UNSURE: the smaller
    // figure is used for the family, so o1 full is under-claimed.
    unsure("o1", 128_000, 32_768),
    // o3 and o4 (including o3-mini, o4-mini): 200k context, 100k output.
    sure("o3", 200_000, 100_000),
    sure("o4", 200_000, 100_000),
    // DeepSeek. The API documents 128k context. chat: 8k output here (default
    // 4k). reasoner: up to 64k output, reasoning included.
    sure("deepseek-chat", 128_000, 8_192),
    sure("deepseek-reasoner", 128_000, 65_536),
    // Other DeepSeek ids (v3 and similar): the smaller historical window. UNSURE.
    unsure("deepseek", 64_000, 8_192),
    // Qwen. Windows differ by release and by DashScope tier. UNSURE throughout.
    unsure("qwen-max", 32_768, 8_192),
    unsure("qwen-plus", 131_072, 8_192),
    unsure("qwen-turbo", 131_072, 8_192),
    // Qwen3 is 32k native (131k with YaRN extension). Native figure used.
    unsure("qwen3", 32_768, 8_192),
    unsure("qwen", 32_768, 8_192),
    // Moonshot / Kimi. The moonshot-v1 sizes are in their names; the 8k id is
    // the one true 8k model. moonshot-v1-auto routes up to 128k, so it takes
    // the 128k figure. The generic fallback takes the same figure. UNSURE.
    sure("moonshot-v1-8k", 8_192, 4_096),
    sure("moonshot-v1-32k", 32_768, 4_096),
    sure("moonshot-v1-128k", 131_072, 4_096),
    unsure("moonshot-v1-auto", 131_072, 4_096),
    unsure("moonshot", 131_072, 4_096),
    // Kimi K2 is 128k (some later variants 256k). UNSURE.
    unsure("kimi-k2", 131_072, 8_192),
    unsure("kimi", 131_072, 8_192),
    // GLM (Zhipu). The GLM-4 line is 128k. Later GLM-4.6 is larger, so 128k is
    // the conservative figure. UNSURE.
    unsure("glm", 128_000, 8_192),
    // Claude through OpenRouter. Claude Instant is 100k in every version, so
    // its row is confident. Claude 2 is 100k for 2.0 but 200k for 2.1, so the
    // family takes the larger figure and stays advisory: it only warns.
    // Claude 3 and 4 families are 200k, but Sonnet 4.6 and Opus 4.6 have 1M
    // windows, so the broad `claude` row must never refuse or clamp a request
    // that a newer model would accept. Advisory on purpose.
    unsure("claude-2", 200_000, 4_096),
    sure("claude-instant", 100_000, 4_096),
    // Match the original Claude 3 models without catching 3.5 or 3.7.
    unsure("claude-3-haiku", 200_000, 4_096),
    unsure("claude-3-sonnet", 200_000, 4_096),
    unsure("claude-3-opus", 200_000, 4_096),
    unsure("claude", 200_000, 8_192),
    // Both native (-5-5) and gateway (-5.5) names match at the version boundary.
    unsure("claude-opus-5", 1_000_000, 128_000),
    unsure("claude-sonnet-5", 1_000_000, 128_000),
    unsure("claude-haiku-5", 1_000_000, 128_000),
    // Claude Sonnet 4.6 and Opus 4.6: 1M windows (OpenRouter and native ids).
    // Advisory until checked against the model card; never refuse or clamp.
    unsure("claude-sonnet-4.6", 1_000_000, 8_192),
    unsure("claude-sonnet-4-6", 1_000_000, 8_192),
    unsure("claude-opus-4.6", 1_000_000, 8_192),
    unsure("claude-opus-4-6", 1_000_000, 8_192),
    // Gemini through OpenRouter. Gemini 1.0 Pro is 32k. Gemini 1.5 Pro is 2M,
    // so the 1.5-named Pro id gets the smaller 1M figure. Gemini 2.x is about
    // 1,048,576, so 1M is used for the family. UNSURE on the exact numbers.
    unsure("gemini-1.0", 32_768, 8_192),
    unsure("gemini-pro-1.5", 1_000_000, 8_192),
    unsure("gemini-pro", 32_768, 8_192),
    unsure("gemini", 1_000_000, 8_192),
];

/// What the table knows about one model id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModelWindow {
    pub window: u32,
    pub max_output: u32,
    /// False when the id matched no row and the default was used.
    pub matched: bool,
    /// True only for a matched row marked confident.
    pub confident: bool,
}

/// Lowercased model name with routing prefixes and `:variant` suffixes removed:
/// `openrouter/anthropic/claude-sonnet-4.5` and `deepseek/deepseek-chat:free`
/// both reduce to the bare model name.
fn model_name(model_id: &str) -> String {
    let lowered = model_id.trim().to_ascii_lowercase();
    let last_segment = lowered.rsplit('/').next().unwrap_or("");
    last_segment.split(':').next().unwrap_or("").to_string()
}

/// Whether `pattern` matches `name` as a whole name or as a prefix that ends at
/// a boundary. A pattern ending in a letter or digit must not be followed by
/// another letter or digit.
fn rule_matches(name: &str, pattern: &str) -> bool {
    let Some(rest) = name.strip_prefix(pattern) else {
        return false;
    };
    let ends_on_word = pattern.chars().last().is_some_and(|c| c.is_ascii_alphanumeric());
    rest.is_empty() || !ends_on_word || !rest.starts_with(|c: char| c.is_ascii_alphanumeric())
}

/// Window and output ceiling for a model id. Unknown ids get the advisory
/// default with `matched: false`.
pub(crate) fn model_window(model_id: &str) -> ModelWindow {
    let name = model_name(model_id);
    WINDOW_RULES
        .iter()
        .filter(|rule| rule_matches(&name, rule.pattern))
        .max_by_key(|rule| rule.pattern.len())
        .map_or(
            ModelWindow {
                window: DEFAULT_WINDOW,
                max_output: DEFAULT_MAX_OUTPUT,
                matched: false,
                confident: false,
            },
            |rule| ModelWindow {
                window: rule.window,
                max_output: rule.max_output,
                matched: true,
                confident: rule.confident,
            },
        )
}

pub(crate) fn model_window_with_cache(model: &str, context_window: Option<u32>) -> ModelWindow {
    let known = model_window(model);
    let Some(window) = context_window.filter(|window| *window > 0) else {
        return known;
    };
    ModelWindow {
        window,
        max_output: known.max_output.min(window),
        matched: true,
        confident: true,
    }
}

pub(crate) fn completion_input_tokens(messages: &[ChatMessage]) -> u32 {
    messages.iter().fold(0u32, |total, message| {
        total
            .saturating_add(PER_MESSAGE_OVERHEAD)
            .saturating_add(estimate_tokens(&message.content))
    })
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
            let mut total = content.as_deref().map_or(0, estimate_tokens);
            for call in tool_calls {
                total = total
                    .saturating_add(estimate_tokens(&call.name))
                    .saturating_add(estimate_tokens(&call.arguments_json));
            }
            if let Some(echo) = reasoning {
                for value in echo.0.values() {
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
    use ielts_application::{AgentToolCall, ReasoningEcho};
    use serde_json::json;

    fn window_of(model: &str) -> u32 {
        model_window(model).window
    }

    #[test]
    fn exact_model_ids_match_their_row() {
        assert_eq!(window_of("gpt-4o"), 128_000);
        assert_eq!(model_window("gpt-4o").max_output, 16_384);
        assert!(model_window("gpt-4o").matched);
        assert!(model_window("gpt-4o").confident);
        assert_eq!(window_of("deepseek-reasoner"), 128_000);
        assert_eq!(model_window("deepseek-reasoner").max_output, 65_536);
    }

    #[test]
    fn dated_and_suffixed_ids_match_by_prefix_at_a_boundary() {
        assert_eq!(window_of("gpt-4o-2024-08-06"), 128_000);
        assert_eq!(window_of("gpt-4.1-mini"), 1_000_000);
        assert_eq!(window_of("o1-mini"), 128_000);
        assert_eq!(window_of("o3-mini"), 200_000);
        // A letter directly after the pattern is a different name, not a prefix match.
        assert!(!model_window("gpt-4omni").matched);
        assert!(!model_window("o3x").matched);
    }

    #[test]
    fn longest_pattern_wins_over_a_broad_fallback() {
        assert_eq!(window_of("gemini-pro-1.5"), 1_000_000);
        assert_eq!(window_of("gemini-pro"), 32_768);
        assert_eq!(window_of("gemini-1.5-pro"), 1_000_000);
        assert_eq!(window_of("moonshot-v1-8k"), 8_192);
        assert_eq!(window_of("moonshot-v1-128k"), 131_072);
        assert_eq!(window_of("claude-2.1"), 200_000);
        assert_eq!(window_of("claude-3-5-sonnet-20241022"), 200_000);
        assert_eq!(window_of("deepseek-chat"), 128_000);
        assert_eq!(window_of("deepseek-v3"), 64_000);
    }

    #[test]
    fn newly_added_rows_have_their_published_windows() {
        assert_eq!(window_of("chatgpt-4o-latest"), 128_000);
        assert_eq!(window_of("gpt-4-turbo-2024-04-09"), 128_000);
        assert_eq!(model_window("gpt-4-turbo").max_output, 4_096);
        assert_eq!(window_of("moonshot-v1-auto"), 131_072);
        assert!(!model_window("moonshot-v1-auto").confident);
    }

    #[test]
    fn provider_prefixed_ids_reduce_to_the_bare_model_name() {
        assert_eq!(window_of("openrouter/anthropic/claude-sonnet-4.5"), 200_000);
        assert_eq!(window_of("anthropic/claude-3.5-haiku"), 200_000);
        assert_eq!(window_of("deepseek/deepseek-chat"), 128_000);
        assert_eq!(model_window("deepseek/deepseek-chat").max_output, 8_192);
        assert_eq!(window_of("deepseek/deepseek-chat:free"), 128_000);
        assert_eq!(window_of("openrouter/google/gemini-2.5-pro"), 1_000_000);
        assert_eq!(window_of("openai/o3-mini"), 200_000);
        assert_eq!(window_of("  GPT-4O  "), 128_000);
    }

    #[test]
    fn unknown_models_get_the_advisory_default() {
        let unknown = model_window("some-local-model:7b");
        assert_eq!(unknown.window, DEFAULT_WINDOW);
        assert_eq!(unknown.window, 32_768);
        assert_eq!(unknown.max_output, DEFAULT_MAX_OUTPUT);
        assert!(!unknown.matched);
        assert!(!unknown.confident);
        assert_eq!(model_window("").window, DEFAULT_WINDOW);
    }

    #[test]
    fn uncertain_rows_are_marked_and_confident_rows_are_not() {
        for model in [
            "qwen3-235b", "moonshot", "kimi-k2", "glm-4.6", "o1", "gpt-5", "deepseek-v3",
            "claude-3-5-sonnet", "claude-2.1", "claude-sonnet-4.6", "claude-opus-4-6",
        ] {
            assert!(!model_window(model).confident, "{model} must be advisory");
        }
        for model in ["gpt-4o", "o3-mini", "deepseek-chat", "claude-instant-1.2", "moonshot-v1-8k"] {
            assert!(model_window(model).confident, "{model} must be confident");
        }
    }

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
                reasoning: Some(ReasoningEcho(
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
