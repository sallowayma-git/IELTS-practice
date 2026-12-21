use async_trait::async_trait;
use ielts_db::{
    BeginAgentRunCommand, BeginAgentToolCallCommand, FinishAgentRunCommand,
    FinishAgentToolCallCommand,
};
use ielts_domain::AgentRunKind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

use crate::ports::routing_key;
use crate::{ApplicationError, ModelError, TokenUsage};
use ielts_domain::{companion::{CompletedTurn, HISTORY_TURNS}, estimate_tokens};

/// Chat extends an assistant message with provider fields. Native protocols
/// replay a complete ordered list of output items instead.
///
/// This is transport state, not content: it lives only in the in-memory message
/// list of a single `AgentService::run` loop, is never serialized (`serde(skip)`
/// at every use), never reaches the audit store, and `Debug` is redacted so it
/// cannot leak through `{:?}` logging. It is dropped with the loop.
#[derive(Clone, PartialEq)]
pub enum ReasoningEcho {
    Chat(serde_json::Map<String, Value>),
    Anthropic(Vec<Value>),
    Responses(Vec<Value>),
    Gemini(Vec<Value>),
}

impl ReasoningEcho {
    fn replace_id(&mut self, index: usize, id: &str) {
        let (items, kind, field) = match self {
            Self::Anthropic(items) => (items, "tool_use", "id"),
            Self::Responses(items) => (items, "function_call", "call_id"),
            // Chat uses the canonical IDs when building its envelope.
            // Gemini sends the original optional ID, even when a local ID was assigned.
            Self::Chat(_) | Self::Gemini(_) => return,
        };
        if let Some(item) = items.iter_mut().filter(|item| item["type"] == kind).nth(index) {
            item[field] = Value::String(id.into());
        }
    }
}

