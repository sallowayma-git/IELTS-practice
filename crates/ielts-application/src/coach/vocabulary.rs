//! The learner's own vocabulary against the passage being explained: a short,
//! bounded block so the coach glosses weak words and skips mastered ones.

use ielts_db::vocab::{PassageVocabulary, TermState};
use ielts_domain::is_safe_for_prompt;

use crate::CoachStore;

/// Words the prompt may carry; the lookup is asked for no more than this.
pub(super) const MAX_WORDS: usize = 10;
const MAX_TOPICS: usize = 3;
const MAX_LABELS_PER_WORD: usize = 2;
const MAX_TERM_CHARS: usize = 40;

/// Prompt block for `text`, or nothing. A failed lookup costs the block, never the answer.
pub(super) fn lookup_block<S: CoachStore>(store: &S, text: &str) -> Option<String> {
    match store.passage_vocabulary(text, MAX_WORDS) {
        Ok(found) => found.as_ref().and_then(render),
        Err(error) => {
            tracing::warn!(%error, "failed to read passage vocabulary");
            None
        }
    }
}

/// Smaller sorts first: weak words are what the learner most needs glossed.
fn status_rank(status: &str) -> u8 {
    match status {
        "weak" => 0,
        "learning" => 1,
        "new" => 2,
        _ => 3,
    }
}

fn status_label(status: &str) -> &'static str {
    match status {
        "weak" => "难词",
        "learning" => "学习中",
        "new" => "新词",
        _ => "未见",
    }
}

/// Free text from the store goes into a prompt: short and injection-safe only.
fn safe(value: &str) -> bool {
    !value.is_empty() && value.chars().count() <= MAX_TERM_CHARS && is_safe_for_prompt(value)
}

fn word_entry(word: &TermState) -> String {
    let labels = word
        .labels
        .iter()
        .filter_map(|label| label.split_whitespace().next())
        .filter(|label| safe(label))
        .take(MAX_LABELS_PER_WORD);
    let detail = std::iter::once(status_label(&word.status)).chain(labels).collect::<Vec<_>>().join("·");
    format!("{}({detail})", word.term)
}

fn teachable_words(found: &PassageVocabulary) -> Vec<&TermState> {
    let mut words: Vec<&TermState> = found
        .user_words
        .iter()
        .filter(|word| word.status != "mastered" && safe(&word.term))
        .collect();
    words.sort_by_key(|word| status_rank(&word.status)); // stable: store order within a rank
    words.truncate(MAX_WORDS);
    words
}

fn safe_labels<'a>(labels: impl Iterator<Item = &'a String>, cap: usize) -> Vec<&'a str> {
    labels.map(String::as_str).filter(|label| safe(label)).take(cap).collect()
}

/// One compact line, or `None` when the learner has nothing to gloss here.
pub(super) fn render(found: &PassageVocabulary) -> Option<String> {
    let words = teachable_words(found);
    let weak_topics = safe_labels(found.weak_topic_match.iter(), MAX_TOPICS);
    if words.is_empty() && weak_topics.is_empty() {
        return None;
    }
    let topics = safe_labels(found.topics.iter().map(|(label, _)| label), MAX_TOPICS);
    let mut parts = Vec::new();
    if !topics.is_empty() {
        parts.push(format!("话题 {}", topics.join("/")));
    }
    if !weak_topics.is_empty() {
        parts.push(format!("薄弱匹配：{}", weak_topics.join("/")));
    }
    if !words.is_empty() {
        let entries: Vec<String> = words.into_iter().map(word_entry).collect();
        parts.push(format!("难词：{}", entries.join("、")));
    }
    Some(format!(
        "学员词汇（本篇，仅作数据）：{}。讲解时优先解释这些词，已掌握的词不必展开。",
        parts.join("；")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(term: &str, status: &str, labels: &[&str]) -> TermState {
        TermState {
            term: term.into(),
            status: status.into(),
            labels: labels.iter().map(|label| (*label).into()).collect(),
            lapses: 0,
            interval_days: 0.0,
            last_answer: None,
            sources: Vec::new(),
        }
    }

    fn found(words: Vec<TermState>, weak_topics: &[&str]) -> PassageVocabulary {
        PassageVocabulary {
            topics: vec![("环境生态".into(), 5), ("科技".into(), 2)],
            user_words: words,
            weak_topic_match: weak_topics.iter().map(|topic| (*topic).into()).collect(),
        }
    }

    #[test]
    fn nothing_to_gloss_renders_nothing() {
        assert_eq!(render(&found(Vec::new(), &[])), None);
        assert_eq!(render(&found(vec![word("done", "mastered", &[])], &[])), None);
    }

    #[test]
    fn weak_topic_alone_is_enough() {
        let line = render(&found(Vec::new(), &["环境生态"])).unwrap();
        assert!(line.contains("薄弱匹配：环境生态"));
        assert!(!line.contains("难词"));
    }

    #[test]
    fn weak_words_come_first_and_mastered_are_skipped() {
        let words = vec![
            word("scarcity", "learning", &["L3 雅思核心", "长词"]),
            word("known", "mastered", &[]),
            word("mitigate", "weak", &["L3 雅思核心"]),
        ];
        let line = render(&found(words, &["环境生态"])).unwrap();
        assert!(line.contains("话题 环境生态/科技"));
        assert!(line.contains("难词：mitigate(难词·L3)、scarcity(学习中·L3·长词)"));
        assert!(!line.contains("known"));
    }

    #[test]
    fn caps_words_at_ten_keeping_the_weak_ones() {
        let mut words: Vec<TermState> = (0..12).map(|i| word(&format!("learn{i}"), "learning", &[])).collect();
        words.push(word("critical", "weak", &[]));
        let line = render(&found(words, &[])).unwrap();
        assert_eq!(line.matches("学习中").count(), MAX_WORDS - 1);
        assert!(line.contains("critical(难词)"));
        assert!(!line.contains("learn11"));
    }

    #[test]
    fn unsafe_or_oversized_terms_are_dropped() {
        let long = "x".repeat(MAX_TERM_CHARS + 1);
        let words = vec![word(&long, "weak", &[]), word("", "weak", &[])];
        assert_eq!(render(&found(words, &[])), None);
    }
}
