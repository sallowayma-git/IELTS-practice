//! Everything that blocks publishing.

use std::collections::{HashMap, HashSet};

use ielts_domain::authored::{
    AuthoredActivity, AuthoredPaper, Block, PaperOption, PaperProblem, Question, TaskGroup,
    TaskType, AUTHORED_SCHEMA_VERSION,
};

use super::html::block_texts;
use super::{blanks, choices, control, kind, named_option, shape, Control, Shape};
use crate::reading::scoring::normalize_token;

const MAX_QUESTION_NUMBER: u64 = 999;
const MAX_POINTS: u32 = 26;

#[derive(Default)]
struct Found(Vec<PaperProblem>);

impl Found {
    fn add(&mut self, code: &str, path: impl Into<String>) {
        self.0.push(PaperProblem { code: code.into(), path: path.into() });
    }
}

pub fn problems(paper: &AuthoredPaper) -> Vec<PaperProblem> {
    let mut found = Found::default();
    check_header(&mut found, paper);
    check_images(&mut found, paper);
    check_ids(&mut found, paper);
    let in_passage = check_passage(&mut found, paper);
    let mut section = 1;
    for (index, group) in paper.groups.iter().enumerate() {
        let path = format!("groups.{index}");
        let allowed = match paper.activity {
            AuthoredActivity::Reading => group.section == 1,
            AuthoredActivity::Listening => (section..=4).contains(&group.section),
        };
        if allowed {
            section = group.section;
        } else {
            found.add("section_invalid", format!("{path}.section"));
        }
        check_group(&mut found, paper, group, &path, &in_passage);
    }
    found.0
}

fn check_header(found: &mut Found, paper: &AuthoredPaper) {
    if paper.schema_version != AUTHORED_SCHEMA_VERSION {
        found.add("schema_version_unsupported", "schemaVersion");
    }
    if paper.title.trim().is_empty() {
        found.add("title_missing", "title");
    }
    match paper.activity {
        AuthoredActivity::Reading => {
            let category = paper.category.as_deref();
            if category.is_some_and(|c| !["P1", "P2", "P3"].contains(&c)) {
                found.add("category_invalid", "category");
            }
        }
        AuthoredActivity::Listening => match &paper.audio {
            None => found.add("audio_missing", "audio"),
            Some(audio) if !is_audio_file(&audio.file) => found.add("audio_invalid", "audio.file"),
            Some(_) => {}
        },
    }
    if paper.groups.is_empty() {
        found.add("groups_missing", "groups");
    }
    let total: u64 = paper
        .groups
        .iter()
        .flat_map(|group| &group.questions)
        .map(|question| u64::from(question.points))
        .sum();
    let first = u64::from(paper.start_number);
    if first == 0 || first.saturating_add(total) > MAX_QUESTION_NUMBER + 1 {
        found.add("start_number_invalid", "startNumber");
    }
}

fn is_audio_file(file: &str) -> bool {
    file.split_once('.').is_some_and(|(hash, extension)| {
        hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && matches!(extension, "mp3" | "m4a" | "wav")
    })
}

fn is_image_data(source: &str) -> bool {
    ["png", "jpeg", "webp"].iter().any(|format| {
        source
            .strip_prefix(&format!("data:image/{format};base64,"))
            .is_some_and(|data| {
                !data.is_empty()
                    && data.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
            })
    })
}

fn check_images(found: &mut Found, paper: &AuthoredPaper) {
    for (id, source) in &paper.images {
        if !is_image_data(source) {
            found.add("image_invalid", format!("images.{id}"));
        }
    }
}

fn check_ids(found: &mut Found, paper: &AuthoredPaper) {
    let mut groups = HashSet::new();
    let mut questions = HashSet::new();
    for (g, group) in paper.groups.iter().enumerate() {
        check_id(found, &mut groups, &group.id, format!("groups.{g}.id"));
        for (q, question) in group.questions.iter().enumerate() {
            let path = format!("groups.{g}.questions.{q}.id");
            check_id(found, &mut questions, &question.id, path);
        }
    }
}

