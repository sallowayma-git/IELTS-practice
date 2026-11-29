use crate::{Activity, PracticeLink};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct DailyReview {
    pub version: u32,
    /// Main finding first, followed by at most one finding per other subject.
    pub findings: Vec<DailyFinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct DailyFinding {
    pub activity: Activity,
    pub route: DailyRoute,
    pub count: usize,
    pub focus_label: String,
    /// Points are public results; no answers, prompts, or essay text.
    pub points: Vec<DailyPoint>,
    pub next_step: Option<DailyNextStep>,
    pub review: Option<PracticeLink>,
    pub recovered: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum DailyRoute {
    Record,
    Structure,
    Previous,
    Today,
    Repeat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct DailyPoint {
    pub label: String,
    pub day: String,
    pub result: DailyResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum DailyResult {
    Questions {
        correct: f64,
        total: f64,
        unanswered: u32,
    },
    Band {
        value: f64,
    },
    Volume {
        value: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum DailyNextStep {
    QuestionType(String),
    WritingCriterion(String),
}
