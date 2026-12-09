//! Learner dimensions: host-measured facts, salience gate, isolation and
//! freezing, against real SQLite with an injected clock.
use chrono::{DateTime, Duration, Utc};
use ielts_db::learner_dimensions::*;
use ielts_db::*;
use ielts_domain::dto::{AttemptAnswer, AttemptRecord};
use ielts_domain::{Activity, AttemptMode, AttemptStatus};
use rusqlite::{params, Connection};
use serde_json::json;

const DIMENSION_CATALOG_MAX: usize = 16;

/// One fixed instant per test run, a minute behind the wall clock so the
/// profile builder (which reads the real clock) sees every seeded row as past.
fn now() -> DateTime<Utc> {
    static NOW: std::sync::OnceLock<DateTime<Utc>> = std::sync::OnceLock::new();
    *NOW.get_or_init(|| Utc::now() - Duration::minutes(1))
}

fn days_ago(days: i64) -> String {
    (now() - Duration::days(days)).to_rfc3339()
}

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("dims.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn attempt_in_mode(conn: &Connection, id: &str, activity: &str, mode: &str, status: &str, days: i64) {
    conn.execute(
        "INSERT INTO attempts (id,activity,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?5,1,?5,?5)",
        params![id, activity, mode, status, days_ago(days)],
    )
    .unwrap();
}

fn done(conn: &Connection, id: &str, activity: &str, days: i64) {
    attempt_in_mode(conn, id, activity, "single", "completed", days);
}

fn answer(conn: &Connection, attempt: &str, question: &str, json: &str, changes: i64, visits: i64, elapsed_ms: i64) {
    conn.execute(
        "INSERT INTO attempt_answers (attempt_id,question_id,answer_json,change_count,visit_count,elapsed_ms) VALUES (?1,?2,?3,?4,?5,?6)",
        params![attempt, question, json, changes, visits, elapsed_ms],
    )
    .unwrap();
}

/// `count` answered questions in one attempt, each taking `elapsed_ms`.
fn answers(conn: &Connection, attempt: &str, count: usize, changes: i64, elapsed_ms: i64) {
    for index in 0..count {
        answer(conn, attempt, &format!("q{index}"), "\"A\"", changes, 1, elapsed_ms);
    }
}

/// A completed reading attempt with `count` answered questions.
fn reading(conn: &Connection, id: &str, days: i64, count: usize, elapsed_ms: i64) {
    done(conn, id, "reading", days);
    answers(conn, id, count, 0, elapsed_ms);
}

/// A reading attempt through the production persist path: one weighted
/// multi-select question (weight 2) and two single answers, all given.
fn submit_reading(conn: &Connection, id: &str, days: i64) {
    let given = |question: &str, value: serde_json::Value, weight: f64| AttemptAnswer {
        question_id: question.into(),
        answer: value,
        is_correct: Some(true),
        weight,
        question_kind: None,
        change_count: 0,
        visit_count: 1,
        elapsed_ms: 60_000,
        marked: false,
        answered_at: None,
    };
    let record = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: id.into(),
        activity: Activity::Reading,
        asset_id: Some("asset-1".into()),
        mode: AttemptMode::Single,
        suite_id: None,
        status: AttemptStatus::Completed,
        started_at: days_ago(days),
        submitted_at: Some(days_ago(days)),
        completed_at: Some(days_ago(days)),
        duration_ms: 180_000,
        score_value: None,
        score_scale: None,
        correct_count: Some(4.0),
        question_count: Some(4),
        title_snapshot: None,
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers: vec![
            given("multi", json!(["A", "C"]), 2.0),
            given("q1", json!("B"), 1.0),
            given("q2", json!("D"), 1.0),
        ],
        annotations: vec![],
    };
    ensure_asset_stub(conn, "asset-1", Activity::Reading, "Passage", Some("asset-1")).unwrap();
    conn.execute_batch("BEGIN").unwrap();
    persist_completed_attempt(conn, &record, "fingerprint").unwrap();
    conn.execute_batch("COMMIT").unwrap();
}

