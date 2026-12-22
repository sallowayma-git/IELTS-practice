//! Turns an [`AuthoredPaper`] into the payload the frozen exam pages render and
//! the Rust graders score.
//!
//! Matching headings: the paragraph a heading question belongs to carries that
//! question's `[[id]]` in its text. The paragraph must have a label.

mod check;
mod html;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use ielts_domain::authored::{
    AuthoredActivity, AuthoredPaper, PaperOption, Question, TaskGroup, TaskType,
};

use crate::sqlite::{DbError, DbResult};

pub use check::problems;

/// How the questions of a task type are answered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Judgement(&'static [&'static str]),
    Single,
    Multiple,
    Headings,
    /// Chooses from the group's bank.
    Matching,
    /// A gap: typed, or chosen from the group's bank when it has one.
    Gap,
}

fn shape(task: TaskType) -> Shape {
    use TaskType::*;
    match task {
        TrueFalseNotGiven => Shape::Judgement(&["TRUE", "FALSE", "NOT GIVEN"]),
        YesNoNotGiven => Shape::Judgement(&["YES", "NO", "NOT GIVEN"]),
        SingleChoice => Shape::Single,
        MultipleChoice => Shape::Multiple,
        MatchingHeadings => Shape::Headings,
        MatchingInformation | MatchingFeatures | MatchingSentenceEndings | Classification => {
            Shape::Matching
        }
        SentenceCompletion | SummaryCompletion | NoteCompletion | TableCompletion
        | FormCompletion | FlowchartCompletion | DiagramLabelCompletion
        | PlanMapLabelCompletion | ShortAnswer => Shape::Gap,
    }
}

/// What a question is answered with. Publish checks and page generation both
/// ask [`control`], so they cannot disagree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    /// Radio buttons or checkboxes of its own.
    Choice,
    Text,
    Select,
    Drop,
    /// A row of the radio table shared with its neighbours.
    Table,
}

/// Whether the question has a blank, in the group content or in its own prompt.
fn is_blank(group: &TaskGroup, question: &Question) -> bool {
    group
        .content
        .iter()
        .flat_map(html::block_texts)
        .chain([question.prompt.as_str()])
        .flat_map(blanks)
        .any(|id| id == question.id)
}

fn control(activity: AuthoredActivity, group: &TaskGroup, question: &Question) -> Control {
    if !matches!(shape(group.task_type), Shape::Headings | Shape::Matching | Shape::Gap) {
        return Control::Choice;
    }
    if group.options.is_empty() {
        return Control::Text;
    }
    let blank = is_blank(group, question);
    if activity == AuthoredActivity::Listening {
        // The listening page has no drag and drop.
        return if blank { Control::Select } else { Control::Table };
    }
    if !blank && group.task_type == TaskType::MatchingInformation {
        Control::Table
    } else {
        Control::Drop
    }
}

/// The group's `kind` in the payload. `None`: the page cannot show this type.
fn kind(task: TaskType, activity: AuthoredActivity) -> Option<&'static str> {
    use TaskType::*;
    let listening = activity == AuthoredActivity::Listening;
    Some(match task {
        TrueFalseNotGiven | YesNoNotGiven | MatchingHeadings if listening => return None,
        MatchingInformation | MatchingFeatures | MatchingSentenceEndings | Classification
            if listening =>
        {
            "matching"
        }
        PlanMapLabelCompletion if listening => "map_labelling",
        SingleChoice => "single_choice",
        MultipleChoice => "multi_choice",
        TrueFalseNotGiven => "true_false_not_given",
        YesNoNotGiven => "yes_no_not_given",
        MatchingInformation => "matching_information",
        MatchingHeadings => "matching_headings",
        MatchingFeatures => "matching_features",
        MatchingSentenceEndings => "matching_sentence_endings",
        Classification => "classification",
        SentenceCompletion => "sentence_completion",
        SummaryCompletion => "summary_completion",
        NoteCompletion => "notes_completion",
        TableCompletion => "table_completion",
        FormCompletion => "form_completion",
        FlowchartCompletion => "flow_chart_completion",
        DiagramLabelCompletion | PlanMapLabelCompletion => "diagram_completion",
        ShortAnswer => "short_answer",
    })
}

fn choices<'a>(group: &'a TaskGroup, question: &'a Question) -> &'a [PaperOption] {
    if question.options.is_empty() {
        &group.options
    } else {
        &question.options
    }
}

/// The option an answer names, spelled as the paper spells it.
fn named_option<'a>(options: &'a [PaperOption], answer: &str) -> Option<&'a str> {
    options
        .iter()
        .map(|option| option.label.trim())
        .find(|label| label.eq_ignore_ascii_case(answer.trim()))
}

/// Question ids referenced as `[[id]]` in a piece of text.
fn blanks(text: &str) -> impl Iterator<Item = &str> {
    let mut segments: Vec<&str> = text.split("]]").collect();
    segments.pop();
    segments
        .into_iter()
        .filter_map(|segment| segment.rfind("[[").map(|at| &segment[at + 2..]))
}

/// First question number of every question, by question id.
fn numbering(paper: &AuthoredPaper) -> HashMap<&str, u32> {
    let mut next = paper.start_number;
    let mut numbers = HashMap::new();
    for question in paper.groups.iter().flat_map(|group| &group.questions) {
        numbers.insert(question.id.as_str(), next);
        next += question.points;
    }
    numbers
}

fn question_ids(first: u32, points: u32) -> Vec<String> {
    (first..first + points).map(|n| format!("q{n}")).collect()
}

