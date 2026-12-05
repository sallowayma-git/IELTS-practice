//! Rule-based data-description language for Writing Task 1.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use ielts_db::BundledDictionary;
use ielts_domain::dto::{ChunkOrigin, SynonymEntry, TopicChunk, TopicGroup};
use regex::Regex;
use serde::Deserialize;

use crate::writing_topic_bank::Chunk;

const CHUNK_LIMIT: usize = 8;
const SYNONYM_LIMIT: usize = 6;
const BANK_JSON: &str = include_str!("../../../assets/writing/task1-language.v1.json");

static BANK: LazyLock<Bank> =
    LazyLock::new(|| serde_json::from_str(BANK_JSON).expect("valid Task 1 language bank"));
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\p{L}[\p{L}\p{M}]*(?:['’][\p{L}\p{M}]+)*").expect("valid lexical word pattern")
});

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum ChartType {
    Line,
    Bar,
    Pie,
    Table,
    Mixed,
    Process,
    Map,
}

static CHART_MARKERS: LazyLock<[(ChartType, Regex); 7]> = LazyLock::new(|| {
    [
        (ChartType::Line, r"\bline\s+(?:graphs?|charts?)\b"),
        (ChartType::Bar, r"\bbar\s+(?:graphs?|charts?)\b"),
        (ChartType::Pie, r"\bpie\s+charts?\b"),
        (ChartType::Table, r"\btables?\b"),
        (ChartType::Map, r"\b(?:maps?|site plans?)\b"),
        (ChartType::Process, r"\b(?:process(?:es)?|flow\s*charts?)\b"),
        (ChartType::Mixed, r"\bmixed\b"),
    ]
    .map(|(kind, pattern)| (kind, Regex::new(pattern).expect("valid chart marker")))
});
static DIAGRAM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bdiagrams?\b").expect("valid diagram marker"));

fn classify(text: &str, allow_generic_diagram: bool) -> Option<ChartType> {
    let text = text.to_ascii_lowercase();
    let mut explicit = CHART_MARKERS
        .iter()
        .filter_map(|(kind, marker)| marker.is_match(&text).then_some(*kind));
    match (explicit.next(), explicit.next()) {
        (Some(_), Some(_)) => Some(ChartType::Mixed),
        (Some(kind), None) => Some(kind),
        (None, _) => {
            (allow_generic_diagram && DIAGRAM.is_match(&text)).then_some(ChartType::Process)
        }
    }
}

pub(super) fn detect_chart_type(prompt: Option<&str>, chart_facts: Option<&str>) -> ChartType {
    let first_fact = chart_facts.and_then(|facts| facts.lines().next());
    first_fact
        .and_then(|line| classify(line, false))
        .or_else(|| prompt.and_then(|prompt| classify(prompt, false)))
        .or_else(|| first_fact.and_then(|line| classify(line, true)))
        .or_else(|| prompt.and_then(|prompt| classify(prompt, true)))
        .unwrap_or(ChartType::Mixed)
}

#[derive(Deserialize)]
struct Bank {
    functions: Vec<Function>,
}

#[derive(Deserialize)]
struct Function {
    key: String,
    label_zh: String,
    chart_types: Vec<ChartType>,
    chunks: Vec<Chunk>,
    synonyms: BTreeMap<String, Vec<String>>,
}

struct Word {
    bytes: Range<usize>,
    utf16: Range<u32>,
    head: String,
}

fn words(text: &str) -> Vec<Word> {
    let mut end_byte = 0;
    let mut end_utf16 = 0;
    WORD.find_iter(text)
        .map(|word| {
            let start = end_utf16 + text[end_byte..word.start()].encode_utf16().count() as u32;
            end_byte = word.end();
            end_utf16 = start + word.as_str().encode_utf16().count() as u32;
            Word {
                bytes: word.range(),
                utf16: start..end_utf16,
                head: word.as_str().to_lowercase().replace('’', "'"),
            }
        })
        .collect()
}

