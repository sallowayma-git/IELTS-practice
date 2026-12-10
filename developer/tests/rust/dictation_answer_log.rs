
use super::super::{upsert_vocab, vocabulary_state_for_terms, UpsertVocabCommand};
use super::*;

fn db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn word(conn: &Connection) {
    upsert_vocab(
        conn,
        &UpsertVocabCommand {
            id: Some("well-being-id".into()),
            term: "well-being".into(),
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
        spelling_answer: answer.map(str::to_owned),
        skipped,
        answered_at: None,
    }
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
fn standalone_dictation_only_counts_authoritatively_graded_misses() {
    let conn = db();
    word(&conn);
    let now = chrono::Utc::now().timestamp_millis();
    let terms = vec!["well-being".to_owned()];
    let item_before = get_vocab(&conn, "well-being-id").unwrap();
    let state_before = vocabulary_state_for_terms(&conn, &terms, now, 1).unwrap();
    for (answer, skipped, expected) in [
        (Some("  WELL‑BEING "), false, Some(true)),
        (Some("wellbeing"), false, Some(false)),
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
    assert_eq!(
        list_vocab_dictation_mistakes(&conn).unwrap(),
        vec![VocabDictationMistake {
            item_id: "well-being-id".into(),
            wrong_count: 2
        }]
    );
    assert!(list_vocab_answers(&conn, "well-being-id", None, 20)
        .unwrap()
        .is_empty());
    assert_eq!(get_vocab(&conn, "well-being-id").unwrap(), item_before);
    assert_eq!(
        vocabulary_state_for_terms(&conn, &terms, now, 1).unwrap(),
        state_before
    );
    let event_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM learning_events", [], |row| row.get(0))
        .unwrap();
    assert_eq!(event_count, 0);
    assert_eq!(normalize_dictation_spelling(" DON’T "), "don't");
    assert_ne!(
        normalize_dictation_spelling("dont"),
        normalize_dictation_spelling("DON’T")
    );
}

#[test]
fn original_receipt_is_replayed_across_term_edits_and_both_modes_reject_same_request() {
    let conn = db();
    word(&conn);
    let request = dictation(Some("wellbeing"), false);
    let original = receipt(&conn, &request);
    assert_eq!(original.correct, Some(false));
    conn.execute(
        "UPDATE vocabulary_items SET term='wellbeing' WHERE id='well-being-id'",
        [],
    )
    .unwrap();
    assert_eq!(receipt(&conn, &request), original);
    let mut tampered = request.clone();
    tampered.spelling_answer = Some(" WELLBEING ".into());
    assert!(record_vocab_dictation_answer(&conn, &tampered).is_err());
    assert!(
        record_vocab_answer(&conn, &review(request.request_id, request.spelling_answer)).is_err()
    );

    let reverse = dictation(Some("well-being"), false);
    record_vocab_answer(
        &conn,
        &review(reverse.request_id.clone(), reverse.spelling_answer.clone()),
    )
    .unwrap();
    assert!(record_vocab_dictation_answer(&conn, &reverse).is_err());
    assert_eq!(
        list_vocab_answers(&conn, "well-being-id", None, 10)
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

    let request = dictation(Some("wellbeing"), false);
    let original = receipt(&source, &request);
    let current = crate::create_backup_package(&source, "test").unwrap();
    let report = crate::import_backup(&restored, &current, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(receipt(&restored, &request), original);
    assert_eq!(
        list_vocab_answers(&restored, "well-being-id", None, 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        list_vocab_dictation_mistakes(&restored).unwrap()[0].wrong_count,
        1
    );
}