impl std::fmt::Debug for ReasoningEcho {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReasoningEcho(<redacted>)")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum AgentMessage {
    System {
        content: String,
    },
    User {
        content: String,
    },
    Assistant {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tool_calls: Vec<AgentToolCall>,
        /// In-memory echo for the current tool loop only; see [`ReasoningEcho`].
        #[serde(skip)]
        reasoning: Option<ReasoningEcho>,
    },
    ToolResult {
        tool_call_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolCall {
    pub id: String,
    pub name: String,
    pub arguments_json: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelRequest {
    pub messages: Vec<AgentMessage>,
    pub tools: Vec<AgentToolDefinition>,
    pub temperature: f32,
    /// Conversations route by thread. A standalone task routes by its own run.
    /// The gateway forwards it only where the endpoint documents a routing field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_key: Option<String>,
    /// The tool definitions stay in the request (the history may hold tool
    /// calls) but the model must answer in text. Closing rounds set it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tool_choice_none: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<AgentToolCall>,
    pub model: String,
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_request_id: Option<String>,
    #[serde(default)]
    pub retry_count: u32,
    /// Set only on a tool-calling reply whose provider requires the reasoning to
    /// be echoed back within the same turn. Never serialized.
    #[serde(skip)]
    pub reasoning: Option<ReasoningEcho>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentModelFailure {
    pub error: ModelError,
    pub model: Option<String>,
    pub latency_ms: u64,
    pub usage: Option<TokenUsage>,
    pub provider_request_id: Option<String>,
    pub retry_count: u32,
}

impl AgentModelFailure {
    pub fn new(error: ModelError) -> Self {
        Self {
            error,
            model: None,
            latency_ms: 0,
            usage: None,
            provider_request_id: None,
            retry_count: 0,
        }
    }

    pub fn with_trace(
        error: ModelError,
        model: Option<String>,
        latency_ms: u64,
        usage: Option<TokenUsage>,
        provider_request_id: Option<String>,
        retry_count: u32,
    ) -> Self {
        Self {
            error,
            model,
            latency_ms,
            usage,
            provider_request_id,
            retry_count,
        }
    }
}

impl From<ModelError> for AgentModelFailure {
    fn from(error: ModelError) -> Self {
        Self::new(error)
    }
}

#[async_trait]
pub trait AgentModel: Send + Sync {
    async fn respond(
        &self,
        request: AgentModelRequest,
    ) -> Result<AgentModelResponse, AgentModelFailure>;

    async fn respond_streaming(
        &self,
        request: AgentModelRequest,
        delta: &mut (dyn for<'a> FnMut(&'a str) + Send),
    ) -> Result<AgentModelResponse, AgentModelFailure> {
        let response = self.respond(request).await?;
        if let Some(content) = response.content.as_deref() {
            delta(content);
        }
        Ok(response)
    }

    /// Caller owns invocation receipts; avoid a second unlinked usage entry.
    async fn respond_traced(&self, request: AgentModelRequest) -> Result<AgentModelResponse, AgentModelFailure> {
        self.respond(request).await
    }
}

pub use ielts_db::{
    StoredAgentRunStatus as AgentRunStatus, StoredAgentToolStatus as AgentToolStatus,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentToolExecution {
    pub status: AgentToolStatus,
    pub model_content: String,
    pub audit_result: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ApplicationError>,
}

impl AgentToolExecution {
    pub fn succeeded(model_content: impl Into<String>, audit_result: Value) -> Self {
        Self {
            status: AgentToolStatus::Succeeded,
            model_content: model_content.into(),
            audit_result,
            error: None,
        }
    }

    pub fn rejected(
        code: impl Into<String>,
        message: impl Into<String>,
        audit_result: Value,
    ) -> Self {
        Self::error(
            AgentToolStatus::Rejected,
            code,
            message,
            false,
            audit_result,
        )
    }

    pub fn failed(
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        audit_result: Value,
    ) -> Self {
        Self::error(
            AgentToolStatus::Failed,
            code,
            message,
            retryable,
            audit_result,
        )
    }

    fn error(
        status: AgentToolStatus,
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        audit_result: Value,
    ) -> Self {
        let error = ApplicationError::new(code, message, retryable);
        let model_content = serde_json::to_string(&error).unwrap_or_else(|_| {
            "{\"code\":\"agent.tool_failed\",\"message\":\"tool failed\",\"retryable\":false}"
                .into()
        });
        Self {
            status,
            model_content,
            audit_result,
            error: Some(error),
        }
    }
}

#[async_trait]
pub trait AgentToolExecutor: Send + Sync {
    fn definitions(&self) -> Vec<AgentToolDefinition>;

    fn audit_arguments(&self, call: &AgentToolCall) -> Value;

    async fn execute(&self, call: &AgentToolCall) -> AgentToolExecution;
}

pub trait AgentStore: Send + Sync {
    fn begin_run(&self, run: &BeginAgentRunCommand) -> Result<(), ApplicationError>;

    fn begin_tool_call(&self, call: &BeginAgentToolCallCommand) -> Result<(), ApplicationError>;

    fn finish_tool_call(&self, call: &FinishAgentToolCallCommand) -> Result<(), ApplicationError>;

    fn finish_run(&self, run: &FinishAgentRunCommand) -> Result<(), ApplicationError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentLimits {
    pub max_rounds: u32,
    pub max_tool_calls: u32,
    /// Extra byte bound on each tool result sent to the model. `None` leaves
    /// the tool's own cap in charge.
    pub tool_output_bytes: Option<usize>,
}

impl Default for AgentLimits {
    fn default() -> Self {
        Self {
            max_rounds: 8,
            max_tool_calls: 24,
            tool_output_bytes: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunAgentCommand {
    pub run_id: String,
    pub provider_id: String,
    pub model: String,
    pub run_kind: AgentRunKind,
    pub system_prompt: String,
    pub user_prompt: String,
    pub temperature: f32,
    pub limits: AgentLimits,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunOutcome {
    pub run_id: String,
    pub content: String,
    pub model: String,
    pub run_kind: AgentRunKind,
    pub actual_model: String,
    pub rounds: u32,
    pub tool_calls: u32,
    pub latency_ms: u64,
    pub retry_count: u32,
    pub prompt_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_request_id: Option<String>,
}

struct AgentRunTrace {
    run_kind: AgentRunKind,
    actual_model: Option<String>,
    latency_ms: u64,
    usage: Option<TokenUsage>,
    retry_count: u32,
    provider_request_id: Option<String>,
    prompt_hash: String,
    /// Which budget ended tool use and forced a closing answer, if any.
    limit_reached: Option<&'static str>,
}

impl AgentRunTrace {
    fn new(run_kind: AgentRunKind, prompt_hash: String) -> Self {
        Self {
            run_kind,
            actual_model: None,
            latency_ms: 0,
            usage: None,
            retry_count: 0,
            provider_request_id: None,
            prompt_hash,
            limit_reached: None,
        }
    }

    fn record_response(&mut self, response: &AgentModelResponse) {
        if !response.model.trim().is_empty() {
            self.actual_model = Some(response.model.clone());
        }
        self.latency_ms = self.latency_ms.saturating_add(response.latency_ms);
        self.retry_count = self.retry_count.saturating_add(response.retry_count);
        self.usage = merge_usage(self.usage.take(), response.usage.clone());
        self.provider_request_id = response.provider_request_id.clone();
    }

    fn record_failure(&mut self, failure: &AgentModelFailure) {
        if let Some(model) = failure
            .model
            .as_ref()
            .filter(|model| !model.trim().is_empty())
        {
            self.actual_model = Some(model.clone());
        }
        self.latency_ms = self.latency_ms.saturating_add(failure.latency_ms);
        self.retry_count = self.retry_count.saturating_add(failure.retry_count);
        self.usage = merge_usage(self.usage.take(), failure.usage.clone());
        self.provider_request_id = failure.provider_request_id.clone();
    }

    fn result_json(&self, has_content: bool) -> Value {
        json!({
            "runKind": self.run_kind,
            "actualModel": self.actual_model,
            "hasContent": has_content,
            "latencyMs": self.latency_ms,
            "usage": self.usage,
            "retryCount": self.retry_count,
            "providerRequestId": self.provider_request_id,
            "promptHash": self.prompt_hash,
            "limitReached": self.limit_reached,
        })
    }
}

pub struct AgentService;

/// Carry only successful user/assistant pairs between runs. Live tool calls
/// and their reasoning are owned by the loop below, never by saved history.
pub(crate) fn dialogue_history(turns: Vec<CompletedTurn>, mut budget: u32) -> Vec<AgentMessage> {
    let mut selected = Vec::new();
    for mut turn in turns.into_iter().rev().take(HISTORY_TURNS) {
        let cost = estimate_tokens(&turn.question) + estimate_tokens(&turn.answer) + 24;
        if cost > budget {
            if selected.is_empty() && budget >= 128 {
                let limit = ((budget - 24) / 2) as usize;
                turn.question = excerpt(&turn.question, limit);
                turn.answer = excerpt(&turn.answer, limit);
                selected.push(turn);
            }
            break;
        }
        budget -= cost;
        selected.push(turn);
    }
    selected.into_iter().rev().flat_map(|turn| [
        AgentMessage::User { content: turn.question },
        AgentMessage::Assistant {
            content: Some(turn.answer),
            tool_calls: Vec::new(),
            reasoning: None,
        },
    ]).collect()
}

fn excerpt(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit { return text.to_owned(); }
    let half = (limit - 8) / 2;
    let head: String = text.chars().take(half).collect();
    let tail: String = text.chars().skip(count - half).collect();
    format!("{head}[…节选…]{tail}")
}

/// Cooperative cancellation token for one agent run (M12-02/M14 cancel path).
///
/// The host (Tauri command layer) owns the token and hands it to the run;
/// the loop waits for it during model I/O and checks tool-call boundaries,
/// landing the run as
/// `Interrupted` — never as a fabricated failure — when cancelled.
#[derive(Debug, Clone, Default)]
pub struct AgentCancelToken {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    notification: std::sync::Arc<tokio::sync::Notify>,
}

impl AgentCancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.notification.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        let notified = self.notification.notified();
        tokio::pin!(notified);
        // Register before checking the flag so cancellation cannot be lost
        // between the check and the first poll of the notification.
        notified.as_mut().enable();
        if !self.is_cancelled() {
            notified.await;
        }
    }
}

impl AgentService {
    pub async fn run<S, M, T>(
        store: &S,
        model: &M,
        tools: &T,
        command: RunAgentCommand,
        cancel: &AgentCancelToken,
    ) -> Result<AgentRunOutcome, ApplicationError>
    where
        S: AgentStore,
        M: AgentModel,
        T: AgentToolExecutor,
    {
        let key = routing_key(&format!("agent-{}", command.run_kind.as_str()), &command.run_id);
        Self::run_inner(store, model, tools, command, cancel, key, Vec::new(), None).await
    }

    pub async fn run_workspace_turn<S: AgentStore, M: AgentModel, T: AgentToolExecutor>(
        store: &S, model: &M, tools: &T, command: RunAgentCommand,
        cancel: &AgentCancelToken, thread_id: &str, turns: Vec<CompletedTurn>,
    ) -> Result<AgentRunOutcome, ApplicationError> {
        let key = routing_key("workspace", thread_id);
        let history = dialogue_history(turns, 8_000);
        Self::run_inner(store, model, tools, command, cancel, key, history, None).await
    }

    pub async fn run_coach_streaming<S: AgentStore, M: AgentModel, T: AgentToolExecutor>(
        store: &S, model: &M, tools: &T, command: RunAgentCommand,
        cancel: &AgentCancelToken, thread_id: &str, history: Vec<AgentMessage>,
        delta: &mut (dyn for<'a> FnMut(u32, &'a str) + Send),
    ) -> Result<AgentRunOutcome, ApplicationError> {
        let key = crate::coach::coach_cache_key(thread_id);
        Self::run_inner(store, model, tools, command, cancel, key, history, Some(delta)).await
    }

    async fn run_inner<S: AgentStore, M: AgentModel, T: AgentToolExecutor>(
        store: &S, model: &M, tools: &T, command: RunAgentCommand,
        cancel: &AgentCancelToken, cache_key: String, history: Vec<AgentMessage>,
        delta: Option<&mut (dyn for<'a> FnMut(u32, &'a str) + Send)>,
    ) -> Result<AgentRunOutcome, ApplicationError> {
        validate_command(&command)?;
        store.begin_run(&BeginAgentRunCommand {
            id: command.run_id.clone(),
            provider_id: command.provider_id.clone(),
            model: command.model.clone(),
            run_kind: command.run_kind,
        })?;
        let mut progress = RunProgress {
            round: 0,
            tool_calls: 0,
            trace: AgentRunTrace::new(command.run_kind, sha256_hex(&command.system_prompt)),
        };
        let run = Self::run_loop(
            store, model, tools, &command, cancel, cache_key, history, delta, &mut progress,
        );
        // The single exit for every failure after `begin_run`: whatever stopped
        // the loop (provider, audit write, cancellation), the run is finalized.
        match run.await {
            Ok(outcome) => Ok(outcome),
            Err((status, error)) => {
                finish_failed_run_best_effort(
                    store,
                    &command.run_id,
                    status,
                    progress.round,
                    progress.tool_calls,
                    &progress.trace,
                    error.clone(),
                );
                Err(error)
            }
        }
    }

    async fn run_loop<S: AgentStore, M: AgentModel, T: AgentToolExecutor>(
        store: &S, model: &M, tools: &T, command: &RunAgentCommand,
        cancel: &AgentCancelToken, cache_key: String, history: Vec<AgentMessage>,
        mut delta: Option<&mut (dyn for<'a> FnMut(u32, &'a str) + Send)>,
        progress: &mut RunProgress,
    ) -> Result<AgentRunOutcome, RunFailure> {
        let mut messages = vec![AgentMessage::System { content: command.system_prompt.clone() }];
        messages.extend(history);
        messages.push(AgentMessage::User { content: command.user_prompt.clone() });
        let definitions = tools.definitions();
        let limits = command.limits;
        let mut seen_tool_call_ids = HashSet::new();

        for round in 1..=limits.max_rounds {
            progress.round = round;
            ensure_not_cancelled(cancel)?;
            // A spent budget is a reason to answer, not to fail: the closing
            // call offers no tools and asks for text from what is known.
            let closing = closing_reason(round, progress.tool_calls, limits);
            if let Some(reason) = closing {
                progress.trace.limit_reached = Some(reason);
                messages.push(AgentMessage::User { content: LIMIT_NOTICE.into() });
            }
            let request = AgentModelRequest {
                messages: messages.clone(),
                tools: definitions.clone(),
                temperature: command.temperature,
                cache_key: Some(cache_key.clone()),
                tool_choice_none: closing.is_some(),
            };
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(cancelled_failure()),
                reply = respond_round(model, request, round, &mut delta) => reply,
            };
            // Retain metadata from a reply that raced with cancellation, but
            // never commit that reply as a successful or failed run.
            match &result {
                Ok(response) => progress.trace.record_response(response),
                Err(failure) => progress.trace.record_failure(failure),
            }
            ensure_not_cancelled(cancel)?;
            let mut response = result.map_err(|failure| {
                let error = ApplicationError::from_model("agent.provider_failed", failure.error);
                (AgentRunStatus::Failed, error)
            })?;

            if response.tool_calls.is_empty() {
                return Self::complete_run(store, command, response, progress);
            }
            if let Some(reason) = closing {
                // A closing answer wins over stray tool calls; only an empty
                // one has nothing to deliver.
                if has_text(&response) {
                    return Self::complete_run(store, command, response, progress);
                }
                return Err((AgentRunStatus::LimitExceeded, limit_error(reason, limits)));
            }
            response.normalize_tool_call_ids(round, &seen_tool_call_ids);
            validate_tool_batch(&response.tool_calls, &seen_tool_call_ids)?;
            seen_tool_call_ids.extend(response.tool_calls.iter().map(|call| call.id.clone()));
            messages.push(AgentMessage::Assistant {
                content: response.content,
                tool_calls: response.tool_calls.clone(),
                reasoning: response.reasoning,
            });
            run_tool_batch(
                store, tools, cancel, command, response.tool_calls, progress, &mut messages,
            )
            .await?;
        }
        Err((AgentRunStatus::LimitExceeded, limit_error("max_rounds", limits)))
    }

    fn complete_run<S: AgentStore>(
        store: &S,
        command: &RunAgentCommand,
        response: AgentModelResponse,
        progress: &RunProgress,
    ) -> Result<AgentRunOutcome, RunFailure> {
        let content = response
            .content
            .as_deref()
            .map(str::trim)
            .filter(|content| !content.is_empty())
            .ok_or_else(|| {
                let error = ApplicationError::new(
                    "agent.invalid_response",
                    "agent response has neither content nor tool calls",
                    false,
                );
                (AgentRunStatus::Failed, error)
            })?
            .to_string();
        let trace = &progress.trace;
        store
            .finish_run(&FinishAgentRunCommand {
                id: command.run_id.clone(),
                status: AgentRunStatus::Completed,
                rounds: progress.round,
                tool_call_count: progress.tool_calls,
                result: Some(trace.result_json(true)),
                error: None,
            })
            .map_err(|error| (AgentRunStatus::Failed, error))?;
        let actual_model = trace
            .actual_model
            .clone()
            .unwrap_or_else(|| command.model.clone());
        Ok(AgentRunOutcome {
            run_id: command.run_id.clone(),
            content,
            model: actual_model.clone(),
            run_kind: command.run_kind,
            actual_model,
            rounds: progress.round,
            tool_calls: progress.tool_calls,
            latency_ms: trace.latency_ms,
            retry_count: trace.retry_count,
            prompt_hash: trace.prompt_hash.clone(),
            usage: trace.usage.clone(),
            provider_request_id: trace.provider_request_id.clone(),
        })
    }
}

type RunFailure = (AgentRunStatus, ApplicationError);

/// Counters the loop advances and the single failure exit reads back.
struct RunProgress {
    round: u32,
    tool_calls: u32,
    trace: AgentRunTrace,
}

pub const LIMIT_NOTICE: &str = "Tool budget is used up. Answer now from what you have; say what you could not check.";

/// Why this round must be the last: a spent tool budget, or the final round of
/// a multi-round run. A single-round run has no loop to close.
fn closing_reason(round: u32, tool_calls: u32, limits: AgentLimits) -> Option<&'static str> {
    if tool_calls >= limits.max_tool_calls {
        Some("max_tool_calls")
    } else if round > 1 && round == limits.max_rounds {
        Some("max_rounds")
    } else {
        None
    }
}

fn has_text(response: &AgentModelResponse) -> bool {
    response.content.as_deref().is_some_and(|text| !text.trim().is_empty())
}

/// Only a closing call that still asks for tools, or a loop that never
/// closed, ends in a limit error.
fn limit_error(reason: &str, limits: AgentLimits) -> ApplicationError {
    if reason == "max_tool_calls" {
        return ApplicationError::new(
            "agent.max_tool_calls_exceeded",
            format!("agent exceeded the tool call limit of {}", limits.max_tool_calls),
            false,
        );
    }
    ApplicationError::new(
        "agent.max_rounds_exceeded",
        format!("agent exceeded the round limit of {}", limits.max_rounds),
        false,
    )
}

fn ensure_not_cancelled(cancel: &AgentCancelToken) -> Result<(), RunFailure> {
    if cancel.is_cancelled() {
        return Err(cancelled_failure());
    }
    Ok(())
}

/// Run the calls in order. Calls beyond the remaining budget get a rejection
/// result so the model sees an answer for every id it sent.
async fn run_tool_batch<S: AgentStore, T: AgentToolExecutor>(
    store: &S,
    tools: &T,
    cancel: &AgentCancelToken,
    command: &RunAgentCommand,
    calls: Vec<AgentToolCall>,
    progress: &mut RunProgress,
    messages: &mut Vec<AgentMessage>,
) -> Result<(), RunFailure> {
    // Reject the entire batch before the first side effect. Still audit and
    // answer each ID so the model can correct malformed input next round.
    let valid = calls.iter().all(|call| serde_json::from_str::<Value>(&call.arguments_json)
        .is_ok_and(|args| args.is_object()));
    for call in calls {
        ensure_not_cancelled(cancel)?;
        if progress.tool_calls >= command.limits.max_tool_calls {
            messages.push(over_budget_result(call.id));
            continue;
        }
        progress.tool_calls += 1;
        let sequence = progress.tool_calls;
        messages.push(run_tool_call(store, tools, command, call, progress.round, sequence, valid).await?);
        ensure_not_cancelled(cancel)?;
    }
    Ok(())
}

fn over_budget_result(tool_call_id: String) -> AgentMessage {
    let rejection = AgentToolExecution::rejected(
        "agent.tool_budget_exhausted",
        "Tool budget is used up; this call was not run. Answer from what you already have.",
        json!({}),
    );
    AgentMessage::ToolResult { tool_call_id, content: rejection.model_content, is_error: true }
}

async fn run_tool_call<S: AgentStore, T: AgentToolExecutor>(
    store: &S,
    tools: &T,
    command: &RunAgentCommand,
    call: AgentToolCall,
    round: u32,
    sequence: u32,
    valid_batch: bool,
) -> Result<AgentMessage, RunFailure> {
    store
        .begin_tool_call(&BeginAgentToolCallCommand {
            run_id: command.run_id.clone(),
            call_id: call.id.clone(),
            sequence,
            round,
            tool_name: call.name.clone(),
            arguments: tools.audit_arguments(&call),
        })
        .map_err(|error| (AgentRunStatus::Failed, error))?;
    let execution = if valid_batch {
        tools.execute(&call).await
    } else {
        AgentToolExecution::rejected(
            "agent.invalid_arguments",
            "No tools ran. Every call in the batch must have a JSON object as arguments.",
            json!({"invalidBatch": true}),
        )
    };
    let finish = |status, result, error| FinishAgentToolCallCommand {
        run_id: command.run_id.clone(),
        call_id: call.id.clone(),
        sequence,
        status,
        result,
        error,
    };
    let finished = store.finish_tool_call(&finish(
        execution.status,
        execution.audit_result.clone(),
        execution.error.as_ref().map(error_json),
    ));
    if let Err(error) = finished {
        // A tool row left `running` would make the run itself unfinalizable.
        let marker = json!({"auditFinishFailed": true});
        let _ = store.finish_tool_call(&finish(
            AgentToolStatus::Interrupted,
            marker,
            Some(error_json(&error)),
        ));
        return Err((AgentRunStatus::Failed, error));
    }
    Ok(AgentMessage::ToolResult {
        tool_call_id: call.id,
        content: bound_tool_output(execution.model_content, command.limits.tool_output_bytes),
        is_error: execution.status != AgentToolStatus::Succeeded,
    })
}

async fn respond_round<M: AgentModel>(
    model: &M, request: AgentModelRequest, round: u32,
    delta: &mut Option<&mut (dyn for<'a> FnMut(u32, &'a str) + Send)>,
) -> Result<AgentModelResponse, AgentModelFailure> {
    match delta {
        Some(delta) => model.respond_streaming(request, &mut |text| delta(round, text)).await,
        None => model.respond(request).await,
    }
}

/// Cap a tool result at `limit` bytes of serialized JSON. No limit, no change.
/// The wrapper is always valid JSON, even when the tool returned plain text.
fn bound_tool_output(content: String, limit: Option<usize>) -> String {
    let Some(limit) = limit else { return content };
    if content.len() <= limit {
        return content;
    }
    let mut end = content.floor_char_boundary(limit);
    loop {
        let wrapped = json!({"truncated":true,"preview":&content[..end]}).to_string();
        if wrapped.len() <= limit || end == 0 {
            return wrapped;
        }
        // Escaping can grow the preview; give back what overflows, then retry.
        let excess = wrapped.len() - limit;
        end = content.floor_char_boundary(end.saturating_sub(excess.max(1)));
    }
}

/// The failure a cancelled run lands as: `Interrupted` and a retryable
/// cancellation error. Cancellation is an audit state, not a provider failure.
fn cancelled_failure() -> RunFailure {
    let error = ApplicationError::new("agent.run_cancelled", "agent run was cancelled", true);
    (AgentRunStatus::Interrupted, error)
}

impl AgentModelResponse {
    /// Gateways can omit IDs or restart their numbering each round. Preserve
    /// existing IDs and update only the corresponding call in the replay.
    pub fn normalize_tool_call_ids(&mut self, round: u32, seen: &HashSet<String>) {
        let mut reserved = seen.clone();
        reserved.extend(self.tool_calls.iter().map(|call| call.id.clone()));
        let mut restarted = HashSet::new();
        for (index, call) in self.tool_calls.iter_mut().enumerate() {
            // Leave repeated nonempty IDs invalid for validate_tool_batch,
            // including two copies of an ID already used in an earlier round.
            if !call.id.trim().is_empty() && (!seen.contains(&call.id) || !restarted.insert(call.id.clone())) {
                continue;
            }
            let mut id = format!("r{round}-{index}");
            while !reserved.insert(id.clone()) {
                id.push('_');
            }
            if let Some(echo) = &mut self.reasoning {
                echo.replace_id(index, &id);
            }
            call.id = id;
        }
    }
}

fn validate_tool_batch(
    calls: &[AgentToolCall],
    seen_ids: &HashSet<String>,
) -> Result<(), RunFailure> {
    let mut ids = seen_ids.clone();
    if calls.iter().any(|call| {
        call.id.trim().is_empty() || call.name.trim().is_empty() || !ids.insert(call.id.clone())
    }) {
        return Err((
            AgentRunStatus::Failed,
            ApplicationError::new(
                "agent.invalid_response",
                "agent tool calls require non-empty, unique ids and non-empty names",
                false,
            ),
        ));
    }

    Ok(())
}

fn validate_command(command: &RunAgentCommand) -> Result<(), ApplicationError> {
    if command.run_id.trim().is_empty()
        || command.provider_id.trim().is_empty()
        || command.model.trim().is_empty()
        || command.system_prompt.trim().is_empty()
        || command.user_prompt.trim().is_empty()
    {
        return Err(ApplicationError::new(
            "agent.invalid_request",
            "run id, provider, model, system prompt, and user prompt are required",
            false,
        ));
    }
    if command.limits.max_rounds == 0 || command.limits.max_tool_calls == 0 {
        return Err(ApplicationError::new(
            "agent.invalid_request",
            "agent limits must be greater than zero",
            false,
        ));
    }
    Ok(())
}

fn finish_run_best_effort<S: AgentStore>(store: &S, run: &FinishAgentRunCommand) {
    if let Err(error) = store.finish_run(run) {
        tracing::warn!(
            run_id = %run.id,
            status = ?run.status,
            error = %error,
            "agent run audit finish failed"
        );
    }
}

fn finish_failed_run_best_effort<S: AgentStore>(
    store: &S,
    run_id: &str,
    status: AgentRunStatus,
    rounds: u32,
    tool_calls: u32,
    trace: &AgentRunTrace,
    error: ApplicationError,
) {
    finish_run_best_effort(
        store,
        &FinishAgentRunCommand {
            id: run_id.to_string(),
            status,
            rounds,
            tool_call_count: tool_calls,
            result: Some(trace.result_json(false)),
            error: Some(error_json(&error)),
        },
    );
}

fn error_json(error: &ApplicationError) -> Value {
    serde_json::to_value(error).unwrap_or_else(|_| {
        json!({
            "code": error.code,
            "message": error.message,
            "retryable": error.retryable,
        })
    })
}

/// Sums two usage reports; a missing side contributes nothing.
pub fn merge_usage(current: Option<TokenUsage>, next: Option<TokenUsage>) -> Option<TokenUsage> {
    match (current, next) {
        (None, None) => None,
        (Some(usage), None) | (None, Some(usage)) => Some(usage),
        (Some(current), Some(next)) => Some(TokenUsage {
            input_tokens: current.input_tokens.saturating_add(next.input_tokens),
            output_tokens: current.output_tokens.saturating_add(next.output_tokens),
            reasoning_tokens: current.reasoning_tokens.saturating_add(next.reasoning_tokens),
            cached_input_tokens: current.cached_input_tokens.saturating_add(next.cached_input_tokens),
        }),
    }
}

fn sha256_hex(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

    include!("../../../developer/tests/rust/agent_conversation.rs");

    #[derive(Default)]
    struct StoreState {
        run_started: bool,
        calls_started: Vec<BeginAgentToolCallCommand>,
        calls_finished: Vec<FinishAgentToolCallCommand>,
        run_finished: Option<FinishAgentRunCommand>,
        fail_begin_tool_call_once: bool,
        fail_finish_tool_call_once: bool,
        fail_finish_run_once: bool,
    }

    #[derive(Clone, Default)]
    struct FakeStore(Arc<Mutex<StoreState>>);

    impl AgentStore for FakeStore {
        fn begin_run(&self, _run: &BeginAgentRunCommand) -> Result<(), ApplicationError> {
            self.0.lock().unwrap().run_started = true;
            Ok(())
        }

        fn begin_tool_call(
            &self,
            call: &BeginAgentToolCallCommand,
        ) -> Result<(), ApplicationError> {
            let mut state = self.0.lock().unwrap();
            if state.fail_begin_tool_call_once {
                state.fail_begin_tool_call_once = false;
                return Err(ApplicationError::new(
                    "agent.persistence_failed",
                    "injected tool audit start failure",
                    true,
                ));
            }
            state.calls_started.push(call.clone());
            Ok(())
        }

        fn finish_tool_call(
            &self,
            call: &FinishAgentToolCallCommand,
        ) -> Result<(), ApplicationError> {
            let mut state = self.0.lock().unwrap();
            if state.fail_finish_tool_call_once {
                state.fail_finish_tool_call_once = false;
                return Err(ApplicationError::new(
                    "agent.persistence_failed",
                    "injected tool audit failure",
                    true,
                ));
            }
            state.calls_finished.push(call.clone());
            Ok(())
        }

        fn finish_run(&self, run: &FinishAgentRunCommand) -> Result<(), ApplicationError> {
            let mut state = self.0.lock().unwrap();
            if state.fail_finish_run_once {
                state.fail_finish_run_once = false;
                return Err(ApplicationError::new(
                    "agent.persistence_failed",
                    "injected run audit failure",
                    true,
                ));
            }
            state.run_finished = Some(run.clone());
            Ok(())
        }
    }

    struct ScriptedModel {
        responses: Mutex<VecDeque<Result<AgentModelResponse, AgentModelFailure>>>,
        requests: Mutex<Vec<AgentModelRequest>>,
        store: FakeStore,
    }

    #[async_trait]
    impl AgentModel for ScriptedModel {
        async fn respond(
            &self,
            request: AgentModelRequest,
        ) -> Result<AgentModelResponse, AgentModelFailure> {
            assert!(
                self.store.0.try_lock().is_ok(),
                "store lock was held during model I/O"
            );
            self.requests.lock().unwrap().push(request);
            self.responses.lock().unwrap().pop_front().unwrap()
        }
    }

    #[derive(Default)]
    struct FakeTools(Mutex<Vec<String>>);

    #[async_trait]
    impl AgentToolExecutor for FakeTools {
        fn definitions(&self) -> Vec<AgentToolDefinition> {
            vec![AgentToolDefinition {
                name: "read_file".into(),
                description: "Read a UTF-8 file".into(),
                parameters: json!({"type":"object"}),
            }]
        }

        fn audit_arguments(&self, call: &AgentToolCall) -> Value {
            json!({"tool": call.name, "hasArguments": !call.arguments_json.is_empty()})
        }

        async fn execute(&self, call: &AgentToolCall) -> AgentToolExecution {
            self.0.lock().unwrap().push(call.name.clone());
            if call.name == "read_file" {
                AgentToolExecution::succeeded(
                    r#"{"content":"hello","sha256":"abc"}"#,
                    json!({"path":"note.txt","bytes":5,"sha256":"abc"}),
                )
            } else {
                AgentToolExecution::rejected(
                    "agent.unknown_tool",
                    "unknown tool",
                    json!({"known":false}),
                )
            }
        }
    }

    #[tokio::test]
    async fn completes_without_calling_tools() {
        let store = FakeStore::default();
        let model = model(&store, vec![Ok(response(Some("done"), vec![]))]);
        let outcome = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "done");
        assert_eq!(outcome.rounds, 1);
        assert_eq!(outcome.tool_calls, 0);
        assert_eq!(outcome.latency_ms, 1);
        assert_eq!(outcome.retry_count, 0);
        assert_eq!(
            outcome.prompt_hash,
            "057f0734e79e11e0529fd0d6bb41e5019d7a14933e6cf8219cba32e676946704"
        );
        assert_eq!(outcome.actual_model, "fake-model");
        assert_eq!(
            store
                .0
                .lock()
                .unwrap()
                .run_finished
                .as_ref()
                .unwrap()
                .status,
            AgentRunStatus::Completed
        );
        let result = store
            .0
            .lock()
            .unwrap()
            .run_finished
            .as_ref()
            .unwrap()
            .result
            .clone()
            .unwrap();
        assert_eq!(result["actualModel"], "fake-model");
        assert_eq!(result["latencyMs"], 1);
        assert_eq!(result["retryCount"], 0);
        assert_eq!(result["usage"]["inputTokens"], 2);
        assert_eq!(result["usage"]["outputTokens"], 1);
        assert_eq!(result["providerRequestId"], "request-1");
        assert_eq!(result["promptHash"], outcome.prompt_hash);
        assert!(result.get("content").is_none());
    }

