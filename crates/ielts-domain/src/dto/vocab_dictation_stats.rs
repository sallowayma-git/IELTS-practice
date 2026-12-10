use serde::{Deserialize, Serialize};

/// Practice counters of one local day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationDay {
    /// Local day, `YYYY-MM-DD`.
    pub date: String,
    /// Words whose first-ever dictation answer is on this day.
    pub learned: u32,
    /// Words answered on this day that had been answered before it.
    pub reviewed: u32,
    pub answers: u32,
    pub correct: u32,
    /// Estimated practice time.
    pub minutes: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationTotals {
    /// Distinct words ever answered in dictation practice.
    pub learned: u32,
    pub minutes: u32,
    pub open_mistakes: u32,
    pub known: u32,
}

/// Reviews due on `date`; today's bucket includes overdue words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationDue {
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationModeStat {
    pub practice_mode: String,
    pub answers: u32,
    pub correct: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationStats {
    pub today: VocabDictationDay,
    pub totals: VocabDictationTotals,
    /// The last `days` local days, oldest first, zero-filled.
    pub daily: Vec<VocabDictationDay>,
    /// Today and the next three local days.
    pub due: Vec<VocabDictationDue>,
    pub by_mode: Vec<VocabDictationModeStat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationDateFacet {
    /// Local day of the latest miss, `YYYY-MM-DD`.
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationWrongCountFacet {
    pub wrong_count: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationModeFacet {
    pub practice_mode: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationListFacet {
    /// `None` is a miss outside any study list.
    pub list_id: Option<String>,
    pub count: u32,
}

/// Filter counts over the open dictation mistakes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabDictationMistakeFacets {
    /// Newest day first.
    pub dates: Vec<VocabDictationDateFacet>,
    /// Fewest misses first.
    pub wrong_counts: Vec<VocabDictationWrongCountFacet>,
    pub modes: Vec<VocabDictationModeFacet>,
    /// Largest first.
    pub lists: Vec<VocabDictationListFacet>,
}