/// The key entries of one question. A multiple-choice question spreads its
/// letters over its ids in the order the page assigns ticked boxes (sorted).
fn answers(group: &TaskGroup, question: &Question, ids: &[String]) -> Vec<(String, Value)> {
    let written = question
        .answer
        .iter()
        .map(|answer| answer.trim())
        .filter(|answer| !answer.is_empty());
    let value = match shape(group.task_type) {
        Shape::Multiple => {
            let mut labels: Vec<&str> = written
                .filter_map(|answer| named_option(choices(group, question), answer))
                .collect();
            labels.sort_unstable();
            labels.dedup();
            return ids
                .iter()
                .cloned()
                .zip(labels.into_iter().map(|label| json!(label)))
                .collect();
        }
        Shape::Judgement(_) => json!(written.map(str::to_ascii_uppercase).next()),
        Shape::Gap if group.options.is_empty() => {
            let accepted: Vec<&str> = written.collect();
            match accepted.as_slice() {
                [only] => json!(only),
                _ => json!(accepted),
            }
        }
        _ => {
            let options = choices(group, question);
            json!(written.filter_map(|answer| named_option(options, answer)).next())
        }
    };
    ids.iter().cloned().map(|id| (id, value.clone())).collect()
}

struct Compiled {
    groups: Vec<Value>,
    order: Vec<String>,
    key: Map<String, Value>,
    display: Map<String, Value>,
}

fn compile_groups(paper: &AuthoredPaper) -> Compiled {
    let page = html::Page::new(paper);
    let mut compiled = Compiled {
        groups: Vec::new(),
        order: Vec::new(),
        key: Map::new(),
        display: Map::new(),
    };
    for group in &paper.groups {
        // Checkbox alignment pools a whole payload group, so every
        // multiple-choice question gets a group of its own.
        let parts: Vec<&[Question]> = match shape(group.task_type) {
            Shape::Multiple => group.questions.chunks(1).collect(),
            _ => vec![group.questions.as_slice()],
        };
        for (index, questions) in parts.into_iter().enumerate() {
            push_group(&mut compiled, &page, group, questions, index == 0);
        }
    }
    compiled
}

fn push_group(
    compiled: &mut Compiled,
    page: &html::Page,
    group: &TaskGroup,
    questions: &[Question],
    with_intro: bool,
) {
    let mut ids = Vec::new();
    for question in questions {
        let own = question_ids(page.number(&question.id), question.points);
        for (id, value) in answers(group, question, &own) {
            compiled.key.insert(id, value);
        }
        ids.extend(own);
    }
    for id in &ids {
        compiled.display.insert(id.clone(), json!(id[1..]));
    }
    let lead = page.lead(group, &ids, with_intro);
    let body = page.body(group, questions, with_intro);
    let mut value = json!({
        "groupId": format!("group-{}", compiled.groups.len() + 1),
        "kind": kind(group.task_type, page.paper.activity),
        "questionIds": ids,
    });
    if page.paper.activity == AuthoredActivity::Listening {
        value["section"] = json!(group.section);
        value["leadHtml"] = json!(lead);
        value["bodyHtml"] = json!(format!(r#"<div class="group">{body}</div>"#));
    } else {
        value["allowOptionReuse"] = json!(group.allow_reuse);
        value["bodyHtml"] = json!(format!(r#"<div class="group">{lead}{body}</div>"#));
    }
    compiled.order.extend(ids);
    compiled.groups.push(value);
}

pub fn compile(paper: &AuthoredPaper, asset_id: &str) -> DbResult<Value> {
    if let Some(problem) = problems(paper).first() {
        return Err(DbError::Validation(format!(
            "authored paper is incomplete: {} at {}",
            problem.code, problem.path
        )));
    }
    let compiled = compile_groups(paper);
    Ok(match paper.activity {
        AuthoredActivity::Reading => reading_payload(paper, asset_id, compiled),
        AuthoredActivity::Listening => listening_payload(paper, asset_id, compiled),
    })
}

fn reading_payload(paper: &AuthoredPaper, asset_id: &str, compiled: Compiled) -> Value {
    let title = paper.title.trim();
    let passage = html::Page::new(paper).passage();
    json!({
        "schemaVersion": "ReadingExamSourceV1",
        "examId": asset_id,
        "meta": { "title": title, "category": paper.category },
        "passage": { "blocks": [{ "blockId": "passage-main", "kind": "html", "html": passage }] },
        "questionGroups": compiled.groups,
        "answerKey": compiled.key,
        "questionOrder": compiled.order,
        "questionDisplayMap": compiled.display,
        "interactionModel": {},
        "reviewExplanations": {
            "schemaVersion": "ReadingExplanationV1",
            "examId": asset_id,
            "passageNotes": [],
            "questionExplanations": [],
        },
    })
}

fn listening_payload(paper: &AuthoredPaper, asset_id: &str, compiled: Compiled) -> Value {
    let file = paper.audio.as_ref().map_or("", |audio| audio.file.as_str());
    json!({
        "schemaVersion": 1,
        "examId": asset_id,
        "meta": { "title": paper.title.trim(), "audio": format!("audio/{file}") },
        "questionCount": compiled.order.len(),
        "questionOrder": compiled.order,
        "questionGroups": compiled.groups,
        "interactionModel": {},
        "answerKey": compiled.key,
        "questionDisplayMap": compiled.display,
        "reviewExplanations": {},
    })
}