fn event(conn: &Connection, key: &str, event_type: &str, attempt: Option<&str>, at: &str, payload: serde_json::Value) {
    conn.execute(
        "INSERT INTO learning_events (id,user_id,event_type,source_kind,source_id,idempotency_key,activity,attempt_id,occurred_at,payload_json,created_at,updated_at)
         VALUES (?1,'local',?2,'test',?1,?1,NULL,?3,?4,?5,?4,?4)",
        params![key, event_type, attempt, at, payload.to_string()],
    )
    .unwrap();
}

fn evaluation(conn: &Connection, key: &str, attempt: &str, status: &str, scores: [f64; 4], days: i64) {
    let score = json!({"overall": 6.0, "taskResponse": scores[0], "coherence": scores[1], "lexical": scores[2], "grammar": scores[3]});
    event(conn, key, "writing_evaluation_completed", Some(attempt), &days_ago(days), json!({"evaluationId": key, "status": status, "score": score}));
}

/// A writing attempt with one completed evaluation.
fn written(conn: &Connection, id: &str, scores: [f64; 4], days: i64) {
    done(conn, id, "writing", days);
    evaluation(conn, &format!("ev-{id}"), id, "completed", scores, days);
}

fn find(conn: &Connection, key: &str) -> Option<MeasuredDimension> {
    measure_dimensions_at(conn, now()).unwrap().into_iter().find(|d| d.key == key)
}

fn profile(conn: &Connection, activity: Activity) -> LearnerProfileSnapshot {
    select_learner_profile_for_scene(conn, &CoachScene { activity }).unwrap()
}

fn injected(conn: &Connection, activity: Activity) -> Vec<String> {
    let found = salient_dimensions_for_activity(conn, activity, now(), PROFILE_MAX_DIMENSIONS).unwrap();
    found.into_iter().map(|d| d.id).collect()
}

fn is_injected(conn: &Connection, activity: Activity, key: &str) -> bool {
    injected(conn, activity).contains(&format!("dim:{key}"))
}

#[test]
fn the_catalog_is_small_and_unique() {
    assert_eq!(DIMENSION_CATALOG.len(), 10);
    assert!(DIMENSION_CATALOG.len() <= DIMENSION_CATALOG_MAX);
    let mut keys: Vec<&str> = DIMENSION_CATALOG.iter().map(|d| d.key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), DIMENSION_CATALOG.len());
}

#[test]
fn an_empty_store_measures_nothing_and_the_profile_bytes_are_unchanged() {
    let (_dir, conn) = open();
    assert!(measure_dimensions_at(&conn, now()).unwrap().is_empty());
    let snapshot = select_learner_profile(&conn).unwrap();
    assert_eq!(serde_json::to_string(&snapshot).unwrap(), "{}");
}

// ---- reading pace ----------------------------------------------------------

#[test]
fn reading_pace_is_the_median_of_timed_answered_questions() {
    let (_dir, conn) = open();
    reading(&conn, "r1", 2, 10, 120_000);
    reading(&conn, "r2", 3, 10, 140_000);
    // Untimed and blank answers never enter the median.
    answer(&conn, "r2", "zero", "\"A\"", 0, 1, 0);
    answer(&conn, "r2", "blank", "\"  \"", 0, 1, 900_000);
    let pace = find(&conn, "reading.pace").unwrap();
    assert_eq!((pace.value, pace.n), (130.0, 20));
    assert_eq!(pace.statement, "Reading pace: median 130s per answered question.");
    assert_eq!(pace.salience, 1.0);
}

