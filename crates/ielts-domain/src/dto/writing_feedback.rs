use serde::{Deserialize, Serialize};

#[cfg(feature = "ts-export")]
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum Criterion {
    Task,
    Coherence,
    Lexical,
    Grammar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum WritingIssueKind {
    Article,
    SubjectVerbAgreement,
    Tense,
    Plural,
    CommaSplice,
    WordForm,
    Punctuation,
    SentenceStructure,
    Collocation,
    Spelling,
    Register,
    WordChoice,
    Referencing,
    Linking,
    TopicSentence,
    Paragraphing,
    PositionClarity,
    Development,
    Relevance,
    Overview,
    DataAccuracy,
    Other,
}

impl WritingIssueKind {
    pub fn criterion(self) -> Option<Criterion> {
        use WritingIssueKind::*;

        match self {
            Article | SubjectVerbAgreement | Tense | Plural | CommaSplice | WordForm
            | Punctuation | SentenceStructure => Some(Criterion::Grammar),
            Collocation | Spelling | Register | WordChoice => Some(Criterion::Lexical),
            Referencing | Linking | TopicSentence | Paragraphing => Some(Criterion::Coherence),
            PositionClarity | Development | Relevance | Overview | DataAccuracy => {
                Some(Criterion::Task)
            }
            Other => None,
        }
    }

    /// Interpret a legacy sentence kind when explicitly requested by a reader.
    pub fn from_legacy_kind(kind: &str) -> Option<Self> {
        match kind {
            "grammar" | "sentence_structure" => Some(Self::SentenceStructure),
            "word_choice" => Some(Self::WordChoice),
            "coherence" => Some(Self::Linking),
            "spelling" => Some(Self::Spelling),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum AnnotationPolarity {
    Good,
    Issue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum IssueSeverity {
    Error,
    Better,
}

/// An annotation over the half-open UTF-16 range `start..end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct WritingAnnotation {
    pub id: u32,
    pub quote: String,
    pub start: u32,
    pub end: u32,
    pub polarity: AnnotationPolarity,
    pub kind: WritingIssueKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub severity: Option<IssueSeverity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub fix: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct CriterionAdvice {
    pub task: Vec<String>,
    pub coherence: Vec<String>,
    pub lexical: Vec<String>,
    pub grammar: Vec<String>,
}

impl CriterionAdvice {
    pub(super) fn is_empty(&self) -> bool {
        self.task.is_empty()
            && self.coherence.is_empty()
            && self.lexical.is_empty()
            && self.grammar.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct WritingLexicalV1 {
    pub synonyms: Vec<SynonymEntry>,
    pub upgrades: Vec<UpgradeEntry>,
    pub topics: Vec<TopicGroup>,
    pub source: LexicalSource,
}

/// A synonym suggestion at the half-open UTF-16 range `start..end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct SynonymEntry {
    pub term: String,
    pub start: u32,
    pub end: u32,
    pub pos: String,
    pub gloss: String,
    pub alternatives: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub origin: Option<ChunkOrigin>,
}

/// An upgrade suggestion at the half-open UTF-16 range `start..end`.
/// When present, `sentence_start` is the sentence's UTF-16 offset in the essay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct UpgradeEntry {
    pub source: String,
    pub start: u32,
    pub end: u32,
    pub target: String,
    pub sentence: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub sentence_start: Option<u32>,
    pub example: String,
    pub reason: String,
    pub collocations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct TopicGroup {
    pub key: String,
    pub label_zh: String,
    pub label_en: String,
    pub chunks: Vec<TopicChunk>,
}

/// When present, `used` is a half-open UTF-16 range in the essay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct TopicChunk {
    pub text: String,
    pub gloss: String,
    pub example: String,
    pub example_zh: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub used: Option<(u32, u32)>,
    pub origin: ChunkOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum LexicalSource {
    Ai,
    BankOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub enum ChunkOrigin {
    Bank,
    Ai,
}
