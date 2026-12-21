use crate::{Activity, ErrorEnvelope};
use serde::{Deserialize, Serialize};

/// A completed exchange, without provider-specific or executable tool state.
#[derive(Clone)]
pub struct CompletedTurn {
    pub question: String,
    pub answer: String,
}

pub const HISTORY_TURNS: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct Reference {
    #[cfg_attr(
        feature = "ts-export",
        ts(type = "'attempt' | 'writing' | 'vocab' | 'thread' | 'memory' | 'journal' | 'suite'")
    )]
    pub kind: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "'reading' | 'listening' | 'writing' | 'vocabulary'"))]
    pub activity: Option<Activity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub asset_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ThreadSource {
    #[cfg_attr(feature = "ts-export", ts(type = "'reading' | 'listening' | 'writing' | 'vocabulary'"))]
    pub activity: Activity,
    pub label: String,
    #[serde(rename = "ref")]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub reference: Option<Reference>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ThreadSummary {
    pub id: String,
    pub title: String,
    #[cfg_attr(feature = "ts-export", ts(type = "'companion' | 'practice'"))]
    pub kind: &'static str,
    pub pinned: bool,
    pub preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub match_snippet: Option<String>,
    pub message_count: u32,
    pub last_message_at: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub source: Option<ThreadSource>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ToolStep {
    pub call_id: String,
    pub tool: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub summary: Option<String>,
    pub ok: bool,
}

#[derive(Clone, Serialize)]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct MemoryCard {
    pub id: String,
    pub text: String,
    #[cfg_attr(
        feature = "ts-export",
        ts(type = "'pending' | 'confirmed' | 'dismissed'")
    )]
    pub state: String,
}

/// One change Nina made to the schedule. `before` and `after` hold the task
/// fields that differ, under the checklist's own names, so undoing is
/// comparing the task with `after` and writing `before` back.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ScheduleEdit {
    pub task_id: String,
    #[cfg_attr(feature = "ts-export", ts(type = "'added' | 'changed' | 'abandoned'"))]
    pub kind: String,
    pub title: String,
    #[cfg_attr(feature = "ts-export", ts(type = "Record<string, unknown>"))]
    pub before: serde_json::Value,
    #[cfg_attr(feature = "ts-export", ts(type = "Record<string, unknown>"))]
    pub after: serde_json::Value,
    /// What the learner's undo did to this edit; absent until they undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "'undone' | 'skipped'"))]
    pub undo: Option<String>,
}

/// A change Nina made to the exam goal. `before` and `after` hold only the
/// fields that changed (`targetBand`, `examDate`); a field that was unset is
/// `null`. Undoing is comparing the profile with `after` and writing `before` back.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct GoalEdit {
    #[cfg_attr(feature = "ts-export", ts(type = "{ targetBand?: number | null; examDate?: string | null }"))]
    pub before: serde_json::Value,
    #[cfg_attr(feature = "ts-export", ts(type = "{ targetBand?: number | null; examDate?: string | null }"))]
    pub after: serde_json::Value,
    /// Set once the learner's undo has put `before` back; absent until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "'undone'"))]
    pub undo: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ConversationMessage {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub reference_labels: Option<Vec<String>>,
    pub id: String,
    pub thread_id: String,
    /// Latest attempt for this answer, including a retry of the same user message.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub client_request_id: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "'user' | 'assistant'"))]
    pub role: String,
    pub content: String,
    #[cfg_attr(
        feature = "ts-export",
        ts(type = "'completed' | 'failed' | 'cancelled'")
    )]
    pub status: String,
    pub sequence: u32,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub tool_trail: Option<Vec<ToolStep>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub citations: Option<Vec<Reference>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub memory_card: Option<MemoryCard>,
    /// Only on messages from before schedule edits: the tasks they added.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub task_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub schedule_edits: Option<Vec<ScheduleEdit>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub goal_edit: Option<GoalEdit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "ts-export",
        ts(optional, type = "'thumbs_up' | 'thumbs_down'")
    )]
    pub feedback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "{ code: string; message: string; retryable: boolean; context?: unknown; causeId?: string }"))]
    pub error: Option<ErrorEnvelope>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ThreadQuery {
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub query: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub filter: Option<ThreadFilter>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub cursor: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub limit: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ThreadPage {
    pub items: Vec<ThreadSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct ThreadDetail {
    pub thread: ThreadSummary,
    pub messages: Vec<ConversationMessage>,
    pub has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct SendResult {
    pub thread: ThreadSummary,
    pub user_message: ConversationMessage,
    pub assistant_message: ConversationMessage,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CompanionProfile {
    pub name: String,
    pub greeting: CompanionGreeting,
    pub suggestions: Vec<CompanionSuggestion>,
    pub ai_configured: bool,
}

/// What Nina opens with, as facts. The UI owns the words, so the language follows its locale.
/// `period` is morning, noon, afternoon or evening; `topic` is fresh, stuck, start, review or ask.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CompanionGreeting {
    pub period: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub nickname: Option<String>,
    pub topic: String,
}

/// A starter question by id; `days` fills the exam countdown one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CompanionSuggestion {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub days: Option<i32>,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CompanionReference {
    pub kind: String,
    pub label: String,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub id: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub text: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CompanionSendRequest {
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub references: Option<Vec<CompanionReference>>,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub thread_id: Option<String>,
    pub content: String,
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub retry_user_message_id: Option<String>,
    pub client_request_id: String,
}

#[derive(Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum CompanionEvent<'a> {
    Thread {
        thread: &'a ThreadSummary,
    },
    Delta {
        text: String,
    },
    ToolStart {
        #[serde(rename = "callId")]
        call_id: &'a str,
        tool: &'a str,
        label: &'static str,
    },
    ToolEnd {
        #[serde(rename = "callId")]
        call_id: &'a str,
        ok: bool,
        summary: &'a str,
    },
    Title {
        #[serde(rename = "threadId")]
        thread_id: &'a str,
        title: &'a str,
    },
    MemoryProposal {
        card: &'a MemoryCard,
    },
    /// Everything this answer has changed in the schedule so far.
    ScheduleEdits {
        edits: &'a [ScheduleEdit],
    },
    /// The exam goal this answer has just changed.
    GoalEdit {
        edit: &'a GoalEdit,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum ThreadFilter {
    All,
    Companion,
    Practice,
}

impl ThreadFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Companion => "companion",
            Self::Practice => "practice",
        }
    }
}
