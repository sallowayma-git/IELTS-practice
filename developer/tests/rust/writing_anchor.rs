use super::{locate, locate_review_quote};

fn original_slice(essay: &str, (start, end): (u32, u32)) -> String {
    let utf16: Vec<_> = essay.encode_utf16().collect();
    String::from_utf16(&utf16[start as usize..end as usize]).unwrap()
}

#[test]
fn normalizes_quotes_and_unicode_whitespace_and_recovers_the_raw_span() {
    let essay = "The “city’s\t\r\n\u{00a0}new” transport plan";
    let raw = original_slice(
        essay,
        locate(essay, "The \"city's new\" transport", 1).unwrap(),
    );
    assert_eq!(raw, "The “city’s\t\r\n\u{00a0}new” transport");
    let straight = "I reported \"today's\" data.";
    let raw = original_slice(
        straight,
        locate(straight, "reported “today’s” data", 1).unwrap(),
    );
    assert_eq!(raw, "reported \"today's\" data");
}

#[test]
fn trims_unicode_punctuation_and_whitespace_only_at_the_edges() {
    let essay = " \t【“Cafe, bus!”】\u{3000}";
    let range = locate(essay, " （『Cafe, bus!』） ", 1).unwrap();
    assert_eq!(original_slice(essay, range), "Cafe, bus");
    assert_eq!(locate(essay, "Cafe bus", 1), None);
}

#[test]
fn counts_nonoverlapping_occurrences() {
    let essay = "share share share";
    assert_eq!(locate(essay, "share", 2), Some((6, 11)));
    assert_eq!(locate(essay, "share", 3), Some((12, 17)));
    assert_eq!(locate(essay, "share", 4), None);
    assert_eq!(locate("aaaa", "aa", 2), Some((2, 4)));
}

#[test]
fn review_counts_occurrences_of_the_complete_quote_with_punctuation() {
    let essay = "A useful strategy is clear. A useful strategy, however, can change.";
    let start = "A useful strategy is clear. ".len() as u32;
    let quote = "A useful strategy,";
    assert_eq!(
        locate_review_quote(essay, quote, 1),
        Some((start, start + quote.len() as u32))
    );
    assert_eq!(
        locate_review_quote(essay, "a useful strategy,", 1),
        locate_review_quote(essay, quote, 1)
    );
    assert_eq!(locate_review_quote(essay, quote, 2), None);
    assert_eq!(
        locate_review_quote(essay, "A useful strategy;", 1),
        Some((0, 17))
    );
    assert_eq!(locate(essay, quote, 1), Some((0, 17)));
}

#[test]
fn uses_the_requested_exact_occurrence_before_case_insensitive_matches() {
    let essay = "ITEM item Item item";
    assert_eq!(locate(essay, "item", 1), Some((5, 9)));
    assert_eq!(locate(essay, "item", 2), Some((15, 19)));
    assert_eq!(locate(essay, "item", 3), Some((10, 14)));
    assert_eq!(locate(essay, "item", 5), None);
}

#[test]
fn fallback_treats_the_quote_as_literal_and_uses_unicode_simple_case_folding() {
    let essay = "🚌  CAFÉ (K+) and CAfé (K+).";
    let range = locate(essay, "café (k+) and café (k+)", 1).unwrap();
    // A closing bracket at the quote's edge is removed. Internal punctuation is literal.
    assert_eq!(original_slice(essay, range), "CAFÉ (K+) and CAfé (K+");
    assert_eq!(locate("Straße", "straße", 1), Some((0, 6)));
    assert_eq!(locate("Straße", "STRASSE", 1), None);
}

#[test]
fn returns_original_utf16_offsets_with_cjk_and_surrogate_pairs() {
    let essay = "“中😀言\r\n  市场🚍变化。”";
    let range = locate(essay, "😀言 市场🚍", 1).unwrap();
    assert_eq!(range, (2, 13));
    assert_eq!(original_slice(essay, range), "😀言\r\n  市场🚍");
}

#[test]
fn drops_empty_unmatched_and_zero_occurrence_quotes() {
    assert_eq!(locate("an essay", "", 1), None);
    assert_eq!(locate("an essay", "， “…”   ", 1), None);
    assert_eq!(locate("an essay", "unrelated", 1), None);
    assert_eq!(locate("an essay", "essay", 0), None);
    assert_eq!(locate("。 ", "essay", 1), None);
}
