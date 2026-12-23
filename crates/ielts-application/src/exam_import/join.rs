//! Joins the replies that together make one paper. Page parts overlap, so a
//! question or paragraph can arrive twice, the first copy cut off.

use std::collections::BTreeSet;

use ielts_domain::authored::{Block, PaperOption, Question, TaskGroup};

use super::map::{covered, number_of, Draft};

/// A shorter text that only starts another is not taken for a cut-off copy.
const MIN_PARTIAL_CHARS: usize = 40;

/// Halves of a large PDF can hold several passages.
pub(super) fn same_paper(a: &Draft, b: &Draft) -> bool {
    let agree = |a: &Option<String>, b: &Option<String>| a.is_none() || b.is_none() || a == b;
    agree(&a.category, &b.category) && agree(&a.test_label, &b.test_label)
}

pub(super) fn absorb(into: &mut Draft, part: Draft) {
    if into.title.is_empty() {
        into.title = part.title;
    }
    into.category = into.category.take().or(part.category);
    into.test_label = into.test_label.take().or(part.test_label);
    for (key, paragraph) in part.paragraphs {
        let known = into.paragraphs.iter_mut().find(|(_, known)| {
            known.label == paragraph.label && same_text(&known.text, &paragraph.text)
        });
        match known {
            Some((_, known)) if paragraph.text.len() > known.text.len() => *known = paragraph,
            Some(_) => {}
            None => into.paragraphs.push((key, paragraph)),
        }
    }
    for (_, group) in part.groups {
        absorb_group(into, group);
    }
    into.images.extend(part.images);
    into.anchors.extend(part.anchors);
    into.pages.extend(part.pages);
    into.declared.extend(part.declared);
    into.examples.extend(part.examples);
}

fn same_text(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long || (short.len() >= MIN_PARTIAL_CHARS && long.starts_with(short))
}

fn absorb_group(into: &mut Draft, mut group: TaskGroup) {
    let numbers = group_numbers(&group);
    let twin = into
        .groups
        .iter()
        .position(|(_, known)| !group_numbers(known).is_disjoint(&numbers));
    // Questions another group already has stay where they are.
    let elsewhere: BTreeSet<u32> = into
        .groups
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != twin)
        .flat_map(|(_, (_, known))| group_numbers(known))
        .collect();
    group.questions.retain(|question| !elsewhere.contains(&number_of(question)));
    match twin {
        Some(index) => {
            let (first, known) = &mut into.groups[index];
            merge_group(known, group);
            *first = known.questions.first().map_or(*first, number_of);
        }
        None => {
            if let Some(first) = group.questions.first().map(number_of) {
                into.groups.push((first, group));
            }
        }
    }
}

fn group_numbers(group: &TaskGroup) -> BTreeSet<u32> {
    covered(&[(0, group.clone())])
}

fn merge_group(into: &mut TaskGroup, part: TaskGroup) {
    if part.instructions.len() > into.instructions.len() {
        into.instructions = part.instructions;
    }
    longer_options(&mut into.options, part.options);
    merge_content(&mut into.content, part.content);
    into.allow_reuse |= part.allow_reuse;
    for question in part.questions {
        match into.questions.iter_mut().find(|known| known.id == question.id) {
            Some(known) => fill_question(known, question),
            None => into.questions.push(question),
        }
    }
    into.questions.sort_by_key(number_of);
    // A partial "choose TWO" leaves a second question inside the full one.
    let mut end = 0;
    into.questions.retain(|question| {
        let number = number_of(question);
        let keep = number >= end;
        if keep {
            end = number + question.points;
        }
        keep
    });
}

fn fill_question(into: &mut Question, copy: Question) {
    if copy.prompt.len() > into.prompt.len() {
        into.prompt = copy.prompt;
    }
    longer_options(&mut into.options, copy.options);
    if into.answer.is_empty() {
        into.answer = copy.answer;
    }
    into.points = into.points.max(copy.points);
}

fn longer_options(into: &mut Vec<PaperOption>, copy: Vec<PaperOption>) {
    let size = |options: &[PaperOption]| {
        options.iter().map(|option| option.label.len() + option.text.len()).sum::<usize>()
    };
    if size(&copy) > size(into) {
        *into = copy;
    }
}

fn written(blocks: &[Block]) -> String {
    serde_json::to_string(blocks).unwrap_or_default()
}

fn blank_ids(blocks: &[Block]) -> BTreeSet<String> {
    written(blocks)
        .split("[[")
        .skip(1)
        .filter_map(|rest| rest.split_once("]]"))
        .map(|(id, _)| id.to_string())
        .collect()
}

/// A fuller copy replaces the content; a continuation is appended.
fn merge_content(into: &mut Vec<Block>, mut part: Vec<Block>) {
    let known = blank_ids(into);
    let fuller = blank_ids(&part).is_superset(&known) && written(&part).len() > written(into).len();
    if fuller && (into.is_empty() || !known.is_empty()) {
        let pictures = into.iter().filter(|block| matches!(block, Block::Image { .. }));
        let lost: Vec<Block> = pictures.filter(|block| !part.contains(block)).cloned().collect();
        part.splice(0..0, lost);
        *into = part;
        return;
    }
    for block in part {
        let blanks = blank_ids(std::slice::from_ref(&block));
        let repeated = !blanks.is_empty() && blanks.is_subset(&blank_ids(into));
        if !repeated && !into.contains(&block) {
            into.push(block);
        }
    }
}
