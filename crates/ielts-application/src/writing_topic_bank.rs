use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use ielts_db::BundledDictionary;
use ielts_domain::dto::{ChunkOrigin, LexicalSource, TopicChunk, TopicGroup, WritingLexicalV1};
use regex::Regex;
use serde::Deserialize;

const MAX_GROUPS: usize = 4;
const MAX_CHUNKS: usize = 6;
pub(super) const MAX_AI_GROUPS: usize = 2;
const MAX_AI_CHUNKS: usize = 3;

static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{L}\p{N}][\p{L}\p{M}\p{N}]*(?:['’‘\-][\p{L}\p{N}][\p{L}\p{M}\p{N}]*)*")
        .expect("valid topic bank word pattern")
});
static LINE_BREAK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\r\n|[\r\n\x0B\u{0085}\u{2028}]").expect("valid line break pattern")
});
static BANK: LazyLock<Option<TopicBank>> = LazyLock::new(|| {
    let json = include_str!("../../../assets/writing/topic-chunks.v1.json");
    TopicBank::parse(json)
        .map_err(|error| tracing::error!(%error, "Invalid Task 2 topic bank"))
        .ok()
});

#[derive(Deserialize)]
pub(super) struct TopicBank {
    version: u32,
    themes: Vec<Theme>,
}

#[derive(Deserialize)]
struct Theme {
    key: String,
    category: String,
    label_zh: String,
    label_en: String,
    chunks: Vec<Chunk>,
}

#[derive(Deserialize)]
pub(super) struct Chunk {
    pub text: String,
    pub gloss: String,
    pub example: String,
    pub example_zh: String,
}

impl Chunk {
    fn to_topic_chunk(&self, origin: ChunkOrigin, used: Option<(u32, u32)>) -> TopicChunk {
        TopicChunk {
            text: self.text.trim().to_owned(),
            gloss: self.gloss.trim().to_owned(),
            example: self.example.trim().to_owned(),
            example_zh: self.example_zh.trim().to_owned(),
            used,
            origin,
        }
    }
}

pub(super) struct AiTopic {
    pub key: String,
    pub chunks: Vec<Chunk>,
}

pub(super) fn bundled_bank() -> Option<&'static TopicBank> {
    BANK.as_ref()
}

pub(super) fn run_bank_only(
    essay: &str,
    category: Option<&str>,
    dictionary: Option<&BundledDictionary>,
) -> WritingLexicalV1 {
    WritingLexicalV1 {
        synonyms: Vec::new(),
        upgrades: Vec::new(),
        topics: bundled_bank()
            .map(|bank| bank.groups(essay, category, dictionary, Vec::new()))
            .unwrap_or_default(),
        source: LexicalSource::BankOnly,
    }
}

impl TopicBank {
    fn parse(json: &str) -> Result<Self, String> {
        let bank: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        if bank.version != 1 {
            return Err(format!("unsupported version {}", bank.version));
        }
        Ok(bank)
    }

    pub(super) fn available_themes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.themes
            .iter()
            .map(|theme| (theme.key.as_str(), theme.label_en.as_str()))
    }

    pub(super) fn groups(
        &self,
        essay: &str,
        category: Option<&str>,
        dictionary: Option<&BundledDictionary>,
        ai_topics: Vec<AiTopic>,
    ) -> Vec<TopicGroup> {
        let mut lemmas = Lemmas {
            dictionary,
            cache: HashMap::new(),
        };
        let essay = Essay::new(essay, &mut lemmas);
        let mut bank_phrases = HashSet::new();
        let mut groups: Vec<_> = self
            .themes
            .iter()
            .map(|theme| rank(theme, category, &essay, &mut lemmas, &mut bank_phrases))
            .collect();
        groups.sort_by_key(|group| Reverse(group.score));
        merge_ai(&mut groups, &essay, &mut lemmas, bank_phrases, ai_topics);

        // Keep two ranked themes even without hits. Include positive scores and
        // accepted AI themes up to the display cap, preserving rank order.
        let mut selected: Vec<_> = (0..groups.len().min(2)).collect();
        for (index, _) in groups
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(_, group)| !group.ai.is_empty())
        {
            selected.push(index);
        }
        for (index, group) in groups.iter().enumerate().skip(2) {
            if selected.len() == MAX_GROUPS || group.score == 0 {
                break;
            }
            if !selected.contains(&index) {
                selected.push(index);
            }
        }
        groups
            .into_iter()
            .enumerate()
            .filter(|(index, _)| selected.contains(index))
            .map(|(_, group)| group.into_topic_group())
            .collect()
    }
}

struct RankedTheme<'a> {
    theme: &'a Theme,
    used: Vec<TopicChunk>,
    ai: Vec<TopicChunk>,
    unused: Vec<TopicChunk>,
    score: usize,
}

impl RankedTheme<'_> {
    fn into_topic_group(self) -> TopicGroup {
        TopicGroup {
            key: self.theme.key.clone(),
            label_zh: self.theme.label_zh.clone(),
            label_en: self.theme.label_en.clone(),
            chunks: self
                .used
                .into_iter()
                .chain(self.ai)
                .chain(self.unused)
                .take(MAX_CHUNKS)
                .collect(),
        }
    }
}

