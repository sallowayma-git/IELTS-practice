
use super::super::{upsert_vocab, UpsertVocabCommand};
use super::super::{dismiss_vocab_dictation_mistakes, list_vocab_dictation_known_ids, set_vocab_dictation_known};
use super::*;

fn db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn word(conn: &Connection) {
    add_word(conn, "well-being-id", "well-being");
}

fn add_word(conn: &Connection, id: &str, term: &str) {
    upsert_vocab(
        conn,
        &UpsertVocabCommand {
            id: Some(id.into()),
            term: term.into(),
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

fn dictation(answer: Option<&str>, skipped: bool) -> RecordVocabDictationAnswerCommand {
    RecordVocabDictationAnswerCommand {
        request_id: Uuid::new_v4().to_string(),
        item_id: "well-being-id".into(),
        session_id: "standalone-session".into(),
        list_id: None,
        practice_mode: "dictation".into(),
        selected_item_id: None,
        spelling_answer: answer.map(str::to_owned),
        skipped,
        answered_at: None,
    }
}

fn in_session(session: &str, answer: Option<&str>, skipped: bool) -> RecordVocabDictationAnswerCommand {
    RecordVocabDictationAnswerCommand { session_id: session.into(), ..dictation(answer, skipped) }
}

fn at(mut cmd: RecordVocabDictationAnswerCommand, minutes_ago: i64) -> RecordVocabDictationAnswerCommand {
    let when = chrono::Utc::now() - chrono::Duration::minutes(minutes_ago);
    cmd.answered_at = Some(format_time(when));
    cmd
}

fn last_reviewed(conn: &Connection) -> Option<String> {
    get_vocab(conn, "well-being-id").unwrap().review.map(|review| review.last_reviewed_at)
}

fn review_events(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM learning_events", [], |row| row.get(0)).unwrap()
}

fn review(request_id: String, spelling_answer: Option<String>) -> RecordVocabAnswerCommand {
    RecordVocabAnswerCommand {
        request_id,
        item_id: "well-being-id".into(),
        list_id: None,
        session_id: Some("standalone-session".into()),
        recognition: 0,
        grade: 0,
        spelling_answer,
        spelling_misses: 1,
        skipped: false,
        cycle_type: None,
        intra_cycles: 0,
        answered_at: None,
        is_final: false,
        intra_grades: None,
    }
}

fn receipt(
    conn: &Connection,
    request: &RecordVocabDictationAnswerCommand,
) -> RecordVocabDictationAnswerResult {
    let DictationWrite::Recorded(result) = record_vocab_dictation_answer(conn, request).unwrap()
    else {
        panic!("a valid dictation must have a receipt");
    };
    result
}

#[test]
fn transient_schedule_errors_roll_back_the_answer_and_replay_only_once() {
    let conn = db();
    word(&conn);
    let request = dictation(Some("wrong"), false);
    conn.execute_batch(
        "CREATE TEMP TRIGGER fail_schedule BEFORE INSERT ON vocabulary_memory
         BEGIN SELECT RAISE(ABORT, 'temporary write failure'); END;",
    )
    .unwrap();
    for _ in 0..5 {
        assert!(matches!(record_vocab_dictation_answer(&conn, &request), Err(DbError::Sqlite(_))));
        assert!(find_answer(&conn, &request.request_id).unwrap().is_none());
    }
    conn.execute_batch("DROP TRIGGER fail_schedule").unwrap();
    let original = receipt(&conn, &request);
    assert_eq!(receipt(&conn, &request), original);
    assert_eq!(list_vocab_dictation_mistakes(&conn).unwrap()[0].wrong_count, 1);
    assert_eq!(review_events(&conn), 1);
}

#[test]
fn choice_modes_grade_by_identity_and_schedule_the_first_miss_once() {
    for mode in ["word_choice", "listen_choice"] {
        let conn = db();
        add_word(&conn, "phrase", "every day");
        add_word(&conn, "adjective", "everyday");
        let request = RecordVocabDictationAnswerCommand {
            item_id: "phrase".into(),
            practice_mode: mode.into(),
            selected_item_id: Some("adjective".into()),
            ..dictation(Some("everyday"), false)
        };
        let original = receipt(&conn, &request);
        assert_eq!(original.correct, Some(false));
        assert_eq!(receipt(&conn, &request), original);
        let (row, _, practice) = find_answer(&conn, &request.request_id).unwrap().unwrap();
        assert_eq!(practice.as_deref(), Some(mode));
        assert_eq!((row.grade, row.spelling_misses), (0, 1));
        assert_eq!(row.spelling_answer.as_deref(), Some("everyday"));
        let mistakes = list_vocab_dictation_mistakes(&conn).unwrap();
        assert_eq!((mistakes[0].item_id.as_str(), mistakes[0].wrong_count), ("phrase", 1));
        assert_eq!(get_vocab(&conn, "phrase").unwrap().review.unwrap().last_grade, Grade::Forgot);
        assert!(get_vocab(&conn, "adjective").unwrap().review.is_none());

        let mut right = request;
        right.selected_item_id = Some("phrase".into());
        assert!(matches!(record_vocab_dictation_answer(&conn, &right), Err(DbError::InvalidDictationAnswer(_))));
        right.request_id = Uuid::new_v4().to_string();
        right.spelling_answer = Some("every day".into());
        assert_eq!(receipt(&conn, &right).correct, Some(true));
        assert_eq!(review_events(&conn), 1);
    }
}

#[test]
fn typed_answers_and_legacy_choices_still_accept_joined_phrases() {
    let conn = db();
    add_word(&conn, "phrase", "every day");
    for mode in ["dictation", "recall", "listen_choice", "word_choice"] {
        let request: RecordVocabDictationAnswerCommand = serde_json::from_value(serde_json::json!({
            "requestId": Uuid::new_v4().to_string(), "itemId": "phrase", "sessionId": "old",
            "practiceMode": mode, "spellingAnswer": "everyday", "skipped": false
        }))
        .unwrap();
        assert_eq!(request.selected_item_id, None);
        assert_eq!(receipt(&conn, &request).correct, Some(true));
    }
    assert_eq!(review_events(&conn), 0);
    assert!(list_vocab_dictation_mistakes(&conn).unwrap().is_empty());
}

#[test]
fn typed_or_skipped_answers_cannot_override_grading_with_an_option_id() {
    let conn = db();
    word(&conn);
    for (mode, skipped, id) in [("dictation", false, "well-being-id"), ("word_choice", true, "other"), ("listen_choice", false, "")] {
        let request = RecordVocabDictationAnswerCommand {
            practice_mode: mode.into(),
            selected_item_id: Some(id.into()),
            ..dictation(Some("wrong"), skipped)
        };
        assert!(matches!(record_vocab_dictation_answer(&conn, &request), Err(DbError::InvalidDictationAnswer(_))));
        assert!(find_answer(&conn, &request.request_id).unwrap().is_none());
    }
    assert_eq!(review_events(&conn), 0);
}

#[test]
fn standalone_dictation_only_counts_authoritatively_graded_misses() {
    let conn = db();
    word(&conn);
    for (answer, skipped, expected) in [
        (Some("  WELL‑BEING "), false, Some(true)),
        (Some("wellbeing"), false, Some(true)),
        (Some("well beings"), false, Some(false)),
        (None, true, None),
        (Some("wellbeing"), true, None),
        (Some(" \u{2003} "), false, None),
    ] {
        let request = dictation(answer, skipped);
        let receipt = receipt(&conn, &request);
        assert_eq!(receipt.answer_id, request.request_id);
        assert_eq!(receipt.correct, expected);
    }
    let mistakes = list_vocab_dictation_mistakes(&conn).unwrap();
    assert_eq!(mistakes.len(), 1);
    // The miss and both skips count; the blank answer does not.
    assert_eq!(mistakes[0].wrong_count, 3);
    assert_eq!(mistakes[0].last_wrong_answer, None);
    assert_eq!(mistakes[0].list_id, None);
    assert_eq!(mistakes[0].practice_mode.as_deref(), Some("dictation"));
    assert!(list_vocab_answers(&conn, "well-being-id", 20)
        .unwrap()
        .is_empty());
    // Only the session's first miss scheduled the word.
    assert_eq!(review_events(&conn), 1);
    assert!(get_vocab(&conn, "well-being-id").unwrap().dictated);
}

#[test]
fn original_receipt_is_replayed_across_term_edits_and_both_modes_reject_same_request() {
    let conn = db();
    word(&conn);
    let request = dictation(Some("wellbeings"), false);
    let original = receipt(&conn, &request);
    assert_eq!(original.correct, Some(false));
    conn.execute(
        "UPDATE vocabulary_items SET term='wellbeings' WHERE id='well-being-id'",
        [],
    )
    .unwrap();
    assert_eq!(receipt(&conn, &request), original);
    let mut tampered = request.clone();
    tampered.spelling_answer = Some(" WELLBEINGS ".into());
    assert!(record_vocab_dictation_answer(&conn, &tampered).is_err());
    assert!(
        record_vocab_answer(&conn, &review(request.request_id.clone(), request.spelling_answer.clone())).is_err()
    );

    let mut tampered_mode = request.clone();
    tampered_mode.practice_mode = "recall".into();
    assert!(record_vocab_dictation_answer(&conn, &tampered_mode).is_err());
    let mut tampered_list = request.clone();
    tampered_list.list_id = Some("unit-1".into());
    assert!(record_vocab_dictation_answer(&conn, &tampered_list).is_err());
    let mut bad_mode = dictation(Some("x"), false);
    bad_mode.practice_mode = "typing".into();
    assert!(record_vocab_dictation_answer(&conn, &bad_mode).is_err());

    let reverse = dictation(Some("well-being"), false);
    record_vocab_answer(
        &conn,
        &review(reverse.request_id.clone(), reverse.spelling_answer.clone()),
    )
    .unwrap();
    assert!(record_vocab_dictation_answer(&conn, &reverse).is_err());
    assert_eq!(
        list_vocab_answers(&conn, "well-being-id", 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        list_vocab_dictation_mistakes(&conn).unwrap()[0].wrong_count,
        1
    );

    assert!(crate::delete_vocab(&conn, "well-being-id").unwrap());
    assert_eq!(
        record_vocab_dictation_answer(&conn, &reverse).unwrap(),
        DictationWrite::MissingItem
    );
    assert!(list_vocab_dictation_mistakes(&conn).unwrap().is_empty());
}

#[test]
fn overlong_fresh_spelling_can_be_edited_without_discarding_a_conflict() {
    let conn = db();
    word(&conn);
    let mut request = dictation(Some(&"é".repeat(257)), false);
    assert_eq!(
        record_vocab_dictation_answer(&conn, &request).unwrap(),
        DictationWrite::InvalidSpelling
    );
    assert!(find_answer(&conn, &request.request_id).unwrap().is_none());
    assert!(list_vocab_dictation_mistakes(&conn).unwrap().is_empty());

    request.spelling_answer = Some("é".repeat(256));
    let original = receipt(&conn, &request);
    assert_eq!(original.correct, Some(false));
    let mut conflict = request.clone();
    conflict.spelling_answer = Some("é".repeat(257));
    assert!(record_vocab_dictation_answer(&conn, &conflict).is_err());
    assert_eq!(receipt(&conn, &request), original);
    assert_eq!(
        list_vocab_dictation_mistakes(&conn).unwrap()[0].wrong_count,
        1
    );
}

#[test]
fn new_backup_restores_both_modes() {
    let source = db();
    word(&source);
    record_vocab_answer(
        &source,
        &review(Uuid::new_v4().to_string(), Some("wellbeing".into())),
    )
    .unwrap();
    let restored = db();

    let request = dictation(Some("wellbeings"), false);
    let original = receipt(&source, &request);
    let current = crate::create_backup_package(&source, "test").unwrap();
    let report = crate::import_backup(&restored, &current, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(receipt(&restored, &request), original);
    assert_eq!(
        list_vocab_answers(&restored, "well-being-id", 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        list_vocab_dictation_mistakes(&restored).unwrap()[0].wrong_count,
        1
    );
}

#[test]
fn list_id_and_practice_mode_are_stored() {
    let conn = db();
    word(&conn);
    let mut request = dictation(Some("well beings"), false);
    request.list_id = Some("unit-7".into());
    request.practice_mode = "word_choice".into();
    receipt(&conn, &request);
    let (list, mode): (String, Option<String>) = conn
        .query_row(
            "SELECT list_id, practice_mode FROM vocabulary_answer_log WHERE id=?1",
            [&request.request_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((list.as_str(), mode.as_deref()), ("unit-7", Some("word_choice")));
    let mistake = &list_vocab_dictation_mistakes(&conn).unwrap()[0];
    assert_eq!(mistake.list_id.as_deref(), Some("unit-7"));
    assert_eq!(mistake.practice_mode.as_deref(), Some("word_choice"));
    receipt(&conn, &request);
}

#[test]
fn first_miss_in_a_session_schedules_once_and_replay_does_not_repeat_it() {
    let conn = db();
    word(&conn);
    assert_eq!(review_events(&conn), 0);
    let first = in_session("s1", Some("wrong"), false);
    receipt(&conn, &first);
    let after_first = last_reviewed(&conn);
    assert!(after_first.is_some());
    receipt(&conn, &first);
    receipt(&conn, &in_session("s1", Some("still wrong"), false));
    receipt(&conn, &in_session("s1", None, true));
    assert_eq!(last_reviewed(&conn), after_first);
    assert_eq!(review_events(&conn), 1);
    assert_eq!(get_vocab(&conn, "well-being-id").unwrap().review.unwrap().last_grade, Grade::Forgot);
    // Another session's miss on the same day does not count again.
    receipt(&conn, &in_session("s2", None, true));
    assert_eq!(review_events(&conn), 1);
}

#[test]
fn a_new_dictation_miss_restores_a_removed_global_review() {
    let conn = db();
    word(&conn);
    let item = "well-being-id".to_owned();
    dismiss_vocab_dictation_mistakes(&conn, std::slice::from_ref(&item), true).unwrap();
    assert!(get_vocab(&conn, &item).unwrap().review.is_none());

    let miss = in_session("after-dismissal", Some("wrong"), false);
    assert_eq!(receipt(&conn, &miss).correct, Some(false));
    assert!(last_reviewed(&conn).is_some());
    assert_eq!(review_events(&conn), 1);
    receipt(&conn, &miss);
    assert_eq!(review_events(&conn), 1);
}

#[test]
fn final_review_and_recognition_answers_restore_a_removed_global_review() {
    let writers: [fn(&Connection, &RecordVocabAnswerCommand) -> DbResult<RecordVocabAnswerResult>; 2] =
        [record_vocab_answer, record_recognition_answer];
    for write in writers {
        let conn = db();
        word(&conn);
        let item = "well-being-id".to_owned();
        dismiss_vocab_dictation_mistakes(&conn, std::slice::from_ref(&item), true).unwrap();
        assert!(get_vocab(&conn, &item).unwrap().review.is_none());

        let mut cmd = review(Uuid::new_v4().to_string(), None);
        cmd.session_id = Some(Uuid::new_v4().to_string());
        cmd.spelling_misses = 0;
        cmd.is_final = true;
        cmd.intra_grades = Some(vec![]);
        let result = write(&conn, &cmd).unwrap();
        assert_eq!(result.answer_id, cmd.request_id);
        assert!(last_reviewed(&conn).is_some());
        assert_eq!(review_events(&conn), 1);
        write(&conn, &cmd).unwrap();
        assert_eq!(review_events(&conn), 1);
    }
}

#[test]
fn correct_first_answer_does_not_schedule_and_the_first_miss_of_the_session_does() {
    let conn = db();
    word(&conn);
    receipt(&conn, &in_session("s1", Some("well-being"), false));
    assert_eq!(review_events(&conn), 0);
    receipt(&conn, &in_session("s1", Some("nope"), false));
    assert_eq!(review_events(&conn), 1);
    receipt(&conn, &in_session("s1", Some("nope again"), false));
    assert_eq!(review_events(&conn), 1);
    assert_eq!(list_vocab_dictation_mistakes(&conn).unwrap().len(), 1);
}

#[test]
fn two_correct_answers_in_a_row_clear_a_mistake_and_a_new_miss_reopens_it() {
    let conn = db();
    word(&conn);
    receipt(&conn, &at(dictation(Some("nope"), false), 50));
    receipt(&conn, &at(dictation(Some("well-being"), false), 40));
    assert_eq!(list_vocab_dictation_mistakes(&conn).unwrap().len(), 1);
    receipt(&conn, &at(dictation(Some("well being"), false), 30));
    assert!(list_vocab_dictation_mistakes(&conn).unwrap().is_empty());
    receipt(&conn, &at(dictation(Some("nope again"), false), 10));
    let reopened = list_vocab_dictation_mistakes(&conn).unwrap();
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened[0].wrong_count, 2);
    assert_eq!(reopened[0].last_wrong_answer.as_deref(), Some("nope again"));
    // A skip is a miss without a misspelling.
    receipt(&conn, &at(dictation(None, true), 5));
    let skipped = list_vocab_dictation_mistakes(&conn).unwrap();
    assert_eq!(skipped[0].wrong_count, 3);
    assert_eq!(skipped[0].last_wrong_answer, None);
}

#[test]
fn known_words_leave_the_mistake_book_and_set_known_round_trips() {
    let conn = db();
    word(&conn);
    receipt(&conn, &dictation(Some("nope"), false));
    let ids = vec!["well-being-id".to_owned()];
    set_vocab_dictation_known(&conn, &ids, true).unwrap();
    set_vocab_dictation_known(&conn, &ids, true).unwrap();
    assert_eq!(list_vocab_dictation_known_ids(&conn).unwrap(), ids);
    assert!(list_vocab_dictation_mistakes(&conn).unwrap().is_empty());
    set_vocab_dictation_known(&conn, &ids, false).unwrap();
    assert!(list_vocab_dictation_known_ids(&conn).unwrap().is_empty());
    assert_eq!(list_vocab_dictation_mistakes(&conn).unwrap().len(), 1);
    assert!(set_vocab_dictation_known(&conn, &["missing".to_owned()], true).is_err());
    let too_many = vec!["well-being-id".to_owned(); 5001];
    assert!(set_vocab_dictation_known(&conn, &too_many, true).is_err());
}
