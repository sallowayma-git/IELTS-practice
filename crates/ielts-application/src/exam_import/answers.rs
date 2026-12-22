//! Makes each answer name an option exactly as the paper prints it.

use std::collections::BTreeSet;

use ielts_domain::authored::{PaperOption, Question, TaskGroup, TaskType};

/// "(b)." and "B" are the same label.
pub(super) fn clean_label(label: &str) -> &str {
    label.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | '(' | ')' | '[' | ']'))
}

/// An answer that names no option is dropped: the editor could not show it.
/// Typed answers stay as printed.
pub(super) fn normalise(group: &mut TaskGroup) {
    let task = group.task_type;
    let bank = &group.options;
    for question in &mut group.questions {
        let mut seen = BTreeSet::new();
        let answer = std::mem::take(&mut question.answer);
        question.answer = answer
            .into_iter()
            .filter_map(|value| exact(task, bank, question, value))
            .filter(|value| seen.insert(value.clone()))
            .collect();
    }
}

fn exact(
    task: TaskType,
    bank: &[PaperOption],
    question: &Question,
    value: String,
) -> Option<String> {
    use TaskType::*;
    let options = if question.options.is_empty() { bank } else { &question.options };
    match task {
        TrueFalseNotGiven | YesNoNotGiven => judgement(task, &value).map(str::to_string),
        SingleChoice | MultipleChoice | MatchingInformation | MatchingHeadings
        | MatchingFeatures | MatchingSentenceEndings | Classification => named(options, &value),
        _ if !bank.is_empty() => named(options, &value),
        _ => Some(value),
    }
}

fn named(options: &[PaperOption], value: &str) -> Option<String> {
    let wanted = clean_label(value);
    options
        .iter()
        .find(|option| option.label.eq_ignore_ascii_case(wanted))
        .map(|option| option.label.clone())
}

fn judgement(task: TaskType, value: &str) -> Option<&'static str> {
    let word = clean_label(value).to_ascii_lowercase().replace(['_', '-'], " ");
    let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
    let yes_no = task == TaskType::YesNoNotGiven;
    match word.as_str() {
        "not given" | "notgiven" | "ng" => Some("NOT GIVEN"),
        "yes" | "y" if yes_no => Some("YES"),
        "no" | "n" if yes_no => Some("NO"),
        "true" | "t" if !yes_no => Some("TRUE"),
        "false" | "f" if !yes_no => Some("FALSE"),
        _ => None,
    }
}
