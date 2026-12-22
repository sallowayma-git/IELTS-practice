//! Model documents (IeltsAuthoringIRV2) -> authored papers. Missing and unknown
//! fields are tolerated; answers are only ever copied from the reply.

use std::collections::{BTreeMap, BTreeSet};

use ielts_domain::authored::{
    AuthoredActivity, AuthoredPaper, Block, Paragraph, Passage, PaperOption, Question, TaskGroup,
    TaskType, AUTHORED_SCHEMA_VERSION,
};
use serde_json::Value;

use super::content::{
    blocks, contains_slot, has_picture, items, kind, lines, node_text, without_range_label, Blanks,
};
use super::answers::{clean_label, normalise};
use super::join::{absorb, same_paper};
use super::pages::{answer_pages, expected_numbers, printed_ranges};
use super::request::{page_numbers, Scope};
use super::{ImportInput, ImportPage};

const MAX_GAP: u32 = 40;

/// A paper before its parts are joined and its numbering is fixed.
#[derive(Default)]
pub(super) struct Draft {
    pub title: String,
    pub category: Option<String>,
    pub test_label: Option<String>,
    /// (passage node id, paragraph)
    pub paragraphs: Vec<(String, Paragraph)>,
    /// (first question number, group)
    pub groups: Vec<(u32, TaskGroup)>,
    pub images: BTreeMap<String, String>,
    /// matching_headings: (question id, passage node id)
    pub anchors: Vec<(String, String)>,
    /// Where the paper's article and questions are printed.
    pub pages: BTreeSet<u32>,
    /// Numbers the reply says the paper has.
    pub declared: BTreeSet<u32>,
    /// Worked examples: numbered, but not questions.
    pub examples: BTreeSet<u32>,
    /// The only article of the PDF, so every question page is its own.
    pub one_article: bool,
}

impl Draft {
    /// What a reply gives for a cover, an answer key or a Writing page. Anything
    /// that names a paper is one, and is never dropped.
    fn says_nothing(&self) -> bool {
        self.title.is_empty()
            && self.category.is_none()
            && self.declared.is_empty()
            && self.has_no_body()
    }

    fn has_no_body(&self) -> bool {
        self.groups.is_empty() && self.paragraphs.is_empty()
    }
}

fn all_answer_pages(scopes: &[Scope], input: &ImportInput) -> BTreeSet<u32> {
    let mut answers = answer_pages(&input.pages);
    for scope in scopes {
        let replies = match scope {
            Scope::Whole(reply) => std::slice::from_ref(reply),
            Scope::Parts { replies, manifest, .. } => {
                if let Some(entry) = manifest {
                    answers.extend(page_numbers(&entry["answerPages"]));
                }
                replies.as_slice()
            }
        };
        for entry in replies.iter().flat_map(entries) {
            answers.extend(page_numbers(&entry["answerPages"]));
        }
    }
    answers
}

pub(super) fn papers(scopes: &[Scope], input: &ImportInput) -> Vec<AuthoredPaper> {
    let answers = all_answer_pages(scopes, input);
    let mut drafts = Vec::new();
    for scope in scopes {
        let before = drafts.len();
        match scope {
            Scope::Whole(reply) => {
                let found = entries(reply).map(|entry| draft(entry, input, &answers, &[]));
                drafts.extend(found.filter(|draft| !draft.says_nothing()));
            }
            Scope::Parts { replies, manifest, several } => {
                let pages = manifest.as_ref().map(|m| page_numbers(&m["sourcePages"])).unwrap_or_default();
                drafts.extend(joined(replies, &pages, *several, input, &answers));
            }
        }
        // Each scoped request represents a whole article. Saving its siblings
        // when it returned no document would silently drop part of the PDF.
        if drafts.len() == before {
            return Vec::new();
        }
    }
    if drafts.iter().any(Draft::has_no_body) {
        return Vec::new();
    }
    let expected = expected_numbers(&drafts, input, &answers);
    drafts
        .into_iter()
        .zip(expected)
        .enumerate()
        .map(|(index, (draft, expected))| finish(draft, expected, index, input))
        .collect()
}

