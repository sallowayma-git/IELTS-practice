//! Locate quoted writing feedback and vocabulary in the original essay.

use std::{ops::Range, sync::LazyLock};

use regex::{Regex, RegexBuilder};

static EDGE_PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A[\p{P} ]+|[\p{P} ]+\z").expect("valid edge punctuation pattern")
});

/// Find a one-based occurrence and return a half-open UTF-16 range in the essay.
///
/// The exact normalized matches take priority. If there are too few, count
/// the nonoverlapping Unicode case-insensitive matches from the beginning.
pub fn locate(essay: &str, quote: &str, occurrence: usize) -> Option<(u32, u32)> {
    locate_impl(essay, quote, occurrence, false)
}

/// Keep quoted edge punctuation and whitespace present at the located span.
pub(super) fn locate_review_quote(
    essay: &str,
    quote: &str,
    occurrence: usize,
) -> Option<(u32, u32)> {
    locate_impl(essay, quote, occurrence, true)
}

fn locate_impl(
    essay: &str,
    quote: &str,
    occurrence: usize,
    keep_quoted_edges: bool,
) -> Option<(u32, u32)> {
    let Some(index) = occurrence.checked_sub(1) else {
        tracing::debug!("Writing anchor requires a positive occurrence");
        return None;
    };
    let quote = NormalizedText::new(quote);
    let needle_range = trimmed_range(&quote.text);
    let needle = &quote.text[needle_range.clone()];
    if needle.is_empty() {
        tracing::debug!("Writing anchor has no usable quote");
        return None;
    }

    let essay = NormalizedText::new(essay);
    if keep_quoted_edges && needle.len() != quote.text.len() {
        if let Some((start, matched)) = essay.text.match_indices(&quote.text).nth(index) {
            return essay.original_range(start..start + matched.len());
        }
        if let Some(pattern) = case_insensitive_pattern(&quote.text) {
            let mut matches = pattern.find_iter(&essay.text).peekable();
            if matches.peek().is_some() {
                // Keep the ordinal tied to the complete quote when it occurs in the essay.
                return matches
                    .nth(index)
                    .and_then(|matched| essay.original_range(matched.range()));
            }
        }
    }
    let range = trimmed_range(&essay.text);
    let haystack = &essay.text[range.clone()];
    let found = haystack
        .match_indices(needle)
        .nth(index)
        .map(|(start, matched)| start..start + matched.len())
        .or_else(|| find_case_insensitive(haystack, needle, index))
        .and_then(|matched| {
            let mut original = range.start + matched.start..range.start + matched.end;
            if keep_quoted_edges {
                let leading = &quote.text[..needle_range.start];
                let trailing = &quote.text[needle_range.end..];
                if essay.text[..original.start].ends_with(leading) {
                    original.start -= leading.len();
                }
                if essay.text[original.end..].starts_with(trailing) {
                    original.end += trailing.len();
                }
            }
            essay.original_range(original)
        });
    if found.is_none() {
        tracing::debug!("Writing anchor could not be located");
    }
    found
}

pub(super) fn occurrence_for(essay: &str, quote: &str, utf16_start: u32) -> Option<usize> {
    let quote = NormalizedText::new(quote);
    let needle = &quote.text[trimmed_range(&quote.text)];
    if needle.is_empty() {
        return None;
    }
    let essay = NormalizedText::new(essay);
    let range = trimmed_range(&essay.text);
    essay.text[range.clone()]
        .match_indices(needle)
        .position(|(start, _)| essay.utf16_offsets[range.start + start] == utf16_start as usize)
        .map(|index| index + 1)
}

fn find_case_insensitive(haystack: &str, needle: &str, index: usize) -> Option<Range<usize>> {
    let pattern = case_insensitive_pattern(needle)?;
    let matched = pattern.find_iter(haystack).nth(index)?;
    Some(matched.range())
}

fn case_insensitive_pattern(needle: &str) -> Option<Regex> {
    RegexBuilder::new(&regex::escape(needle))
        .case_insensitive(true)
        .build()
        .ok()
}

fn trimmed_range(text: &str) -> Range<usize> {
    let mut range = 0..text.len();
    for edge in EDGE_PUNCTUATION.find_iter(text) {
        if edge.start() == 0 {
            range.start = edge.end();
        } else {
            range.end = edge.start();
        }
    }
    range
}

struct NormalizedText {
    text: String,
    // At each normalized UTF-8 byte boundary, the original UTF-16 offset.
    // Searches only return character boundaries, never offsets within a scalar.
    utf16_offsets: Vec<usize>,
}

impl NormalizedText {
    fn new(original: &str) -> Self {
        let mut text = String::with_capacity(original.len());
        let mut utf16_offsets = vec![0];
        let mut utf16_offset = 0;

        for character in original.chars() {
            utf16_offset += character.len_utf16();
            let character = match character {
                '\u{2018}'..='\u{201b}' => '\'',
                '\u{201c}'..='\u{201f}' => '"',
                character if character.is_whitespace() => ' ',
                character => character,
            };
            if character == ' ' && text.ends_with(' ') {
                // The normalized space still covers all the original whitespace.
                utf16_offsets[text.len()] = utf16_offset;
            } else {
                text.push(character);
                utf16_offsets.resize(text.len() + 1, utf16_offset);
            }
        }
        Self {
            text,
            utf16_offsets,
        }
    }

    fn original_range(&self, range: Range<usize>) -> Option<(u32, u32)> {
        let start = u32::try_from(self.utf16_offsets[range.start]).ok()?;
        let end = u32::try_from(self.utf16_offsets[range.end]).ok()?;
        Some((start, end))
    }
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/writing_anchor.rs"]
mod tests;
