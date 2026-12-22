//! What the printed pages themselves say: question headings, answer pages, and
//! which question numbers each paper should therefore have.

use std::collections::BTreeSet;

use ielts_domain::authored::AuthoredActivity;
use regex::Regex;

use super::map::{covered, Draft};
use super::{ImportInput, ImportPage};

/// A text layer shorter than this cannot be a page of prose.
const SPARSE_TEXT_CHARS: usize = 200;
/// No real block or paper overview is wider than this.
const MAX_RANGE: u32 = 40;
/// A number this far from the recognised ones is a misread.
const MAX_GAP: u32 = 40;
/// A page naming one of these is past the questions of a listening test.
const AFTER_THE_TEST: [&str; 7] = [
    "reading passage",
    "read the text",
    "audioscript",
    "audio script",
    "tapescript",
    "transcript",
    "听力原文",
];
/// Question pages say what to do; scripts, answer sheets and keys do not. The
/// capitals tell an instruction from a script's "you complete the form".
const QUESTION_INSTRUCTIONS: [&str; 11] = [
    "Complete the",
    "Choose the correct",
    "Choose TWO",
    "Choose THREE",
    "Label the",
    "Write the correct letter",
    "NO MORE THAN",
    "Write no more than",
    "ONE WORD",
    "Write one word",
    "Answer the questions below",
];
/// An answer key's title in English is made of these and numbers.
const TITLE_WORDS: [&str; 16] = [
    "answers", "answer", "solutions", "explanations", "key", "ielts", "listening", "reading",
    "academic", "practice", "test", "section", "part", "passage", "and", "to",
];
/// A longer Chinese line that mentions 答案 is a sentence.
const MAX_CHINESE_TITLE: usize = 8;

/// "Questions 1-6" anywhere, and a heading line "Question 13".
pub(super) fn printed_ranges(text: &str) -> Vec<(u32, u32)> {
    let patterns = [
        r"(?i)questions?\s+(\d{1,3})\s*(?:-|–|—|to|and|&)\s*(\d{1,3})\b",
        r"(?m)^[ \t]*(?:Question|QUESTION)[ \t]+(\d{1,3})[ \t]*[:.]?(?:[ \t]*\r?$|[ \t]+(?:Choose|Which|What|Complete|Label|Write)\b)",
    ];
    let mut out = Vec::new();
    for pattern in patterns {
        let Ok(heading) = Regex::new(pattern) else { continue };
        for hit in heading.captures_iter(text) {
            let start = hit[1].parse::<u32>().ok();
            let end = hit.get(2).map_or(start, |end| end.as_str().parse().ok());
            let range = start.zip(end);
            out.extend(range.filter(|(a, b)| *a >= 1 && a <= b && b - a < MAX_RANGE));
        }
    }
    out
}

fn chars(page: &ImportPage) -> usize {
    page.text.trim().chars().count()
}

/// A page with a picture and no readable text layer.
pub(super) fn is_scan(page: &ImportPage) -> bool {
    page.image.is_some() && chars(page) < SPARSE_TEXT_CHARS
}

fn is_answer_title(line: &str) -> bool {
    // Dots and rules are room to write in, or lead to a page number.
    if line.contains("..") || line.contains("__") {
        return false;
    }
    if is_chinese_answer_title(line) {
        return true;
    }
    let line = line.to_lowercase();
    if line.contains("answer key") {
        return true;
    }
    let words: Vec<&str> =
        line.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let in_title = |word: &&str| TITLE_WORDS.contains(word) || word.parse::<u8>().is_ok();
    // "Answer" alone heads a column of a form, "Solutions" a part of some notes.
    let whose = words.contains(&"listening") || words.contains(&"reading");
    let unclear = words.contains(&"answer") || words.contains(&"solutions");
    (words.contains(&"answers") || (unclear && whose)) && words.iter().all(in_title)
}

/// Further down a page these head a map's legend, some notes or one answer.
fn is_title_at_the_top(line: &str) -> bool {
    let title = line.trim().trim_end_matches([':', '：']);
    matches!(title, "KEY" | "Solutions" | "SOLUTIONS" | "答案")
}

/// "答案" and "听力答案解析", not "选择正确答案", "答案：B" or "答案见第10页".
fn is_chinese_answer_title(line: &str) -> bool {
    let mut line = line.trim();
    let named = line.contains("参考答案");
    if named {
        line = line.trim_end_matches([':', '：']);
    }
    let length = line.chars().filter(|c| !c.is_whitespace()).count();
    let ends = ["答案", "解析", "详解"].iter().any(|end| line.ends_with(end));
    let short = length <= MAX_CHINESE_TITLE && ends && line.contains("答案");
    (named || short) && !line.contains(['写', '填', '选', '见', ':', '：'])
}

/// Where the line starts that turns a page into an answer key.
fn answer_title(text: &str) -> Option<usize> {
    let mut start = 0;
    let mut top = true;
    for line in text.split_inclusive('\n') {
        if is_answer_title(line) || (top && is_title_at_the_top(line)) {
            return Some(start);
        }
        top &= line.trim().is_empty();
        start += line.len();
    }
    None
}

/// What a page prints before its answers: all of it on a question page, nothing
/// on an answer page without a title of its own.
fn question_text<'p>(page: &'p ImportPage, answers: &BTreeSet<u32>) -> &'p str {
    match answer_title(&page.text) {
        Some(start) => &page.text[..start],
        None if answers.contains(&page.number) => "",
        None => &page.text,
    }
}