fn joined(
    replies: &[Value],
    pages: &[u32],
    several: bool,
    input: &ImportInput,
    answers: &BTreeSet<u32>,
) -> Vec<Draft> {
    let mut drafts: Vec<Draft> = Vec::new();
    for entry in replies.iter().flat_map(entries) {
        let part = draft(entry, input, answers, pages);
        // A continuation most likely belongs to the latest paper it agrees with.
        let found = drafts.iter_mut().rev().find(|known| !several || same_paper(known, &part));
        match found {
            Some(known) => absorb(known, part),
            None => {
                let mut first = Draft::default();
                absorb(&mut first, part);
                drafts.push(first);
            }
        }
    }
    for draft in &mut drafts {
        draft.one_article = !several && pages.is_empty();
    }
    drafts
}

/// Reading replies wrap each passage in `documents[]`; listening does not.
fn entries(reply: &Value) -> impl Iterator<Item = &Value> {
    let entries: Vec<&Value> = match reply["documents"].as_array() {
        Some(entries) => entries.iter().collect(),
        None => vec![reply],
    };
    entries.into_iter()
}

/// The paper itself: a reading entry wraps it, a listening reply does not.
fn body(entry: &Value) -> &Value {
    match &entry["document"] {
        Value::Null => entry,
        document => document,
    }
}

/// Whether a reply holds any article or question at all.
pub(super) fn has_body(reply: &Value) -> bool {
    let filled = |list: &Value| items(list).next().is_some();
    entries(reply).map(body).any(|document| {
        filled(&document["passage"]["content"]) || filled(&document["taskGroups"])
    })
}

/// Every imported question is `q` and its printed number.
pub(super) fn number_of(question: &Question) -> u32 {
    question.id.trim_start_matches('q').parse().unwrap_or(0)
}

/// Every number the questions take.
pub(super) fn covered(groups: &[(u32, TaskGroup)]) -> BTreeSet<u32> {
    groups
        .iter()
        .flat_map(|(_, group)| &group.questions)
        .flat_map(|question| {
            let number = number_of(question);
            number..number + question.points
        })
        .collect()
}

fn declared_numbers(document: &Value) -> BTreeSet<u32> {
    let number = |value: &Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
    let ranges = items(&document["taskGroups"])
        .filter_map(|group| {
            let range = &group["displayRange"];
            number(&range["start"]).zip(number(&range["end"]))
        })
        .filter(|(start, end)| start <= end && end - start < 40)
        .flat_map(|(start, end)| start..=end);
    let listed = items(&document["parts"])
        .flat_map(|part| items(&part["expectedQuestionNumbers"]))
        .filter_map(number);
    ranges.chain(listed).filter(|n| (1..=999).contains(n)).collect()
}

fn example_numbers(document: &Value) -> BTreeSet<u32> {
    let slots = document["answerSlots"].as_object().into_iter().flatten();
    slots
        .filter(|(_, slot)| slot["participation"] == "example")
        .filter_map(|(id, _)| slot_number(document, id))
        .collect()
}

/// One `documents[]` entry, or a whole listening reply.
fn draft(entry: &Value, input: &ImportInput, answers: &BTreeSet<u32>, pages: &[u32]) -> Draft {
    let document = body(entry);
    let meta = &document["meta"];
    let mut draft = Draft {
        title: printed_title(meta).or_else(|| printed_title(entry)).unwrap_or_default(),
        category: meta["category"]
            .as_str()
            .filter(|value| matches!(*value, "P1" | "P2" | "P3"))
            .map(str::to_string),
        test_label: entry["testLabel"].as_str().map(|label| label.trim().to_ascii_lowercase()),
        pages: if pages.is_empty() {
            page_numbers(&entry["sourcePages"]).into_iter().collect()
        } else {
            pages.iter().copied().collect()
        },
        declared: declared_numbers(document),
        examples: example_numbers(document),
        ..Draft::default()
    };
    if input.activity == AuthoredActivity::Reading {
        draft.paragraphs = paragraphs(&document["passage"], &draft.title);
    }
    let blanks = blank_ids(document);
    let mut used = BTreeSet::new();
    for group in items(&document["taskGroups"]) {
        let builder = GroupBuilder { document, group, blanks: &blanks, input, answers };
        builder.build(&mut used, &mut draft);
    }
    draft
}