fn rank<'a>(
    theme: &'a Theme,
    category: Option<&str>,
    essay: &Essay<'_>,
    lemmas: &mut Lemmas<'_>,
    bank_phrases: &mut HashSet<Vec<String>>,
) -> RankedTheme<'a> {
    let mut used = Vec::new();
    let mut unused = Vec::new();
    for chunk in &theme.chunks {
        let phrase = lemmas.phrase(&chunk.text);
        let range = essay.locate(&phrase);
        bank_phrases.insert(phrase);
        let target = if range.is_some() {
            &mut used
        } else {
            &mut unused
        };
        target.push(chunk.to_topic_chunk(ChunkOrigin::Bank, range));
    }
    let category_matches =
        category.is_some_and(|category| category.trim().eq_ignore_ascii_case(&theme.category));
    let score = used.len() * 2 + if category_matches { 3 } else { 0 };
    RankedTheme {
        theme,
        used,
        unused,
        ai: Vec::new(),
        score,
    }
}

fn merge_ai(
    groups: &mut [RankedTheme<'_>],
    essay: &Essay<'_>,
    lemmas: &mut Lemmas<'_>,
    mut seen: HashSet<Vec<String>>,
    ai_topics: Vec<AiTopic>,
) {
    if groups.is_empty() {
        return;
    }
    for topic in ai_topics.into_iter().take(MAX_AI_GROUPS) {
        let index = groups
            .iter()
            .position(|group| group.theme.key == topic.key.trim())
            .unwrap_or(0);
        let group = &mut groups[index];
        let remaining = MAX_AI_CHUNKS
            .min(MAX_CHUNKS.saturating_sub(group.used.len()))
            .saturating_sub(group.ai.len());
        let candidates = topic.chunks.iter().filter_map(|chunk| {
            let phrase = lemmas.phrase(&chunk.text);
            if phrase.len() < 2
                || chunk.gloss.trim().is_empty()
                || chunk.example.trim().is_empty()
                || chunk.example_zh.trim().is_empty()
                || chunk.example.split_whitespace().count() > 20
                || essay.locate(&phrase).is_some()
                || seen.contains(&phrase)
                || Essay::new(&chunk.example, lemmas).locate(&phrase).is_none()
            {
                return None;
            }
            seen.insert(phrase);
            Some(chunk.to_topic_chunk(ChunkOrigin::Ai, None))
        });
        group.ai.extend(candidates.take(remaining));
    }
}

struct Lemmas<'a> {
    dictionary: Option<&'a BundledDictionary>,
    cache: HashMap<String, String>,
}

impl Lemmas<'_> {
    fn word(&mut self, word: &str) -> String {
        let word = word.replace(['’', '‘'], "'").to_lowercase();
        if matches!(
            word.as_str(),
            "one's" | "their" | "his" | "her" | "my" | "our" | "your"
        ) {
            return word;
        }
        let dictionary = self.dictionary;
        self.cache
            .entry(word)
            .or_insert_with_key(|word| {
                dictionary
                    .and_then(|dictionary| dictionary.get(word))
                    .map(|entry| entry.normalized_term)
                    .unwrap_or_else(|| word.clone())
            })
            .clone()
    }

    fn phrase(&mut self, text: &str) -> Vec<String> {
        WORD.find_iter(text)
            .map(|word| self.word(word.as_str()))
            .collect()
    }
}

struct Essay<'a> {
    text: &'a str,
    words: Vec<regex::Match<'a>>,
    lemmas: Vec<String>,
}

impl<'a> Essay<'a> {
    fn new(text: &'a str, dictionary: &mut Lemmas<'_>) -> Self {
        let words: Vec<_> = WORD.find_iter(text).collect();
        let lemmas = words
            .iter()
            .map(|word| dictionary.word(word.as_str()))
            .collect();
        Self {
            text,
            words,
            lemmas,
        }
    }

    fn locate(&self, phrase: &[String]) -> Option<(u32, u32)> {
        if phrase.is_empty() {
            return None;
        }
        let start = self
            .lemmas
            .windows(phrase.len())
            .enumerate()
            .find_map(|(index, words)| {
                let words_match = words.iter().zip(phrase).all(|(word, pattern)| {
                    word == pattern
                        || pattern == "one's"
                            && matches!(
                                word.as_str(),
                                "their" | "his" | "her" | "my" | "our" | "your"
                            )
                });
                let span = &self.words[index..index + phrase.len()];
                let contiguous = span
                    .windows(2)
                    .all(|pair| phrase_gap(&self.text[pair[0].end()..pair[1].start()]));
                (words_match && contiguous).then_some(index)
            })?;
        let first = self.words[start];
        let last = self.words[start + phrase.len() - 1];
        Some((
            u32::try_from(self.text[..first.start()].encode_utf16().count()).ok()?,
            u32::try_from(self.text[..last.end()].encode_utf16().count()).ok()?,
        ))
    }
}

fn phrase_gap(gap: &str) -> bool {
    // A wrapped line remains part of a phrase. A blank line, paragraph marker,
    // or punctuation between tokens ends it. CRLF counts as one line break.
    gap.chars().all(char::is_whitespace)
        && !gap.contains(['\x0C', '\u{2029}'])
        && LINE_BREAK.find_iter(gap).nth(1).is_none()
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/writing_topic_bank.rs"]
mod tests;