    #[tokio::test]
    async fn standalone_agent_runs_do_not_share_session_ids() {
        let store = FakeStore::default();
        let first = model(&store, vec![Ok(response(Some("a"), vec![]))]);
        AgentService::run(&store, &first, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();
        // Even an identical prompt in a different run has an independent session.
        let mut other_user = command();
        other_user.run_id = "run-2".into();
        let second = model(&store, vec![Ok(response(Some("b"), vec![]))]);
        AgentService::run(&store, &second, &FakeTools::default(), other_user, &AgentCancelToken::new())
            .await
            .unwrap();
        // The run identity does not depend on the system prompt.
        let mut other_system = command();
        other_system.system_prompt = "Use tools differently.".into();
        let third = model(&store, vec![Ok(response(Some("c"), vec![]))]);
        AgentService::run(&store, &third, &FakeTools::default(), other_system, &AgentCancelToken::new())
            .await
            .unwrap();

        let key = |m: &ScriptedModel| m.requests.lock().unwrap()[0].cache_key.clone();
        let (a, b, c) = (key(&first), key(&second), key(&third));
        assert!(a.as_deref().is_some_and(|k| k.starts_with("agent-workspace-")), "{a:?}");
        assert_ne!(a, b);
        assert_eq!(a, c);
    }

    #[tokio::test]
    async fn replays_read_file_then_content() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-1", "read_file")])),
                Ok(response(Some("finished"), vec![])),
            ],
        );
        let tools = FakeTools::default();
        let outcome = AgentService::run(&store, &model, &tools, command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(*tools.0.lock().unwrap(), vec!["read_file"]);
        let requests = model.requests.lock().unwrap();
        let second = &requests[1].messages;
        assert!(matches!(
            second[3],
            AgentMessage::ToolResult {
                is_error: false,
                ..
            }
        ));
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_started.len(), 1);
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Succeeded);
        assert!(!state.calls_finished[0].result.to_string().contains("hello"));
    }

    /// Provider reasoning (DeepSeek `reasoning_content`, OpenRouter
    /// `reasoning_details`) must be echoed inside the tool-calling turn that
    /// produced it and nowhere else: not in the first request, not in the
    /// outcome, not in the audit rows, and not in anything serializable.
    #[tokio::test]
    async fn reasoning_is_echoed_within_the_tool_turn_and_never_persisted() {
        const SECRET: &str = "CHAIN_OF_THOUGHT_SENTINEL";
        let store = FakeStore::default();
        let mut first = response(None, vec![call("call-1", "read_file")]);
        first.reasoning = Some(ReasoningEcho::Chat(
            json!({"reasoning_content": SECRET}).as_object().unwrap().clone(),
        ));
        let model = model(&store, vec![Ok(first), Ok(response(Some("finished"), vec![]))]);
        let outcome = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        let requests = model.requests.lock().unwrap();
        assert!(requests[0].messages.iter().all(|message| !matches!(
            message, AgentMessage::Assistant { reasoning: Some(_), .. }
        )));
        let AgentMessage::Assistant { reasoning: Some(echo), .. } = &requests[1].messages[2] else {
            panic!("the assistant turn that called the tool must carry its reasoning");
        };
        assert!(matches!(echo, ReasoningEcho::Chat(fields) if fields["reasoning_content"] == SECRET));

        // Never serialized, never debug-printed, never audited, never returned.
        assert!(!serde_json::to_string(&requests[1]).unwrap().contains(SECRET));
        assert!(!format!("{:?}", requests[1].messages).contains(SECRET));
        assert!(!serde_json::to_string(&outcome).unwrap().contains(SECRET));
        let state = store.0.lock().unwrap();
        assert!(!state.run_finished.as_ref().unwrap().result.as_ref().unwrap().to_string().contains(SECRET));
        assert!(state.calls_started.iter().all(|call| !call.arguments.to_string().contains(SECRET)));
        assert!(state.calls_finished.iter().all(|call| !call.result.to_string().contains(SECRET)));
    }

    #[test]
    fn usage_merge_keeps_the_reasoning_share_and_wire_omits_zero() {
        let merged = merge_usage(
            Some(TokenUsage { input_tokens: 1, output_tokens: 10, reasoning_tokens: 6, ..Default::default() }),
            Some(TokenUsage { input_tokens: 2, output_tokens: 20, reasoning_tokens: 4, ..Default::default() }),
        ).unwrap();
        assert_eq!((merged.input_tokens, merged.output_tokens, merged.reasoning_tokens), (3, 30, 10));
        assert_eq!(serde_json::to_value(&merged).unwrap()["reasoningTokens"], 10);
        let plain = TokenUsage { input_tokens: 1, output_tokens: 2, reasoning_tokens: 0, ..Default::default() };
        assert!(serde_json::to_value(plain).unwrap().get("reasoningTokens").is_none());
    }

    #[tokio::test]
    async fn replays_multiple_tools_in_sequence() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(
                    None,
                    vec![call("call-1", "read_file"), call("call-2", "read_file")],
                )),
                Ok(response(Some("finished"), vec![])),
            ],
        );
        let tools = FakeTools::default();

        let outcome = AgentService::run(&store, &model, &tools, command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.tool_calls, 2);
        assert_eq!(*tools.0.lock().unwrap(), vec!["read_file", "read_file"]);
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_started[0].sequence, 1);
        assert_eq!(state.calls_started[1].sequence, 2);
    }

    #[tokio::test]
    async fn replays_unknown_tool_as_rejected_result() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-unknown", "unknown")])),
                Ok(response(Some("handled"), vec![])),
            ],
        );

        let outcome = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "handled");
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Rejected);
        let requests = model.requests.lock().unwrap();
        assert!(matches!(
            requests[1].messages[3],
            AgentMessage::ToolResult { is_error: true, .. }
        ));
    }

    #[tokio::test]
    async fn aggregates_trace_metadata_across_model_rounds() {
        let store = FakeStore::default();
        let mut first = response(None, vec![call("call-1", "read_file")]);
        first.latency_ms = 7;
        first.retry_count = 1;
        first.provider_request_id = Some("request-first".into());
        let mut terminal = response(Some("finished"), vec![]);
        terminal.latency_ms = 11;
        terminal.retry_count = 2;
        terminal.model = "provider-terminal-model".into();
        terminal.provider_request_id = Some("request-terminal".into());
        let model = model(&store, vec![Ok(first), Ok(terminal)]);

        let outcome = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.latency_ms, 18);
        assert_eq!(outcome.retry_count, 3);
        assert_eq!(outcome.actual_model, "provider-terminal-model");
        assert_eq!(
            outcome.provider_request_id.as_deref(),
            Some("request-terminal")
        );
        assert_eq!(outcome.usage.unwrap().input_tokens, 4);
    }

    #[tokio::test]
    async fn rejects_malformed_tool_arguments_without_losing_audit() {
        let store = FakeStore::default();
        let malformed = AgentToolCall {
            id: "call-bad-json".into(),
            name: "read_file".into(),
            arguments_json: "{not-json".into(),
        };
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![malformed])),
                Ok(response(Some("handled"), vec![])),
            ],
        );

        let outcome = AgentService::run(&store, &model, &JsonValidatingTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "handled");
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Rejected);
        assert_eq!(
            state.calls_finished[0].error.as_ref().unwrap()["code"],
            "agent.invalid_arguments"
        );
        assert!(!state.calls_started[0]
            .arguments
            .to_string()
            .contains("not-json"));
    }

    #[tokio::test]
    async fn persists_provider_failure() {
        let store = FakeStore::default();
        let model = model(&store, vec![Err(failure("provider timeout", true))]);
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.provider_failed");
        let state = store.0.lock().unwrap();
        let finish = state.run_finished.as_ref().unwrap();
        assert_eq!(finish.status, AgentRunStatus::Failed);
        assert_eq!(
            finish.error.as_ref().unwrap()["retryable"].as_bool(),
            Some(true)
        );
        let trace = finish.result.as_ref().unwrap();
        assert!(trace["actualModel"].is_null());
        assert_eq!(trace["latencyMs"], 3);
        assert_eq!(trace["retryCount"], 2);
        assert_eq!(trace["providerRequestId"], "request-failed");
        assert_eq!(
            trace["promptHash"],
            "057f0734e79e11e0529fd0d6bb41e5019d7a14933e6cf8219cba32e676946704"
        );
        assert_eq!(trace["hasContent"], false);
        assert!(trace.get("content").is_none());
    }

    #[tokio::test]
    async fn persists_aggregated_trace_when_a_later_model_round_fails() {
        let store = FakeStore::default();
        let mut first = response(None, vec![call("call-1", "read_file")]);
        first.latency_ms = 7;
        first.retry_count = 1;
        first.provider_request_id = Some("request-first".into());
        let terminal_failure = AgentModelFailure::with_trace(
            ModelError::new("provider timeout", true),
            Some("provider-failure-model".into()),
            13,
            Some(TokenUsage {
                input_tokens: 5,
                output_tokens: 0,
                reasoning_tokens: 0,
                ..Default::default()
            }),
            Some("request-failed".into()),
            2,
        );
        let model = model(&store, vec![Ok(first), Err(terminal_failure)]);

        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.provider_failed");
        let state = store.0.lock().unwrap();
        let finish = state.run_finished.as_ref().unwrap();
        let trace = finish.result.as_ref().unwrap();
        assert_eq!(finish.rounds, 2);
        assert_eq!(finish.tool_call_count, 1);
        assert_eq!(trace["actualModel"], "provider-failure-model");
        assert_eq!(trace["latencyMs"], 20);
        assert_eq!(trace["retryCount"], 3);
        assert_eq!(trace["usage"]["inputTokens"], 7);
        assert_eq!(trace["usage"]["outputTokens"], 1);
        assert_eq!(trace["providerRequestId"], "request-failed");
    }

    #[tokio::test]
    async fn tool_audit_finish_failure_stops_before_next_model_round() {
        let store = FakeStore::default();
        store.0.lock().unwrap().fail_finish_tool_call_once = true;
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-1", "read_file")])),
                Ok(response(Some("finished"), vec![])),
            ],
        );
        let tools = FakeTools::default();
        let error = AgentService::run(&store, &model, &tools, command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.persistence_failed");
        assert_eq!(model.requests.lock().unwrap().len(), 1);
        assert_eq!(*tools.0.lock().unwrap(), vec!["read_file"]);
        // The audit failure must not leave an orphan: the tool row is closed and
        // the run lands as failed.
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_finished.len(), 1);
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Interrupted);
        let run = state.run_finished.as_ref().unwrap();
        assert_eq!(run.status, AgentRunStatus::Failed);
        assert_eq!(run.error.as_ref().unwrap()["code"], "agent.persistence_failed");
    }

    #[tokio::test]
    async fn successful_run_audit_finish_failure_is_returned() {
        let store = FakeStore::default();
        store.0.lock().unwrap().fail_finish_run_once = true;
        let model = model(&store, vec![Ok(response(Some("finished"), vec![]))]);
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.persistence_failed");
        assert_eq!(
            store.0.lock().unwrap().run_finished.as_ref().unwrap().status,
            AgentRunStatus::Failed
        );
    }

    #[tokio::test]
    async fn failed_run_audit_finish_failure_does_not_mask_provider_error() {
        let store = FakeStore::default();
        store.0.lock().unwrap().fail_finish_run_once = true;
        let model = model(&store, vec![Err(failure("provider timeout", true))]);
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.provider_failed");
        assert!(store.0.lock().unwrap().run_finished.is_none());
    }

    #[tokio::test]
    async fn over_budget_batch_runs_the_first_calls_and_rejects_the_rest() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(
                    None,
                    vec![call("call-1", "read_file"), call("call-2", "read_file")],
                )),
                Ok(response(Some("answer from one read"), vec![])),
            ],
        );
        let mut command = command();
        command.limits.max_tool_calls = 1;
        let tools = FakeTools::default();
        let outcome = AgentService::run(&store, &model, &tools, command, &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "answer from one read");
        assert_eq!(*tools.0.lock().unwrap(), vec!["read_file"]);
        let requests = model.requests.lock().unwrap();
        // Budget spent: the next call offers no tools and carries the host notice.
        assert!(requests[1].tool_choice_none);
        assert!(!requests[1].tools.is_empty());
        assert!(matches!(
            requests[1].messages.last(),
            Some(AgentMessage::User { content }) if content == LIMIT_NOTICE
        ));
        let results: Vec<_> = requests[1]
            .messages
            .iter()
            .filter_map(|message| match message {
                AgentMessage::ToolResult { tool_call_id, is_error, .. } => Some((tool_call_id.as_str(), *is_error)),
                _ => None,
            })
            .collect();
        assert_eq!(results, vec![("call-1", false), ("call-2", true)]);
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_started.len(), 1);
        let run = state.run_finished.as_ref().unwrap();
        assert_eq!(run.status, AgentRunStatus::Completed);
        assert_eq!(run.result.as_ref().unwrap()["limitReached"], "max_tool_calls");
    }

    #[tokio::test]
    async fn last_round_offers_no_tools_and_completes_with_text() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-1", "read_file")])),
                Ok(response(Some("best effort answer"), vec![])),
            ],
        );
        let mut command = command();
        command.limits.max_rounds = 2;
        let outcome = AgentService::run(&store, &model, &FakeTools::default(), command, &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "best effort answer");
        assert_eq!(outcome.rounds, 2);
        let requests = model.requests.lock().unwrap();
        assert!(!requests[0].tool_choice_none);
        assert!(requests[1].tool_choice_none);
        assert!(!requests[1].tools.is_empty());
        let state = store.0.lock().unwrap();
        let run = state.run_finished.as_ref().unwrap();
        assert_eq!(run.status, AgentRunStatus::Completed);
        assert_eq!(run.result.as_ref().unwrap()["limitReached"], "max_rounds");
    }

    #[tokio::test]
    async fn closing_call_that_still_asks_for_tools_is_a_limit_error() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-1", "read_file")])),
                Ok(response(None, vec![call("call-2", "read_file")])),
            ],
        );
        let mut command = command();
        command.limits.max_rounds = 2;
        let error = AgentService::run(&store, &model, &FakeTools::default(), command, &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.max_rounds_exceeded");
        assert_eq!(
            store.0.lock().unwrap().run_finished.as_ref().unwrap().status,
            AgentRunStatus::LimitExceeded
        );
    }

    #[tokio::test]
    async fn closing_answer_wins_over_stray_tool_calls() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("call-1", "read_file")])),
                Ok(response(Some("answer anyway"), vec![call("call-2", "read_file")])),
            ],
        );
        let mut command = command();
        command.limits.max_rounds = 2;
        let tools = FakeTools::default();
        let outcome = AgentService::run(&store, &model, &tools, command, &AgentCancelToken::new())
            .await
            .unwrap();

        assert_eq!(outcome.content, "answer anyway");
        assert_eq!(*tools.0.lock().unwrap(), vec!["read_file"]);
        let state = store.0.lock().unwrap();
        let run = state.run_finished.as_ref().unwrap();
        assert_eq!(run.status, AgentRunStatus::Completed);
        assert_eq!(run.result.as_ref().unwrap()["limitReached"], "max_rounds");
    }

    #[tokio::test]
    async fn missing_and_restarted_tool_call_ids_are_accepted_and_answered() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![
                Ok(response(None, vec![call("", "read_file"), call("call_0", "read_file")])),
                Ok(response(None, vec![call("call_0", "read_file")])),
                Ok(response(Some("done"), vec![])),
            ],
        );
        AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap();

        let requests = model.requests.lock().unwrap();
        let sent: Vec<_> = requests[2]
            .messages
            .iter()
            .filter_map(|message| match message {
                AgentMessage::Assistant { tool_calls, .. } => Some(tool_calls.iter().map(|c| c.id.clone())),
                _ => None,
            })
            .flatten()
            .collect();
        let answered: Vec<_> = requests[2]
            .messages
            .iter()
            .filter_map(|message| match message {
                AgentMessage::ToolResult { tool_call_id, .. } => Some(tool_call_id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(sent, vec!["r1-0", "call_0", "r2-0"]);
        assert_eq!(answered, sent);
    }

    #[tokio::test]
    async fn tool_audit_begin_failure_finalizes_the_run() {
        let store = FakeStore::default();
        store.0.lock().unwrap().fail_begin_tool_call_once = true;
        let model = model(&store, vec![Ok(response(None, vec![call("call-1", "read_file")]))]);
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();

        assert_eq!(error.code, "agent.persistence_failed");
        let state = store.0.lock().unwrap();
        assert_eq!(state.run_finished.as_ref().unwrap().status, AgentRunStatus::Failed);
    }

    #[tokio::test]
    async fn tool_output_is_bounded_only_when_the_run_asks_for_it() {
        struct BigTool;

        #[async_trait]
        impl AgentToolExecutor for BigTool {
            fn definitions(&self) -> Vec<AgentToolDefinition> {
                FakeTools::default().definitions()
            }

            fn audit_arguments(&self, _call: &AgentToolCall) -> Value {
                json!({})
            }

            async fn execute(&self, _call: &AgentToolCall) -> AgentToolExecution {
                AgentToolExecution::succeeded("x\n".repeat(20 * 1024), json!({}))
            }
        }

        async fn tool_result_len(limit: Option<usize>) -> usize {
            let store = FakeStore::default();
            let model = model(
                &store,
                vec![
                    Ok(response(None, vec![call("call-1", "read_file")])),
                    Ok(response(Some("done"), vec![])),
                ],
            );
            let mut command = command();
            command.limits.tool_output_bytes = limit;
            AgentService::run(&store, &model, &BigTool, command, &AgentCancelToken::new())
                .await
                .unwrap();
            let requests = model.requests.lock().unwrap();
            let Some(AgentMessage::ToolResult { content, .. }) = requests[1].messages.last() else {
                panic!("the tool result must close the history");
            };
            content.len()
        }

        let limit = 8 * 1024;
        assert!(tool_result_len(Some(limit)).await <= limit);
        assert_eq!(tool_result_len(None).await, 40 * 1024);
    }

    #[test]
    fn bounded_output_is_valid_json_within_the_limit() {
        let escaped = "\"\u{1}".repeat(5_000);
        let bounded = bound_tool_output(escaped, Some(8 * 1024));
        assert!(bounded.len() <= 8 * 1024);
        let parsed: Value = serde_json::from_str(&bounded).unwrap();
        assert_eq!(parsed["truncated"], true);
        assert_eq!(bound_tool_output("short".into(), Some(8 * 1024)), "short");
    }

    #[tokio::test]
    async fn enforces_round_limit_and_rejects_empty_final_response() {
        let store = FakeStore::default();
        let round_limited_model = model(
            &store,
            vec![Ok(response(None, vec![call("call-1", "read_file")]))],
        );
        let mut round_limited_command = command();
        round_limited_command.limits.max_rounds = 1;
        let error = AgentService::run(
            &store,
            &round_limited_model,
            &FakeTools::default(),
            round_limited_command,
            &AgentCancelToken::new(),
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, "agent.max_rounds_exceeded");

        let store = FakeStore::default();
        let model = model(&store, vec![Ok(response(Some("  "), vec![]))]);
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();
        assert_eq!(error.code, "agent.invalid_response");
    }

    #[test]
    fn gemini_normalizes_local_ids_without_changing_wire_parts() {
        let parts = vec![
            json!({"functionCall":{"name":"find","args":{}},"thoughtSignature":"private"}),
            json!({"functionCall":{"name":"find","args":{},"id":"used"}}),
        ];
        let mut reply = response(None, vec![call("", "find"), call("used", "find")]);
        reply.reasoning = Some(ReasoningEcho::Gemini(parts.clone()));
        reply.normalize_tool_call_ids(2, &HashSet::from(["used".into()]));
        assert_eq!(reply.tool_calls[0].id, "r2-0");
        assert_eq!(reply.tool_calls[1].id, "r2-1");
        assert_eq!(reply.reasoning, Some(ReasoningEcho::Gemini(parts)));
        assert!(!format!("{reply:?}").contains("private"));
        assert!(!serde_json::to_string(&reply).unwrap().contains("private"));
    }

    #[test]
    fn normalized_ids_update_only_matching_replay_slots() {
        for (kind, field) in [("tool_use", "id"), ("function_call", "call_id")] {
            let mut item = json!({"type":kind,"id":"item","name":"find","opaque":"keep"});
            item[field] = json!("used");
            let mut items = vec![json!({"type":"text","id":"used"}), item.clone(), item];
            items[1][field] = json!("first");
            let mut reply = response(None, vec![call("first", "find"), call("used", "find")]);
            let echo = |v| if kind == "tool_use" { ReasoningEcho::Anthropic(v) } else { ReasoningEcho::Responses(v) };
            reply.reasoning = Some(echo(items.clone()));
            reply.normalize_tool_call_ids(2, &HashSet::from(["used".into()]));
            items[2][field] = json!("r2-1");
            assert_eq!(reply.reasoning, Some(echo(items)));
        }
    }

    #[tokio::test]
    async fn one_malformed_call_prevents_the_whole_batch_from_executing() {
        let store = FakeStore::default();
        let tools = FakeTools::default();
        let mut bad = call("b", "read_file");
        bad.arguments_json = "[]".into();
        let model = model(&store, vec![
            Ok(response(None, vec![call("a", "read_file"), bad])),
            Ok(response(Some("handled"), vec![])),
        ]);
        AgentService::run(&store, &model, &tools, command(), &AgentCancelToken::new()).await.unwrap();
        assert!(tools.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rejects_duplicate_tool_call_ids() {
        let store = FakeStore::default();
        let model = model(
            &store,
            vec![Ok(response(
                None,
                vec![call("call-1", "read_file"), call("call-1", "read_file")],
            ))],
        );
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &AgentCancelToken::new())
            .await
            .unwrap_err();
        assert_eq!(error.code, "agent.invalid_response");
        let state = store.0.lock().unwrap();
        assert!(state.calls_started.is_empty());
        assert!(state.calls_finished.is_empty());
    }

    fn model(
        store: &FakeStore,
        responses: Vec<Result<AgentModelResponse, AgentModelFailure>>,
    ) -> ScriptedModel {
        ScriptedModel {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
            store: store.clone(),
        }
    }

    fn response(content: Option<&str>, tool_calls: Vec<AgentToolCall>) -> AgentModelResponse {
        AgentModelResponse {
            content: content.map(str::to_string),
            tool_calls,
            model: "fake-model".into(),
            latency_ms: 1,
            usage: Some(TokenUsage {
                input_tokens: 2,
                output_tokens: 1,
                reasoning_tokens: 0,
                ..Default::default()
            }),
            provider_request_id: Some("request-1".into()),
            retry_count: 0,
            reasoning: None,
        }
    }

    fn failure(message: &str, retryable: bool) -> AgentModelFailure {
        AgentModelFailure::with_trace(
            ModelError::new(message, retryable),
            None,
            3,
            None,
            Some("request-failed".into()),
            2,
        )
    }

    #[derive(Default)]
    struct JsonValidatingTools(FakeTools);

    #[async_trait]
    impl AgentToolExecutor for JsonValidatingTools {
        fn definitions(&self) -> Vec<AgentToolDefinition> {
            self.0.definitions()
        }

        fn audit_arguments(&self, call: &AgentToolCall) -> Value {
            json!({"tool": call.name, "validJson": serde_json::from_str::<Value>(&call.arguments_json).is_ok()})
        }

        async fn execute(&self, call: &AgentToolCall) -> AgentToolExecution {
            if serde_json::from_str::<Value>(&call.arguments_json).is_err() {
                return AgentToolExecution::rejected(
                    "agent.invalid_arguments",
                    "tool arguments must be valid JSON",
                    json!({"validJson": false}),
                );
            }
            self.0.execute(call).await
        }
    }

    fn call(id: &str, name: &str) -> AgentToolCall {
        AgentToolCall {
            id: id.into(),
            name: name.into(),
            arguments_json: r#"{"path":"note.txt"}"#.into(),
        }
    }

    fn command() -> RunAgentCommand {
        RunAgentCommand {
            run_id: "run-1".into(),
            provider_id: "openai-compatible".into(),
            model: "fake-model".into(),
            run_kind: AgentRunKind::Workspace,
            system_prompt: "Use tools when needed.".into(),
            user_prompt: "Read note.txt".into(),
            temperature: 0.1,
            limits: AgentLimits::default(),
        }
    }

    #[tokio::test]
    async fn run_lands_interrupted_when_cancelled_before_round() {
        let store = FakeStore::default();
        // An empty scripted queue panics if the model is reached — a
        // cancelled run must never get that far.
        let model = ScriptedModel {
            responses: Mutex::new(VecDeque::new()),
            requests: Mutex::new(Vec::new()),
            store: store.clone(),
        };
        let cancel = AgentCancelToken::new();
        cancel.cancel();
        let error = AgentService::run(&store, &model, &FakeTools::default(), command(), &cancel)
            .await
            .unwrap_err();
        assert_eq!(error.code, "agent.run_cancelled");
        assert!(error.retryable);
        let state = store.0.lock().unwrap();
        assert!(state.run_started);
        let finish = state.run_finished.as_ref().expect("run must land a terminal row");
        assert_eq!(finish.status, AgentRunStatus::Interrupted);
        assert!(
            model.requests.lock().unwrap().is_empty(),
            "cancelled run must not reach the model"
        );
    }

    struct DropFlag<'a>(&'a std::sync::atomic::AtomicBool);

    impl Drop for DropFlag<'_> {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[derive(Default)]
    struct PendingModel {
        requests: std::sync::atomic::AtomicUsize,
        dropped: std::sync::atomic::AtomicBool,
    }

    #[async_trait]
    impl AgentModel for PendingModel {
        async fn respond(
            &self,
            _request: AgentModelRequest,
        ) -> Result<AgentModelResponse, AgentModelFailure> {
            if self.requests.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                return Ok(response(None, vec![call("call-1", "read_file")]));
            }
            let _drop = DropFlag(&self.dropped);
            std::future::pending().await
        }
    }

    #[derive(Default)]
    struct WakeFlag(std::sync::atomic::AtomicBool);

    impl std::task::Wake for WakeFlag {
        fn wake(self: Arc<Self>) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn cancellation_wakes_run_and_drops_pending_model_with_existing_trace() {
        use std::future::Future;
        use std::sync::atomic::Ordering::SeqCst;

        let store = FakeStore::default();
        let model = PendingModel::default();
        let tools = FakeTools::default();
        let cancel = AgentCancelToken::new();
        let mut run = Box::pin(AgentService::run(&store, &model, &tools, command(), &cancel));
        let wake = Arc::new(WakeFlag::default());
        let waker = std::task::Waker::from(wake.clone());
        let mut context = std::task::Context::from_waker(&waker);
        assert!(run.as_mut().poll(&mut context).is_pending());
        assert_eq!(model.requests.load(SeqCst), 2);
        assert!(!model.dropped.load(SeqCst));

        cancel.clone().cancel();
        assert!(wake.0.load(SeqCst), "cancellation must wake model I/O");
        let std::task::Poll::Ready(result) = run.as_mut().poll(&mut context) else {
            panic!("cancelled run must terminate without another model reply");
        };
        assert_eq!(result.unwrap_err().code, "agent.run_cancelled");
        assert!(model.dropped.load(SeqCst));
        let state = store.0.lock().unwrap();
        let finish = state.run_finished.as_ref().unwrap();
        assert_eq!(finish.status, AgentRunStatus::Interrupted);
        assert_eq!(finish.rounds, 2);
        assert_eq!(finish.tool_call_count, 1);
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Succeeded);
        let trace = finish.result.as_ref().unwrap();
        assert_eq!(trace["hasContent"], false);
        assert_eq!(trace["actualModel"], "fake-model");
        assert_eq!(trace["latencyMs"], 1);
        assert_eq!(trace["usage"]["inputTokens"], 2);
        assert_eq!(trace["providerRequestId"], "request-1");
    }

    struct CancelThenReplyModel {
        cancel: AgentCancelToken,
        fail: bool,
    }

    #[async_trait]
    impl AgentModel for CancelThenReplyModel {
        async fn respond(
            &self,
            _request: AgentModelRequest,
        ) -> Result<AgentModelResponse, AgentModelFailure> {
            self.cancel.cancel();
            if self.fail {
                Err(failure("provider timeout", true))
            } else {
                Ok(response(Some("must not succeed"), vec![]))
            }
        }
    }

    #[tokio::test]
    async fn cancel_then_final_reply_or_failure_remains_interrupted_with_real_trace() {
        for fail in [false, true] {
            let store = FakeStore::default();
            let cancel = AgentCancelToken::new();
            let model = CancelThenReplyModel {
                cancel: cancel.clone(),
                fail,
            };
            let tools = FakeTools::default();
            let error = AgentService::run(&store, &model, &tools, command(), &cancel)
                .await
                .unwrap_err();
            assert_eq!(error.code, "agent.run_cancelled");
            let state = store.0.lock().unwrap();
            let finish = state.run_finished.as_ref().unwrap();
            assert_eq!(finish.status, AgentRunStatus::Interrupted);
            assert!(state.calls_started.is_empty());
            let trace = finish.result.as_ref().unwrap();
            assert_eq!(trace["hasContent"], false);
            assert!(trace.get("content").is_none());
            assert_eq!(trace["latencyMs"], if fail { 3 } else { 1 });
            assert_eq!(trace["retryCount"], if fail { 2 } else { 0 });
            assert_eq!(
                trace["providerRequestId"],
                if fail { "request-failed" } else { "request-1" }
            );
        }
    }

    #[derive(Default)]
    struct PendingWriteTool {
        release: std::sync::atomic::AtomicBool,
        dropped: std::sync::atomic::AtomicBool,
        executions: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl AgentToolExecutor for PendingWriteTool {
        fn definitions(&self) -> Vec<AgentToolDefinition> {
            vec![]
        }

        fn audit_arguments(&self, _call: &AgentToolCall) -> Value {
            json!({"write": true})
        }

        async fn execute(&self, _call: &AgentToolCall) -> AgentToolExecution {
            use std::sync::atomic::Ordering::SeqCst;
            self.executions.fetch_add(1, SeqCst);
            let _drop = DropFlag(&self.dropped);
            std::future::poll_fn(|_| {
                if self.release.load(SeqCst) {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            }).await;
            AgentToolExecution::succeeded("written", json!({"written": true}))
        }
    }

    #[tokio::test]
    async fn cancellation_during_write_waits_for_tool_audit_without_replay() {
        use std::future::Future;
        use std::sync::atomic::Ordering::SeqCst;

        let store = FakeStore::default();
        let model = model(&store, vec![Ok(response(None, vec![call("write-1", "write_file")]))]);
        let tools = PendingWriteTool::default();
        let cancel = AgentCancelToken::new();
        let mut command = command();
        command.limits.max_rounds = 1;
        let mut run = Box::pin(AgentService::run(&store, &model, &tools, command, &cancel));
        let waker = std::task::Waker::from(Arc::new(WakeFlag::default()));
        let mut context = std::task::Context::from_waker(&waker);
        assert!(run.as_mut().poll(&mut context).is_pending());
        cancel.cancel();
        assert!(run.as_mut().poll(&mut context).is_pending());
        assert!(!tools.dropped.load(SeqCst));
        assert!(store.0.lock().unwrap().calls_finished.is_empty());

        tools.release.store(true, SeqCst);
        let std::task::Poll::Ready(result) = run.as_mut().poll(&mut context) else {
            panic!("run must terminate after the write finishes");
        };
        assert_eq!(result.unwrap_err().code, "agent.run_cancelled");
        assert_eq!(tools.executions.load(SeqCst), 1);
        assert_eq!(model.requests.lock().unwrap().len(), 1);
        let state = store.0.lock().unwrap();
        assert_eq!(state.calls_finished.len(), 1);
        assert_eq!(state.calls_finished[0].status, AgentToolStatus::Succeeded);
        assert_eq!(state.calls_finished[0].result["written"], true);
        assert_eq!(state.run_finished.as_ref().unwrap().status, AgentRunStatus::Interrupted);
    }
}