/// The question numbers a page asks for, not those its answer key repeats.
pub(super) fn asked_ranges(page: &ImportPage, answers: &BTreeSet<u32>) -> Vec<(u32, u32)> {
    printed_ranges(question_text(page, answers))
}

/// Pages positively recognised as answer pages: the text says so, or a scan
/// without a question heading among mostly text pages. In a fully scanned PDF
/// none can be told apart.
pub(super) fn answer_pages(pages: &[ImportPage]) -> BTreeSet<u32> {
    let scans = pages.iter().filter(|page| is_scan(page)).count();
    let texts = pages.iter().filter(|page| chars(page) >= SPARSE_TEXT_CHARS).count();
    let lone_scan = |page: &ImportPage| {
        is_scan(page) && scans < texts && printed_ranges(&page.text).is_empty()
    };
    pages
        .iter()
        .filter(|page| answer_title(&page.text).is_some() || lone_scan(page))
        .map(|page| page.number)
        .collect()
}

/// The numbers each paper should have: those its replies declare, and those
/// printed on its own pages. Nothing is taken from a page whose owner is unclear.
pub(super) fn expected_numbers(
    drafts: &[Draft],
    input: &ImportInput,
    answers: &BTreeSet<u32>,
) -> Vec<BTreeSet<u32>> {
    let known: Vec<BTreeSet<u32>> = drafts.iter().map(|draft| covered(&draft.groups)).collect();
    let pages: Vec<(u32, Vec<(u32, u32)>)> =
        input.pages.iter().map(|page| (page.number, asked_ranges(page, answers))).collect();
    (0..drafts.len())
        .map(|index| {
            let mut expected = drafts[index].declared.clone();
            for (page, ranges) in &pages {
                let owned = owned_numbers(drafts, &known, index, *page, ranges, input.activity);
                expected.extend(owned);
            }
            expected.retain(|number| near(&known[index], *number));
            expected.retain(|number| !drafts[index].examples.contains(number));
            expected
        })
        .collect()
}

fn near(known: &BTreeSet<u32>, number: u32) -> bool {
    match (known.first(), known.last()) {
        (Some(&first), Some(&last)) => number + MAX_GAP >= first && number <= last + MAX_GAP,
        _ => true,
    }
}

/// A heading is this paper's when its page is this paper's alone, or when the
/// page is shared and the range touches numbers the paper already has.
fn owned_numbers(
    drafts: &[Draft],
    known: &[BTreeSet<u32>],
    index: usize,
    page: u32,
    ranges: &[(u32, u32)],
    activity: AuthoredActivity,
) -> BTreeSet<u32> {
    let draft = &drafts[index];
    let sole = drafts.len() == 1;
    let holds = |other: &Draft| other.pages.contains(&page);
    // One listening test, or one article split up: every question page is its own.
    let all_mine = sole
        && (activity == AuthoredActivity::Listening || draft.one_article || draft.pages.is_empty());
    if !all_mine && !holds(draft) {
        return BTreeSet::new();
    }
    let others: Vec<usize> =
        (0..drafts.len()).filter(|&other| other != index && holds(&drafts[other])).collect();
    let exclusive = all_mine || (holds(draft) && others.is_empty());
    let own: BTreeSet<u32> = known[index].union(&draft.declared).copied().collect();
    let touches = |range: &(u32, u32)| exclusive || own.range(range.0..=range.1).next().is_some();
    let free = |number: &u32| !others.iter().any(|&other| known[other].contains(number));
    let mine = ranges.iter().copied().filter(touches);
    mine.flat_map(|(start, end)| start..=end).filter(free).collect()
}

/// Listening tests share their question numbers, so one reply would mix their
/// answers. Scanned question pages cannot show it.
pub(super) fn holds_several_tests(pages: &[ImportPage]) -> bool {
    let answers = answer_pages(pages);
    names_several_tests(pages, &answers) || numbering_restarts(pages, &answers)
}

/// Two different "Test N" headings on question pages.
fn names_several_tests(pages: &[ImportPage], answers: &BTreeSet<u32>) -> bool {
    let Ok(heading) = Regex::new(
        r"(?m)^[ \t]*(?:PRACTICE |Practice )?(?:TEST|Test)[ \t]+(\d{1,2})(?:[ \t]*[-–:|]?[ \t]*(?:LISTENING|Listening))?[ \t]*\r?$",
    ) else {
        return false;
    };
    let mut tests = BTreeSet::new();
    // Covers and contents pages list tests without printing questions.
    for page in pages.iter().filter(|page| !asked_ranges(page, answers).is_empty()) {
        let text = question_text(page, answers);
        tests.extend(heading.captures_iter(text).map(|hit| hit[1].to_string()));
    }
    tests.len() > 1
}

/// Question pages that start from 1 again after the last part.
fn numbering_restarts(pages: &[ImportPage], answers: &BTreeSet<u32>) -> bool {
    let mut reached_last_part = false;
    for page in pages {
        let whole = one_line(&page.text).to_lowercase();
        if AFTER_THE_TEST.iter().any(|name| whole.contains(name)) {
            return false;
        }
        let ranges = asked_ranges(page, answers);
        let from_one = ranges.iter().any(|range| range.0 == 1);
        if reached_last_part && from_one && instructs(question_text(page, answers)) {
            return true;
        }
        // An overview lists every part on one page.
        reached_last_part |= !from_one && ranges.iter().any(|range| range.0 >= 31);
    }
    false
}

fn instructs(text: &str) -> bool {
    let text = one_line(text);
    QUESTION_INSTRUCTIONS.iter().any(|phrase| text.contains(phrase))
}

/// Phrases may be broken over lines.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
