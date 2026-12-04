use serde::{Deserialize, Serialize};

use crate::Activity;

pub const PRACTICE_LIBRARY_MAX_QUERY_CHARS: usize = 256;
pub const PRACTICE_LIBRARY_MAX_HITS: u32 = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SearchPracticeLibraryQuery {
    pub query: Option<String>,
    pub activity: Option<Activity>,
    pub asset_id: Option<String>,
    pub question_id: Option<String>,
    pub exclude_asset_id: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeLibrarySearchResult {
    pub hits: Vec<PracticeLibraryHit>,
    pub coverage: Vec<PracticeLibraryCoverage>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeLibraryCoverage {
    pub activity: Activity,
    /// Registered materials inside the requested scope.
    pub materials: usize,
    /// Materials from which verified exercise text could be extracted.
    pub searchable_materials: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PracticeLibraryEvidenceKind {
    Title,
    Passage,
    Question,
    QuestionGroup,
    WritingPrompt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeLibraryHit {
    pub activity: Activity,
    pub asset_id: String,
    pub title: String,
    pub kind: PracticeLibraryEvidenceKind,
    pub locator: String,
    pub excerpt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_id: Option<String>,
    pub revision: String,
}
