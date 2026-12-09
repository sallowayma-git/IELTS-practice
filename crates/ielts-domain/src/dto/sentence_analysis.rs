use serde::{Deserialize, Serialize};

#[cfg(feature = "ts-export")]
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(TS), ts(export))]
pub struct SentenceAnalysisNode {
    pub id: String,
    pub parent: Option<String>,
    /// Half-open offsets in UTF-16 code units.
    pub start: u32,
    pub end: u32,
    pub role: String,
    pub form: String,
    pub tags: Vec<String>,
    pub zh: String,
    pub rel: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(TS), ts(export))]
pub struct SentenceAnalysis {
    pub text_hash: String,
    #[serde(default)]
    pub skeleton: String,
    pub gist: String,
    pub nodes: Vec<SentenceAnalysisNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(TS), ts(export))]
pub struct SentenceAnalysisHit {
    pub sentence_id: String,
    pub text: String,
    pub analysis: Option<SentenceAnalysis>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(TS), ts(export))]
pub struct SentenceAnalysisLookup {
    pub hits: Vec<SentenceAnalysisHit>,
    pub miss: bool,
    pub snapped_text: String,
}