#[test]
fn reading_pace_is_two_sided_around_the_exam_pace() {
    let (_dir, conn) = open();
    reading(&conn, "r1", 2, 10, 60_000);
    reading(&conn, "r2", 3, 10, 60_000);
    let fast = find(&conn, "reading.pace").unwrap();
    assert_eq!(fast.salience, 1.0);
    conn.execute("UPDATE attempt_answers SET elapsed_ms = 90000", []).unwrap();
    assert_eq!(find(&conn, "reading.pace").unwrap().salience, 0.0);
}

#[test]
fn reading_pace_needs_enough_questions_from_two_attempts() {
    let (_dir, conn) = open();
    reading(&conn, "r1", 2, 30, 100_000);
    assert!(find(&conn, "reading.pace").is_none());
    reading(&conn, "r2", 3, 3, 100_000);
    assert!(find(&conn, "reading.pace").is_some());
}

#[test]
fn memorize_mode_incomplete_attempts_and_old_attempts_are_excluded() {
    let (_dir, conn) = open();
    attempt_in_mode(&conn, "m1", "reading", "memorize", "completed", 1);
    answers(&conn, "m1", 10, 0, 100_000);
    attempt_in_mode(&conn, "d1", "reading", "single", "draft", 1);
    answers(&conn, "d1", 10, 0, 100_000);
    reading(&conn, "r1", 1, 10, 100_000);
    assert!(find(&conn, "reading.pace").is_none());
}

#[test]
fn the_window_keeps_29_days_and_drops_31() {
    let (_dir, conn) = open();
    reading(&conn, "inside", 29, 10, 100_000);
    reading(&conn, "r1", 1, 10, 100_000);
    assert_eq!(find(&conn, "reading.pace").unwrap().n, 20);
    conn.execute("UPDATE attempts SET completed_at = ?1 WHERE id = 'inside'", [days_ago(31)]).unwrap();
    assert!(find(&conn, "reading.pace").is_none());
}

// ---- reading answer changes ------------------------------------------------

#[test]
fn answer_change_share_counts_changed_answers_on_timelined_attempts() {
    let (_dir, conn) = open();
    done(&conn, "r1", "reading", 2);
    for index in 0..20 {
        answer(&conn, "r1", &format!("q{index}"), "\"A\"", i64::from(index < 8), 1, 0);
    }
    // No visit data at all: an empty timeline is not evidence.
    done(&conn, "r2", "reading", 3);
    for index in 0..20 {
        answer(&conn, "r2", &format!("q{index}"), "\"A\"", 0, 0, 0);
    }
    let share = find(&conn, "reading.answer_change_share").unwrap();
    assert_eq!((share.value, share.n), (0.4, 20));
    assert_eq!(share.statement, "Reading answer changes: 40% of answered questions changed before submitting.");
    assert_eq!(share.salience, 1.0);
}

#[test]
fn a_fifth_of_questions_changed_is_exactly_the_salience_floor_and_is_injected() {
    let (_dir, conn) = open();
    done(&conn, "r1", "reading", 2);
    for index in 0..20 {
        answer(&conn, "r1", &format!("q{index}"), "\"A\"", i64::from(index < 4), 1, 0);
    }
    assert!((find(&conn, "reading.answer_change_share").unwrap().salience - 0.5).abs() < 1e-9);
    assert!(is_injected(&conn, Activity::Reading, "reading.answer_change_share"));
}

#[test]
fn a_salience_below_the_floor_is_not_injected() {
    let (_dir, conn) = open();
    done(&conn, "r1", "reading", 2);
    for index in 0..20 {
        answer(&conn, "r1", &format!("q{index}"), "\"A\"", i64::from(index < 3), 1, 0);
    }
    let share = find(&conn, "reading.answer_change_share").unwrap();
    assert!(share.salience < 0.5);
    assert!(!is_injected(&conn, Activity::Reading, "reading.answer_change_share"));
}

// ---- reading unanswered ----------------------------------------------------

