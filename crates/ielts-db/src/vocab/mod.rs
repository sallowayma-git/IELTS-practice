//! Vocabulary items and the one memory each word has.
//!
//! A word is remembered once, whatever lists it belongs to: `vocabulary_memory`
//! holds one row per reviewed word, and no row means a new word.

pub mod books;
pub mod list_membership;
pub mod core_lexicon;
pub mod expressions;
pub mod expression_study;
pub mod list_metadata;
mod answer_log;
mod dictation_known;
mod dictation_stats;
pub mod listening_spelling;
pub mod progress;
pub mod projection;
pub mod wordlist;

pub use crate::review_schedule::ReviewState;
pub use answer_log::{
    list_vocab_answers, list_vocab_dictation_mistakes, record_vocab_answer,
    record_vocab_dictation_answer, record_recognition_answer, wordbook_answer_summary,
    DictationWrite, RecordVocabAnswerResult, WordbookAnswerSummary,
};
pub use dictation_known::{
    dismiss_vocab_dictation_mistakes, list_vocab_dictation_known_ids, set_vocab_dictation_known,
};
pub use dictation_stats::{load_vocab_dictation_mistake_facets, load_vocab_dictation_stats};
pub use projection::*;

use chrono::{DateTime, Utc};
use ielts_domain::{srs::Grade, LearningEventType};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::learning_events::{append_learning_event, NewLearningEvent};
use crate::review_schedule;
use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyItem {
    pub id: String,
    pub term: String,
    pub normalized_term: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonetic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of_speech: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_attempt_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    /// `None` is a new word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewState>,
    /// The word has been practised as dictation.
    #[serde(default)]
    pub dictated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertVocabCommand {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub term: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonetic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of_speech: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_attempt_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Canonical lookup/dedupe key: trims whitespace and surrounding punctuation
/// (a highlight like `“Abandon,”` must hit the same key as `abandon`).
pub fn normalize_term(term: &str) -> String {
    const EDGE_PUNCT: &str = ".,;:!?\"'()[]\u{201c}\u{201d}\u{2018}\u{2019}";
    term.trim_matches(|c: char| c.is_whitespace() || EDGE_PUNCT.contains(c))
        .to_ascii_lowercase()
}

/// UI placeholder written by older clients when a lookup missed. Never a real definition.
pub const PLACEHOLDER_DEFINITION: &str = "待补充释义";

/// `None` for blank text or the placeholder, so a merge never overwrites real data with it.
fn meaningful(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != PLACEHOLDER_DEFINITION)
}

fn find_vocab_id_by_normalized(conn: &Connection, normalized: &str) -> DbResult<Option<String>> {
    match conn.query_row(
        "SELECT id FROM vocabulary_items WHERE normalized_term = ?1
         ORDER BY created_at ASC, id ASC LIMIT 1",
        params![normalized],
        |r| r.get::<_, String>(0),
    ) {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn upsert_vocab(conn: &Connection, cmd: &UpsertVocabCommand) -> DbResult<VocabularyItem> {
    let term = cmd.term.trim();
    if term.is_empty() {
        return Err(DbError::Validation("term required".into()));
    }
    let normalized = normalize_term(term);
    let now = chrono::Utc::now().to_rfc3339();
    // One row per normalized word: an id-less save of a known word updates that row.
    let id = match cmd.id.clone().filter(|s| !s.trim().is_empty()) {
        Some(id) => id,
        None => find_vocab_id_by_normalized(conn, &normalized)?
            .unwrap_or_else(|| format!("vocab-{}", Uuid::new_v4())),
    };
    let tags_json =
        serde_json::to_string(&cmd.tags).map_err(|e| DbError::Message(e.to_string()))?;

    conn.execute(
        "INSERT INTO vocabulary_items (
            id, term, normalized_term, definition, phonetic, part_of_speech, example,
            source_asset_id, source_attempt_id, tags_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)
         ON CONFLICT(id) DO UPDATE SET
            term = excluded.term,
            normalized_term = excluded.normalized_term,
            definition = CASE
                WHEN definition IS NULL OR trim(definition) = '' OR definition = ?12
                    THEN excluded.definition
                ELSE definition END,
            phonetic = COALESCE(excluded.phonetic, phonetic),
            part_of_speech = COALESCE(excluded.part_of_speech, part_of_speech),
            example = COALESCE(excluded.example, example),
            source_asset_id = COALESCE(excluded.source_asset_id, source_asset_id),
            source_attempt_id = COALESCE(excluded.source_attempt_id, source_attempt_id),
            tags_json = (SELECT json_group_array(value) FROM (
                SELECT value FROM json_each(vocabulary_items.tags_json)
                UNION SELECT value FROM json_each(excluded.tags_json)
            )),
            updated_at = excluded.updated_at",
        params![
            id,
            term,
            normalized,
            meaningful(&cmd.definition),
            meaningful(&cmd.phonetic),
            meaningful(&cmd.part_of_speech),
            meaningful(&cmd.example),
            cmd.source_asset_id,
            cmd.source_attempt_id,
            tags_json,
            now,
            PLACEHOLDER_DEFINITION,
        ],
    )?;

    get_vocab(conn, &id)
}

const ITEM_SELECT: &str =
    "SELECT v.id, v.term, v.normalized_term, v.definition, v.phonetic, v.part_of_speech, v.example,
            v.source_asset_id, v.source_attempt_id, v.tags_json, v.created_at, v.updated_at,
            m.stability, m.difficulty, m.interval_days, m.due_at, m.last_reviewed_at, m.last_grade,
            m.correct_count, m.lapses,
            EXISTS (SELECT 1 FROM vocabulary_answer_log d WHERE d.item_id = v.id AND d.answer_mode = 'dictation')
       FROM vocabulary_items v LEFT JOIN vocabulary_memory m ON m.item_id = v.id";

pub fn get_vocab(conn: &Connection, id: &str) -> DbResult<VocabularyItem> {
    conn.query_row(&format!("{ITEM_SELECT} WHERE v.id = ?1"), params![id], map_item)
        .optional()?
        .ok_or_else(|| DbError::Message(format!("vocab not found: {id}")))
}

pub fn list_vocab(conn: &Connection, limit: u32, offset: u32) -> DbResult<Vec<VocabularyItem>> {
    let mut stmt = conn.prepare(&format!(
        "{ITEM_SELECT} ORDER BY v.updated_at DESC, v.id ASC LIMIT ?1 OFFSET ?2"
    ))?;
    let rows = stmt.query_map(params![limit.min(500) as i64, offset as i64], map_item)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn delete_vocab(conn: &Connection, id: &str) -> DbResult<bool> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let n = with_delete_gate(&tx, || {
        Ok(tx.execute("DELETE FROM vocabulary_items WHERE id = ?1", params![id])?)
    })?;
    tx.commit()?;
    Ok(n > 0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChronicVocabItem {
    pub term: String,
    pub lapses: u32,
    pub source_asset_id: Option<String>,
}

/// Words repeatedly forgotten, including their originating material.
pub fn chronic_vocab(
    conn: &Connection,
    min_lapses: u32,
    limit: u32,
) -> DbResult<Vec<ChronicVocabItem>> {
    let mut stmt = conn.prepare(
        "SELECT v.term, m.lapses, v.source_asset_id
         FROM vocabulary_items v JOIN vocabulary_memory m ON m.item_id = v.id
         WHERE m.lapses >= ?1
         ORDER BY m.lapses DESC, v.normalized_term ASC, v.id ASC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![min_lapses, limit.min(500)], |row| {
        Ok(ChronicVocabItem {
            term: row.get(0)?,
            lapses: row.get(1)?,
            source_asset_id: row.get(2)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

/// The memory columns of `vocabulary_memory`, aliased `m`; `None` when the word has no row.
fn decode_memory(row: &Row<'_>, start: usize) -> rusqlite::Result<Option<ReviewState>> {
    let Some(stability) = row.get::<_, Option<f64>>(start)? else {
        return Ok(None);
    };
    let grade = Grade::try_from(row.get::<_, u8>(start + 5)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(start + 5, rusqlite::types::Type::Integer, error.into())
    })?;
    Ok(Some(ReviewState {
        stability,
        difficulty: row.get(start + 1)?,
        interval_days: row.get(start + 2)?,
        due_at: row.get(start + 3)?,
        last_reviewed_at: row.get(start + 4)?,
        last_grade: grade,
        correct_count: row.get(start + 6)?,
        lapses: row.get(start + 7)?,
    }))
}

pub(crate) fn read_memory(conn: &Connection, item_id: &str) -> DbResult<Option<ReviewState>> {
    let row = conn
        .query_row(
            "SELECT m.stability, m.difficulty, m.interval_days, m.due_at, m.last_reviewed_at, m.last_grade,
                    m.correct_count, m.lapses
               FROM vocabulary_memory m WHERE m.item_id = ?1",
            [item_id],
            |row| decode_memory(row, 0),
        )
        .optional()?;
    Ok(row.flatten())
}

pub(crate) fn store_memory(conn: &Connection, item_id: &str, review: &ReviewState) -> DbResult<()> {
    conn.execute(
        "INSERT INTO vocabulary_memory (
             item_id, stability, difficulty, interval_days, due_at, last_reviewed_at, last_grade, correct_count, lapses
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(item_id) DO UPDATE SET
             stability = excluded.stability, difficulty = excluded.difficulty,
             interval_days = excluded.interval_days, due_at = excluded.due_at,
             last_reviewed_at = excluded.last_reviewed_at, last_grade = excluded.last_grade,
             correct_count = excluded.correct_count, lapses = excluded.lapses",
        params![
            item_id,
            review.stability,
            review.difficulty,
            review.interval_days,
            review.due_at,
            review.last_reviewed_at,
            u8::from(review.last_grade),
            review.correct_count,
            review.lapses,
        ],
    )?;
    Ok(())
}

/// Grade a word at `at`. Returns `false` when that local day already counted
/// for it and nothing changed. The caller owns the transaction.
pub fn review_word(conn: &Connection, item_id: &str, grade: Grade, at: DateTime<Utc>) -> DbResult<bool> {
    let word: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT normalized_term, source_asset_id FROM vocabulary_items WHERE id = ?1",
            [item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (normalized_term, asset_id) =
        word.ok_or_else(|| DbError::Message(format!("vocab not found: {item_id}")))?;
    let previous = read_memory(conn, item_id)?;
    let Some(review) = review_schedule::advance(previous.as_ref(), grade, at, 1)? else {
        return Ok(false);
    };
    crate::device_sync::schedule::record(conn, item_id, previous, grade, at)?;
    store_memory(conn, item_id, &review)?;
    let source_id = format!("{item_id}:{}", at.timestamp_millis());
    append_learning_event(
        conn,
        NewLearningEvent {
            event_type: LearningEventType::VocabularyReviewCompleted,
            source_kind: "vocabulary_review".into(),
            source_id: Some(source_id),
            activity: Some("vocabulary".into()),
            asset_id,
            attempt_id: None,
            question_id: None,
            skill_key: None,
            occurred_at: review.last_reviewed_at.clone(),
            payload: json!({"normalizedTerm": normalized_term, "grade": u8::from(grade),
                "lapses": review.lapses, "intervalDays": review.interval_days}),
            schema_version: LearningEventType::SCHEMA_VERSION,
            sensitivity: "normal".into(),
        },
    )?;
    Ok(true)
}

fn map_item(row: &Row<'_>) -> rusqlite::Result<VocabularyItem> {
    let tags_json: Option<String> = row.get(9)?;
    let tags: Vec<String> = tags_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    Ok(VocabularyItem {
        id: row.get(0)?,
        term: row.get(1)?,
        normalized_term: row.get(2)?,
        definition: row.get(3)?,
        phonetic: row.get(4)?,
        part_of_speech: row.get(5)?,
        example: row.get(6)?,
        source_asset_id: row.get(7)?,
        source_attempt_id: row.get(8)?,
        tags,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        review: decode_memory(row, 12)?,
        dictated: row.get(20)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::migrate;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        migrate(&mut conn).unwrap();
        conn
    }

    fn add_word(conn: &Connection, id: &str) -> VocabularyItem {
        upsert_vocab(
            conn,
            &UpsertVocabCommand {
                id: Some(id.into()),
                term: id.into(),
                definition: None,
                phonetic: None,
                part_of_speech: None,
                example: None,
                source_asset_id: Some("asset-1".into()),
                source_attempt_id: None,
                tags: vec![],
            },
        )
        .unwrap()
    }

    fn at(value: &str) -> DateTime<Utc> {
        review_schedule::parse_instant(value).unwrap()
    }

    fn event_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM learning_events", [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn a_new_word_has_no_memory_and_each_day_counts_once() {
        let conn = db();
        let word = add_word(&conn, "abandon");
        assert_eq!(word.review, None);
        assert!(review_word(&conn, "abandon", Grade::Good, at("2026-12-01T12:00:10Z")).unwrap());
        let first = get_vocab(&conn, "abandon").unwrap();
        let memory = first.review.clone().unwrap();
        assert_eq!((memory.interval_days, memory.last_grade), (2, Grade::Good));
        assert_eq!(first.updated_at, word.updated_at);

        assert!(!review_word(&conn, "abandon", Grade::Forgot, at("2026-12-01T12:00:40Z")).unwrap());
        assert_eq!(get_vocab(&conn, "abandon").unwrap(), first);

        assert!(review_word(&conn, "abandon", Grade::Forgot, at("2026-12-03T12:00:10Z")).unwrap());
        let later = get_vocab(&conn, "abandon").unwrap().review.unwrap();
        assert_eq!((later.lapses, later.correct_count), (1, 0));
        assert_eq!(event_count(&conn), 2);
        let payload: String = conn
            .query_row("SELECT payload_json FROM learning_events ORDER BY occurred_at LIMIT 1", [], |row| row.get(0))
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload, json!({"normalizedTerm": "abandon", "grade": 2, "lapses": 0, "intervalDays": 2}));
    }

    #[test]
    fn a_failed_event_leaves_the_memory_to_the_callers_rollback() {
        let conn = db();
        add_word(&conn, "abandon");
        conn.execute_batch("CREATE TRIGGER fail_vocab_event BEFORE INSERT ON learning_events BEGIN SELECT RAISE(ABORT,'test event failure'); END;").unwrap();
        let tx = Transaction::new_unchecked(&conn, TransactionBehavior::Immediate).unwrap();
        assert!(review_word(&tx, "abandon", Grade::Good, at("2026-12-01T12:00:10Z")).is_err());
        drop(tx);
        assert_eq!(get_vocab(&conn, "abandon").unwrap().review, None);
        assert!(review_word(&conn, "missing", Grade::Good, at("2026-12-01T12:00:10Z")).is_err());
    }

    #[test]
    fn upsert_keeps_a_real_definition_but_fills_blank_or_placeholder_ones() {
        let conn = db();
        let save = |definition: Option<&str>| {
            upsert_vocab(&conn, &UpsertVocabCommand {
                id: Some("w".into()), term: "w".into(), definition: definition.map(Into::into),
                phonetic: None, part_of_speech: None, example: None,
                source_asset_id: None, source_attempt_id: None, tags: vec![],
            }).unwrap().definition
        };
        assert_eq!(save(Some("mine")).as_deref(), Some("mine"));
        assert_eq!(save(Some("dictionary")).as_deref(), Some("mine"));
        conn.execute("UPDATE vocabulary_items SET definition=?1", [PLACEHOLDER_DEFINITION]).unwrap();
        assert_eq!(save(Some("dictionary")).as_deref(), Some("dictionary"));
        conn.execute("UPDATE vocabulary_items SET definition='  '", []).unwrap();
        assert_eq!(save(Some("again")).as_deref(), Some("again"));
    }

    #[test]
    fn deleting_a_word_deletes_its_memory() {
        let conn = db();
        add_word(&conn, "abandon");
        review_word(&conn, "abandon", Grade::Good, at("2026-12-01T12:00:10Z")).unwrap();
        assert!(delete_vocab(&conn, "abandon").unwrap());
        let rows: i64 = conn.query_row("SELECT COUNT(*) FROM vocabulary_memory", [], |row| row.get(0)).unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn chronic_words_filter_sort_limit_and_keep_source() {
        let conn = db();
        for (word, lapses) in [("a", 4), ("b", 7), ("c", 1)] {
            add_word(&conn, word);
            let review = ReviewState {
                stability: 1.0,
                difficulty: 5.0,
                interval_days: 1,
                due_at: "2026-12-02T00:00:00+00:00".into(),
                last_reviewed_at: "2026-12-01T00:00:00+00:00".into(),
                last_grade: Grade::Forgot,
                correct_count: 0,
                lapses,
            };
            store_memory(&conn, word, &review).unwrap();
        }
        assert_eq!(
            chronic_vocab(&conn, 3, 2).unwrap(),
            vec![
                ChronicVocabItem { term: "b".into(), lapses: 7, source_asset_id: Some("asset-1".into()) },
                ChronicVocabItem { term: "a".into(), lapses: 4, source_asset_id: Some("asset-1".into()) },
            ]
        );
        assert_eq!(chronic_vocab(&conn, 3, 1).unwrap().len(), 1);
        assert!(chronic_vocab(&conn, 3, 0).unwrap().is_empty());
    }
}