fn word_window<'a>(essay: &str, words: &'a [Word], count: usize) -> Option<&'a [Word]> {
    let window = words.get(..count)?;
    window
        .windows(2)
        .all(|pair| {
            essay[pair[0].bytes.end..pair[1].bytes.start]
                .chars()
                .all(|ch| ch.is_whitespace() && ch != '\n' && ch != '\r')
        })
        .then_some(window)
}

fn first_use(essay: &str, tokens: &[Word], expression: &str) -> Option<(u32, u32)> {
    let needle = expression.split_whitespace().collect::<Vec<_>>();
    let count = needle.len();
    if count == 0 {
        return None;
    }
    tokens.windows(count).find_map(|window| {
        let window = word_window(essay, window, count)?;
        window
            .iter()
            .zip(&needle)
            .all(|(word, needle)| word.head == *needle)
            .then(|| (window[0].utf16.start, window[count - 1].utf16.end))
    })
}

pub(super) struct Task1Language {
    pub group: TopicGroup,
    pub synonyms: Vec<SynonymEntry>,
    pub covered_phrases: HashSet<&'static str>,
}

pub(super) fn select(
    essay: &str,
    prompt: Option<&str>,
    chart_facts: Option<&str>,
    dictionary: Option<&BundledDictionary>,
) -> Task1Language {
    let chart_type = detect_chart_type(prompt, chart_facts);
    let functions = BANK
        .functions
        .iter()
        .filter(|item| item.chart_types.contains(&chart_type))
        .collect::<Vec<_>>();
    let tokens = words(essay);
    Task1Language {
        group: TopicGroup {
            key: "data_description".into(),
            label_zh: "数据描述语言".into(),
            label_en: "Data description language".into(),
            chunks: select_chunks(essay, &tokens, &functions),
        },
        synonyms: select_synonyms(essay, &tokens, &functions, dictionary),
        covered_phrases: functions
            .iter()
            .flat_map(|item| item.chunks.iter().map(|chunk| chunk.text.as_str()))
            .collect(),
    }
}

fn select_chunks(essay: &str, words: &[Word], functions: &[&Function]) -> Vec<TopicChunk> {
    let mut used = Vec::new();
    let mut unused = Vec::with_capacity(functions.len());
    for function in functions {
        let mut fill = Vec::new();
        for chunk in &function.chunks {
            if let Some(span) = first_use(essay, words, &chunk.text) {
                used.push((chunk, Some(span)));
            } else {
                fill.push(chunk);
            }
        }
        unused.push(fill.into_iter());
    }
    used.sort_by_key(|(_, span)| span.map(|(start, end)| (start, u32::MAX - end)));
    let mut result = Vec::with_capacity(CHUNK_LIMIT);
    let mut seen = HashSet::new();
    let mut covered = Vec::new();
    for (chunk, span) in used {
        let anchored = span.expect("matched chunk has a span");
        if covered
            .iter()
            .any(|&(start, end)| start < anchored.1 && anchored.0 < end)
        {
            continue;
        }
        if seen.insert(chunk.text.as_str()) {
            covered.push(anchored);
            result.push(topic_chunk(chunk, span));
        }
        if result.len() == CHUNK_LIMIT {
            return result;
        }
    }
    loop {
        let before = result.len();
        for options in &mut unused {
            if let Some(chunk) = options.find(|chunk| seen.insert(chunk.text.as_str())) {
                result.push(topic_chunk(chunk, None));
            }
            if result.len() == CHUNK_LIMIT {
                return result;
            }
        }
        if result.len() == before {
            return result;
        }
    }
}

fn topic_chunk(chunk: &Chunk, used: Option<(u32, u32)>) -> TopicChunk {
    TopicChunk {
        text: chunk.text.clone(),
        gloss: chunk.gloss.clone(),
        example: chunk.example.clone(),
        example_zh: chunk.example_zh.clone(),
        used,
        origin: ChunkOrigin::Bank,
    }
}