#[test]
fn weighted_multi_select_questions_fully_answered_leave_nothing_unanswered() {
    let (_dir, conn) = open();
    for (index, days) in [1, 2, 3].into_iter().enumerate() {
        submit_reading(&conn, &format!("p{index}"), days);
    }
    let blank = find(&conn, "reading.unanswered_share").unwrap();
    assert_eq!((blank.value, blank.n), (0.0, 3));
    assert_eq!(blank.statement, "Reading unanswered: 0% of questions.");
    assert_eq!(blank.salience, 0.0);
}

#[test]
fn unanswered_share_is_blank_rows_over_answer_rows_and_ignores_unanswered_attempts() {
    let (_dir, conn) = open();
    for index in 0..3 {
        let id = format!("r{index}");
        done(&conn, &id, "reading", 1 + index);
        answers(&conn, &id, 8, 0, 0);
        answer(&conn, &id, "blank1", "\"\"", 0, 1, 0);
        answer(&conn, &id, "blank2", "[]", 0, 1, 0);
    }
    done(&conn, "empty", "reading", 1); // no answer rows: not an attempt with questions
    let blank = find(&conn, "reading.unanswered_share").unwrap();
    assert_eq!(blank.n, 3);
    assert!((blank.value - 0.2).abs() < 1e-9);
    assert_eq!(blank.statement, "Reading unanswered: 20% of questions.");
    assert_eq!(blank.salience, 1.0);
}

#[test]
fn unanswered_share_needs_three_attempts() {
    let (_dir, conn) = open();
    for index in 0..2 {
        reading(&conn, &format!("r{index}"), 1, 10, 0);
    }
    assert!(find(&conn, "reading.unanswered_share").is_none());
}

#[test]
fn malformed_and_non_string_answers_never_crash_the_measurement() {
    let (_dir, conn) = open();
    for index in 0..3 {
        let id = format!("r{index}");
        done(&conn, &id, "reading", 1);
        for (question, raw) in ["not json", "42", "{\"a\":1}", "true", "null", "\"A\""].iter().enumerate() {
            answer(&conn, &id, &format!("q{question}"), raw, 0, 1, 1000);
        }
    }
    measure_dimensions_at(&conn, now()).unwrap();
    assert!(find(&conn, "reading.unanswered_share").is_some());
}

// ---- writing ---------------------------------------------------------------

#[test]
fn writing_criteria_names_the_lowest_average_and_skips_degraded() {
    let (_dir, conn) = open();
    for index in 0..4 {
        written(&conn, &format!("w{index}"), [6.5, 6.5, 5.5, 6.5], 1 + index);
    }
    done(&conn, "wd", "writing", 1);
    evaluation(&conn, "evd", "wd", "degraded", [1.0, 1.0, 1.0, 1.0], 1);
    let weakest = find(&conn, "writing.weakest_criterion").unwrap();
    assert_eq!(weakest.n, 4);
    assert!((weakest.value - 1.0).abs() < 1e-9);
    assert_eq!(weakest.statement, "Recent writing evaluations: Lexical Resource averages 1.0 band below the other three.");
    assert_eq!(weakest.salience, 1.0);
}

#[test]
fn two_completed_evaluations_of_one_attempt_count_once_and_the_latest_wins() {
    let (_dir, conn) = open();
    written(&conn, "w0", [6.0, 6.0, 4.0, 6.0], 1);
    written(&conn, "w1", [6.0, 6.0, 4.0, 6.0], 2);
    // A retry of w1: older evaluation says 1.0 everywhere, newer matches the rest.
    evaluation(&conn, "retry-old", "w1", "completed", [1.0, 1.0, 1.0, 1.0], 5);
    assert!(find(&conn, "writing.weakest_criterion").is_none(), "two attempts are not enough");
    written(&conn, "w2", [6.0, 6.0, 4.0, 6.0], 3);
    evaluation(&conn, "retry-dup", "w2", "completed", [6.0, 6.0, 4.0, 6.0], 4);
    let weakest = find(&conn, "writing.weakest_criterion").unwrap();
    assert_eq!(weakest.n, 3);
    assert!((weakest.value - 2.0).abs() < 1e-9);
}

