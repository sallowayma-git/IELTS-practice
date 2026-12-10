//! Answer traces for vocabulary reviews and standalone dictation.
//!
//! Only a final review answer schedules the word, inside the same transaction
//! as its log row. Dictation uses the authoritative word and never schedules it.

use ielts_domain::dto::{
    RecordVocabAnswerCommand, RecordVocabDictationAnswerCommand, RecordVocabDictationAnswerResult,
    VocabAnswerRecord, VocabDictationMistake,
};
use ielts_domain::vocab_sm2::MAX_INTRA_CYCLES;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use uuid::Uuid;

use super::{apply_vocab_review_in, get_vocab, ReviewVocabCommand, VocabularyItem};
use crate::sqlite::{DbError, DbResult};

const MAX_HISTORY: u32 = 50;
const MAX_TEXT: usize = 512;
const MAX_COUNT: u32 = 1000;
const MAX_INTRA_GRADES: usize = 256;
const MAX_CLOCK_SKEW_SECS: i64 = 5 * 60;
const MAX_ANSWER_AGE_DAYS: i64 = 30;
const CYCLE_TYPES: [&str; 2] = ["normal", "easy_verification"];
const REVIEW_MODE: &str = "review";
const DICTATION_MODE: &str = "dictation";

const COLUMNS: &str = "id, item_id, list_id, session_id, answered_at, recognition, grade, \
    spelling_answer, spelling_misses, skipped, cycle_type, intra_cycles, final";

/// `item` is set only when the answer was final and scheduled the word.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordVocabAnswerResult {
    pub answer_id: String,
    pub item: Option<VocabularyItem>,
}

#[derive(Debug, PartialEq)]
pub enum DictationWrite {
    Recorded(RecordVocabDictationAnswerResult),
    MissingItem,
    InvalidSpelling,
}

fn invalid(what: &str) -> DbError {
    DbError::Validation(format!("invalid vocabulary answer: {what}"))
}

fn check(ok: bool, what: &str) -> DbResult<()> {
    ok.then_some(()).ok_or_else(|| invalid(what))
}

fn too_long(text: &Option<String>) -> bool {
    text.as_deref().is_some_and(|text| text.len() > MAX_TEXT)
}

fn validate(cmd: &RecordVocabAnswerCommand) -> DbResult<()> {
    check(Uuid::parse_str(&cmd.request_id).is_ok(), "request ID")?;
    check(cmd.recognition <= 3 && cmd.grade <= 3, "grade")?;
    check(cmd.spelling_misses <= MAX_COUNT, "spelling misses")?;
    check(cmd.intra_cycles <= MAX_INTRA_CYCLES, "intra cycles")?;
    check(!too_long(&cmd.spelling_answer) && !too_long(&cmd.session_id), "text length")?;
    let list_ok = cmd.list_id.as_deref().map_or(true, |id| !id.trim().is_empty() && id.len() <= MAX_TEXT);
    check(list_ok, "list ID")?;
    let cycle_ok = cmd.cycle_type.as_deref().map_or(true, |cycle| CYCLE_TYPES.contains(&cycle));
    check(cycle_ok, "cycle type")?;
    if cmd.is_final {
        let grades = cmd.intra_grades.as_deref().ok_or_else(|| invalid("intra grades required"))?;
        check(grades.len() <= MAX_INTRA_GRADES && grades.iter().all(|&g| g <= 3), "intra grades")?;
    }
    Ok(())
}

fn format_time(time: chrono::DateTime<chrono::Utc>) -> String {
    time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The client's answer time when plausible: at most a little in the future
/// (clamped to `now`) and not older than 30 days. Anything else is `now`.
fn resolve_answered_at(requested: Option<&str>, now: chrono::DateTime<chrono::Utc>) -> String {
    let parsed = requested
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|time| time.with_timezone(&chrono::Utc));
    let plausible = parsed.filter(|time| {
        *time <= now + chrono::Duration::seconds(MAX_CLOCK_SKEW_SECS)
            && *time >= now - chrono::Duration::days(MAX_ANSWER_AGE_DAYS)
    });
    format_time(plausible.map_or(now, |time| time.min(now)))
}

