use crate::{
    get_setting, lookup_term, normalize_term, upsert_setting, upsert_vocab, DbError, DbResult,
    UpsertVocabCommand,
};
use ielts_domain::domain::{Activity, AttemptStatus};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

const SPELLING: &str = "vocabulary-spelling";
const RECEIPTS: &str = "vocabulary-spelling-attempts";

pub(super) fn clear_list_evidence(conn: &Connection, list_id: &str, tag: &str) -> DbResult<()> {
    let path = match list_id {
        "spelling-errors-p1" => ("$.p1", "$.lastP1"),
        "spelling-errors-p4" => ("$.p4", "$.lastP4"),
        "spelling-errors-master" => ("$.count", "$.last"),
        _ => return Ok(()),
    };
    conn.execute(
        "UPDATE settings SET value_json=json_remove(value_json,?1,?2)
         WHERE namespace=?3 AND EXISTS (
           SELECT 1 FROM vocabulary_items AS item, json_each(item.tags_json) AS tag
           WHERE item.id=settings.key AND tag.value=?4
         )",
        rusqlite::params![path.0, path.1, SPELLING, tag],
    )?;
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningSpellingCandidate {
    term: String,
    user_input: String,
    question_id: String,
    section: Option<u8>,
    accepted_answers: Vec<String>,
    canonical_answer: String,
    reason_code: String,
    confidence: f64,
    token_index: usize,
    mode: String,
}

pub fn record_listening_spelling(
    conn: &Connection,
    attempt_id: &str,
    entries: &[ListeningSpellingCandidate],
) -> DbResult<u32> {
    if entries.len() > 200 {
        return Err(DbError::Validation(
            "too many listening spelling errors".into(),
        ));
    }
    if entries.is_empty() {
        return Ok(0);
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    if get_setting(&tx, RECEIPTS, attempt_id)?.is_some() {
        return Ok(0);
    }
    let attempt = crate::history::load_attempt(&tx, attempt_id)?;
    if attempt.activity != Activity::Listening || attempt.status != AttemptStatus::Completed {
        return Err(DbError::Validation(
            "spelling capture requires completed listening".into(),
        ));
    }
    let wrong: HashSet<_> = attempt
        .answers
        .iter()
        .filter(|answer| answer.is_correct == Some(false))
        .map(|answer| answer.question_id.as_str())
        .collect();
    let mut questions = HashSet::new();
    let mut recorded = 0;
    for entry in entries {
        if !wrong.contains(entry.question_id.as_str())
            || !questions.insert(entry.question_id.as_str())
            || normalize_term(&entry.term).is_empty()
            || entry.term.chars().count() > 50
            || !(0.0..=1.0).contains(&entry.confidence)
        {
            return Err(DbError::Validation(
                "invalid listening spelling candidate".into(),
            ));
        }

        let old_id: Option<String> = tx.query_row(
            "SELECT id FROM vocabulary_items WHERE normalized_term=?1 ORDER BY created_at,id LIMIT 1",
            [normalize_term(&entry.term)], |row| row.get(0),
        ).optional()?;
        let old = old_id.map(|id| crate::get_vocab(&tx, &id)).transpose()?;
        let mut tags = old
            .as_ref()
            .map(|item| item.tags.clone())
            .unwrap_or_default();
        let source = match entry.section {
            Some(1) => Some("listening-spelling-p1"),
            Some(4) => Some("listening-spelling-p4"),
            _ => None,
        };
        for tag in [Some("listening-spelling"), source].into_iter().flatten() {
            if !tags.iter().any(|existing| existing == tag) {
                tags.push(tag.into());
            }
        }
        let dictionary = lookup_term(&tx, &entry.term)?;
        let item = upsert_vocab(
            &tx,
            &UpsertVocabCommand {
                id: old.as_ref().map(|item| item.id.clone()),
                term: old
                    .as_ref()
                    .map(|item| item.term.clone())
                    .unwrap_or_else(|| entry.term.clone()),
                definition: dictionary
                    .found
                    .then_some(dictionary.definition)
                    .filter(|_| {
                        old.as_ref()
                            .and_then(|item| item.definition.as_ref())
                            .is_none()
                    }),
                phonetic: dictionary.phonetic.filter(|_| {
                    old.as_ref()
                        .and_then(|item| item.phonetic.as_ref())
                        .is_none()
                }),
                part_of_speech: dictionary.part_of_speech.filter(|_| {
                    old.as_ref()
                        .and_then(|item| item.part_of_speech.as_ref())
                        .is_none()
                }),
                example: dictionary.example.filter(|_| {
                    old.as_ref()
                        .and_then(|item| item.example.as_ref())
                        .is_none()
                }),
                source_asset_id: old
                    .as_ref()
                    .and_then(|item| item.source_asset_id.clone())
                    .or_else(|| attempt.asset_id.clone()),
                source_attempt_id: old
                    .as_ref()
                    .and_then(|item| item.source_attempt_id.clone())
                    .or_else(|| Some(attempt.id.clone())),
                tags,
            },
        )?;
        let old_meta = get_setting(&tx, SPELLING, &item.id)?
            .map(|value| value.value)
            .unwrap_or_default();
        let number = |key: &str| old_meta.get(key).and_then(Value::as_u64).unwrap_or(0);
        let latest = json!({
            "entry": entry,
            "assetId": attempt.asset_id,
            "attemptId": attempt.id,
            "submittedAt": attempt.submitted_at,
        });
        let evidence = json!({
                "count": number("count").saturating_add(1),
                "p1": number("p1").saturating_add(u64::from(entry.section == Some(1))),
                "p4": number("p4").saturating_add(u64::from(entry.section == Some(4))),
                "last": entry,
                "assetId": attempt.asset_id,
                "attemptId": attempt.id,
                "submittedAt": attempt.submitted_at,
                "lastP1": if entry.section == Some(1) { &latest } else { &old_meta["lastP1"] },
                "lastP4": if entry.section == Some(4) { &latest } else { &old_meta["lastP4"] },
        });
        upsert_setting(&tx, SPELLING, &item.id, &evidence)?;
        recorded += 1;
    }
    upsert_setting(&tx, RECEIPTS, attempt_id, &json!(recorded))?;
    tx.commit()?;
    Ok(recorded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_repeated_misses_once_per_attempt_and_keeps_core_membership() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        for id in ["first", "second"] {
            conn.execute(
                "INSERT INTO attempts (id, activity, mode, status, started_at, schema_version, created_at, updated_at)
                 VALUES (?1, 'listening', 'single', 'completed', datetime('now'), 1, datetime('now'), datetime('now'))",
                [id],
            ).unwrap();
            conn.execute(
                "INSERT INTO attempt_answers (attempt_id, question_id, answer_json, is_correct)
                 VALUES (?1, 'q1', '\"emporor\"', 0)",
                [id],
            )
            .unwrap();
        }
        let mut candidate: ListeningSpellingCandidate = serde_json::from_value(json!({
            "term": "emperor", "userInput": "emporor", "questionId": "q1", "section": 1,
            "acceptedAnswers": ["emperor"], "canonicalAnswer": "emperor", "reasonCode": "one_edit",
            "confidence": 0.9, "tokenIndex": 0, "mode": "single-token"
        }))
        .unwrap();
        assert_eq!(
            record_listening_spelling(&conn, "first", std::slice::from_ref(&candidate)).unwrap(),
            1
        );
        assert_eq!(
            record_listening_spelling(&conn, "first", std::slice::from_ref(&candidate)).unwrap(),
            0
        );
        candidate.section = Some(4);
        assert_eq!(
            record_listening_spelling(&conn, "second", &[candidate]).unwrap(),
            1
        );
        let item = crate::get_vocab(&conn, "vocab-core-00000").unwrap();
        assert!(item.tags.iter().any(|tag| tag == "ielts-core"));
        assert!(item.tags.iter().any(|tag| tag == "listening-spelling-p1"));
        assert!(item.tags.iter().any(|tag| tag == "listening-spelling-p4"));
        let meta = get_setting(&conn, SPELLING, &item.id)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(meta["count"], 2);
        assert_eq!(meta["p1"], 1);
        assert_eq!(meta["p4"], 1);
        assert_eq!(meta["last"]["userInput"], "emporor");
    }
}