#[test]
fn late_completion_of_an_old_evaluation_does_not_replace_the_retry_in_dimensions() {
    let (_dir, conn) = open();
    for index in 0..3 {
        let attempt = format!("w{index}");
        done(&conn, &attempt, "writing", 6);
        let old = format!("old-{index}");
        let retry = format!("retry-{index}");
        for (id, retry_of, started, completed) in [
            (&old, None, 5, 1),
            (&retry, Some(&old), 4, 2),
        ] {
            conn.execute(
                "INSERT INTO writing_evaluations
                    (id, attempt_id, status, stage, retry_of, rubric_version, prompt_version,
                     started_at, completed_at, updated_at)
                 VALUES (?1, ?2, 'completed', 'finalizing', ?3, 'test', 'test', ?4, ?5, ?5)",
                params![id, attempt, retry_of, days_ago(started), days_ago(completed)],
            )
            .unwrap();
        }
        evaluation(&conn, &retry, &attempt, "completed", [7.0, 7.0, 4.0, 7.0], 2);
        evaluation(&conn, &old, &attempt, "completed", [4.0, 7.0, 7.0, 7.0], 1);
    }

    let weakest = find(&conn, "writing.weakest_criterion").unwrap();
    assert_eq!(weakest.n, 3);
    assert_eq!(weakest.statement, "Recent writing evaluations: Lexical Resource averages 3.0 band below the other three.");
}

#[test]
fn writing_criteria_needs_three_attempts_in_the_window_with_valid_payloads() {
    let (_dir, conn) = open();
    written(&conn, "w0", [6.0, 6.0, 5.0, 6.0], 1);
    written(&conn, "w1", [6.0, 6.0, 5.0, 6.0], 2);
    written(&conn, "wold", [6.0, 6.0, 5.0, 6.0], 60);
    done(&conn, "wbad", "writing", 1);
    event(&conn, "bad", "writing_evaluation_completed", Some("wbad"), &days_ago(1), json!("not an object"));
    conn.execute("UPDATE learning_events SET payload_json = '{broken' WHERE id = 'bad'", []).unwrap();
    assert!(find(&conn, "writing.weakest_criterion").is_none());
}

// ---- vocabulary ------------------------------------------------------------

fn word(conn: &Connection, index: usize) -> String {
    let cmd = UpsertVocabCommand {
        id: None,
        term: format!("term{index}"),
        definition: Some("d".into()),
        phonetic: None,
        part_of_speech: None,
        example: None,
        source_asset_id: None,
        source_attempt_id: None,
        tags: vec![],
    };
    upsert_vocab(conn, &cmd).unwrap().id
}

/// Review through the production path, then pin the due date (None removes it).
fn review_scoped(conn: &Connection, item: &str, list: &str, due_days_ago: Option<i64>) {
    review_vocab_session(conn, &ReviewVocabCommand { item_id: item.into(), grade: 3 }, &[], Some(list)).unwrap();
    conn.execute(
        "UPDATE vocabulary_review_state SET due_at=?1,last_reviewed_at=?2 WHERE item_id=?3 AND list_id=?4",
        params![due_days_ago.map(days_ago), days_ago(1), item, list],
    ).unwrap();
}

fn review_unscoped(conn: &Connection, item: &str, due_days_ago: i64) {
    review_vocab(conn, &ReviewVocabCommand { item_id: item.into(), grade: 2 }).unwrap();
    conn.execute("UPDATE vocabulary_review_state SET due_at=?1,last_reviewed_at=?3 WHERE item_id=?2 AND list_id=''", params![days_ago(due_days_ago), item, days_ago(2)]).unwrap();
}

