use async_trait::async_trait;
use ielts_db::{
    AppendCoachMessageCommand, CoachMessage, EvaluationEvent, EvaluationProgress,
    EvaluationRunResult, PreparedEvaluation, ProviderError, RecordCoachFailureCommand,
    StartEvaluationCommand, WritingReviewFailure,
};
use ielts_domain::domain::EvaluationStage;
use ielts_domain::dto::{WritingDiagnosisV4, WritingFeedbackV4, WritingLexicalV1, WritingScoreV4};
use ielts_domain::{
    EmbeddingRequest, EmbeddingResponse, PracticeLibrarySearchResult, ReadingSimilarPracticeResult,
    SearchPracticeLibraryQuery,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ApplicationError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Sent after the text, in user turns only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ChatImage>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatImage {
    /// Names the image for the model, such as "Page 3".
    pub label: String,
    pub media_type: String,
    /// Base64, without a data-URL prefix.
    pub data: String,
}

/// Never prints the image itself.
impl std::fmt::Debug for ChatImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatImage")
            .field("label", &self.label)
            .field("media_type", &self.media_type)
            .field("data_bytes", &self.data.len())
            .finish()
    }
}

impl ChatMessage {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            images: Vec::new(),
        }
    }

    pub fn with_images(mut self, images: Vec<ChatImage>) -> Self {
        self.images = images;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionRequest {
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    /// Stable routing key for provider-side prompt caching, set by the caller
    /// (see `prompt_cache_key`). The gateway sends it only to endpoints that
    /// document a routing parameter for it; everywhere else it is ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_key: Option<String>,
}

/// Provider-reported token counts. `output_tokens` is the provider's completion
/// total, which already INCLUDES hidden reasoning; `reasoning_tokens` is that
/// reasoning share when the provider reports it separately
/// (`completion_tokens_details.reasoning_tokens`), otherwise 0. Counts only:
/// reasoning text is never part of this structure.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reasoning_tokens: u64,
    /// The part of `input_tokens` the provider served from its prompt cache,
    /// when it reports one (0 otherwise). Counts only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cached_input_tokens: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionResponse {
    pub content: String,
    pub model: String,
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_request_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelError {
    pub message: String,
    pub retryable: bool,
    /// True when the provider stopped at the output ceiling (`finish_reason`
    /// `length` / `max_tokens`). The reply is cut off, so a JSON caller cannot
    /// use it; the gateway never retries it with a larger ceiling.
    pub truncated: bool,
    /// True when the provider rejected the prompt for exceeding its context window.
    pub context_exceeded: bool,
    /// HTTP status of a provider error response, when there was one.
    pub status: Option<u16>,
    /// Coarse failure class for the usage ledger (`http_4xx`, `http_5xx`,
    /// `timeout`, `transport`, `stream_error`, `invalid_response`, `truncated`,
    /// `context_exceeded`, `provider_error`, `interrupted`). Never carries provider text.
    pub class: &'static str,
    pub recovery: Option<ielts_domain::ErrorEnvelope>,
}

impl ModelError {
    pub fn new(message: impl Into<String>, retryable: bool) -> Self {
        Self::classed(message, retryable, "provider_error")
    }

    /// A failure with a ledger class and no HTTP status.
    pub fn classed(message: impl Into<String>, retryable: bool, class: &'static str) -> Self {
        Self {
            message: message.into(),
            retryable,
            truncated: false,
            context_exceeded: false,
            status: None,
            class,
            recovery: None,
        }
    }

    /// A non-success HTTP status from the provider.
    pub fn http_status(message: impl Into<String>, retryable: bool, status: u16) -> Self {
        let class = if status >= 500 { "http_5xx" } else { "http_4xx" };
        Self { status: Some(status), ..Self::classed(message, retryable, class) }
    }

    pub fn recoverable_with_api_key(error: ielts_domain::ErrorEnvelope, status: Option<u16>) -> Self {
        Self {
            status,
            recovery: Some(error.clone()),
            ..Self::classed(error.message, error.retryable, "subscription")
        }
    }

    /// The typed error for a reply cut off at its output ceiling.
    pub fn output_truncated() -> Self {
        Self {
            truncated: true,
            ..Self::classed("model output truncated at max_tokens", false, "truncated")
        }
    }

    /// A provider's own context-length rejection (HTTP 400 with its message).
    pub fn provider_context_exceeded(message: impl Into<String>, status: u16) -> Self {
        Self {
            context_exceeded: true,
            status: Some(status),
            ..Self::classed(message, false, "context_exceeded")
        }
    }
}

/// Standalone calls with identical system prefixes can share cache routing.
pub fn prompt_cache_key(purpose: &str, stable_prefix: &str) -> String {
    routing_key(purpose, stable_prefix)
}

/// Share the opaque key format, leaving the choice of routing scope to the caller.
pub(crate) fn routing_key(purpose: &str, scope: &str) -> String {
    let digest = Sha256::digest(scope.as_bytes());
    let hex: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("{purpose}-{hex}")
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ModelError {}

impl From<ModelError> for ProviderError {
    fn from(error: ModelError) -> Self {
        Self {
            message: error.message,
            retryable: error.retryable,
            recovery: error.recovery,
        }
    }
}

#[async_trait]
pub trait LanguageModel: Send + Sync {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, ModelError>;

    /// Give this completion at least `minimum` time to receive the full response.
    /// Transports that support an override retain any longer configured timeout.
    async fn complete_with_minimum_timeout(
        &self,
        request: CompletionRequest,
        _minimum: std::time::Duration,
    ) -> Result<CompletionResponse, ModelError> {
        self.complete(request).await
    }

    /// Report arriving model output without exposing its contents. Models
    /// that answer in one piece may complete without reporting activity.
    async fn complete_with_activity(
        &self,
        request: CompletionRequest,
        minimum: std::time::Duration,
        _on_activity: &mut (dyn FnMut() + Send),
    ) -> Result<CompletionResponse, ModelError> {
        if minimum.is_zero() {
            self.complete(request).await
        } else {
            self.complete_with_minimum_timeout(request, minimum).await
        }
    }

    fn identity(&self) -> (&str, &str) { ("unknown", "unknown") }

    /// Optional tool transport; the existing completion path remains available.
    fn evidence_agent(&self) -> Option<&dyn crate::AgentModel> { None }

    async fn complete_with_trace(&self, request: CompletionRequest) -> Result<(CompletionResponse, u32), crate::AgentModelFailure> {
        self.complete(request).await.map(|response| (response, 0)).map_err(Into::into)
    }

    /// Same result as [`complete_with_trace`], while forwarding the raw content
    /// deltas of the reply as they arrive. A model that cannot stream ignores
    /// `on_delta` and answers as `complete_with_trace` does.
    async fn complete_with_trace_streaming(
        &self,
        request: CompletionRequest,
        on_delta: &mut (dyn for<'a> FnMut(&'a str) + Send),
    ) -> Result<(CompletionResponse, u32), crate::AgentModelFailure> {
        let _ = on_delta;
        self.complete_with_trace(request).await
    }

    /// M5-04: request an embedding batch through the Rust Model Gateway.
    ///
    /// The default implementation returns a non-retryable `embedding_not_supported`
    /// error. This keeps embedding opt-in: a provider only advertises
    /// `model.embed.batch` once the M5-11 eval gate proves lexical retrieval is
    /// insufficient — the plan forbids defaulting to vectorization. Implementors
    /// that have a real embedding endpoint override this with a provider call.
    async fn embed(&self, _request: EmbeddingRequest) -> Result<EmbeddingResponse, ModelError> {
        Err(ModelError::new("embedding_not_supported: this provider does not expose an embedding endpoint", false))
    }
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: EvaluationEvent);
}

