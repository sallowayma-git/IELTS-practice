use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use ielts_domain::dto::{SentenceAnalysisHit, SentenceAnalysisLookup};
use sha2::{Digest, Sha256};
use tauri::State;

struct IndexedSentence {
    normalized: String,
    hit: SentenceAnalysisHit,
}

pub struct SentenceAnalysisState {
    root: PathBuf,
    exams: Mutex<HashMap<String, Vec<IndexedSentence>>>,
}

impl SentenceAnalysisState {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            exams: Mutex::default(),
        }
    }

    fn load(&self, exam_id: &str) -> Vec<IndexedSentence> {
        let path = self.root.join(format!("{exam_id}.json"));
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(%error, path = %path.display(), "sentence analysis pack unavailable");
                }
                return Vec::new();
            }
        };
        match serde_json::from_slice::<Vec<SentenceAnalysisHit>>(&bytes) {
            Ok(hits) => hits.into_iter().map(index).collect(),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "invalid sentence analysis pack");
                Vec::new()
            }
        }
    }
}

fn normalize(text: &str) -> String {
    collapse_whitespace(text)
        .chars()
        .map(|ch| match ch {
            '‘' | '’' | '‚' | '‛' => '\'',
            '“' | '”' | '„' | '‟' => '"',
            '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' => '-',
            other => other,
        })
        .collect()
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn index(mut hit: SentenceAnalysisHit) -> IndexedSentence {
    if hit.analysis.as_ref().is_some_and(|analysis| {
        analysis.text_hash != hex::encode(Sha256::digest(hit.text.as_bytes()))
    }) {
        hit.analysis = None;
    }
    IndexedSentence {
        normalized: normalize(&hit.text),
        hit,
    }
}

fn covered_end(selection: &str, sentence: &str, cursor: usize) -> Option<usize> {
    selection[cursor..]
        .match_indices(sentence)
        .find_map(|(offset, _)| {
            let start = cursor + offset;
            let end = start + sentence.len();
            let before = selection[..start].chars().next_back();
            let after = selection[end..].chars().next();
            (!before.is_some_and(char::is_alphanumeric)
                && !after.is_some_and(char::is_alphanumeric))
            .then_some(end)
        })
}

fn lookup(
    exam: &[IndexedSentence],
    selected: &str,
    passage: Option<&str>,
) -> SentenceAnalysisLookup {
    let selection = normalize(selected);
    let passage = passage.map(collapse_whitespace);
    let candidates = || {
        exam.iter().filter(|sentence| {
            !sentence.normalized.is_empty()
                && passage
                    .as_ref()
                    .is_none_or(|live| live.contains(&sentence.hit.text))
        })
    };
    let mut cursor = 0;
    let mut hits = candidates()
        .filter_map(|sentence| {
            cursor = covered_end(&selection, &sentence.normalized, cursor)?;
            Some(sentence.hit.clone())
        })
        .take(3)
        .collect::<Vec<_>>();
    if hits.is_empty() && !selection.is_empty() {
        if let Some(sentence) =
            candidates().find(|sentence| sentence.normalized.contains(&selection))
        {
            hits.push(sentence.hit.clone());
        }
    }
    let snapped_text = if hits.is_empty() {
        selected.trim().to_owned()
    } else {
        hits.iter()
            .map(|hit| hit.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    SentenceAnalysisLookup {
        miss: hits.is_empty() || hits.iter().any(|hit| hit.analysis.is_none()),
        hits,
        snapped_text,
    }
}

#[tauri::command]
pub fn sentence_analysis_lookup(
    state: State<'_, SentenceAnalysisState>,
    exam_id: String,
    selected_text: String,
    passage_text: Option<String>,
) -> SentenceAnalysisLookup {
    if exam_id.is_empty()
        || !exam_id
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-' || ch == b'_')
    {
        return lookup(&[], &selected_text, None);
    }
    let mut exams = state
        .exams
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let sentences = exams
        .entry(exam_id.clone())
        .or_insert_with(|| state.load(&exam_id));
    lookup(sentences, &selected_text, passage_text.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_domain::dto::SentenceAnalysis;

    fn exam() -> Vec<IndexedSentence> {
        [
            "They said “it works.”",
            "The team checked again.",
            "The findings held.",
        ]
        .into_iter()
        .enumerate()
        .map(|(idx, text)| {
            index(SentenceAnalysisHit {
                sentence_id: format!("test:A:{idx}"),
                text: text.into(),
                analysis: Some(SentenceAnalysis {
                    text_hash: hex::encode(Sha256::digest(text.as_bytes())),
                    skeleton: String::new(),
                    gist: String::new(),
                    nodes: Vec::new(),
                }),
            })
        })
        .collect()
    }

    #[test]
    fn snaps_a_selection_inside_one_sentence() {
        let hit = lookup(&exam(), "team checked", None);
        assert!(!hit.miss);
        assert_eq!(hit.snapped_text, "The team checked again.");
    }

    #[test]
    fn selects_all_fully_covered_sentences_in_order() {
        let hit = lookup(&exam(), "The team checked again.\nThe findings held.", None);
        assert_eq!(hit.hits.len(), 2);
        assert!(!hit.miss);
    }

    #[test]
    fn folds_curly_quotes() {
        assert_eq!(lookup(&exam(), r#"said "it works.""#, None).hits.len(), 1);
    }

    #[test]
    fn misses_unknown_or_stale_text() {
        assert!(lookup(&exam(), "Unknown phrase", None).miss);
        assert!(lookup(&exam(), "team checked", Some("The team checked later.")).miss);
    }
}