struct Term<'a> {
    function: &'a Function,
    alternatives: &'a [String],
}

fn select_synonyms(
    essay: &str,
    words: &[Word],
    functions: &[&Function],
    dictionary: Option<&BundledDictionary>,
) -> Vec<SynonymEntry> {
    let lookup = functions
        .iter()
        .flat_map(|function| {
            function.synonyms.iter().map(move |(key, alternatives)| {
                (
                    key.as_str(),
                    Term {
                        function,
                        alternatives,
                    },
                )
            })
        })
        .collect::<BTreeMap<_, _>>();
    let longest = lookup
        .keys()
        .map(|term| term.split_whitespace().count())
        .max()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    let mut last_end = 0;
    for (index, first) in words.iter().enumerate() {
        if first.utf16.start < last_end {
            continue;
        }
        let preceding = index.checked_sub(1).and_then(|i| words.get(i));
        let Some((card, identity)) = match_synonym(
            essay,
            &words[index..],
            preceding,
            &lookup,
            longest,
            dictionary,
        ) else {
            continue;
        };
        if seen.insert(identity) {
            last_end = card.end;
            results.push(card);
        }
        if results.len() == SYNONYM_LIMIT {
            break;
        }
    }
    results
}

fn match_synonym(
    essay: &str,
    words: &[Word],
    preceding: Option<&Word>,
    lookup: &BTreeMap<&str, Term<'_>>,
    longest: usize,
    dictionary: Option<&BundledDictionary>,
) -> Option<(SynonymEntry, String)> {
    let first = words.first()?;
    // Most curated trend mappings are verb mappings. Skip an overtly nominal
    // use such as "an increase" or "a rise" where "grow" cannot substitute.
    if preceding.is_some_and(|word| {
        matches!(
            word.head.as_str(),
            "a" | "an" | "the" | "its" | "this" | "that"
        ) && essay[word.bytes.end..first.bytes.start]
            .chars()
            .all(char::is_whitespace)
    }) {
        return None;
    }
    let entry = dictionary.and_then(|dictionary| dictionary.get(&first.head));
    let base = entry
        .as_ref()
        .map_or(first.head.as_str(), |entry| entry.normalized_term.as_str());
    let head_exchange = entry
        .as_ref()
        .and_then(|entry| entry.payload.as_ref())
        .and_then(|payload| payload.get("exchange"))
        .and_then(|exchange| exchange.as_str());
    let inflection = head_exchange.and_then(|exchange| inflection_of(exchange, &first.head));

    // First seek any authored surface match, even if an ECDICT match is longer.
    for exact in [true, false] {
        for count in (1..=longest.min(words.len())).rev() {
            let Some(window) = word_window(essay, words, count) else {
                continue;
            };
            let source = phrase(first.head.as_str(), &window[1..]);
            let (key, inflection) = if exact {
                (source.clone(), None)
            } else {
                let Some(inflection) = inflection.filter(|_| base != first.head) else {
                    continue;
                };
                (phrase(base, &window[1..]), Some(inflection))
            };
            let Some(term) = lookup.get(key.as_str()) else {
                continue;
            };
            let last = &window[count - 1];
            if could_take_object(&key) && !has_intransitive_continuation(&essay[last.bytes.end..]) {
                continue;
            }
            let alternatives = alternatives(term, &source, inflection, dictionary);
            if alternatives.is_empty() {
                continue;
            }
            let original = &essay[first.bytes.start..last.bytes.end];
            let card = SynonymEntry {
                term: original.to_owned(),
                start: first.utf16.start,
                end: last.utf16.end,
                pos: position(&term.function.key, source.as_str()).into(),
                gloss: term.function.label_zh.clone(),
                alternatives,
                origin: Some(ChunkOrigin::Bank),
            };
            return Some((card, phrase(base, &window[1..])));
        }
    }
    None
}