pub trait WritingEvaluationStore: Send + Sync {
    fn prepare(
        &self,
        command: &StartEvaluationCommand,
        provider_id: &str,
        model: &str,
    ) -> Result<PreparedEvaluation, ApplicationError>;

    fn list_events(
        &self,
        evaluation_id: &str,
        after_sequence: u32,
    ) -> Result<Vec<EvaluationEvent>, ApplicationError>;

    fn record_progress(
        &self,
        evaluation_id: &str,
        stage: EvaluationStage,
        progress: &EvaluationProgress,
    ) -> Result<Option<EvaluationEvent>, ApplicationError>;

    fn finish(
        &self,
        prepared: &PreparedEvaluation,
        score: Result<WritingScoreV4, ProviderError>,
        diagnosis: Option<WritingDiagnosisV4>,
        feedback: Option<WritingFeedbackV4>,
        review_error: Option<WritingReviewFailure>,
        lexical: Option<Result<WritingLexicalV1, ProviderError>>,
    ) -> Result<EvaluationRunResult, ApplicationError>;

    fn request_cancel(&self, evaluation_id: &str) -> Result<bool, ApplicationError>;

    /// Only the original, still running session may start another model call.
    fn can_continue(&self, prepared: &PreparedEvaluation) -> Result<bool, ApplicationError>;
}

#[async_trait]
pub trait PracticeLibrarySearch: Send + Sync {
    async fn search_practice_library(
        &self,
        query: SearchPracticeLibraryQuery,
    ) -> Result<PracticeLibrarySearchResult, ApplicationError>;

    async fn reading_similar_practice(
        &self,
        asset_id: &str,
        revision: &str,
    ) -> Result<ReadingSimilarPracticeResult, ApplicationError>;
}