fn candidate(cmd: &RecordVocabAnswerCommand, answered_at: String) -> VocabAnswerRecord {
    VocabAnswerRecord {
        id: cmd.request_id.clone(),
        item_id: cmd.item_id.clone(),
        list_id: cmd.list_id.clone(),
        session_id: cmd.session_id.clone(),
        answered_at,
        recognition: cmd.recognition,
        grade: cmd.grade,
        spelling_answer: cmd.spelling_answer.clone(),
        spelling_misses: cmd.spelling_misses,
        skipped: cmd.skipped,
        cycle_type: cmd.cycle_type.clone(),
        intra_cycles: cmd.intra_cycles,
        is_final: cmd.is_final,
    }
}

fn map_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<VocabAnswerRecord> {
    let list_id: String = row.get(2)?;
    Ok(VocabAnswerRecord {
        id: row.get(0)?,
        item_id: row.get(1)?,
        list_id: Some(list_id).filter(|id| !id.is_empty()),
        session_id: row.get(3)?,
        answered_at: row.get(4)?,
        recognition: row.get(5)?,
        grade: row.get(6)?,
        spelling_answer: row.get(7)?,
        spelling_misses: row.get(8)?,
        skipped: row.get(9)?,
        cycle_type: row.get(10)?,
        intra_cycles: row.get(11)?,
        is_final: row.get(12)?,
    })
}

fn find_answer(conn: &Connection, id: &str) -> DbResult<Option<(VocabAnswerRecord, String)>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS}, answer_mode FROM vocabulary_answer_log WHERE id=?1"),
            [id],
            |row| Ok((map_record(row)?, row.get(13)?)),
        )
        .optional()?)
}

fn insert_answer(conn: &Connection, row: &VocabAnswerRecord, mode: &str) -> DbResult<()> {
    conn.execute(
        &format!("INSERT INTO vocabulary_answer_log ({COLUMNS},answer_mode) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)"),
        params![
            row.id, row.item_id, row.list_id.as_deref().unwrap_or_default(), row.session_id,
            row.answered_at, row.recognition, row.grade, row.spelling_answer, row.spelling_misses,
            row.skipped, row.cycle_type, row.intra_cycles, row.is_final, mode
        ],
    )?;
    Ok(())
}

fn request_conflict() -> DbError {
    DbError::Validation("vocabulary answer request ID already used".into())
}

/// Store the answer once; a replay must carry the identical payload.
fn store_answer(conn: &Connection, cmd: &RecordVocabAnswerCommand) -> DbResult<()> {
    let answered_at = resolve_answered_at(cmd.answered_at.as_deref(), chrono::Utc::now());
    let mut fresh = candidate(cmd, answered_at);
    let Some((stored, mode)) = find_answer(conn, &cmd.request_id)? else {
        return insert_answer(conn, &fresh, REVIEW_MODE);
    };
    fresh.answered_at.clone_from(&stored.answered_at);
    if mode != REVIEW_MODE || stored != fresh {
        return Err(request_conflict());
    }
    Ok(())
}

fn schedule(conn: &Connection, cmd: &RecordVocabAnswerCommand) -> DbResult<VocabularyItem> {
    let review = ReviewVocabCommand { item_id: cmd.item_id.clone(), grade: cmd.grade };
    apply_vocab_review_in(
        conn,
        &review,
        cmd.intra_grades.as_deref(),
        cmd.list_id.as_deref(),
        None,
        Some(&cmd.request_id),
    )
}

