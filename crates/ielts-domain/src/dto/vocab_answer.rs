use serde::{Deserialize, Serialize};

#[cfg(feature = "ts-export")]
use ts_rs::TS;

/// One vocabulary answer, sent for every answer of a review session. The first
/// answer of a round (no `cycle_type`) schedules the word; retest answers only
/// reach the log.
///
/// Grades: 0 forgot, 1 vague, 2 good, 3 easy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct RecordVocabAnswerCommand {
    /// Client request UUID; replaying the same payload under it is a no-op.
    pub request_id: String,
    pub item_id: String,
    /// `None` is the global scope.
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The learner's self-rating.
    pub recognition: u8,
    /// The final grade of this answer.
    pub grade: u8,
    #[serde(default)]
    pub spelling_answer: Option<String>,
    pub spelling_misses: u32,
    pub skipped: bool,
    /// The retest this answer belongs to: `normal` or `easy_verification`; none
    /// for the first answer of a round.
    #[serde(default)]
    pub cycle_type: Option<String>,
    pub intra_cycles: u32,
    /// When the learner answered (RFC3339). Queued answers drained after a
    /// restart carry their original time; the server falls back to now when it
    /// is missing, unparseable, in the future or older than 30 days.
    #[serde(default)]
    pub answered_at: Option<String>,
    /// Set by clients before the upgrade when this answer completed the word.
    /// It then schedules by the first of `intra_grades`.
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Grades of the whole in-session loop of a pre-upgrade client; the first
    /// one is the grade that schedules the word.
    #[serde(default)]
    pub intra_grades: Option<Vec<u8>>,
}

/// A stored vocabulary answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct VocabAnswerRecord {
    pub id: String,
    pub item_id: String,
    pub list_id: Option<String>,
    pub session_id: Option<String>,
    pub answered_at: String,
    pub recognition: u8,
    pub grade: u8,
    pub spelling_answer: Option<String>,
    pub spelling_misses: u32,
    pub skipped: bool,
    pub cycle_type: Option<String>,
    pub intra_cycles: u32,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// One practice answer outside the SM-2 review flow. `practice_mode` is one of
/// `dictation`, `recall`, `listen_choice`, `word_choice`. Choices carry the
/// selected word ID for grading and its text for history. Old outboxes only
/// have the text and still use spelling matching.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordVocabDictationAnswerCommand {
    pub request_id: String,
    pub item_id: String,
    pub session_id: String,
    /// Study list or book unit; `None` is no list.
    #[serde(default)]
    pub list_id: Option<String>,
    #[serde(default = "default_practice_mode")]
    pub practice_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_item_id: Option<String>,
    #[serde(default)]
    pub spelling_answer: Option<String>,
    pub skipped: bool,
    #[serde(default)]
    pub answered_at: Option<String>,
}

fn default_practice_mode() -> String {
    "dictation".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordVocabDictationAnswerResult {
    pub answer_id: String,
    pub correct: Option<bool>,
}

/// An open dictation mistake; see `list_vocab_dictation_mistakes`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationMistake {
    pub item_id: String,
    /// All-time misses.
    pub wrong_count: u32,
    /// The misspelling of the latest miss.
    pub last_wrong_answer: Option<String>,
    /// RFC3339 time of the latest miss.
    pub last_wrong_at: String,
    pub list_id: Option<String>,
    pub practice_mode: Option<String>,
}