pub trait CoachStore: Send + Sync {
    fn supports_evidence_tools(&self) -> bool { false }
    fn practice_library(&self) -> Option<&dyn PracticeLibrarySearch> {
        None
    }
    fn begin_evidence_round(&self, _run: &str, _round: u32, _request: &Value, _budget: u32) -> Result<(), ApplicationError> {
        Err(ApplicationError::new("coach.trace_unavailable", "evidence trace unavailable", false))
    }
    fn finish_evidence_round(&self, _run: &str, _round: u32, _response: &Value, _error: Option<&Value>) -> Result<(), ApplicationError> {
        Err(ApplicationError::new("coach.trace_unavailable", "evidence trace unavailable", false))
    }
    fn begin_evidence_tool(&self, _call: &ielts_db::BeginAgentToolCallCommand) -> Result<(), ApplicationError> { Ok(()) }
    fn finish_evidence_tool(&self, _call: &ielts_db::FinishAgentToolCallCommand) -> Result<(), ApplicationError> { Ok(()) }
    fn begin_trace(&self, thread: &str, user_message: &str, request: &Value, provider: &str, model: &str, budget: u32) -> Result<String, ApplicationError>;
    fn complete_trace(&self, run: &str, thread: &str, answer: &str, payload: Value, response: &Value) -> Result<CoachMessage, ApplicationError>;
    fn fail_trace(&self, run: &str, error: &Value, response: Option<&Value>) -> Result<(), ApplicationError>;
    /// Counts this turn's memories as recalled in the run's trace. The default records nothing.
    fn record_turn_memories(&self, _run_id: &str, _memory_ids: &[String]) -> Result<(), ApplicationError> { Ok(()) }
    fn resolve_context(
        &self,
        thread_id: &str,
        selector: Option<&Value>,
    ) -> Result<ielts_db::ResolvedCoachContext, ApplicationError>;

    /// Newest completed automatic review (`review_set`) on the thread, if any.
    fn find_completed_review(
        &self,
        thread_id: &str,
    ) -> Result<Option<ielts_db::CoachRunResult>, ApplicationError>;

    fn append_message(
        &self,
        command: &AppendCoachMessageCommand,
    ) -> Result<CoachMessage, ApplicationError>;

    /// The newest `limit` completed user/assistant turns, chronological. Failure
    /// notes and unfinished rows do not count against the limit.
    fn load_history(
        &self,
        thread_id: &str,
        limit: u32,
    ) -> Result<Vec<CoachMessage>, ApplicationError>;

    fn complete_run(
        &self,
        thread_id: &str,
        content: &str,
        payload: Option<Value>,
    ) -> Result<CoachMessage, ApplicationError>;

    fn record_failure(&self, command: &RecordCoachFailureCommand) -> Result<(), ApplicationError>;

    /// The thread's learner profile, frozen on its first coach run and
    /// returned verbatim afterwards.
    fn learner_profile(
        &self,
        thread_id: &str,
        activity: ielts_domain::Activity,
    ) -> Result<ielts_db::LearnerProfileSnapshot, ApplicationError>;

    /// Question-type memories for the questions the learner is asking about this
    /// turn. Never frozen with the thread profile: the caller places them in the
    /// volatile final message. The default offers none.
    fn question_type_memories(
        &self,
        _thread_id: &str,
        _activity: ielts_domain::Activity,
        _question_ids: &[String],
    ) -> Result<Vec<ielts_db::ProfileStatement>, ApplicationError> {
        Ok(Vec::new())
    }

    /// The learner's weak/learning words found in `passage_text` (at most
    /// `limit`) and the passage topics. Volatile like question-type memories:
    /// never frozen with the thread profile. The default knows no vocabulary.
    fn passage_vocabulary(
        &self,
        _passage_text: &str,
        _limit: usize,
    ) -> Result<Option<ielts_db::vocab::PassageVocabulary>, ApplicationError> {
        Ok(None)
    }

    /// The learner's guidance for a prompt-customization point, from the active
    /// prompt profile. The default offers none.
    fn coach_name(&self) -> Result<Option<String>, ApplicationError> {
        Ok(None)
    }

    fn prompt_override(&self, _point_id: &str) -> Result<Option<String>, ApplicationError> {
        Ok(None)
    }

    /// Persist a long-term teaching preference the learner stated explicitly
    /// and clear the thread's frozen profile so the next turn re-freezes with it.
    fn remember_teaching_preference(
        &self,
        thread_id: &str,
        text: &str,
    ) -> Result<ielts_db::RememberedPreference, ApplicationError>;
}

#[cfg(test)]
mod tests {
    use super::prompt_cache_key;

    #[test]
    fn prompt_cache_key_is_stable_for_one_prefix_and_differs_across_prefixes() {
        let key = prompt_cache_key("dream-weekly", "system prompt");
        assert_eq!(key, prompt_cache_key("dream-weekly", "system prompt"));
        assert!(key.starts_with("dream-weekly-") && key.len() == "dream-weekly-".len() + 32);
        assert_ne!(key, prompt_cache_key("dream-weekly", "system prompt 2"));
        assert_ne!(key, prompt_cache_key("memory-candidate", "system prompt"));
    }
}
