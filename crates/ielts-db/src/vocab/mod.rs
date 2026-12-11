//! Vocabulary items and persisted SM-2 review scheduling.

pub mod books;
pub mod list_membership;
pub mod core_lexicon;
pub mod list_metadata;
mod answer_log;
mod dictation_known;
mod dictation_stats;
mod list_review;
pub mod listening_spelling;
pub mod progress;
pub mod projection;
pub mod wordlist;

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

use ielts_domain::{
    vocab_sm2::{
        adjust_intra_cycle_ef, schedule_after_result, set_initial_ease_factor, Sm2Rating, Sm2State,
        DEFAULT_EASE_FACTOR, MAX_INTRA_CYCLES,
    },
    LearningEventType,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::learning_events::{append_learning_event, event_key, NewLearningEvent};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewState>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewState {
    pub ease: f64,
    #[serde(default)]
    pub initialized: bool,
    #[serde(default)]
    pub intra_cycles: u32,
    #[serde(default)]
    pub correct_count: u32,
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub legacy_box: Option<u32>,
    pub interval_days: f64,
    pub repetitions: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reviewed_at: Option<String>,
    pub lapses: u32,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewVocabCommand {
    pub item_id: String,
    /// 0 again, 1 hard, 2 good, 3 easy
    pub grade: u8,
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

    // ensure review row
    conn.execute(
        "INSERT OR IGNORE INTO vocabulary_review_state (item_id) VALUES (?1)",
        params![id],
    )?;

    get_vocab(conn, &id)
}

pub fn get_vocab(conn: &Connection, id: &str) -> DbResult<VocabularyItem> {
    conn.query_row(
        "SELECT v.id, v.term, v.normalized_term, v.definition, v.phonetic, v.part_of_speech, v.example,
                v.source_asset_id, v.source_attempt_id, v.tags_json, v.created_at, v.updated_at,
                r.ease_factor, r.interval_days, r.repetitions, r.due_at, r.last_reviewed_at, r.lapses, r.intra_cycles, r.correct_count, r.legacy_box
         FROM vocabulary_items v
         LEFT JOIN vocabulary_review_state r ON r.item_id = v.id AND r.list_id = ''
         WHERE v.id = ?1",
        params![id],
        map_item,
    )
    .optional()?
    .ok_or_else(|| DbError::Message(format!("vocab not found: {id}")))
}

pub fn list_vocab(conn: &Connection, limit: u32, offset: u32) -> DbResult<Vec<VocabularyItem>> {
    let mut stmt = conn.prepare(
        "SELECT v.id, v.term, v.normalized_term, v.definition, v.phonetic, v.part_of_speech, v.example,
                v.source_asset_id, v.source_attempt_id, v.tags_json, v.created_at, v.updated_at,
                r.ease_factor, r.interval_days, r.repetitions, r.due_at, r.last_reviewed_at, r.lapses, r.intra_cycles, r.correct_count, r.legacy_box
         FROM vocabulary_items v
         LEFT JOIN vocabulary_review_state r ON r.item_id = v.id AND r.list_id = ''
         ORDER BY v.updated_at DESC, v.id ASC
         LIMIT ?1 OFFSET ?2",
    )?;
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
        "SELECT v.term, SUM(r.lapses) AS lapses, v.source_asset_id
         FROM vocabulary_items v JOIN vocabulary_review_state r ON r.item_id = v.id
         GROUP BY v.id HAVING SUM(r.lapses) >= ?1
         ORDER BY lapses DESC, v.normalized_term ASC, v.id ASC LIMIT ?2",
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

/// Apply review grade; does not touch attempt scores.
pub fn review_vocab(conn: &Connection, cmd: &ReviewVocabCommand) -> DbResult<VocabularyItem> {
    review_vocab_single(conn, cmd, None, None)
}

/// Apply one grade outside a multi-step session, optionally in a named list.
pub fn review_vocab_single(
    conn: &Connection,
    cmd: &ReviewVocabCommand,
    list_id: Option<&str>,
    request_id: Option<&str>,
) -> DbResult<VocabularyItem> {
    apply_vocab_review(conn, cmd, None, list_id, None, request_id)
}

/// Commit the spaced session result as a single review. Provisional grades
/// affect ease but do not advance the interval or emit separate reviews.
pub fn review_vocab_session(
    conn: &Connection,
    cmd: &ReviewVocabCommand,
    intra_grades: &[u8],
    list_id: Option<&str>,
) -> DbResult<VocabularyItem> {
    apply_vocab_review(conn, cmd, Some(intra_grades), list_id, None, None)
}

pub fn review_vocab_session_once(
    conn: &Connection,
    cmd: &ReviewVocabCommand,
    intra_grades: &[u8],
    list_id: Option<&str>,
    request_id: &str,
) -> DbResult<VocabularyItem> {
    apply_vocab_review(conn, cmd, Some(intra_grades), list_id, None, Some(request_id))
}

fn review_rating(grade: u8) -> DbResult<Sm2Rating> {
    match grade {
        0 => Ok(Sm2Rating::Wrong),
        1 => Ok(Sm2Rating::Hard),
        2 => Ok(Sm2Rating::Good),
        3 => Ok(Sm2Rating::Easy),
        _ => Err(DbError::Validation(format!("invalid vocabulary grade: {grade}"))),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReviewCycle {
    Normal,
    Verification,
}

#[derive(Default)]
struct SessionReview {
    state: Sm2State,
    correct_count: u32,
    due_ms: Option<i64>,
}

impl SessionReview {
    fn schedule(&mut self, grade: Sm2Rating, now: i64) {
        if self.state.ease_factor.is_some() {
            self.correct_count = match grade {
                Sm2Rating::Wrong => 0,
                _ => self.correct_count.saturating_add(1),
            };
        }
        let outcome = schedule_after_result(&self.state, grade, now);
        self.state = outcome.state;
        self.due_ms = outcome.next_review;
    }
}

fn advance_session_review(
    review: &mut SessionReview,
    cycle: Option<ReviewCycle>,
    grade: Sm2Rating,
    now: i64,
) -> Option<ReviewCycle> {
    use ReviewCycle::{Normal, Verification};
    use Sm2Rating::{Easy, Good, Hard, Wrong};

    if review.state.ease_factor.is_none() {
        review.state = set_initial_ease_factor(&review.state, if grade == Wrong { Hard } else { grade });
        if grade == Wrong {
            review.schedule(Wrong, now);
        }
    } else if cycle.is_some() {
        review.state = adjust_intra_cycle_ef(&review.state, if grade == Wrong { Hard } else { grade });
    } else {
        review.schedule(grade, now);
    }

    match (cycle, grade) {
        (None | Some(Verification), Easy) => {
            review.schedule(Easy, now);
            None
        }
        (None, Good | Hard) => Some(Normal),
        (None, Wrong) => None,
        (Some(Verification), _) => {
            review.state.intra_cycles = 1;
            Some(Normal)
        }
        (Some(Normal), Easy) => {
            review.state.intra_cycles = 0;
            Some(Verification)
        }
        (Some(Normal), _) if review.state.intra_cycles < MAX_INTRA_CYCLES => Some(Normal),
        (Some(Normal), _) => {
            review.schedule(grade, now);
            None
        }
    }
}

fn replay_session_review(
    old: &StoredReview,
    grade: Sm2Rating,
    provisional: &[u8],
    now: i64,
) -> DbResult<SessionReview> {
    let mut cycle = None;
    let mut review = SessionReview { state: old.state, correct_count: old.correct_count, due_ms: None };
    for &step in provisional {
        cycle = advance_session_review(&mut review, cycle, review_rating(step)?, now);
        if cycle.is_none() {
            return Err(DbError::Validation("vocabulary grades continue after the word is complete".into()));
        }
    }
    if advance_session_review(&mut review, cycle, grade, now).is_some() {
        return Err(DbError::Validation("vocabulary word still has a pending retest".into()));
    }
    Ok(review)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedVocabularyReview {
    pub list_id: String,
    pub item_id: String,
    pub review: ReviewState,
}

fn decode_review(row: &rusqlite::Row<'_>, start: usize) -> rusqlite::Result<ReviewState> {
    let ease: Option<f64> = row.get(start)?;
    Ok(ReviewState {
        ease: ease.unwrap_or(DEFAULT_EASE_FACTOR),
        initialized: ease.is_some(),
        interval_days: row.get(start + 1)?,
        repetitions: row.get(start + 2)?,
        intra_cycles: row.get(start + 3)?,
        correct_count: row.get(start + 4)?,
        lapses: row.get(start + 5)?,
        due_at: row.get(start + 6)?,
        last_reviewed_at: row.get(start + 7)?,
        legacy_box: row.get(start + 8)?,
    })
}

const REVIEW_COLUMNS: &str =
    "ease_factor,interval_days,repetitions,intra_cycles,correct_count,lapses,due_at,last_reviewed_at,legacy_box";

pub fn list_vocab_reviews(conn: &Connection) -> DbResult<Vec<ScopedVocabularyReview>> {
    let mut query = conn.prepare(&format!(
        "SELECT list_id,item_id,{REVIEW_COLUMNS} FROM vocabulary_review_state
         WHERE list_id != '' ORDER BY list_id,item_id"
    ))?;
    let rows = query.query_map([], |row| {
        Ok(ScopedVocabularyReview { list_id: row.get(0)?, item_id: row.get(1)?, review: decode_review(row, 2)? })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn read_review(conn: &Connection, item_id: &str, list_id: &str) -> DbResult<Option<ReviewState>> {
    Ok(conn.query_row(
        &format!("SELECT {REVIEW_COLUMNS} FROM vocabulary_review_state WHERE item_id=?1 AND list_id=?2"),
        params![item_id, list_id],
        |row| decode_review(row, 0),
    ).optional()?)
}

fn store_review(conn: &Connection, item_id: &str, list_id: &str, review: &ReviewState) -> DbResult<()> {
    conn.execute(
        "INSERT INTO vocabulary_review_state (
             item_id,list_id,ease_factor,interval_days,repetitions,intra_cycles,correct_count,lapses,due_at,last_reviewed_at,legacy_box
         ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(item_id,list_id) DO UPDATE SET
             ease_factor=excluded.ease_factor, interval_days=excluded.interval_days, repetitions=excluded.repetitions,
             intra_cycles=excluded.intra_cycles, correct_count=excluded.correct_count, lapses=excluded.lapses,
             due_at=excluded.due_at, last_reviewed_at=excluded.last_reviewed_at, legacy_box=excluded.legacy_box",
        params![item_id, list_id, review.initialized.then_some(review.ease), review.interval_days,
            review.repetitions, review.intra_cycles, review.correct_count, review.lapses,
            review.due_at, review.last_reviewed_at, review.legacy_box],
    )?;
    Ok(())
}

#[derive(Debug, PartialEq)]
struct StoredReview {
    state: Sm2State,
    correct_count: u32,
    last_reviewed_at: Option<String>,
}

impl From<&ReviewState> for StoredReview {
    fn from(review: &ReviewState) -> Self {
        Self {
            state: Sm2State {
                ease_factor: review.initialized.then_some(review.ease),
                interval: review.interval_days,
                repetitions: review.repetitions,
                intra_cycles: review.intra_cycles,
                lapses: review.lapses,
            },
            correct_count: review.correct_count,
            last_reviewed_at: review.last_reviewed_at.clone(),
        }
    }
}

#[cfg(test)]
fn load_review(conn: &Connection, item_id: &str) -> DbResult<StoredReview> {
    read_review(conn, item_id, "")?
        .as_ref()
        .map(StoredReview::from)
        .ok_or_else(|| DbError::Validation(format!("vocabulary review state missing: {item_id}")))
}

// A supplied time identifies an exact review for replay; production assigns a fresh time.
#[cfg(test)]
fn review_vocab_at(
    conn: &Connection,
    cmd: &ReviewVocabCommand,
    intra_grades: Option<&[u8]>,
    list_id: Option<&str>,
    at_ms: Option<i64>,
) -> DbResult<VocabularyItem> {
    apply_vocab_review(conn, cmd, intra_grades, list_id, at_ms, None)
}

fn apply_vocab_review(
    conn: &Connection,
    cmd: &ReviewVocabCommand,
    intra_grades: Option<&[u8]>,
    list_id: Option<&str>,
    at_ms: Option<i64>,
    request_id: Option<&str>,
) -> DbResult<VocabularyItem> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let item = apply_vocab_review_in(&tx, cmd, intra_grades, list_id, at_ms, request_id)?;
    tx.commit()?;
    Ok(item)
}

/// The review core, run inside a transaction the caller owns and commits.
pub(crate) fn apply_vocab_review_in(
    tx: &Connection,
    cmd: &ReviewVocabCommand,
    intra_grades: Option<&[u8]>,
    list_id: Option<&str>,
    at_ms: Option<i64>,
    request_id: Option<&str>,
) -> DbResult<VocabularyItem> {
    if request_id.is_some_and(|id| Uuid::parse_str(id).is_err()) {
        return Err(DbError::Validation("invalid vocabulary review request ID".into()));
    }
    let rating = review_rating(cmd.grade)?;
    let mut item = get_vocab(tx, &cmd.item_id)?;
    let signature = request_id.map(|_| json!([cmd.item_id, list_id, cmd.grade, intra_grades]));
    if let Some((request_id, signature)) = request_id.zip(signature.as_ref()) {
        if let Some(receipt) = list_review::receipt(tx, request_id)? {
            if receipt.signature != *signature {
                return Err(DbError::Validation("vocabulary review request ID already used".into()));
            }
            item.review = receipt.review;
            return Ok(item);
        }
    }
    if list_id.is_some_and(|id| id.trim().is_empty() || id.len() > 512) {
        return Err(DbError::Validation("invalid vocabulary list ID".into()));
    }
    let list = list_id.unwrap_or_default();
    if let Some(list_id) = list_id {
        let review = read_review(tx, &cmd.item_id, list_id)?;
        item.review = review.or_else(|| {
            if list_id != "default" {
                return None;
            }
            // Carry the schedule into the core list. The global row still owns its lapses.
            item.review.take().map(|mut inherited| {
                inherited.lapses = 0;
                inherited
            })
        });
    }
    let dismissed_at = if list_id.is_none() && item.review.is_none() {
        let dismissed_at = tx.query_row(
            "SELECT dismissed_at FROM vocabulary_dictation_dismissals WHERE item_id = ?1",
            [&cmd.item_id],
            |row| row.get::<_, String>(0),
        ).optional()?;
        Some(dismissed_at.ok_or_else(|| {
            DbError::Validation(format!("vocabulary review state missing: {}", cmd.item_id))
        })?)
    } else {
        None
    };
    let old = item.review.as_ref().map(StoredReview::from).unwrap_or_else(|| StoredReview {
        state: Sm2State::default(),
        correct_count: 0,
        last_reviewed_at: None,
    });
    let previous_ms = old
        .last_reviewed_at
        .as_deref()
        .or(dismissed_at.as_deref())
        .map(rfc3339_to_ms)
        .transpose()?;
    // Rapid successive reviews and a clock moving backwards must still have distinct event IDs.
    let now_ms = at_ms.unwrap_or_else(|| {
        chrono::Utc::now()
            .timestamp_millis()
            .max(previous_ms.map_or(i64::MIN, |v| v.saturating_add(1)))
    });
    let source_scope = list_id.map_or_else(|| cmd.item_id.clone(), |list| json!([list, cmd.item_id]).to_string());
    let source_id = format!("{source_scope}:{now_ms}");
    let key = event_key(
        LearningEventType::VocabularyReviewCompleted,
        Some(&source_id),
        LearningEventType::SCHEMA_VERSION,
    );
    let existing_grade: Option<u8> = tx.query_row(
        "SELECT json_extract(payload_json, '$.grade') FROM learning_events WHERE idempotency_key=?1",
        [&key], |row| row.get(0),
    ).optional()?;
    if let Some(grade) = existing_grade {
        if grade != cmd.grade {
            return Err(DbError::Validation(format!(
                "vocabulary review replay grade conflict: {source_id}"
            )));
        }
        return Ok(item);
    }
    let review = match intra_grades {
        Some(grades) => replay_session_review(&old, rating, grades, now_ms)?,
        None => {
            let mut review = SessionReview { state: old.state, correct_count: old.correct_count, due_ms: None };
            review.schedule(rating, now_ms);
            review
        }
    };
    let state = review.state;
    let reviewed_at = ms_to_rfc3339(now_ms)?;
    let due_at = match (intra_grades, review.due_ms) {
        (Some(_), Some(_)) => Some(local_next_review(now_ms, state.interval)?),
        (_, due) => due.map(ms_to_rfc3339).transpose()?,
    };
    let saved = ReviewState {
        ease: state.ease_factor.unwrap_or(DEFAULT_EASE_FACTOR),
        initialized: state.ease_factor.is_some(),
        intra_cycles: state.intra_cycles,
        correct_count: review.correct_count,
        legacy_box: item.review.as_ref().and_then(|review| review.legacy_box),
        interval_days: state.interval,
        repetitions: state.repetitions,
        due_at,
        last_reviewed_at: Some(reviewed_at.clone()),
        lapses: state.lapses,
    };
    store_review(tx, &cmd.item_id, list, &saved)?;
    item.review = Some(saved);
    if list.is_empty() {
        tx.execute("UPDATE vocabulary_items SET updated_at=?1 WHERE id=?2", params![reviewed_at, cmd.item_id])?;
        item.updated_at.clone_from(&reviewed_at);
    }
    let mut payload = json!({"normalizedTerm": item.normalized_term, "grade": cmd.grade,
        "lapses": state.lapses, "intervalDays": state.interval, "repetitions": state.repetitions});
    if let Some(list_id) = list_id {
        payload["listId"] = json!(list_id);
    }
    let event = NewLearningEvent {
        event_type: LearningEventType::VocabularyReviewCompleted,
        source_kind: "vocabulary_review".into(),
        source_id: Some(source_id),
        activity: Some("vocabulary".into()),
        asset_id: item.source_asset_id.clone(),
        attempt_id: None,
        question_id: None,
        skill_key: None,
        occurred_at: reviewed_at.clone(),
        payload,
        schema_version: LearningEventType::SCHEMA_VERSION,
        sensitivity: "normal".into(),
    };
    append_learning_event(tx, event)?;
    if let Some((request_id, signature)) = request_id.zip(signature) {
        list_review::save_receipt(tx, request_id, &cmd.item_id, &signature, item.review.as_ref())?;
    }
    Ok(item)
}

/// Match Date.setDate: preserve local wall time, pick the earlier repeated
/// time, and move a skipped wall time forward by the timezone's gap.
fn local_next_review(now: i64, days: f64) -> DbResult<String> {
    use chrono::{Days, Local, Offset, TimeDelta, TimeZone};
    let invalid = || DbError::Validation("invalid vocabulary due date".into());
    let utc = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(now).ok_or_else(invalid)?;
    let target = utc.with_timezone(&Local).naive_local()
        .checked_add_days(Days::new(days.max(0.0) as u64)).ok_or_else(invalid)?;
    let resolve = |time| Local.from_local_datetime(&time).earliest();
    if let Some(date) = resolve(target) {
        return ms_to_rfc3339(date.timestamp_millis());
    }
    let offset = |direction: i64| (1_i64..=48).find_map(|hour| {
        target.checked_add_signed(TimeDelta::hours(hour * direction)).and_then(resolve)
            .map(|date| date.offset().fix().local_minus_utc())
    });
    let difference = offset(1).ok_or_else(invalid)? - offset(-1).ok_or_else(invalid)?;
    let adjusted = target.checked_add_signed(TimeDelta::seconds(i64::from(difference)))
        .and_then(resolve).ok_or_else(invalid)?;
    ms_to_rfc3339(adjusted.timestamp_millis())
}

fn ms_to_rfc3339(value: i64) -> DbResult<String> {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(value)
        .map(|dt| dt.to_rfc3339())
        .ok_or_else(|| DbError::Validation(format!("invalid vocabulary timestamp: {value}")))
}

fn rfc3339_to_ms(value: &str) -> DbResult<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.timestamp_millis())
        .map_err(|e| DbError::Validation(format!("invalid vocabulary review time: {e}")))
}

fn map_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<VocabularyItem> {
    let tags_json: Option<String> = row.get(9)?;
    let tags: Vec<String> = tags_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let review = match row.get::<_, Option<f64>>(13)? {
        Some(interval_days) => Some(ReviewState {
            // The public DTO keeps its numeric ease; nullable EF is internal to the scheduler.
            ease: row.get::<_, Option<f64>>(12)?.unwrap_or(DEFAULT_EASE_FACTOR),
            initialized: row.get::<_, Option<f64>>(12)?.is_some(),
            intra_cycles: row.get(18)?,
            correct_count: row.get(19)?,
            legacy_box: row.get(20)?,
            interval_days,
            repetitions: row.get(14)?,
            due_at: row.get(15)?,
            last_reviewed_at: row.get(16)?,
            lapses: row.get(17)?,
        }),
        None => None,
    };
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
        review,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{learning_events::list_learning_events_filtered, migrate::migrate};
    use ielts_domain::SearchLearningEventsQuery;
    use ielts_domain::vocab_sm2::DAY_MS;
    const NOW: i64 = 1_700_000_000_000;

    #[test]
    fn replayed_session_request_keeps_one_review_and_rejects_changed_grades() {
        let conn = db();
        let item = add_word(&conn, "replay");
        let request = Uuid::new_v4().to_string();
        let mut command = ReviewVocabCommand { item_id: item.id, grade: 3 };
        let saved = review_vocab_session_once(&conn, &command, &[], Some("default"), &request).unwrap();
        let replay = review_vocab_session_once(&conn, &command, &[], Some("default"), &request).unwrap();
        assert_eq!(serde_json::to_value(saved.review).unwrap(), serde_json::to_value(replay.review).unwrap());
        command.grade = 0;
        assert!(review_vocab_session_once(&conn, &command, &[], Some("default"), &request).is_err());
    }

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
    fn review(conn: &Connection, grade: u8, at: i64) -> DbResult<VocabularyItem> {
        review_vocab_at(
            conn,
            &ReviewVocabCommand {
                item_id: "abandon".into(),
                grade,
            },
            None,
            None,
            Some(at),
        )
    }
    fn mid_progress(conn: &Connection) {
        conn.execute(
            "UPDATE vocabulary_review_state SET ease_factor=2.5, interval_days=15,
            repetitions=2, intra_cycles=4, lapses=3, correct_count=7,
            last_reviewed_at='2023-11-01T00:00:00Z' WHERE item_id='abandon'",
            [],
        )
        .unwrap();
    }
    #[test]
    fn spaced_session_updates_ease_without_counting_each_retest() {
        let conn = db();
        add_word(&conn, "abandon");
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };
        let item = review_vocab_at(&conn, &cmd, Some(&[1, 2, 3]), None, Some(NOW)).unwrap();
        let review = item.review.unwrap();
        assert!((review.ease - 2.25).abs() < 1e-9);
        assert_eq!(review.repetitions, 1);
        assert_eq!(review.due_at, Some(local_next_review(NOW, 6.0).unwrap()));
        assert_eq!(load_review(&conn, "abandon").unwrap().correct_count, 1);
        assert_eq!(
            list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap().len(),
            1
        );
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
    fn deleting_a_word_removes_its_receipts_and_list_state() {
        let conn = db();
        add_word(&conn, "abandon");
        let request = Uuid::new_v4().to_string();
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };
        review_vocab_session_once(&conn, &cmd, &[], Some("custom"), &request).unwrap();
        assert!(list_review::receipt(&conn, &request).unwrap().is_some());
        assert!(delete_vocab(&conn, "abandon").unwrap());
        assert!(list_review::receipt(&conn, &request).unwrap().is_none());
        assert!(list_vocab_reviews(&conn).unwrap().is_empty());
    }

    #[test]
    fn each_named_list_saves_independent_review_progress() {
        let conn = db();
        add_word(&conn, "abandon");
        review(&conn, 2, NOW - DAY_MS).unwrap();
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };

        let default_item = review_vocab_at(&conn, &cmd, Some(&[]), Some("default"), Some(NOW)).unwrap();
        assert_eq!(default_item.review.unwrap().repetitions, 2);
        let separate = review_vocab_at(&conn, &cmd, Some(&[]), Some("custom-1"), Some(NOW)).unwrap();
        assert_eq!(separate.review.unwrap().repetitions, 1);

        let records = list_vocab_reviews(&conn).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].list_id, "custom-1");
        assert_eq!(records[0].item_id, "abandon");
        assert_eq!(records[0].review.repetitions, 1);
        assert_eq!(records[1].list_id, "default");
        assert_eq!(records[1].review.repetitions, 2);
        let unscoped = read_review(&conn, "abandon", "").unwrap().unwrap();
        assert!(unscoped.last_reviewed_at.is_some());
        assert_eq!(get_vocab(&conn, "abandon").unwrap().review.unwrap().repetitions, 0);
        assert!(delete_vocab(&conn, "abandon").unwrap());
        assert!(list_vocab_reviews(&conn).unwrap().is_empty());
        assert!(read_review(&conn, "abandon", "").unwrap().is_none());
    }

    #[test]
    fn single_grade_with_a_list_preserves_scope_and_receipt() {
        let conn = db();
        let item = add_word(&conn, "single");
        let cmd = ReviewVocabCommand { item_id: item.id.clone(), grade: 3 };
        let request = Uuid::new_v4().to_string();
        let result = review_vocab_single(&conn, &cmd, Some("custom"), Some(&request)).unwrap();
        assert_eq!(read_review(&conn, &item.id, "custom").unwrap(), result.review);
        assert_eq!(review_vocab_single(&conn, &cmd, Some("custom"), Some(&request)).unwrap(), result);
        assert!(read_review(&conn, &item.id, "").unwrap().unwrap().last_reviewed_at.is_none());
    }

    #[test]
    fn default_list_inherits_schedule_without_copying_global_lapses() {
        let conn = db();
        add_word(&conn, "abandon");
        review(&conn, 0, NOW - 2 * DAY_MS).unwrap();
        review(&conn, 0, NOW - DAY_MS).unwrap();
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };
        let scoped = review_vocab_at(&conn, &cmd, Some(&[]), Some("default"), Some(NOW)).unwrap();
        assert_eq!(scoped.review.unwrap().lapses, 0);
        assert_eq!(get_vocab(&conn, "abandon").unwrap().review.unwrap().lapses, 2);
        assert!(chronic_vocab(&conn, 3, 20).unwrap().is_empty());
    }

    #[test]
    fn scoped_reviews_preserve_imported_legacy_box() {
        let conn = db();
        add_word(&conn, "abandon");
        let imported = serde_json::from_value(json!({
            "ease": 2.5, "intervalDays": 1, "repetitions": 0, "lapses": 0, "box": 4
        })).unwrap();
        store_review(&conn, "abandon", "custom", &imported).unwrap();
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };
        let item = review_vocab_session(&conn, &cmd, &[], Some("custom")).unwrap();
        assert_eq!(item.review.unwrap().legacy_box, Some(4));
        assert_eq!(read_review(&conn, "abandon", "custom").unwrap().unwrap().legacy_box, Some(4));
    }

    #[test]
    fn failed_verification_resets_cycle_and_adjusts_difficulty() {
        let conn = db();
        add_word(&conn, "abandon");
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 3 };
        let grades = [1, 3, 0, 3];
        let item = review_vocab_at(&conn, &cmd, Some(&grades), None, Some(NOW)).unwrap();
        let review = item.review.unwrap();
        assert!((review.ease - 2.25).abs() < 1e-9);
        assert_eq!(review.correct_count, 1);
        assert_eq!(review.intra_cycles, 0);
    }

    #[test]
    fn first_session_failure_schedules_a_retry_and_invalid_grades_do_not_mutate() {
        let conn = db();
        add_word(&conn, "abandon");
        let cmd = ReviewVocabCommand { item_id: "abandon".into(), grade: 0 };
        let before = load_review(&conn, "abandon").unwrap();
        assert!(review_vocab_session(&conn, &cmd, &[4], None).is_err());
        assert!(review_vocab_session(&conn, &cmd, &[0], None).is_err());
        assert!(review_vocab_session(&conn, &cmd, &[1; 12], None).is_err());
        assert_eq!(load_review(&conn, "abandon").unwrap(), before);

        let item = review_vocab_at(&conn, &cmd, Some(&[]), None, Some(NOW)).unwrap();
        let review = item.review.unwrap();
        assert!((review.ease - 1.6).abs() < 1e-9);
        assert_eq!(review.due_at, Some(local_next_review(NOW, 1.0).unwrap()));
        assert_eq!(review.lapses, 1);
        assert_eq!(review.repetitions, 0);
    }

    #[test]
    fn first_review_four_ratings_initialize_without_scheduling_or_counting_success() {
        for (grade, ease, cycles, lapses) in [
            (0, 2.5, 1, 1),
            (1, 1.8, 1, 0),
            (2, 2.5, 1, 0),
            (3, 2.8, 0, 0),
        ] {
            let conn = db();
            add_word(&conn, "abandon");
            conn.execute(
                "UPDATE vocabulary_review_state SET correct_count=7 WHERE item_id='abandon'",
                [],
            )
            .unwrap();
            let item = review(&conn, grade, NOW).unwrap();
            let stored = load_review(&conn, "abandon").unwrap();
            assert_eq!(
                stored.state,
                Sm2State {
                    ease_factor: Some(ease),
                    interval: 1.0,
                    repetitions: 0,
                    intra_cycles: cycles,
                    lapses
                }
            );
            assert_eq!(stored.correct_count, 7);
            assert_eq!(item.review.unwrap().due_at, None);
            let events = list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(events.len(), 1);
            if let Some(event) = events.first() {
                assert_eq!(
                    event.event_type,
                    LearningEventType::VocabularyReviewCompleted
                );
                assert_eq!(event.source_kind, "vocabulary_review");
                assert_eq!(
                    event.source_id.as_deref(),
                    Some(format!("abandon:{NOW}").as_str())
                );
                assert_eq!(event.activity.as_deref(), Some("vocabulary"));
                assert_eq!(event.asset_id.as_deref(), Some("asset-1"));
                assert_eq!(
                    event.payload,
                    json!({"normalizedTerm":"abandon","grade":grade,"lapses":lapses,"intervalDays":1.0,"repetitions":0})
                );
            }
        }
    }
    #[test]
    fn existing_four_ratings_match_domain_examples_and_main_correct_count() {
        for (grade, ease, interval, reps, cycles, lapses, count) in [
            (0, 2.3, 1.0, 0, 1, 4, 0),
            (1, 2.36, 35.0, 3, 0, 3, 8),
            (2, 2.5, 38.0, 3, 0, 3, 8),
            (3, 2.6, 39.0, 3, 0, 3, 8),
        ] {
            let conn = db();
            add_word(&conn, "abandon");
            mid_progress(&conn);
            let item = review(&conn, grade, NOW).unwrap();
            let stored = load_review(&conn, "abandon").unwrap();
            assert!((stored.state.ease_factor.unwrap() - ease).abs() < 1e-9);
            assert_eq!(
                (
                    stored.state.interval,
                    stored.state.repetitions,
                    stored.state.intra_cycles,
                    stored.state.lapses,
                    stored.correct_count
                ),
                (interval, reps, cycles, lapses, count)
            );
            assert_eq!(
                rfc3339_to_ms(item.review.unwrap().due_at.as_deref().unwrap()).unwrap(),
                NOW + interval as i64 * DAY_MS
            );
            assert_eq!(item.updated_at, ms_to_rfc3339(NOW).unwrap());
        }
    }
    #[test]
    fn good_progression_persists_new_then_six_then_fifteen_days() {
        let conn = db();
        add_word(&conn, "abandon");
        assert_eq!(review(&conn, 2, NOW).unwrap().review.unwrap().due_at, None);
        assert_eq!(
            review(&conn, 2, NOW + 1)
                .unwrap()
                .review
                .unwrap()
                .interval_days,
            6.0
        );
        assert_eq!(
            review(&conn, 2, NOW + DAY_MS * 6)
                .unwrap()
                .review
                .unwrap()
                .interval_days,
            15.0
        );
        assert_eq!(load_review(&conn, "abandon").unwrap().correct_count, 2);
    }
    #[test]
    fn exact_review_replay_is_noop_and_different_grade_conflicts() {
        let conn = db();
        add_word(&conn, "abandon");
        mid_progress(&conn);
        let first = review(&conn, 2, NOW).unwrap();
        let stored = load_review(&conn, "abandon").unwrap();
        assert_eq!(review(&conn, 2, NOW).unwrap(), first);
        assert_eq!(load_review(&conn, "abandon").unwrap(), stored);
        assert_eq!(
            list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap().len(),
            1
        );
        assert!(review(&conn, 0, NOW).is_err());
        assert_eq!(get_vocab(&conn, "abandon").unwrap(), first);
        assert_eq!(load_review(&conn, "abandon").unwrap(), stored);
        assert_eq!(
            list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap().len(),
            1
        );
    }
    #[test]
    fn event_failure_rolls_back_state_and_word_metadata() {
        let conn = db();
        let before = add_word(&conn, "abandon");
        let state = load_review(&conn, "abandon").unwrap();
        conn.execute_batch("CREATE TRIGGER fail_vocab_event BEFORE INSERT ON learning_events BEGIN SELECT RAISE(ABORT,'test event failure'); END;").unwrap();
        assert!(review(&conn, 0, NOW).is_err());
        assert_eq!(get_vocab(&conn, "abandon").unwrap(), before);
        assert_eq!(load_review(&conn, "abandon").unwrap(), state);
        assert_eq!(
            list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap().len(),
            0
        );
    }
    #[test]
    fn successive_public_reviews_use_distinct_times_even_when_clock_moves_backwards() {
        let conn = db();
        add_word(&conn, "abandon");
        let future = chrono::Utc::now().timestamp_millis() + DAY_MS;
        conn.execute(
            "UPDATE vocabulary_review_state SET last_reviewed_at=?1 WHERE item_id='abandon'",
            [ms_to_rfc3339(future).unwrap()],
        )
        .unwrap();
        let cmd = ReviewVocabCommand {
            item_id: "abandon".into(),
            grade: 2,
        };
        let a = review_vocab(&conn, &cmd).unwrap();
        let b = review_vocab(&conn, &cmd).unwrap();
        assert_eq!(
            rfc3339_to_ms(a.review.unwrap().last_reviewed_at.as_deref().unwrap()).unwrap(),
            future + 1
        );
        assert_eq!(
            rfc3339_to_ms(b.review.unwrap().last_reviewed_at.as_deref().unwrap()).unwrap(),
            future + 2
        );
    }
    #[test]
    fn invalid_grade_missing_word_or_missing_state_cannot_write_events() {
        let conn = db();
        add_word(&conn, "abandon");
        for grade in [4, 255] {
            assert!(review(&conn, grade, NOW).is_err());
        }
        assert!(review_vocab(
            &conn,
            &ReviewVocabCommand {
                item_id: "missing".into(),
                grade: 2
            }
        )
        .is_err());
        with_delete_gate(&conn, || {
            Ok(conn.execute(
                "DELETE FROM vocabulary_review_state WHERE item_id='abandon'",
                [],
            )?)
        })
        .unwrap();
        assert_eq!(get_vocab(&conn, "abandon").unwrap().review, None);
        assert!(review(&conn, 2, NOW).is_err());
        assert_eq!(
            list_learning_events_filtered(
                &conn,
                &SearchLearningEventsQuery {
                    limit: 100,
                    ..Default::default()
                },
            )
            .unwrap().len(),
            0
        );
    }
    #[test]
    fn chronic_words_filter_sort_limit_and_keep_source() {
        let conn = db();
        for word in ["a", "b", "c"] {
            add_word(&conn, word);
        }
        conn.execute("UPDATE vocabulary_review_state SET lapses=CASE item_id WHEN 'a' THEN 4 WHEN 'b' THEN 7 ELSE 1 END",[]).unwrap();
        assert_eq!(
            chronic_vocab(&conn, 3, 2).unwrap(),
            vec![
                ChronicVocabItem {
                    term: "b".into(),
                    lapses: 7,
                    source_asset_id: Some("asset-1".into())
                },
                ChronicVocabItem {
                    term: "a".into(),
                    lapses: 4,
                    source_asset_id: Some("asset-1".into())
                }
            ]
        );
        assert_eq!(chronic_vocab(&conn, 3, 1).unwrap().len(), 1);
        assert!(chronic_vocab(&conn, 3, 0).unwrap().is_empty());
    }
    #[test]
    fn review_wire_shape_keeps_numeric_ease_and_existing_fields() {
        let conn = db();
        let item = add_word(&conn, "abandon");
        assert_eq!(
            serde_json::to_value(item.review.unwrap()).unwrap(),
            json!({"ease":2.5,"intervalDays":1.0,"repetitions":0,"lapses":0,"initialized":false,"intraCycles":0,"correctCount":0})
        );
        let value = serde_json::to_value(review(&conn, 2, NOW).unwrap().review.unwrap()).unwrap();
        assert!(value["ease"].is_number());
        assert_eq!(value["initialized"], true);
        assert_eq!(value["intraCycles"], 1);
        assert_eq!(value["correctCount"], 0);
    }
    #[test]
    fn time_conversion_preserves_offsets_milliseconds_and_fixed_days() {
        assert_eq!(
            rfc3339_to_ms("2023-11-14T22:13:20.123+00:00").unwrap(),
            NOW + 123
        );
        assert_eq!(
            rfc3339_to_ms("2023-11-15T06:13:20.123+08:00").unwrap(),
            NOW + 123
        );
        assert_eq!(
            rfc3339_to_ms(&ms_to_rfc3339(NOW + 123).unwrap()).unwrap(),
            NOW + 123
        );
        let spring = rfc3339_to_ms("2026-03-28T12:00:00+00:00").unwrap();
        let next = ielts_domain::vocab_sm2::next_review_at(spring, 1.0);
        assert_eq!(next - spring, DAY_MS);
        assert_eq!(ms_to_rfc3339(next).unwrap(), "2026-03-29T12:00:00+00:00");
        assert!(rfc3339_to_ms("bad date").is_err());
        assert!(ms_to_rfc3339(i64::MAX).is_err());
    }
}