fn check_id<'a>(found: &mut Found, seen: &mut HashSet<&'a str>, id: &'a str, path: String) {
    if id.trim().is_empty() {
        found.add("id_missing", path);
    } else if !seen.insert(id) {
        found.add("id_duplicate", path);
    }
}

/// Returns the heading questions that have their paragraph.
fn check_passage<'a>(found: &mut Found, paper: &'a AuthoredPaper) -> HashSet<&'a str> {
    let mut placed = HashSet::new();
    if paper.activity != AuthoredActivity::Reading {
        return placed;
    }
    let paragraphs = paper.passage.as_ref().map_or(&[][..], |p| p.paragraphs.as_slice());
    if paragraphs.iter().all(|p| p.text.trim().is_empty() && p.image_id.is_none()) {
        found.add("passage_missing", "passage");
    }
    let headings: HashSet<&str> = paper
        .groups
        .iter()
        .filter(|group| shape(group.task_type) == Shape::Headings)
        .flat_map(|group| &group.questions)
        .map(|question| question.id.as_str())
        .collect();
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let path = format!("passage.paragraphs.{index}");
        if let Some(image) = &paragraph.image_id {
            if !paper.images.contains_key(image) {
                found.add("image_missing", format!("{path}.imageId"));
            }
        }
        for (count, id) in blanks(&paragraph.text).enumerate() {
            if !headings.contains(id) {
                found.add("blank_unknown", format!("{path}.text"));
                continue;
            }
            if count > 0 || !placed.insert(id) {
                found.add("blank_duplicate", format!("{path}.text"));
            }
            if paragraph.label.as_deref().is_none_or(|label| label.trim().is_empty()) {
                found.add("paragraph_label_missing", format!("{path}.label"));
            }
        }
    }
    placed
}

fn check_group(
    found: &mut Found,
    paper: &AuthoredPaper,
    group: &TaskGroup,
    path: &str,
    in_passage: &HashSet<&str>,
) {
    if kind(group.task_type, paper.activity).is_none() {
        found.add("task_type_unsupported", format!("{path}.taskType"));
    }
    if group.questions.is_empty() {
        found.add("questions_missing", format!("{path}.questions"));
    }
    let needs_bank = matches!(shape(group.task_type), Shape::Matching | Shape::Headings);
    if needs_bank && group.options.len() < 2 {
        found.add("options_missing", format!("{path}.options"));
    }
    check_labels(found, &group.options, &format!("{path}.options"));
    let content = check_content(found, paper, group, path);
    for (index, question) in group.questions.iter().enumerate() {
        let path = format!("{path}.questions.{index}");
        check_labels(found, &question.options, &format!("{path}.options"));
        check_placement(found, group, question, &content, in_passage, &path);
        check_answer(found, group, question, &path);
    }
    check_reuse(found, paper.activity, group, path);
}

/// Unless reuse is allowed, the reading page greys out an option once any
/// question of the group holds it, and no box of the group takes it again.
fn check_reuse(found: &mut Found, activity: AuthoredActivity, group: &TaskGroup, path: &str) {
    if group.allow_reuse {
        return;
    }
    // Whether a box holds the option, by label.
    let mut held: HashMap<&str, bool> = HashMap::new();
    for (index, question) in group.questions.iter().enumerate() {
        let answer = question.answer.first();
        let Some(label) = answer.and_then(|a| named_option(&group.options, a)) else {
            continue;
        };
        let dragged = control(activity, group, question) == Control::Drop;
        if let Some(earlier) = held.get(label) {
            if dragged || *earlier {
                found.add("answer_reused", format!("{path}.questions.{index}.answer"));
            }
        }
        *held.entry(label).or_default() |= dragged;
    }
}

fn check_labels(found: &mut Found, options: &[PaperOption], path: &str) {
    let mut written = HashSet::new();
    let mut marked = HashSet::new();
    for (index, option) in options.iter().enumerate() {
        // Answers name an option whatever their case.
        let token = normalize_token(&option.label).to_ascii_lowercase();
        let new_spelling = written.insert(option.label.trim().to_ascii_lowercase());
        // Marking reads F and N alike, and T and Y: such labels cannot share a list.
        let ambiguous = new_spelling && matches!(token.as_str(), "true" | "false");
        if token.is_empty() {
            found.add("option_label_missing", format!("{path}.{index}.label"));
        } else if !marked.insert(token) {
            let code = if ambiguous { "option_label_ambiguous" } else { "option_label_duplicate" };
            found.add(code, format!("{path}.{index}.label"));
        }
    }
}