fn printed_title(holder: &Value) -> Option<String> {
    let title = holder["title"].as_str()?.trim();
    (!title.is_empty()).then(|| title.to_string())
}

fn paragraphs(passage: &Value, title: &str) -> Vec<(String, Paragraph)> {
    let none = Blanks::new();
    let labels: BTreeMap<&str, &str> = passage["paragraphMap"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(label, id)| Some((id.as_str()?, label.as_str())))
        .collect();
    let mut out = Vec::new();
    for node in items(&passage["content"]) {
        let id = node["id"].as_str().unwrap_or("").to_string();
        let label = node["paragraphLabel"].as_str().or_else(|| labels.get(id.as_str()).copied());
        for text in paragraph_texts(node, &none) {
            let text = text.trim();
            let is_title = kind(node) == "heading" && text.eq_ignore_ascii_case(title);
            if text.is_empty() || is_title {
                continue;
            }
            let text = if kind(node) == "heading" { format!("**{text}**") } else { text.into() };
            let paragraph =
                Paragraph { label: label.map(str::to_string), text, image_id: None };
            out.push((id.clone(), paragraph));
        }
    }
    out
}

fn paragraph_texts(node: &Value, none: &Blanks) -> Vec<String> {
    match kind(node) {
        "figure" | "image" | "diagram" => Vec::new(),
        "bullet_list" | "ordered_list" => {
            items(&node["items"]).map(|item| node_text(item, none)).collect()
        }
        "table" => items(&node["rows"])
            .map(|row| {
                let cells: Vec<_> =
                    items(&row["cells"]).map(|cell| node_text(cell, none)).collect();
                cells.join(" | ")
            })
            .collect(),
        _ => vec![node_text(node, none)],
    }
}

fn slot_ids(group: &Value) -> Vec<String> {
    let listed: Vec<String> = items(&group["responseGroups"])
        .flat_map(|response| items(&response["slotIds"]))
        .filter_map(|id| id.as_str().map(str::to_string))
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    let range = &group["displayRange"];
    match (range["start"].as_u64(), range["end"].as_u64()) {
        (Some(start), Some(end)) if start <= end && end - start < 40 => {
            (start..=end).map(|number| format!("q{number}")).collect()
        }
        _ => Vec::new(),
    }
}

