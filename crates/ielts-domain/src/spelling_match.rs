//! One spelling rule for every dictation mode.
//!
//! The JS client mirrors this against `developer/tests/fixtures/spelling_match_cases.json`.
//! Both sides fold diacritics, ignore case and punctuation, and ignore spacing
//! when the expected answer is a phrase.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// ASCII replacement for a lowercase letter that NFKD does not decompose.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'ø' => "o",
        'ł' => "l",
        'đ' | 'ð' => "d",
        'ı' => "i",
        'þ' => "th",
        _ => return None,
    })
}

/// Lowercase, NFKD, drop combining marks, keep `[a-z0-9']`, turn everything
/// else into single spaces.
fn base_form(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().nfkd().filter(|c| !is_combining_mark(*c)) {
        match c {
            '\u{2018}' | '\u{2019}' | '\u{02bc}' => out.push('\''),
            'a'..='z' | '0'..='9' | '\'' => out.push(c),
            _ => match fold(c) {
                Some(ascii) => out.push_str(ascii),
                None => out.push(' '),
            },
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn compare_key(text: &str, strip_spaces: bool) -> String {
    let base = base_form(text);
    if strip_spaces { base.replace(' ', "") } else { base }
}

/// `a/b` accepts `a` or `b` only; a term without `/` accepts itself.
fn candidates(term: &str) -> Vec<&str> {
    if !term.contains('/') {
        return vec![term];
    }
    term.split('/').map(str::trim).filter(|part| !part.is_empty()).collect()
}

/// Whether `input` is an accepted spelling of `expected` (a term, optionally
/// with `/`-separated variants). Empty input is never correct.
pub fn spelling_matches(expected: &str, input: &str) -> bool {
    if base_form(input).is_empty() {
        return false;
    }
    candidates(expected).into_iter().any(|candidate| {
        let phrase = base_form(candidate).contains(' ');
        let key = compare_key(candidate, phrase);
        !key.is_empty() && key == compare_key(input, phrase)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Case {
        expected: String,
        input: String,
        correct: bool,
    }

    #[test]
    fn fixture_cases_hold() {
        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../developer/tests/fixtures/spelling_match_cases.json"
        ))
        .unwrap();
        assert!(cases.len() >= 30);
        for case in cases {
            assert_eq!(
                spelling_matches(&case.expected, &case.input),
                case.correct,
                "expected={:?} input={:?}",
                case.expected,
                case.input
            );
        }
    }
}
