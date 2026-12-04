use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingSimilarityStatus {
    Ready,
    Unavailable,
    Stale,
    NoMatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSimilarPracticeResult {
    pub asset_id: String,
    pub status: ReadingSimilarityStatus,
    pub recommendations: Vec<ReadingSimilarPractice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSimilarPractice {
    pub asset_id: String,
    pub title: String,
    pub revision: String,
    pub locator: String,
    pub excerpt: String,
    pub source_locator: String,
    pub source_excerpt: String,
    pub shared_terms: Vec<String>,
}