#[test]
fn vocabulary_due_share_reads_list_scoped_rows() {
    let (_dir, conn) = open();
    for index in 0..20 {
        let item = word(&conn, index);
        review_scoped(&conn, &item, "list-a", Some(if index < 8 { 1 } else { -1 }));
    }
    let overdue = find(&conn, "vocabulary.overdue_share").unwrap();
    assert_eq!((overdue.value, overdue.n), (0.4, 20));
    assert_eq!(overdue.statement, "Vocabulary: 40% of reviewed words are due for review.");
    assert_eq!(overdue.salience, 1.0);
}

#[test]
fn vocabulary_due_share_reads_unscoped_table_rows_and_skips_unreviewed_words() {
    let (_dir, conn) = open();
    for index in 0..20 {
        let item = word(&conn, index);
        review_unscoped(&conn, &item, if index < 4 { 1 } else { -1 });
    }
    word(&conn, 99); // never reviewed
    let overdue = find(&conn, "vocabulary.overdue_share").unwrap();
    assert_eq!((overdue.value, overdue.n), (0.2, 20));
}

#[test]
fn a_word_reviewed_in_several_lists_and_unscoped_counts_once_with_the_latest_entry() {
    let (_dir, conn) = open();
    for index in 0..20 {
        let item = word(&conn, index);
        review_unscoped(&conn, &item, 1); // table row says overdue
        review_scoped(&conn, &item, "list-a", Some(-1));
        review_scoped(&conn, &item, "list-b", Some(-1)); // the most recent review
    }
    let overdue = find(&conn, "vocabulary.overdue_share").unwrap();
    assert_eq!((overdue.value, overdue.n), (0.0, 20));
}

#[test]
fn words_without_a_due_date_are_in_neither_numerator_nor_denominator() {
    let (_dir, conn) = open();
    for index in 0..20 {
        let item = word(&conn, index);
        review_scoped(&conn, &item, "list-a", Some(1));
    }
    let item = word(&conn, 50);
    review_scoped(&conn, &item, "list-a", None);
    let overdue = find(&conn, "vocabulary.overdue_share").unwrap();
    assert_eq!((overdue.value, overdue.n), (1.0, 20));
}

#[test]
fn vocabulary_due_share_needs_twenty_words() {
    let (_dir, conn) = open();
    for index in 0..19 {
        let item = word(&conn, index);
        review_scoped(&conn, &item, "list-a", Some(1));
    }
    assert!(find(&conn, "vocabulary.overdue_share").is_none());
}

// ---- practice cadence ------------------------------------------------------

#[test]
fn cadence_counts_distinct_active_days_among_the_last_fourteen() {
    let (_dir, conn) = open();
    reading(&conn, "r1", 1, 1, 0);
    reading(&conn, "r2", 1, 1, 0); // same day twice
    done(&conn, "r3", "writing", 20); // history, outside the cadence window
    event(&conn, "v1", "vocabulary_review_completed", None, &days_ago(3), json!({}));
    let cadence = find(&conn, "practice.active_days_14d").unwrap();
    assert_eq!(cadence.value, 2.0);
    assert_eq!(cadence.n, 20);
    assert_eq!(cadence.statement, "Practice: active on 2 of the last 14 days.");
}

#[test]
fn a_learner_with_under_fourteen_days_of_history_has_no_cadence() {
    let (_dir, conn) = open();
    assert!(find(&conn, "practice.active_days_14d").is_none());
    done(&conn, "r1", "reading", 13);
    assert!(find(&conn, "practice.active_days_14d").is_none());
    done(&conn, "r0", "reading", 14);
    assert!(find(&conn, "practice.active_days_14d").is_some());
}

#[test]
fn practising_every_one_of_the_fourteen_days_is_not_injected() {
    let (_dir, conn) = open();
    done(&conn, "old", "reading", 20);
    for day in 0..14 {
        done(&conn, &format!("r{day}"), "reading", day);
    }
    let cadence = find(&conn, "practice.active_days_14d").unwrap();
    assert_eq!((cadence.value, cadence.salience), (14.0, 0.0));
    assert!(!is_injected(&conn, Activity::Reading, "practice.active_days_14d"));
}