fn slot_number(document: &Value, slot: &str) -> Option<u32> {
    document["answerSlots"][slot]["questionNumber"]
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .or_else(|| {
            let digits: String = slot.chars().filter(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .filter(|number| (1..=999).contains(number))
}

fn blank_ids(document: &Value) -> Blanks {
    items(&document["taskGroups"])
        .flat_map(slot_ids)
        .filter_map(|slot| {
            let number = slot_number(document, &slot)?;
            Some((slot, format!("q{number}")))
        })
        .collect()
}

fn task_type(group: &Value) -> TaskType {
    let name = group["taskType"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_");
    serde_json::from_value(Value::String(name)).unwrap_or(TaskType::ShortAnswer)
}

/// Labels are non-empty and unique; a repeated one is dropped.
fn options(list: &Value) -> Vec<PaperOption> {
    let none = Blanks::new();
    let mut seen = BTreeSet::new();
    items(list)
        .filter_map(|option| {
            let label = clean_label(option["label"].as_str()?).to_string();
            let text = node_text(&option["content"], &none).trim().to_string();
            let fresh = !label.is_empty() && seen.insert(label.to_ascii_lowercase());
            fresh.then_some(PaperOption { label, text })
        })
        .collect()
}

/// Only what the reply took from a printed key; `unresolved` gives nothing.
fn answer_values(document: &Value, slot: &str) -> Vec<String> {
    let key = &document["answerKey"][slot];
    if key["kind"] == "unresolved" {
        return Vec::new();
    }
    let values = if key["labels"].is_array() { &key["labels"] } else { &key["values"] };
    items(values)
        .filter_map(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

/// Answered beside the stem, never in a blank.
fn is_choice(task_type: TaskType) -> bool {
    matches!(
        task_type,
        TaskType::SingleChoice
            | TaskType::MultipleChoice
            | TaskType::TrueFalseNotGiven
            | TaskType::YesNoNotGiven
    )
}

/// Where the compiler accepts a `[[id]]` in the content or prompt.
fn takes_blanks(task_type: TaskType) -> bool {
    !is_choice(task_type) && task_type != TaskType::MatchingHeadings
}

fn repeats_answer(questions: &[(u32, Question)]) -> bool {
    let mut seen = BTreeSet::new();
    questions
        .iter()
        .filter_map(|(_, question)| question.answer.first())
        .any(|answer| !seen.insert(clean_label(answer).to_ascii_lowercase()))
}

struct GroupBuilder<'a> {
    document: &'a Value,
    group: &'a Value,
    blanks: &'a Blanks,
    input: &'a ImportInput,
    /// Positively recognised answer pages.
    answers: &'a BTreeSet<u32>,
}

impl GroupBuilder<'_> {
    fn build(&self, used: &mut BTreeSet<u32>, draft: &mut Draft) {
        let mut task_type = task_type(self.group);
        let responses: Vec<&Value> = items(&self.group["responseGroups"]).collect();
        if responses.iter().any(|response| response["assignment"] == "unordered_set") {
            task_type = TaskType::MultipleChoice;
        }
        let none = Blanks::new();
        let blanks = if takes_blanks(task_type) { self.blanks } else { &none };
        let mut content = blocks(&self.group["stimulus"], blanks);
        let mut questions = Vec::new();
        for response in self.responses(responses) {
            self.questions(&response, task_type, used, &mut content, &mut questions, draft);
        }
        questions.sort_by_key(|(number, _)| *number);
        let Some(first) = questions.first().map(|(number, _)| *number) else {
            return;
        };
        let bank = self.bank(task_type);
        let allow_reuse = self.allow_reuse(task_type)
            || (!bank.is_empty() && repeats_answer(&questions));
        if let Some(image_id) = self.picture(task_type, first, draft) {
            let alt = image_id.replace("page", "Page ");
            content.insert(0, Block::Image { image_id, alt });
        }
        draft.groups.push((
            first,
            TaskGroup {
                id: format!("g{first}"),
                section: self.section(first),
                task_type,
                instructions: without_range_label(&lines(&self.group["instructions"], &none)),
                content,
                options: bank,
                allow_reuse,
                questions: questions.into_iter().map(|(_, question)| question).collect(),
            },
        ));
    }

    /// A reply without response groups still has its numbered range.
    fn responses(&self, listed: Vec<&Value>) -> Vec<Value> {
        if listed.is_empty() {
            return vec![serde_json::json!({ "slotIds": slot_ids(self.group) })];
        }
        listed.into_iter().cloned().collect()
    }

    fn questions(
        &self,
        response: &Value,
        task_type: TaskType,
        used: &mut BTreeSet<u32>,
        content: &mut Vec<Block>,
        questions: &mut Vec<(u32, Question)>,
        draft: &mut Draft,
    ) {
        let slots: Vec<(u32, &str)> = items(&response["slotIds"])
            .filter_map(Value::as_str)
            .filter(|slot| self.document["answerSlots"][*slot]["participation"] != "example")
            .filter_map(|slot| Some((slot_number(self.document, slot)?, slot)))
            .filter(|(number, _)| used.insert(*number))
            .collect();
        // Where the page can show a blank, a prompt holding one is part of the
        // content, not a question stem.
        let (inline, stems): (Vec<&Value>, Vec<&Value>) = items(&response["prompt"])
            .partition(|node| takes_blanks(task_type) && contains_slot(node));
        for node in inline {
            let text = node_text(node, self.blanks);
            if !content.iter().any(|block| matches!(block, Block::Text { text: t } if *t == text)) {
                content.push(Block::Text { text });
            }
        }
        if task_type == TaskType::MultipleChoice {
            questions.extend(self.choose_many(response, &slots, &stems));
            return;
        }
        for (index, &(number, slot)) in slots.iter().enumerate() {
            let own = matches!(task_type, TaskType::SingleChoice);
            let prompt = if task_type == TaskType::MatchingHeadings {
                String::new()
            } else {
                self.stem(task_type, &stems, slot, index, slots.len())
            };
            let question = Question {
                id: format!("q{number}"),
                prompt,
                options: if own { self.choices(response) } else { Vec::new() },
                points: 1,
                answer: answer_values(self.document, slot),
            };
            let host = &self.document["answerSlots"][slot];
            if task_type == TaskType::MatchingHeadings {
                if let Some(node) = host["hostNodeId"].as_str() {
                    draft.anchors.push((question.id.clone(), node.to_string()));
                }
            }
            questions.push((number, question));
        }
    }

    fn choose_many(
        &self,
        response: &Value,
        slots: &[(u32, &str)],
        stems: &[&Value],
    ) -> Option<(u32, Question)> {
        let number = slots.iter().map(|(number, _)| *number).min()?;
        let points = slots.len() as u32;
        let mut answer: Vec<String> = Vec::new();
        for label in slots.iter().flat_map(|(_, slot)| answer_values(self.document, slot)) {
            if !answer.contains(&label) {
                answer.push(label);
            }
        }
        if answer.len() != slots.len() {
            answer.clear();
        }
        let none = Blanks::new();
        let prompt = stems
            .iter()
            .map(|node| node_text(node, &none))
            .collect::<Vec<_>>()
            .join("\n");
        let options = self.choices(response);
        Some((number, Question { id: format!("q{number}"), prompt, options, points, answer }))
    }

    fn stem(
        &self,
        task_type: TaskType,
        stems: &[&Value],
        slot: &str,
        index: usize,
        count: usize,
    ) -> String {
        let host = &self.document["answerSlots"][slot]["hostNodeId"];
        let none = Blanks::new();
        let blanks = if takes_blanks(task_type) { self.blanks } else { &none };
        let own = stems.iter().find(|node| !host.is_null() && node["id"] == *host);
        let own = own.or_else(|| stems.get(index).filter(|_| stems.len() == count));
        match own {
            Some(node) => node_text(node, blanks).trim().to_string(),
            None if count == 1 => {
                let all = stems.iter().map(|node| node_text(node, blanks));
                all.collect::<Vec<_>>().join("\n")
            }
            None => String::new(),
        }
    }

    fn choices(&self, response: &Value) -> Vec<PaperOption> {
        let own = options(&response["options"]);
        if own.is_empty() {
            options(&self.group["optionBank"]["options"])
        } else {
            own
        }
    }

    /// The group's shared list. Choice questions carry their own.
    fn bank(&self, task_type: TaskType) -> Vec<PaperOption> {
        if is_choice(task_type) {
            return Vec::new();
        }
        let bank = options(&self.group["optionBank"]["options"]);
        if !bank.is_empty() {
            return bank;
        }
        items(&self.group["responseGroups"])
            .map(|response| options(&response["options"]))
            .find(|list| !list.is_empty())
            .unwrap_or_default()
    }

    fn allow_reuse(&self, task_type: TaskType) -> bool {
        task_type == TaskType::MatchingInformation
            || self.group["optionBank"]["allowReuse"]
                .as_bool()
                .unwrap_or_else(|| {
                    items(&self.group["responseGroups"])
                        .any(|response| response["allowOptionReuse"] == true)
                        && !matches!(task_type, TaskType::MultipleChoice)
                })
    }

    fn section(&self, first: u32) -> u32 {
        if self.input.activity == AuthoredActivity::Reading {
            return 1;
        }
        let task = &self.group["taskId"];
        items(&self.document["parts"])
            .find(|part| {
                (!task.is_null() && items(&part["taskIds"]).any(|id| id == task))
                    || items(&part["expectedQuestionNumbers"]).any(|n| n == first)
            })
            .and_then(|part| {
                let id = part["partId"].as_str()?;
                id.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()
            })
            .filter(|section| (1..=4).contains(section))
            .unwrap_or_else(|| listening_section(first))
    }

    /// The whole page, for the learner to crop or replace.
    fn picture(
        &self,
        task_type: TaskType,
        first: u32,
        draft: &mut Draft,
    ) -> Option<String> {
        let visual = &self.group["sourceVisual"];
        let needed = matches!(
            task_type,
            TaskType::PlanMapLabelCompletion | TaskType::DiagramLabelCompletion
        ) || visual.is_object()
            || has_picture(&self.group["stimulus"]);
        if !needed {
            return None;
        }
        let named = visual["page"].as_u64();
        let page = picture_page(&self.input.pages, &draft.pages, self.answers, named, first)?;
        let id = format!("page{}", page.number);
        draft.images.insert(id.clone(), page.image.clone()?);
        Some(id)
    }
}

/// The page the model named, else the one printing this question block. Never an
/// answer page, and never a guess: a missing picture stops publishing.
fn picture_page<'p>(
    pages: &'p [ImportPage],
    sources: &BTreeSet<u32>,
    answers: &BTreeSet<u32>,
    named: Option<u64>,
    first: u32,
) -> Option<&'p ImportPage> {
    let usable = |page: &&ImportPage| {
        page.image.is_some()
            && !answers.contains(&page.number)
            && (sources.is_empty() || sources.contains(&page.number))
    };
    let prints_heading = |page: &&ImportPage| {
        printed_ranges(&page.text).iter().any(|(start, _)| *start == first)
    };
    let mut candidates = pages.iter().filter(usable);
    if let Some(number) = named {
        return candidates.find(|page| number == u64::from(page.number));
    }
    let mut matching = candidates.filter(prints_heading);
    let page = matching.next()?;
    matching.next().is_none().then_some(page)
}

fn finish(
    mut draft: Draft,
    expected: BTreeSet<u32>,
    index: usize,
    input: &ImportInput,
) -> AuthoredPaper {
    let reading = input.activity == AuthoredActivity::Reading;
    draft.groups.sort_by_key(|(first, _)| *first);
    place_headings(&mut draft);
    fill_paragraph_letters(&mut draft);
    for (_, group) in &mut draft.groups {
        normalise(group);
    }
    let groups = fill_gaps(draft.groups, expected, &draft.examples, input.activity);
    let first = groups.first().and_then(|group| group.questions.first()).map(number_of);
    let category = reading.then(|| {
        draft.category.take().unwrap_or_else(|| {
            let part = match first {
                Some(number) => (number.saturating_sub(1) / 13).min(2),
                None => (index as u32).min(2),
            };
            format!("P{}", part + 1)
        })
    });
    let start_number = first.unwrap_or(match category.as_deref() {
        Some("P2") => 14,
        Some("P3") => 27,
        _ => 1,
    });
    AuthoredPaper {
        schema_version: AUTHORED_SCHEMA_VERSION,
        activity: input.activity,
        title: title(&draft.title, index, input),
        category,
        start_number,
        passage: reading.then(|| Passage {
            paragraphs: draft.paragraphs.into_iter().map(|(_, paragraph)| paragraph).collect(),
        }),
        audio: None,
        groups,
        images: draft.images,
    }
}

/// Numbers follow position, so every number the paper should have and the reply
/// skipped gets an empty question: later questions keep their printed numbers,
/// and the paper cannot be published until the learner fills or removes it.
fn fill_gaps(
    groups: Vec<(u32, TaskGroup)>,
    expected: BTreeSet<u32>,
    examples: &BTreeSet<u32>,
    activity: AuthoredActivity,
) -> Vec<TaskGroup> {
    let mut missing = missing_numbers(&covered(&groups), expected, examples);
    let mut out: Vec<TaskGroup> = Vec::new();
    for (_, mut group) in groups {
        let mut questions: Vec<Question> = Vec::new();
        for question in std::mem::take(&mut group.questions) {
            let later = missing.split_off(&number_of(&question));
            let before = std::mem::replace(&mut missing, later);
            if questions.is_empty() && !before.is_empty() {
                out.push(placeholders(before, &out, Some(group.section), activity));
            } else {
                questions.extend(before.into_iter().map(empty_question));
            }
            questions.push(question);
        }
        group.questions = questions;
        out.push(group);
    }
    if !missing.is_empty() {
        out.push(placeholders(missing, &out, None, activity));
    }
    for (index, group) in out.iter_mut().enumerate() {
        group.id = format!("g{}", index + 1);
    }
    out
}

/// Expected numbers not recognised, and the holes between recognised ones.
fn missing_numbers(
    known: &BTreeSet<u32>,
    mut missing: BTreeSet<u32>,
    examples: &BTreeSet<u32>,
) -> BTreeSet<u32> {
    for (&before, &after) in known.iter().zip(known.iter().skip(1)) {
        // A wider jump is a misread number, not a missing block.
        if after - before <= MAX_GAP {
            missing.extend(before + 1..after);
        }
    }
    missing.retain(|number| !known.contains(number) && !examples.contains(number));
    missing
}

/// A group of its own for numbers no recognised group reaches.
fn placeholders(
    numbers: BTreeSet<u32>,
    before: &[TaskGroup],
    next_section: Option<u32>,
    activity: AuthoredActivity,
) -> TaskGroup {
    let previous = before.last().map_or(1, |group| group.section);
    let by_number = numbers.first().map_or(1, |first| listening_section(*first));
    let section = match activity {
        AuthoredActivity::Reading => 1,
        AuthoredActivity::Listening => by_number.min(next_section.unwrap_or(4)).max(previous),
    };
    TaskGroup {
        id: String::new(),
        section,
        task_type: TaskType::ShortAnswer,
        instructions: String::new(),
        content: Vec::new(),
        options: Vec::new(),
        allow_reuse: false,
        questions: numbers.into_iter().map(empty_question).collect(),
    }
}

fn listening_section(number: u32) -> u32 {
    (number.saturating_sub(1) / 10 + 1).min(4)
}

fn empty_question(number: u32) -> Question {
    Question {
        id: format!("q{number}"),
        prompt: String::new(),
        options: Vec::new(),
        points: 1,
        answer: Vec::new(),
    }
}

fn title(found: &str, index: usize, input: &ImportInput) -> String {
    if !found.is_empty() {
        return found.chars().take(200).collect();
    }
    let name = input.file_name.rsplit_once('.').map_or(input.file_name.as_str(), |(stem, _)| stem);
    let name: String = name.chars().take(180).collect();
    format!("{name} ({})", index + 1)
}

/// The compiler's convention: the `[[id]]` of a matching_headings question starts
/// the text of its paragraph, and that paragraph has a letter.
fn place_headings(draft: &mut Draft) {
    for (question, node) in &draft.anchors {
        let target = draft.paragraphs.iter_mut().find(|(id, paragraph)| {
            let named = id == node
                || paragraph
                    .label
                    .as_ref()
                    .is_some_and(|label| node.ends_with(&format!("-{label}")));
            named && !paragraph.text.starts_with("[[")
        });
        if let Some((_, paragraph)) = target {
            if paragraph.label.is_none() {
                paragraph.label = node
                    .rsplit('-')
                    .next()
                    .filter(|tail| tail.len() == 1 && tail.chars().all(|c| c.is_ascii_uppercase()))
                    .map(str::to_string);
            }
            paragraph.text = format!("[[{question}]] {}", paragraph.text);
        }
    }
}

/// "Which paragraph contains" chooses among the passage's letters.
fn fill_paragraph_letters(draft: &mut Draft) {
    let letters: BTreeSet<&String> =
        draft.paragraphs.iter().filter_map(|(_, paragraph)| paragraph.label.as_ref()).collect();
    for (_, group) in &mut draft.groups {
        if group.task_type == TaskType::MatchingInformation && group.options.is_empty() {
            group.options = letters
                .iter()
                .map(|label| PaperOption { label: (*label).clone(), text: String::new() })
                .collect();
        }
    }
}
