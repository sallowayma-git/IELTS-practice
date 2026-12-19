mod listening_fixture;

use ielts_domain::SearchLearningEventsQuery;
use serde_json::json;
use tempfile::tempdir;

use ielts_db::{
    append_learning_event, event_key, import_asset_payload_file, learning_events_rebuild,
    learning_events_verify, list_learning_events_filtered, migrate, open_connection,
    seed_builtin_listening_pack, submit_listening_attempt, submit_reading_attempt, DbOpenOptions,
    ListeningSubmitCommand, NewLearningEvent, ReadingQuestionProgress, ReadingSubmitCommand,
};
use ielts_domain::LearningEventType;
use listening_fixture::{
    sample_payload as listening_payload, wav_bytes, write_pack as write_listening_pack,
};

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

#[test]
fn append_is_deterministic_and_idempotent() {
    let (_dir, conn) = open_db();
    let event = generic_event("source-1");
    let first = append_learning_event(&conn, event.clone()).unwrap();
    let second = append_learning_event(&conn, event).unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(
        first.idempotency_key,
        event_key(LearningEventType::CoachQuestionAsked, Some("source-1"), 1)
    );
    assert_eq!(learning_events_verify(&conn).unwrap().total, 1);
}

#[test]
fn rebuild_is_idempotent_and_payloads_parse() {
    let (_dir, conn) = open_db();
    let report = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(report.inserted_events, 0);
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.bad_payloads, 0);
}