#[test]
fn a_lapsed_learner_with_long_history_reports_zero_days_and_is_injected() {
    let (_dir, conn) = open();
    done(&conn, "r1", "reading", 40);
    let lapsed = find(&conn, "practice.active_days_14d").unwrap();
    assert_eq!((lapsed.value, lapsed.salience), (0.0, 1.0));
    assert!(is_injected(&conn, Activity::Writing, "practice.active_days_14d"));
}

// ---- injection -------------------------------------------------------------

/// Reading: slow, many changes, blanks; writing and vocabulary facts; a
/// three-day cadence over a long history.
fn seed_busy_learner(conn: &Connection) {
    for index in 0..3 {
        let id = format!("r{index}");
        done(conn, &id, "reading", 1 + index);
        for question in 0..8 {
            answer(conn, &id, &format!("q{question}"), "\"A\"", i64::from(question < 4), 1, 150_000);
        }
        answer(conn, &id, "b1", "\"\"", 0, 1, 0);
        answer(conn, &id, "b2", "\"\"", 0, 1, 0);
        written(conn, &format!("w{index}"), [6.0, 6.0, 4.0, 6.0], 1 + index);
    }
    done(conn, "old", "reading", 30);
    for index in 0..20 {
        let item = word(conn, index);
        review_scoped(conn, &item, "list-a", Some(1));
    }
}

#[test]
fn salient_dimensions_are_ranked_by_salience_then_key() {
    let (_dir, conn) = open();
    seed_busy_learner(&conn);
    assert_eq!(
        injected(&conn, Activity::Reading),
        vec![
            "dim:reading.answer_change_share",
            "dim:reading.pace",
            "dim:reading.unanswered_share",
            "dim:practice.active_days_14d"
        ]
    );
}

#[test]
fn dimensions_are_capped_at_the_maximum_most_salient_first() {
    let (_dir, conn) = open();
    seed_busy_learner(&conn);
    assert_eq!(PROFILE_MAX_DIMENSIONS, 5);
    let few = salient_dimensions_for_activity(&conn, Activity::Reading, now(), 2).unwrap();
    let ids: Vec<&str> = few.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["dim:reading.answer_change_share", "dim:reading.pace"]);
}

#[test]
fn a_profile_only_carries_its_own_activity_and_the_global_dimensions() {
    let (_dir, conn) = open();
    seed_busy_learner(&conn);
    let reading = injected(&conn, Activity::Reading);
    assert!(reading.iter().all(|id| !id.contains("writing") && !id.contains("vocabulary")));
    let writing = injected(&conn, Activity::Writing);
    assert!(writing.contains(&"dim:writing.weakest_criterion".to_owned()));
    assert!(writing.iter().all(|id| !id.contains("reading")));
    let vocabulary = injected(&conn, Activity::Vocabulary);
    assert!(vocabulary.contains(&"dim:vocabulary.overdue_share".to_owned()));
    assert!(vocabulary.iter().all(|id| !id.contains("reading")));
    for activity in [Activity::Reading, Activity::Writing, Activity::Listening, Activity::Vocabulary] {
        assert!(is_injected(&conn, activity, "practice.active_days_14d"), "{activity:?}");
    }
}