fn could_take_object(term: &str) -> bool {
    matches!(
        term,
        "increase"
            | "increases"
            | "increased"
            | "increasing"
            | "decrease"
            | "decreases"
            | "decreased"
            | "decreasing"
    )
}

fn has_intransitive_continuation(mut tail: &str) -> bool {
    loop {
        tail = tail.trim_start();
        if tail.is_empty() || tail.starts_with(['.', ',', ';', ':', '!', '?', ')', ']']) {
            return true;
        }
        if [
            "year on year",
            "last year",
            "last month",
            "each year",
            "each month",
        ]
        .iter()
        .any(|prefix| {
            tail.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.is_empty() || suffix.starts_with(['.', ',', ';', ':', '!', '?', ')', ']'])
            })
        }) {
            return true;
        }
        let Some(word) = WORD.find(tail).filter(|word| word.start() == 0) else {
            // A bare percentage may express the amount of change.
            return tail
                .trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.')
                .starts_with('%');
        };
        match word.as_str().to_ascii_lowercase().as_str() {
            "by" | "from" | "to" | "at" | "in" | "over" | "after" | "before" | "during"
            | "until" | "between" | "throughout" | "within" | "for" | "and" | "but" | "while"
            | "since" | "then" | "again" => return true,
            "sharply" | "steeply" | "slightly" | "steadily" | "gradually" | "rapidly"
            | "slowly" | "significantly" | "considerably" | "substantially" | "moderately"
            | "marginally" | "dramatically" | "initially" | "subsequently" | "approximately"
            | "roughly" | "annually" | "monthly" => tail = &tail[word.end()..],
            _ => return false,
        }
    }
}

fn phrase(head: &str, rest: &[Word]) -> String {
    let mut value = head.to_owned();
    for word in rest {
        value.push(' ');
        value.push_str(&word.head);
    }
    value
}

fn position(function: &str, source: &str) -> &'static str {
    if function == "approximation" {
        "adv."
    } else if source.contains(' ') {
        "phr."
    } else {
        "v."
    }
}

fn forms(exchange: &str) -> impl Iterator<Item = (&str, &str)> {
    exchange
        .split('/')
        .filter_map(|part| part.split_once(':'))
        .filter(|(kind, form)| matches!(*kind, "p" | "d" | "i" | "3") && !form.is_empty())
}

fn inflection_of<'a>(exchange: &'a str, surface: &str) -> Option<&'a str> {
    let mut matching = forms(exchange).filter(|(_, form)| form.eq_ignore_ascii_case(surface));
    let (kind, _) = matching.next()?;
    // Ambiguous tense/participle forms may be projected only if the reader
    // knows which role they have. Exact curated inflections cover these cases.
    matching.all(|(other, _)| other == kind).then_some(kind)
}

fn alternatives(
    term: &Term<'_>,
    source: &str,
    inflection: Option<&str>,
    dictionary: Option<&BundledDictionary>,
) -> Vec<String> {
    let mut seen = HashSet::new();
    term.alternatives
        .iter()
        .filter_map(|alternative| match inflection {
            None => Some(alternative.clone()),
            Some(kind) => project_form(alternative, kind, dictionary?),
        })
        .filter(|alternative| {
            let normalized = alternative.to_lowercase();
            !normalized.is_empty() && normalized != source && seen.insert(normalized)
        })
        .collect()
}

fn project_form(alternative: &str, kind: &str, dictionary: &BundledDictionary) -> Option<String> {
    let (head, rest) = alternative.split_once(' ').unwrap_or((alternative, ""));
    let entry = dictionary.get(head)?;
    if entry.normalized_term != head {
        return None;
    }
    let exchange = entry.payload.as_ref()?.get("exchange")?.as_str()?;
    let (_, form) = forms(exchange).find(|(label, _)| *label == kind)?;
    if rest.is_empty() {
        Some(form.into())
    } else {
        Some(format!("{form} {rest}"))
    }
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/writing_task1_bank.rs"]
mod tests;