/// Checks the blocks and returns the ids of the blanks in them.
fn check_content<'a>(
    found: &mut Found,
    paper: &AuthoredPaper,
    group: &'a TaskGroup,
    path: &str,
) -> HashSet<&'a str> {
    let takes_blanks = matches!(shape(group.task_type), Shape::Matching | Shape::Gap);
    let mut placed = HashSet::new();
    for (index, block) in group.content.iter().enumerate() {
        let path = format!("{path}.content.{index}");
        if let Block::Image { image_id, .. } = block {
            if !paper.images.contains_key(image_id) {
                found.add("image_missing", path.as_str());
            }
        }
        for id in block_texts(block).into_iter().flat_map(blanks) {
            if !takes_blanks || !group.questions.iter().any(|q| q.id == id) {
                found.add("blank_unknown", path.as_str());
            } else if !placed.insert(id) {
                found.add("blank_duplicate", path.as_str());
            }
        }
    }
    let pictured = matches!(
        group.task_type,
        TaskType::DiagramLabelCompletion | TaskType::PlanMapLabelCompletion
    );
    if pictured && !group.content.iter().any(|b| matches!(b, Block::Image { .. })) {
        found.add("image_missing", format!("{path}.content"));
    }
    placed
}

/// A question must be visible somewhere, exactly once.
fn check_placement(
    found: &mut Found,
    group: &TaskGroup,
    question: &Question,
    content: &HashSet<&str>,
    in_passage: &HashSet<&str>,
    path: &str,
) {
    let id = question.id.as_str();
    let task = shape(group.task_type);
    if task == Shape::Headings {
        if !in_passage.contains(id) {
            found.add("blank_missing", path);
        }
        return;
    }
    let takes_blanks = matches!(task, Shape::Matching | Shape::Gap);
    let mut in_prompt = 0;
    for blank in blanks(&question.prompt) {
        if takes_blanks && blank == id {
            in_prompt += 1;
        } else {
            found.add("blank_unknown", format!("{path}.prompt"));
        }
    }
    if in_prompt + usize::from(content.contains(id)) > 1 {
        found.add("blank_duplicate", format!("{path}.prompt"));
    }
    if question.prompt.trim().is_empty() && !content.contains(id) {
        found.add("prompt_missing", format!("{path}.prompt"));
    }
    // The page writes the content and skips the prompt of a question placed there.
    if content.contains(id) && !question.prompt.trim().is_empty() {
        found.add("prompt_hidden", format!("{path}.prompt"));
    }
}

fn check_answer(found: &mut Found, group: &TaskGroup, question: &Question, path: &str) {
    let task = shape(group.task_type);
    let most = if task == Shape::Multiple { MAX_POINTS } else { 1 };
    if !(1..=most).contains(&question.points) {
        found.add("points_invalid", format!("{path}.points"));
    }
    let options = choices(group, question);
    if matches!(task, Shape::Single | Shape::Multiple) && options.len() < 2 {
        found.add("options_missing", format!("{path}.options"));
    }
    let written: Vec<&str> = question
        .answer
        .iter()
        .map(|answer| answer.trim())
        .filter(|answer| !normalize_token(answer).is_empty())
        .collect();
    let path = format!("{path}.answer");
    if written.is_empty() {
        found.add("answer_missing", path);
        return;
    }
    let typed = task == Shape::Gap && group.options.is_empty();
    if typed {
        return;
    }
    let known = |answer: &&str| match task {
        Shape::Judgement(words) => words.iter().any(|word| word.eq_ignore_ascii_case(answer)),
        _ => named_option(options, answer).is_some(),
    };
    if !written.iter().all(known) {
        found.add("answer_unknown_option", path);
        return;
    }
    let distinct: HashSet<String> = written.iter().map(|a| a.to_ascii_lowercase()).collect();
    let wanted = if task == Shape::Multiple { question.points as usize } else { 1 };
    if distinct.len() != wanted {
        found.add("answer_count", path);
    }
}