/// Persist one answer. A final answer also applies the SRS review in the same
/// transaction; its replay returns the stored review through the receipt.
pub fn record_vocab_answer(
    conn: &Connection,
    cmd: &RecordVocabAnswerCommand,
) -> DbResult<RecordVocabAnswerResult> {
    validate(cmd)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    get_vocab(&tx, &cmd.item_id)?;
    store_answer(&tx, cmd)?;
    let item = cmd.is_final.then(|| schedule(&tx, cmd)).transpose()?;
    tx.commit()?;
    Ok(RecordVocabAnswerResult { answer_id: cmd.request_id.clone(), item })
}

fn normalize_dictation_spelling(text: &str) -> String {
    text.trim()
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{2010}', '\u{2011}'], "-")
        .to_lowercase()
}

fn typed_answer(spelling: Option<&str>, skipped: bool) -> Option<&str> {
    spelling.map(str::trim).filter(|value| !skipped && !value.is_empty())
}

/// Keep the receipt from the first grading even if the word is later edited.
/// Missing words and editable input failures do not write a receipt.
pub fn record_vocab_dictation_answer(
    conn: &Connection,
    cmd: &RecordVocabDictationAnswerCommand,
) -> DbResult<DictationWrite> {
    check(Uuid::parse_str(&cmd.request_id).is_ok(), "request ID")?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let correct = if let Some((stored, mode)) = find_answer(&tx, &cmd.request_id)? {
        if mode != DICTATION_MODE
            || stored.item_id != cmd.item_id
            || stored.session_id.as_deref() != Some(cmd.session_id.as_str())
            || stored.spelling_answer != cmd.spelling_answer
            || stored.skipped != cmd.skipped
        {
            return Err(request_conflict());
        }
        typed_answer(stored.spelling_answer.as_deref(), stored.skipped).map(|_| stored.grade > 0)
    } else {
        check(!cmd.session_id.trim().is_empty() && cmd.session_id.len() <= MAX_TEXT, "session ID")?;
        if too_long(&cmd.spelling_answer) {
            return Ok(DictationWrite::InvalidSpelling);
        }
        let term: Option<String> = tx.query_row(
            "SELECT term FROM vocabulary_items WHERE id = ?1",
            [&cmd.item_id],
            |row| row.get(0),
        ).optional()?;
        let Some(term) = term else { return Ok(DictationWrite::MissingItem) };
        let correct = typed_answer(cmd.spelling_answer.as_deref(), cmd.skipped)
            .map(|answer| normalize_dictation_spelling(answer) == normalize_dictation_spelling(&term));
        let row = VocabAnswerRecord {
            id: cmd.request_id.clone(),
            item_id: cmd.item_id.clone(),
            list_id: None,
            session_id: Some(cmd.session_id.clone()),
            answered_at: resolve_answered_at(cmd.answered_at.as_deref(), chrono::Utc::now()),
            recognition: 0,
            grade: if correct == Some(true) { 3 } else { 0 },
            spelling_answer: cmd.spelling_answer.clone(),
            // Unlike grade, this column distinguishes a mistake from a blank
            // or skipped answer, neither of which has a correctness value.
            spelling_misses: u32::from(correct == Some(false)),
            skipped: cmd.skipped,
            cycle_type: None,
            intra_cycles: 0,
            is_final: false,
        };
        insert_answer(&tx, &row, DICTATION_MODE)?;
        correct
    };
    tx.commit()?;
    Ok(DictationWrite::Recorded(RecordVocabDictationAnswerResult {
        answer_id: cmd.request_id.clone(), correct,
    }))
}

pub fn list_vocab_dictation_mistakes(conn: &Connection) -> DbResult<Vec<VocabDictationMistake>> {
    let mut query = conn.prepare(
        "SELECT item_id, COUNT(*) AS wrong_count FROM vocabulary_answer_log
         WHERE answer_mode = 'dictation' AND skipped = 0 AND spelling_misses = 1
         GROUP BY item_id ORDER BY wrong_count DESC, item_id",
    )?;
    let mistakes = query.query_map([], |row| Ok(VocabDictationMistake {
        item_id: row.get(0)?,
        wrong_count: row.get(1)?,
    }))?;
    Ok(mistakes.collect::<Result<_, _>>()?)
}