#[test]
fn a_frozen_thread_keeps_its_dimensions_and_dim_ids_are_not_recalls() {
    let (_dir, conn) = open();
    seed_busy_learner(&conn);
    let thread = ensure_coach_thread(&conn, &EnsureCoachThreadCommand { thread_id: None, attempt_id: None, asset_id: None, kind: "chat".into() }).unwrap().id;
    let live = profile(&conn, Activity::Reading);
    assert!(!live.dimensions.is_empty());
    let frozen = freeze_coach_learner_profile(&conn, &thread).unwrap();
    assert!(!frozen.dimensions.is_empty());
    assert!(frozen.dimensions.iter().all(|d| d.id.starts_with("dim:")));
    assert!(frozen.memory_ids().is_empty());
    assert!(frozen_profile_memory_ids(&conn, &thread).unwrap().is_empty());
    let stored = |conn: &Connection| -> String {
        conn.query_row("SELECT learner_profile_json FROM coach_threads WHERE id=?1", [&thread], |row| row.get(0)).unwrap()
    };
    let bytes = stored(&conn);
    for index in 0..6 {
        done(&conn, &format!("later{index}"), "reading", 0);
    }
    freeze_coach_learner_profile(&conn, &thread).unwrap();
    assert_eq!(stored(&conn), bytes);
    assert!(coach_profile_message(&frozen).unwrap().contains("dim:"));
}


#[test]
fn chronic_vocabulary_combines_lapses_from_production_reviews_across_lists() {
    let (_dir, conn) = open();
    for i in 0..20 {
        let item = word(&conn, i);
        if i >= 3 {
            review_scoped(&conn, &item, "list-a", Some(1));
            continue;
        }
        let asset = if i == 0 { "passage-a" } else { "passage-b" };
        conn.execute("UPDATE vocabulary_items SET source_asset_id=?1 WHERE id=?2", params![asset, item]).unwrap();
        for (list, misses) in [("list-a", 2), ("list-b", 1)] {
            for _ in 0..misses {
                review_vocab_session(&conn, &ReviewVocabCommand { item_id: item.clone(), grade: 0 }, &[], Some(list)).unwrap();
            }
        }
        conn.execute("UPDATE vocabulary_review_state SET last_reviewed_at=?1 WHERE item_id=?2 AND list_id != ''", params![days_ago(1), item]).unwrap();
    }
    assert!(find(&conn, "vocabulary.chronic_misses").is_none());
    for asset in ["passage-a", "passage-b"] {
        conn.execute(
            "INSERT INTO learning_events (id,user_id,event_type,source_kind,source_id,idempotency_key,activity,asset_id,occurred_at,payload_json,created_at,updated_at)
             VALUES (?1,'local','reading_question_outcome','test',?1,?1,'reading',?1,?2,?3,?2,?2)",
            params![asset, days_ago(2), r#"{"isCorrect":false,"answered":true}"#],
        ).unwrap();
    }
    let measured = find(&conn, "vocabulary.chronic_misses").unwrap();
    assert_eq!(measured.n, 20);
    assert_eq!(measured.value, 0.15);
    assert!(is_injected(&conn, Activity::Vocabulary, "vocabulary.chronic_misses"));
}

#[test]
fn vocabulary_profile_renders_a_short_line_and_needs_twenty_learned_words() {
    let (_dir, conn) = open();
    for index in 0..19 {
        review_unscoped(&conn, &word(&conn, index), 1);
    }
    assert!(find(&conn, "vocabulary.profile").is_none());
    for term in ["aeration", "aridity", "biodiversity"] {
        let cmd = UpsertVocabCommand {
            id: Some(term.into()), term: term.into(), definition: None, phonetic: None,
            part_of_speech: None, example: None, source_asset_id: None, source_attempt_id: None, tags: vec![],
        };
        upsert_vocab(&conn, &cmd).unwrap();
        review_unscoped(&conn, term, 1);
        conn.execute("UPDATE vocabulary_review_state SET lapses=4 WHERE item_id=?1", [term]).unwrap();
    }
    let profile = find(&conn, "vocabulary.profile").unwrap();
    assert_eq!(profile.n, 22);
    assert!(profile.statement.starts_with("词汇：已学 22"));
    assert!(profile.statement.contains("难词 3"));
    assert!(profile.statement.contains("话题·环境生态"));
    assert!(profile.statement.contains("aeration(环境生态"));
    assert!(profile.statement.chars().count() < 600);
    assert!(profile.statement.chars().count() <= 300);
}
