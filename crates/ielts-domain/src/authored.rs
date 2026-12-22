//! The paper a learner writes: the one format the editor saves, the AI import
//! produces and the compiler turns into an exam page payload.
//!
//! Question numbers are never stored. They follow from `start_number`, the
//! order of the groups and each question's `points`.
//!
//! Text fields hold plain text with a small inline markup: `**bold**`,
//! `*italic*`, and `[[<question id>]]` for that question's blank.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const AUTHORED_SCHEMA_VERSION: u32 = 1;
/// Every asset id made from an authored paper starts with this.
pub const AUTHORED_ASSET_PREFIX: &str = "user-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthoredActivity {
    Reading,
    Listening,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuthoredPaper {
    pub schema_version: u32,
    pub activity: AuthoredActivity,
    pub title: String,
    /// Reading only: P1, P2 or P3.
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default = "one")]
    pub start_number: u32,
    /// Reading only.
    #[serde(default)]
    pub passage: Option<Passage>,
    /// Listening only. One recording for the whole paper.
    #[serde(default)]
    pub audio: Option<PaperAudio>,
    #[serde(default)]
    pub groups: Vec<TaskGroup>,
    /// Pictures by id, as `data:image/(png|jpeg|webp);base64,...`.
    #[serde(default)]
    pub images: BTreeMap<String, String>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Passage {
    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Paragraph {
    /// A, B, C... when the paper letters its paragraphs.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub image_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaperAudio {
    /// `<sha256>.<mp3|m4a|wav>` in the app's authored audio folder.
    pub file: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    SingleChoice,
    MultipleChoice,
    TrueFalseNotGiven,
    YesNoNotGiven,
    MatchingInformation,
    MatchingHeadings,
    MatchingFeatures,
    MatchingSentenceEndings,
    Classification,
    SentenceCompletion,
    SummaryCompletion,
    NoteCompletion,
    TableCompletion,
    FormCompletion,
    FlowchartCompletion,
    DiagramLabelCompletion,
    PlanMapLabelCompletion,
    ShortAnswer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TaskGroup {
    pub id: String,
    /// Listening part, 1 to 4. Always 1 in reading.
    #[serde(default = "one")]
    pub section: u32,
    pub task_type: TaskType,
    /// One paragraph per line.
    #[serde(default)]
    pub instructions: String,
    /// What the questions sit in: notes, a summary, a table, a map. Blanks are
    /// `[[id]]` inside its text.
    #[serde(default)]
    pub content: Vec<Block>,
    /// The bank every question of the group chooses from (matching, or a
    /// summary with a word list). Empty when questions have their own options.
    #[serde(default)]
    pub options: Vec<PaperOption>,
    #[serde(default)]
    pub allow_reuse: bool,
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Block {
    Text { text: String },
    Heading { text: String },
    List { items: Vec<String> },
    /// Rows of cells; `header` says the first row is one.
    Table { rows: Vec<Vec<String>>, header: bool },
    Flow { steps: Vec<String> },
    Image { image_id: String, alt: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaperOption {
    /// A, B... or i, ii... Unique within its list.
    pub label: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Question {
    pub id: String,
    /// Empty when the question is only a blank inside `content`.
    #[serde(default)]
    pub prompt: String,
    /// Its own choices (single and multiple choice).
    #[serde(default)]
    pub options: Vec<PaperOption>,
    /// How many question numbers it takes. Above 1 only for multiple choice:
    /// "choose TWO" is one question of 2 points.
    #[serde(default = "one")]
    pub points: u32,
    /// Empty: not answered yet, so the paper cannot be published.
    /// Multiple choice: the `points` correct labels. Everything else: the
    /// accepted alternatives; a choice names one label, TFNG/YNNG the words
    /// TRUE, FALSE, YES, NO, NOT GIVEN.
    #[serde(default)]
    pub answer: Vec<String>,
}

/// One reason a paper cannot be published. `path` points at the field, for
/// example `groups.0.questions.2.answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperProblem {
    /// Stable, for example `answer_missing`; the UI words it.
    pub code: String,
    pub path: String,
}