/// Newest first. `list_id` `None` is the global scope, like the review state.
pub fn list_vocab_answers(
    conn: &Connection,
    item_id: &str,
    list_id: Option<&str>,
    limit: u32,
) -> DbResult<Vec<VocabAnswerRecord>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM vocabulary_answer_log WHERE item_id=?1 AND list_id=?2 AND answer_mode='review'
         ORDER BY answered_at DESC, rowid DESC LIMIT ?3"
    ))?;
    let limit = limit.clamp(1, MAX_HISTORY);
    let rows = stmt.query_map(params![item_id, list_id.unwrap_or_default(), limit], map_record)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/dictation_answer_log.rs"]
mod dictation_tests;

#[cfg(test)]
mod tests {
    use super::super::{review_vocab_session_once, upsert_vocab, UpsertVocabCommand};
    use super::*;
    use crate::migrate::migrate;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        migrate(&mut conn).unwrap();
        conn
    }

    fn add_word(conn: &Connection, id: &str) {
        upsert_vocab(
            conn,
            &UpsertVocabCommand {
                id: Some(id.into()),
                term: id.into(),
                definition: None,
                phonetic: None,
                part_of_speech: None,
                example: None,
                source_asset_id: None,
                source_attempt_id: None,
                tags: vec![],
            },
        )
        .unwrap();
    }

    fn answer(item: &str, is_final: bool) -> RecordVocabAnswerCommand {
        RecordVocabAnswerCommand {
            request_id: Uuid::new_v4().to_string(),
            item_id: item.into(),
            list_id: None,
            session_id: Some("session-1".into()),
            recognition: if is_final { 3 } else { 2 },
            grade: if is_final { 3 } else { 2 },
            spelling_answer: Some("abandon".into()),
            spelling_misses: 0,
            skipped: false,
            cycle_type: (!is_final).then(|| "normal".to_string()),
            intra_cycles: 1,
            answered_at: None,
            is_final,
            intra_grades: is_final.then(|| vec![2, 3]),
        }
    }

    fn schedule_of(item: &VocabularyItem) -> (f64, f64, u32, u32, u32, u32) {
        let r = item.review.as_ref().unwrap();
        (r.ease, r.interval_days, r.repetitions, r.lapses, r.intra_cycles, r.correct_count)
    }

    #[test]
    fn replay_with_same_id_is_idempotent_and_conflict_is_rejected() {
        let conn = db();
        add_word(&conn, "abandon");
        let cmd = answer("abandon", true);
        let first = record_vocab_answer(&conn, &cmd).unwrap();
        let replay = record_vocab_answer(&conn, &cmd).unwrap();
        assert_eq!(first.answer_id, cmd.request_id);
        assert_eq!(first, replay);
        assert_eq!(list_vocab_answers(&conn, "abandon", None, 10).unwrap().len(), 1);
        let mut changed = cmd.clone();
        changed.spelling_misses = 3;
        assert!(matches!(record_vocab_answer(&conn, &changed), Err(DbError::Validation(_))));
        let mut other_grades = cmd;
        other_grades.intra_grades = Some(vec![2]);
        assert!(matches!(record_vocab_answer(&conn, &other_grades), Err(DbError::Validation(_))));
    }

    #[test]
    fn client_answer_time_is_honoured_and_future_time_is_clamped() {
        let conn = db();
        add_word(&conn, "abandon");
        let now = chrono::Utc::now();
        let past = format_time(now - chrono::Duration::hours(2));
        let mut early = answer("abandon", false);
        early.answered_at = Some(past.clone());
        record_vocab_answer(&conn, &early).unwrap();
        let mut skewed = answer("abandon", false);
        skewed.answered_at = Some(format_time(now + chrono::Duration::minutes(1)));
        record_vocab_answer(&conn, &skewed).unwrap();
        let mut ancient = answer("abandon", false);
        ancient.answered_at = Some(format_time(now - chrono::Duration::days(31)));
        record_vocab_answer(&conn, &ancient).unwrap();
        let rows = list_vocab_answers(&conn, "abandon", None, 10).unwrap();
        let time_of = |id: &str| rows.iter().find(|row| row.id == id).unwrap().answered_at.clone();
        assert_eq!(time_of(&early.request_id), past);
        assert!(time_of(&skewed.request_id) <= format_time(chrono::Utc::now()));
        assert!(time_of(&skewed.request_id) >= format_time(now));
        assert!(time_of(&ancient.request_id) >= format_time(now));
        let far = format_time(now + chrono::Duration::hours(1));
        assert!(resolve_answered_at(Some(&far), now) == format_time(now));
        assert!(resolve_answered_at(Some("garbage"), now) == format_time(now));
    }

    #[test]
    fn non_final_answer_leaves_review_state_and_events_untouched() {
        let conn = db();
        add_word(&conn, "abandon");
        let before = get_vocab(&conn, "abandon").unwrap();
        let result = record_vocab_answer(&conn, &answer("abandon", false)).unwrap();
        assert!(result.item.is_none());
        assert_eq!(get_vocab(&conn, "abandon").unwrap(), before);
        let events: i64 = conn
            .query_row("SELECT COUNT(*) FROM learning_events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(events, 0);
    }

    #[test]
    fn final_answer_matches_the_session_review() {
        let conn = db();
        add_word(&conn, "abandon");
        add_word(&conn, "control");
        let cmd = answer("abandon", true);
        let saved = record_vocab_answer(&conn, &cmd).unwrap().item.unwrap();
        let review = ReviewVocabCommand { item_id: "control".into(), grade: cmd.grade };
        let request = Uuid::new_v4().to_string();
        let grades = cmd.intra_grades.as_deref().unwrap();
        let expected = review_vocab_session_once(&conn, &review, grades, None, &request).unwrap();
        assert_eq!(schedule_of(&saved), schedule_of(&expected));
        let logged = list_vocab_answers(&conn, "abandon", None, 10).unwrap();
        assert!(logged[0].is_final);
    }

    #[test]
    fn invalid_payloads_are_rejected_before_writing() {
        let conn = db();
        add_word(&conn, "abandon");
        let mut bad_grade = answer("abandon", false);
        bad_grade.grade = 4;
        let mut bad_cycle = answer("abandon", false);
        bad_cycle.cycle_type = Some("other".into());
        let mut no_grades = answer("abandon", true);
        no_grades.intra_grades = None;
        let missing = answer("missing", false);
        for cmd in [bad_grade, bad_cycle, no_grades, missing] {
            assert!(record_vocab_answer(&conn, &cmd).is_err());
        }
        assert!(list_vocab_answers(&conn, "abandon", None, 10).unwrap().is_empty());
    }

    #[test]
    fn history_is_newest_first_scoped_and_limit_clamped() {
        let conn = db();
        add_word(&conn, "abandon");
        for index in 0..55 {
            let mut cmd = answer("abandon", false);
            cmd.spelling_misses = index;
            record_vocab_answer(&conn, &cmd).unwrap();
        }
        let mut scoped = answer("abandon", false);
        scoped.list_id = Some("custom".into());
        record_vocab_answer(&conn, &scoped).unwrap();
        let newest = list_vocab_answers(&conn, "abandon", None, 3).unwrap();
        let misses: Vec<u32> = newest.iter().map(|row| row.spelling_misses).collect();
        assert_eq!(misses, [54, 53, 52]);
        assert_eq!(list_vocab_answers(&conn, "abandon", None, 0).unwrap().len(), 1);
        assert_eq!(list_vocab_answers(&conn, "abandon", None, 500).unwrap().len(), 50);
        let custom = list_vocab_answers(&conn, "abandon", Some("custom"), 10).unwrap();
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].list_id.as_deref(), Some("custom"));
    }
}