#[test]
fn event_append_rolls_back_with_failed_business_transaction() {
    let (_dir, conn) = open_db();
    let tx = conn.unchecked_transaction().unwrap();
    append_learning_event(&tx, generic_event("source-rollback")).unwrap();
    drop(tx);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM learning_events", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn reading_submit_projection_is_atomic_idempotent_rebuildable_and_cascades() {
    let (dir, conn) = open_db();
    let asset_path = dir.path().join("asset.json");
    std::fs::write(&asset_path, serde_json::to_vec(&sample_payload()).unwrap()).unwrap();
    let asset = import_asset_payload_file(&conn, &asset_path).unwrap();
    let command = ReadingSubmitCommand {
        attempt_id: "attempt-ledger-1".into(),
        asset_id: "ledger-asset".into(),
        asset_revision: Some(asset.schema_version),
        asset_fingerprint: Some(asset.fingerprint),
        answers: json!({"q1":"TRUE","q2":"B"}),
        marked_questions: vec!["q2".into()],
        question_timeline: vec![ReadingQuestionProgress {
            question_id: "q1".into(),
            change_count: 0,
            visit_count: 2,
            elapsed_ms: 900,
            answered_at: Some("2026-08-12T00:10:00Z".into()),
            change_count_version: Some(2),
            editing_from: None,
        }],
        duration_ms: Some(10_000),
        title_snapshot: Some("Ledger Passage".into()),
        idempotency_key: "submit-ledger-1".into(),
    };
    let first = submit_reading_attempt(&conn, &command).unwrap();
    assert!(!first.idempotent_replay);
    let query = SearchLearningEventsQuery {
        attempt_id: Some("attempt-ledger-1".to_owned()),
        limit: 20,
        ..Default::default()
    };
    let events = list_learning_events_filtered(&conn, &query).unwrap();
    assert_eq!(events.len(), 3);
    assert!(events.iter().all(|event| event.payload["changeCountVersion"] == 2));
    let first_answer = events.iter().find(|event| event.question_id.as_deref() == Some("q1")).unwrap();
    assert_eq!(first_answer.payload["changeCount"], 0);
    assert_eq!(first_answer.payload["firstTryCorrect"], true);
    assert_eq!(
        events
            .iter()
            .filter(|event| event.question_id.is_some())
            .count(),
        2
    );
    assert!(learning_events_verify(&conn).unwrap().consistent);

    let replay = submit_reading_attempt(&conn, &command).unwrap();
    assert!(replay.idempotent_replay);
    assert_eq!(
        list_learning_events_filtered(&conn, &query)
            .unwrap()
            .len(),
        3
    );

    let payloads = events
        .iter()
        .map(|event| (event.idempotency_key.clone(), event.payload.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    conn.execute(
        "DELETE FROM learning_events WHERE attempt_id = 'attempt-ledger-1'",
        [],
    )
    .unwrap();
    let rebuild = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(rebuild.inserted_events, 3);
    assert_eq!(
        list_learning_events_filtered(&conn, &query)
            .unwrap()
            .iter()
            .map(|event| (event.idempotency_key.clone(), event.payload.clone()))
            .collect::<std::collections::BTreeMap<_, _>>(),
        payloads
    );

    // An attempt is erased only through the explicit path, which removes its
    // ledger rows deliberately (migration 0028 made the foreign key RESTRICT).
    ielts_db::delete_attempt(&conn, "attempt-ledger-1").unwrap();
    assert!(
        list_learning_events_filtered(&conn, &query)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn failed_event_projection_rolls_back_reading_attempt_and_idempotency() {
    let (dir, conn) = open_db();
    let asset_path = dir.path().join("asset.json");
    std::fs::write(&asset_path, serde_json::to_vec(&sample_payload()).unwrap()).unwrap();
    let asset = import_asset_payload_file(&conn, &asset_path).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_learning_event BEFORE INSERT ON learning_events
         BEGIN SELECT RAISE(ABORT, 'injected ledger failure'); END;",
    )
    .unwrap();
    let error = submit_reading_attempt(
        &conn,
        &ReadingSubmitCommand {
            attempt_id: "attempt-fail".into(),
            asset_id: "ledger-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint),
            answers: json!({"q1":"TRUE","q2":"B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1000),
            title_snapshot: None,
            idempotency_key: "submit-fail".into(),
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("injected ledger failure"));
    let attempts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE id='attempt-fail'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let idempotency: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempt_idempotency WHERE idempotency_key='submit-fail'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((attempts, idempotency), (0, 0));
}

#[test]
fn submit_after_deleting_early_attempts_preserves_ledger_chronology() {
    let (dir, conn) = open_db();
    let asset_path = dir.path().join("asset.json");
    std::fs::write(&asset_path, serde_json::to_vec(&sample_payload()).unwrap()).unwrap();
    let asset = import_asset_payload_file(&conn, &asset_path).unwrap();
    let submit = |id: &str, correct: bool| {
        submit_reading_attempt(&conn, &ReadingSubmitCommand {
            attempt_id: id.into(),
            asset_id: "ledger-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint.clone()),
            answers: json!({"q1": if correct { "TRUE" } else { "FALSE" }, "q2": "B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1000),
            title_snapshot: None,
            idempotency_key: format!("submit-{id}"),
        }).unwrap();
    };
    for id in ["a1", "a2", "a3"] {
        submit(id, false);
    }
    let old_query = SearchLearningEventsQuery {
        attempt_id: Some("a3".to_owned()),
        limit: 20,
        ..Default::default()
    };
    let old_events = list_learning_events_filtered(&conn, &old_query).unwrap();
    assert!(old_events.iter().all(|event| event.payload["attemptOrdinal"] == 3));
    assert!(old_events.iter().all(|event| event.payload.get("changeCountVersion").is_none()));
    assert!(ielts_db::delete_attempt(&conn, "a1").unwrap());
    assert!(ielts_db::delete_attempt(&conn, "a2").unwrap());
    submit("a4", true);
    let new_query = SearchLearningEventsQuery {
        attempt_id: Some("a4".to_owned()),
        limit: 20,
        ..Default::default()
    };
    let new_events = list_learning_events_filtered(&conn, &new_query).unwrap();
    assert!(new_events.iter().all(|event| event.payload["attemptOrdinal"] == 4));
    for _ in 0..2 {
        let ledger = learning_events_rebuild(&conn, 100).unwrap();
        assert_eq!(ledger.inserted_events, 0);
        assert_eq!(ledger.existing_events, 6);
        assert!(learning_events_verify(&conn).unwrap().consistent);
        assert_eq!(list_learning_events_filtered(&conn, &old_query).unwrap(), old_events);
        assert_eq!(list_learning_events_filtered(&conn, &new_query).unwrap(), new_events);
    }
    let first = ielts_db::learning_observations_rebuild(&conn).unwrap();
    let second = ielts_db::learning_observations_rebuild(&conn).unwrap();
    assert_eq!(first.input_count, second.input_count);
    assert_eq!(first.output_count, second.output_count);
    let payload: String = conn.query_row(
        "SELECT payload_json FROM learner_observations
         WHERE observation_type = 'reading.repeat.corrected' AND scope_key = 'ledger-asset:q1'",
        [], |row| row.get(0),
    ).unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["previousAttemptId"], "a3");
    assert_eq!(payload["currentAttemptId"], "a4");
    assert!(payload["gapHours"].as_f64().unwrap() >= 0.0);
    let newly_wrong: i64 = conn.query_row(
        "SELECT COUNT(*) FROM learner_observations WHERE observation_type = 'reading.repeat.newly_wrong'",
        [], |row| row.get(0),
    ).unwrap();
    assert_eq!(newly_wrong, 0);
    assert!(ielts_db::learning_observations_verify(&conn).unwrap().consistent);
    conn.execute("DELETE FROM learning_events WHERE attempt_id='a3' AND event_type='attempt_completed'", []).unwrap();
    let repaired = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(repaired.inserted_events, 1);
    let repaired_events = list_learning_events_filtered(&conn, &old_query).unwrap();
    assert!(repaired_events.iter().all(|event| event.payload["attemptOrdinal"] == 3));
    assert!(learning_events_verify(&conn).unwrap().consistent);
    assert_eq!(learning_events_rebuild(&conn, 100).unwrap().inserted_events, 0);
    // Contradictory surviving chronology must fail, not choose one record.
    conn.execute("UPDATE learning_events SET payload_json=json_set(payload_json,'$.attemptOrdinal',99) WHERE attempt_id='a3' AND event_type='attempt_completed'", []).unwrap();
    assert!(learning_events_rebuild(&conn, 100).unwrap_err().to_string().contains("conflicting frozen"));
    conn.execute("UPDATE learning_events SET payload_json=json_set(payload_json,'$.attemptOrdinal',3) WHERE attempt_id='a3' AND event_type='attempt_completed'", []).unwrap();
    // Frozen chronology must not hide changes to the other authoritative fields.
    conn.execute("UPDATE attempt_answers SET change_count = 1 WHERE attempt_id = 'a3' AND question_id = 'q1'", []).unwrap();
    assert!(!learning_events_verify(&conn).unwrap().consistent);
    assert!(learning_events_rebuild(&conn, 100).is_err());
    conn.execute("UPDATE learning_events SET payload_json = json_set(payload_json,'$.forged',1) WHERE attempt_id = 'a3'", []).unwrap();
    assert!(learning_events_verify(&conn).unwrap().mismatched > 0);
}

#[test]
fn listening_question_event_delete_is_reported_and_rebuilt() {
    let (dir, conn) = open_db();
    submit_listening_ledger_attempt(dir.path(), &conn, "l-ledger-1");
    assert!(learning_events_verify(&conn).unwrap().consistent);

    conn.execute(
        "DELETE FROM learning_events
         WHERE attempt_id = 'l-ledger-1' AND event_type = 'listening_question_outcome'
           AND question_id = 'q2'",
        [],
    )
    .unwrap();
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.missing, 1);
    assert_eq!(verify.orphaned, 0);
    assert_eq!(verify.mismatched, 0);
    assert!(!verify.consistent);

    let rebuilt = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(rebuilt.scanned_attempts, 1);
    assert_eq!(rebuilt.inserted_events, 1);
    assert!(learning_events_verify(&conn).unwrap().consistent);

    let second = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(second.inserted_events, 0);
    assert_eq!(second.existing_events, 7);
}

#[test]
fn listening_attempt_event_delete_is_reported_and_rebuilt() {
    let (dir, conn) = open_db();
    submit_listening_ledger_attempt(dir.path(), &conn, "l-ledger-2");

    conn.execute(
        "DELETE FROM learning_events
         WHERE attempt_id = 'l-ledger-2' AND event_type = 'attempt_completed'",
        [],
    )
    .unwrap();
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.missing, 1);
    assert!(!verify.consistent);

    let rebuilt = learning_events_rebuild(&conn, 100).unwrap();
    assert_eq!(rebuilt.inserted_events, 1);
    assert!(learning_events_verify(&conn).unwrap().consistent);
    assert_eq!(learning_events_rebuild(&conn, 100).unwrap().inserted_events, 0);
}

#[test]
fn listening_rows_participate_in_the_payload_check() {
    let (dir, conn) = open_db();
    submit_listening_ledger_attempt(dir.path(), &conn, "l-ledger-3");
    conn.execute(
        "UPDATE learning_events SET payload_json = json_set(payload_json, '$.isCorrect', json('null'), '$.forged', 1)
         WHERE attempt_id = 'l-ledger-3' AND event_type = 'listening_question_outcome'",
        [],
    )
    .unwrap();
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.mismatched, 6);
    assert!(!verify.consistent);
    conn.execute(
        "UPDATE learning_events SET payload_json = '{bad'
         WHERE attempt_id = 'l-ledger-3' AND event_type = 'listening_question_outcome'",
        [],
    )
    .unwrap();
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.bad_payloads, 6);
    assert!(!verify.consistent);
}

/// A listening rebuild must not renumber or rewrite reading chronology: the
/// reading ledger rows are byte-identical before and after.
#[test]
fn listening_rebuild_leaves_reading_events_untouched() {
    let (dir, conn) = open_db();
    submit_reading_ledger_attempt(dir.path(), &conn, "r-ledger-1");
    let query = SearchLearningEventsQuery {
        attempt_id: Some("r-ledger-1".to_owned()),
        limit: 20,
        ..Default::default()
    };
    let reading_events = list_learning_events_filtered(&conn, &query).unwrap();
    assert_eq!(reading_events.len(), 3);

    submit_listening_ledger_attempt(dir.path(), &conn, "l-ledger-4");
    conn.execute(
        "DELETE FROM learning_events
         WHERE attempt_id = 'l-ledger-4' AND event_type = 'listening_question_outcome'
           AND question_id = 'q1'",
        [],
    )
    .unwrap();
    assert_eq!(learning_events_rebuild(&conn, 100).unwrap().inserted_events, 1);

    assert_eq!(
        list_learning_events_filtered(&conn, &query)
        .unwrap(),
        reading_events
    );
    assert!(learning_events_verify(&conn).unwrap().consistent);
}

/// Without the pack, the section and question kind cannot be derived. Verify
/// must fall back to the stable keys instead of inventing a payload, so a
/// deleted row is still reported missing.
#[test]
fn listening_verification_uses_stable_keys_when_the_pack_is_gone() {
    let (dir, conn) = open_db();
    submit_listening_ledger_attempt(dir.path(), &conn, "l-ledger-5");
    std::fs::remove_file(dir.path().join("listening/exam.json")).unwrap();
    assert!(learning_events_verify(&conn).unwrap().consistent);

    conn.execute(
        "DELETE FROM learning_events
         WHERE attempt_id = 'l-ledger-5' AND event_type = 'listening_question_outcome'
           AND question_id = 'q1'",
        [],
    )
    .unwrap();
    let verify = learning_events_verify(&conn).unwrap();
    assert_eq!(verify.missing, 1);
    assert!(!verify.consistent);
}

fn submit_reading_ledger_attempt(
    dir: &std::path::Path,
    conn: &rusqlite::Connection,
    attempt_id: &str,
) {
    let asset_path = dir.join("asset.json");
    std::fs::write(&asset_path, serde_json::to_vec(&sample_payload()).unwrap()).unwrap();
    let asset = import_asset_payload_file(conn, &asset_path).unwrap();
    submit_reading_attempt(
        conn,
        &ReadingSubmitCommand {
            attempt_id: attempt_id.into(),
            asset_id: "ledger-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint),
            answers: json!({"q1":"TRUE","q2":"B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1000),
            title_snapshot: None,
            idempotency_key: format!("submit-{attempt_id}"),
        },
    )
    .unwrap();
}

fn submit_listening_ledger_attempt(
    dir: &std::path::Path,
    conn: &rusqlite::Connection,
    attempt_id: &str,
) {
    let pack = dir.join("listening");
    let sha = write_listening_pack(&pack, &listening_payload(), &wav_bytes());
    seed_builtin_listening_pack(conn, &pack).unwrap();
    submit_listening_attempt(
        conn,
        &ListeningSubmitCommand {
            attempt_id: attempt_id.into(),
            asset_id: "l1-test".into(),
            asset_revision: None,
            asset_fingerprint: Some(sha),
            answers: json!({"q1": "waterproof", "q3": "B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1000),
            title_snapshot: None,
            idempotency_key: format!("submit-{attempt_id}"),
        },
    )
    .unwrap();
}

#[allow(dead_code)]
fn _submit_shape_is_kept_visible(_command: ReadingSubmitCommand) {
    let _ = submit_reading_attempt;
}

fn generic_event(source_id: &str) -> NewLearningEvent {
    NewLearningEvent {
        event_type: LearningEventType::CoachQuestionAsked,
        source_kind: "test".into(),
        source_id: Some(source_id.into()),
        activity: None,
        asset_id: None,
        attempt_id: None,
        question_id: None,
        skill_key: None,
        occurred_at: "2026-08-12T00:00:00Z".into(),
        payload: json!({"ok": true}),
        schema_version: 1,
        sensitivity: "normal".into(),
    }
}

fn sample_payload() -> serde_json::Value {
    json!({
        "examId": "ledger-asset",
        "meta": {"title": "Ledger Passage", "category": "P1"},
        "questionCount": 2,
        "questionOrder": ["q1", "q2"],
        "answerKey": {"q1": "TRUE", "q2": "B"},
        "questionGroups": [
            {"kind": "tfng", "questionIds": ["q1"]},
            {"kind": "mcq", "questionIds": ["q2"]}
        ]
    })
}
