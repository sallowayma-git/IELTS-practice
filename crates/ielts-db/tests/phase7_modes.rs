//! Phase 7: suite / endless / memorize / timer state machines.

use serde_json::json;
use tempfile::tempdir;

use ielts_db::{
    advance_endless, cancel_endless, create_endless_session, create_memorize_session,
    create_suite_session, finish_memorize_session, get_endless_session, get_open_reading_draft,
    get_open_reading_draft_for_scope, get_open_reading_draft_with_timer, get_suite_session,
    import_asset_payload_file, list_history, migrate, open_connection, patch_reading_answer,
    pick_reading_practice_asset, remaining_pool, save_endless_passage_draft, save_reading_draft,
    save_suite_passage_draft, submit_endless_passage, submit_reading_attempt, submit_suite_passage,
    AdvanceEndlessCommand, CreateEndlessCommand, CreateMemorizeCommand, CreateSuiteCommand,
    DbOpenOptions, PassageStatus, PickReadingPracticeAssetCommand, ReadingDraftCommand,
    ReadingQuestionProgress, ReadingSubmitCommand, SaveEndlessPassageDraftCommand,
    SaveSuitePassageDraftCommand, SubmitEndlessCommand, SubmitSuitePassageCommand, SuiteAssetSeed,
    TimerMode, TimerState,
};
use ielts_domain::domain::{Activity, AttemptMode, SuiteFlowMode, SuiteStatus};
use ielts_domain::dto::ListHistoryQuery;

#[path = "../../../developer/tests/rust/reading_suite_workflow.rs"]
mod reading_suite_workflow;

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn payload_with_frequency(exam_id: &str, frequency: &str) -> serde_json::Value {
    let category = if exam_id.starts_with("p2") {
        "P2"
    } else if exam_id.starts_with("p3") {
        "P3"
    } else {
        "P1"
    };
    json!({
        "examId": exam_id,
        "category": category,
        "frequency": frequency,
        "meta": { "category": category, "frequency": frequency },
        "answerKey": { "q1": "TRUE", "q2": "A" },
        "interactionModel": {},
        "questionGroups": []
    })
}

fn seed_asset(conn: &rusqlite::Connection, dir: &tempfile::TempDir, id: &str, frequency: &str) {
    let path = dir.path().join(format!("{id}.json"));
    std::fs::write(
        &path,
        serde_json::to_vec(&payload_with_frequency(id, frequency)).unwrap(),
    )
    .unwrap();
    import_asset_payload_file(conn, &path).unwrap();
}

fn seed_assets(conn: &rusqlite::Connection, dir: &tempfile::TempDir, ids: &[&str]) {
    for id in ids {
        seed_asset(conn, dir, id, "high");
    }
}

#[test]
fn native_single_practice_picker_is_seeded_and_category_scoped() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1-a", "p1-b", "p2-a"]);

    let command = PickReadingPracticeAssetCommand {
        category: Some("P1".into()),
        seed: Some("picker-seed".into()),
    };
    let first = pick_reading_practice_asset(&conn, &command).unwrap();
    let again = pick_reading_practice_asset(&conn, &command).unwrap();
    assert_eq!(first, again);
    assert!(matches!(first.asset_id.as_str(), "p1-a" | "p1-b"));

    let missing = pick_reading_practice_asset(
        &conn,
        &PickReadingPracticeAssetCommand {
            category: Some("P3".into()),
            seed: Some("picker-seed".into()),
        },
    )
    .unwrap_err();
    assert!(missing.to_string().contains("no answerable reading assets"));
}

#[test]
fn answerable_listing_uses_the_index_flag_only() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1-a", "p1-unflagged", "p1-gone"]);
    let mut unanswerable = payload_with_frequency("p1-none", "high");
    unanswerable["answerKey"] = json!({});
    let path = dir.path().join("p1-none.json");
    std::fs::write(&path, serde_json::to_vec(&unanswerable).unwrap()).unwrap();
    import_asset_payload_file(&conn, &path).unwrap();

    let flag = |id: &str| -> Option<bool> {
        conn.query_row(
            "SELECT json_extract(metadata_json, '$.answerable') FROM practice_assets WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(flag("p1-a"), Some(true));
    assert_eq!(flag("p1-none"), Some(false));

    // Indexed assets are never read or parsed at pick time (only stat'ed).
    std::fs::write(dir.path().join("p1-gone.json"), b"not json").unwrap();
    // A row without the flag is never answerable.
    conn.execute(
        "UPDATE practice_assets SET metadata_json = '{}' WHERE id = 'p1-unflagged'",
        [],
    )
    .unwrap();
    // Public view of the answerable set: every pick over many seeds.
    let ids = |conn: &rusqlite::Connection| {
        let mut ids: Vec<String> = (0..60)
            .map(|n| PickReadingPracticeAssetCommand {
                category: None,
                seed: Some(format!("seed-{n}")),
            })
            .map(|cmd| pick_reading_practice_asset(conn, &cmd).unwrap().asset_id)
            .collect();
        ids.sort();
        ids.dedup();
        ids
    };
    assert_eq!(ids(&conn), ["p1-a", "p1-gone"]);
    // A flagged row whose file is gone is never picked.
    std::fs::remove_file(dir.path().join("p1-gone.json")).unwrap();
    assert_eq!(ids(&conn), ["p1-a"]);
}

fn suite_sequence() -> Vec<SuiteAssetSeed> {
    vec![
        SuiteAssetSeed {
            asset_id: "p1".into(),
            title: Some("P1".into()),
            category: Some("P1".into()),
        },
        SuiteAssetSeed {
            asset_id: "p2".into(),
            title: Some("P2".into()),
            category: Some("P2".into()),
        },
        SuiteAssetSeed {
            asset_id: "p3".into(),
            title: Some("P3".into()),
            category: Some("P3".into()),
        },
    ]
}

fn suite_submit_command(
    suite_id: &str,
    asset_id: &str,
    idempotency_key: &str,
) -> SubmitSuitePassageCommand {
    SubmitSuitePassageCommand {
        suite_id: suite_id.into(),
        asset_id: asset_id.into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({ "q1": "TRUE", "q2": "A" }),
        marked_questions: vec![],
        question_timeline: vec![],
        duration_ms: Some(5_000),
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: idempotency_key.into(),
    }
}

fn endless_submit_command(
    session_id: &str,
    asset_id: &str,
    idempotency_key: &str,
) -> SubmitEndlessCommand {
    SubmitEndlessCommand {
        session_id: session_id.into(),
        asset_id: asset_id.into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({ "q1": "TRUE", "q2": "A" }),
        marked_questions: vec![],
        question_timeline: vec![],
        duration_ms: Some(5_000),
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: idempotency_key.into(),
    }
}

#[test]
fn timer_pause_and_countdown_policy() {
    let mut t = TimerState::new_suite(1_000);
    t.mode = TimerMode::Countdown;
    t.limit_seconds = Some(10);
    assert!(!t.should_auto_submit(5_000));
    t.pause(5_000);
    assert_eq!(t.elapsed_seconds(20_000), 4);
    t.resume(20_000);
    assert!(t.should_auto_submit(26_000));
}

#[test]
fn malformed_suite_timer_is_rejected_instead_of_silently_reset() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("all".into()),
            seed: Some("malformed-timer".into()),
            sequence: suite_sequence(),
            timer: None,
            idempotency_key: Some("malformed-suite-timer".into()),
        },
    )
    .unwrap();
    let mut timer = session.timer.clone();
    timer.effective_start_time_ms += 1_000;
    ielts_db::modes::save_reading_timer_state(
        &conn,
        ielts_db::modes::TimerOwnerScope::Suite,
        &session.session_id,
        &timer,
    )
    .unwrap();
    let stored: String = conn
        .query_row(
            "SELECT state_json FROM reading_timer_states WHERE suite_id = ?1",
            [&session.session_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, serde_json::to_string(&timer).unwrap());
    assert_eq!(
        get_suite_session(&conn, &session.session_id).unwrap().timer,
        timer
    );

    conn.execute(
        "UPDATE reading_timer_states SET state_json = '{}' WHERE suite_id = ?1",
        [&session.session_id],
    )
    .unwrap();

    let error = get_suite_session(&conn, &session.session_id).unwrap_err();
    assert!(error.to_string().contains("suite timer state is invalid"));

    conn.execute(
        "DELETE FROM reading_timer_states WHERE suite_id = ?1",
        [&session.session_id],
    )
    .unwrap();
    let created_at = chrono::DateTime::parse_from_rfc3339(&session.created_at)
        .unwrap()
        .timestamp_millis();
    assert_eq!(
        get_suite_session(&conn, &session.session_id).unwrap().timer,
        TimerState::new_suite(created_at)
    );
}

#[test]
fn suite_create_submit_and_recover() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("stationary".into()),
            frequency_scope: Some("all".into()),
            seed: Some("s1".into()),
            sequence: suite_sequence(),
            timer: None,
            idempotency_key: Some("create-suite-1".into()),
        },
    )
    .unwrap();
    assert_eq!(session.status, SuiteStatus::Active);
    assert_eq!(session.flow_mode, SuiteFlowMode::Stationary);
    assert_eq!(session.current_index, 0);

    let replay = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("stationary".into()),
            frequency_scope: None,
            seed: None,
            sequence: suite_sequence(),
            timer: None,
            idempotency_key: Some("create-suite-1".into()),
        },
    )
    .unwrap();
    assert_eq!(replay.session_id, session.session_id);

    let r1 = submit_suite_passage(
        &conn,
        &SubmitSuitePassageCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p1".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(30_000),
            title_snapshot: Some("P1".into()),
            timer_snapshot: None,
            idempotency_key: "suite-sub-1".into(),
        },
    )
    .unwrap();
    assert_eq!(r1.suite_session.current_index, 1);
    assert_eq!(r1.suite_session.aggregate.submitted_passages, 1);
    assert_eq!(r1.submission.attempt.mode, AttemptMode::Suite);
    assert_eq!(
        r1.submission.attempt.suite_id.as_deref(),
        Some(session.session_id.as_str())
    );

    let bad = submit_suite_passage(
        &conn,
        &SubmitSuitePassageCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p3".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: None,
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "suite-sub-bad".into(),
        },
    );
    assert!(bad.is_err());

    let loaded = get_suite_session(&conn, &session.session_id).unwrap();
    assert_eq!(loaded.current_index, 1);
    assert_eq!(loaded.sequence[0].status, PassageStatus::Submitted);

    let r2 = submit_suite_passage(
        &conn,
        &SubmitSuitePassageCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p2".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(10_000),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "suite-sub-2".into(),
        },
    )
    .unwrap();
    let r3 = submit_suite_passage(
        &conn,
        &SubmitSuitePassageCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p3".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(10_000),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "suite-sub-3".into(),
        },
    )
    .unwrap();
    assert_eq!(r3.suite_session.status, SuiteStatus::Completed);
    assert_eq!(r3.suite_session.aggregate.submitted_passages, 3);
    let reloaded = get_suite_session(&conn, &session.session_id).unwrap();
    assert_eq!(
        serde_json::to_value(&reloaded.aggregate).unwrap(),
        serde_json::to_value(&r3.suite_session.aggregate).unwrap()
    );
    for (loaded, submitted) in reloaded.sequence.iter().zip(&r3.suite_session.sequence) {
        assert_eq!(loaded.score_info, submitted.score_info);
        assert_eq!(loaded.submitted_at, submitted.submitted_at);
        assert_eq!(loaded.title, submitted.title);
    }
    assert!(r2.submission.score.accuracy > 0.0);

    let again = submit_suite_passage(
        &conn,
        &SubmitSuitePassageCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p3".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "FALSE" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "suite-sub-3".into(),
        },
    )
    .unwrap();
    assert_eq!(
        again.submission.score.accuracy,
        r3.submission.score.accuracy
    );
    assert!(again.submission.idempotent_replay);

    let attempt_id = &r1.submission.attempt.id;
    conn.execute(
        "INSERT INTO reading_timer_states (attempt_id, state_json, updated_at)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![
            attempt_id,
            serde_json::to_string(&session.timer).unwrap(),
            session.updated_at,
        ],
    )
    .unwrap();
    ielts_db::safety::with_delete_gate(&conn, || {
        conn.execute(
            "DELETE FROM learning_events WHERE attempt_id = ?1",
            [attempt_id],
        )?;
        conn.execute("DELETE FROM attempts WHERE id = ?1", [attempt_id])?;
        Ok(())
    })
    .unwrap();

    let without_first_attempt = get_suite_session(&conn, &session.session_id).unwrap();
    assert_eq!(
        without_first_attempt.sequence[0].status,
        PassageStatus::Submitted
    );
    assert!(without_first_attempt.sequence[0].attempt_id.is_none());
    assert!(without_first_attempt.sequence[0].score_info.is_none());
    assert_eq!(
        without_first_attempt.aggregate.total_questions,
        reloaded.aggregate.total_questions - r1.suite_session.aggregate.total_questions
    );
    let timer_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM reading_timer_states WHERE attempt_id = ?1)",
            [attempt_id],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!timer_exists);

    conn.execute(
        "DELETE FROM reading_suites WHERE id = ?1",
        [&session.session_id],
    )
    .unwrap();
    let survivors: u32 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE suite_id = ?1",
            [&session.session_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(survivors, 2);
}

fn start_workflow_suite(
    conn: &rusqlite::Connection,
    mode: &str,
    key: &str,
) -> ielts_db::ReadingSuiteSession {
    let prepared = ielts_db::prepare_suite(
        conn,
        &ielts_db::PrepareSuiteCommand {
            frequency_scope: "all".into(),
            source_scope: "imported".into(),
            seed: Some("fixed".into()),
            sequence: vec![],
        },
    )
    .unwrap();
    let fingerprints = prepared
        .passages
        .iter()
        .map(|p| (p.asset_id.clone(), p.fingerprint.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut session = ielts_db::start_suite(
        conn,
        &serde_json::from_value::<ielts_db::StartSuiteCommand>(json!({
            "flowMode": mode, "frequencyScope": "all", "selectionMode": "random",
            "sourceScope": "imported", "sequence": prepared.sequence,
            "fingerprints": fingerprints, "idempotencyKey": key
        }))
        .unwrap(),
    )
    .unwrap();
    // Snapshots below are fixed offsets; keep the anchor in the past of the real clock.
    session.timer.anchor_ms -= 60_000;
    session.timer.effective_start_time_ms = session.timer.anchor_ms;
    conn.execute(
        "UPDATE reading_timer_states SET state_json = ?1 WHERE suite_id = ?2",
        rusqlite::params![
            serde_json::to_string(&session.timer).unwrap(),
            session.session_id
        ],
    )
    .unwrap();
    session
}

fn leave_passage(
    conn: &rusqlite::Connection,
    session: &ielts_db::ReadingSuiteSession,
    asset_id: &str,
    seconds: i64,
    next_index: u32,
) -> Result<ielts_db::ReadingSuiteSession, ielts_db::DbError> {
    let mut timer = session.timer.clone();
    timer.running = false;
    timer.paused_at_ms = Some(timer.anchor_ms + seconds * 1000);
    ielts_db::save_suite_progress(
        conn,
        &ielts_db::SuiteProgressCommand {
            suite_id: session.session_id.clone(),
            asset_id: asset_id.into(),
            timer_snapshot: timer,
            next_index: Some(next_index),
            position: json!({}),
        },
    )
}

#[test]
fn whole_paper_submission_finishes_unmounted_text_rounds_once() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start_workflow_suite(&conn, "simulation", "open-rounds");
    let mut timer = session.timer.clone();
    timer.pause(timer.anchor_ms + 5_000);
    let draft = SaveSuitePassageDraftCommand {
        position: None,
        suite_id: session.session_id.clone(),
        asset_id: "p1".into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({"q1":"TRUE","q2":"A"}),
        marked_questions: vec![],
        question_timeline: [("q1", "FALSE"), ("q2", "")].into_iter().map(|(question, previous)| {
            ReadingQuestionProgress {
                question_id: question.into(),
                change_count_version: Some(2),
                editing_from: Some(previous.into()),
                ..Default::default()
            }
        }).collect(),
        title_snapshot: None,
        timer_snapshot: Some(timer),
        idempotency_key: "draft-rounds".into(),
    };
    save_suite_passage_draft(&conn, &draft).unwrap();
    let finish = ielts_db::SubmitSuiteCommand {
        suite_id: session.session_id, idempotency_key: "finish-rounds".into(),
    };
    for _ in 0..2 {
        ielts_db::submit_suite_all(&conn, &finish).unwrap();
        for (id, changes) in [("q1", 1), ("q2", 0)] {
            let count: i64 = conn.query_row(
                "SELECT count(*) FROM learning_events WHERE asset_id='p1' AND question_id=?1
                   AND json_extract(payload_json,'$.changeCountVersion')=2
                   AND json_extract(payload_json,'$.changeCount')=?2
                   AND json_extract(payload_json,'$.firstTryCorrect')=?3",
                rusqlite::params![id, changes, changes == 0], |r| r.get(0),
            ).unwrap();
            assert_eq!(count, 1);
        }
    }
}

#[test]
fn classic_suite_navigates_and_submits_out_of_order_with_exact_time() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start_workflow_suite(&conn, "classic", "classic-free");

    let session = leave_passage(&conn, &session, "p1", 10, 2).unwrap();
    assert_eq!(session.current_index, 2);
    let session = leave_passage(&conn, &session, "p3", 25, 0).unwrap();
    assert_eq!(session.current_index, 0);
    let session = leave_passage(&conn, &session, "p1", 30, 0).unwrap();
    let workflow = session.workflow.as_ref().unwrap();
    assert_eq!(workflow.passages[0].duration_ms, 15_000);
    assert_eq!(workflow.passages[1].duration_ms, 0);
    assert_eq!(workflow.passages[2].duration_ms, 15_000);
    assert_eq!(workflow.elapsed_ms, 30_000);

    let r3 = submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p3", "c-3"))
        .unwrap();
    assert_eq!(r3.suite_session.status, SuiteStatus::Active);
    assert_eq!(r3.suite_session.current_index, 0);
    assert!(
        submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p3", "c-3b"))
            .is_err(),
        "a submitted passage cannot be submitted again"
    );
    let r1 = submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p1", "c-1"))
        .unwrap();
    assert_eq!(r1.suite_session.current_index, 1);
    let r2 = submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p2", "c-2"))
        .unwrap();
    assert_eq!(r2.suite_session.status, SuiteStatus::Completed);
    assert_eq!(r2.suite_session.aggregate.submitted_passages, 3);
}

#[test]
fn stationary_suite_rejects_jumping_to_another_passage() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start_workflow_suite(&conn, "stationary", "stationary-locked");

    assert!(leave_passage(&conn, &session, "p1", 10, 2).is_err());
    assert!(
        submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p3", "s-3"))
            .is_err()
    );
    let moved = leave_passage(&conn, &session, "p1", 10, 0).unwrap();
    assert_eq!(moved.current_index, 0);
}

#[test]
fn suite_custom_sequence_rejects_duplicates_and_wrong_order() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let sequence = suite_sequence();

    let duplicate = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("custom".into()),
            seed: None,
            sequence: vec![
                sequence[0].clone(),
                sequence[0].clone(),
                sequence[2].clone(),
            ],
            timer: None,
            idempotency_key: Some("invalid-suite-duplicate".into()),
        },
    )
    .unwrap_err();
    assert!(duplicate
        .to_string()
        .contains("suite sequence cannot contain duplicate assets"));

    let wrong_order = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("custom".into()),
            seed: None,
            sequence: vec![
                sequence[1].clone(),
                sequence[0].clone(),
                sequence[2].clone(),
            ],
            timer: None,
            idempotency_key: Some("invalid-suite-order".into()),
        },
    )
    .unwrap_err();
    assert!(wrong_order
        .to_string()
        .contains("suite passage 1 must be P1, got P2"));

    let suite_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM reading_suites", [], |row| row.get(0))
        .unwrap();
    assert_eq!(suite_count, 0);
}

#[test]
fn suite_frequency_scope_never_falls_back() {
    let (dir, conn) = open_db();
    seed_asset(&conn, &dir, "p1", "high");
    seed_asset(&conn, &dir, "p2", "low");
    seed_asset(&conn, &dir, "p3", "high");

    let error = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("high".into()),
            seed: Some("strict-high".into()),
            sequence: vec![],
            timer: None,
            idempotency_key: Some("strict-high-suite".into()),
        },
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("no reading assets available for P2 under frequency scope"));
    let suite_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM reading_suites", [], |row| row.get(0))
        .unwrap();
    assert_eq!(suite_count, 0);
}

#[test]
fn suite_draft_recovers_answers_progress_and_timer_after_reopen() {
    let (dir, conn) = open_db();
    let db_path = dir.path().join("v2.db");
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("custom".into()),
            seed: None,
            sequence: suite_sequence(),
            timer: None,
            idempotency_key: Some("draft-suite".into()),
        },
    )
    .unwrap();
    let mut timer = session.timer.clone();
    timer.mode = TimerMode::Countdown;
    timer.limit_seconds = Some(3_600);
    timer.paused_offset_ms = 2_500;
    timer.pause(timer.anchor_ms + 8_000);

    let mut draft = SaveSuitePassageDraftCommand {
        position: None,
        suite_id: session.session_id.clone(),
        asset_id: "p1".into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({ "q1": "TRUE" }),
        marked_questions: vec!["q2".into()],
        question_timeline: vec![ReadingQuestionProgress {
            question_id: "q1".into(),
            change_count: 2,
            visit_count: 3,
            elapsed_ms: 4_000,
            answered_at: Some("2026-07-13T12:00:00Z".into()),
            ..Default::default()
        }],
        title_snapshot: Some("P1".into()),
        timer_snapshot: Some(timer.clone()),
        idempotency_key: "draft-p1".into(),
    };
    let saved = save_suite_passage_draft(&conn, &draft).unwrap();
    for operation in ["INSERT", "UPDATE", "DELETE"] {
        conn.execute_batch(&format!(
            "CREATE TEMP TRIGGER reject_suite_item_{operation} BEFORE {operation} ON reading_suite_items
             BEGIN SELECT RAISE(ABORT, 'autosave wrote a suite item'); END;"
        ))
        .unwrap();
    }
    draft.idempotency_key = "draft-p1-repeat".into();
    save_suite_passage_draft(&conn, &draft).unwrap();
    assert_eq!(saved.attempt.mode, AttemptMode::Suite);
    assert_eq!(
        saved.attempt.suite_id.as_deref(),
        Some(session.session_id.as_str())
    );
    assert_eq!(saved.suite_session.timer.mode, TimerMode::Countdown);
    assert!(!saved.suite_session.timer.running);
    drop(conn);

    let mut reopened = open_connection(&DbOpenOptions::create(db_path)).unwrap();
    migrate(&mut reopened).unwrap();
    assert!(get_open_reading_draft(&reopened, "p1").unwrap().is_none());
    let restored =
        get_open_reading_draft_for_scope(&reopened, "p1", Some(session.session_id.as_str()))
            .unwrap()
            .unwrap();
    assert_eq!(restored.mode, AttemptMode::Suite);
    assert_eq!(
        restored.suite_id.as_deref(),
        Some(session.session_id.as_str())
    );
    let q1 = restored
        .answers
        .iter()
        .find(|answer| answer.question_id == "q1")
        .unwrap();
    assert_eq!(q1.answer, json!("TRUE"));
    assert_eq!(q1.change_count, 2);
    assert_eq!(q1.visit_count, 3);
    assert_eq!(q1.elapsed_ms, 4_000);
    assert_eq!(q1.answered_at.as_deref(), Some("2026-07-13T12:00:00Z"));
    assert!(restored
        .answers
        .iter()
        .any(|answer| answer.question_id == "q2" && answer.marked));
    let restored_session = get_suite_session(&reopened, &session.session_id).unwrap();
    assert_eq!(restored_session.timer.mode, TimerMode::Countdown);
    assert_eq!(restored_session.timer.limit_seconds, Some(3_600));
    assert_eq!(restored_session.timer.paused_offset_ms, 2_500);
    assert_eq!(restored_session.timer.paused_at_ms, timer.paused_at_ms);
    assert!(!restored_session.timer.running);

    // The common hand-in path reads the saved draft even if the old suite
    // predates manifests. It must not invent an attempt for the next part.
    assert!(restored_session.workflow.is_none());
    let command = ielts_db::suite_submission_from_draft(&reopened, &restored_session, 0, "saved-p1").unwrap();
    assert_eq!(command.answers["q1"], "TRUE");
    assert_eq!(command.duration_ms, Some(5_500));
    assert!(command.marked_questions.iter().any(|id| id == "q2"));
    assert!(ielts_db::suite_submission_from_draft(&reopened, &restored_session, 1, "missing-p2").is_err());
    let submitted = ielts_db::submit_suite_part_from_draft(
        &reopened, &session.session_id, 0, "saved-p1", None,
    ).unwrap();
    assert_eq!(submitted.aggregate.submitted_passages, 1);
    assert_eq!(submitted.current_index, 1);
    assert_eq!(submitted.sequence[0].attempt_id.as_deref(), Some(restored.id.as_str()));
}

#[test]
fn suite_submit_rolls_back_attempt_session_and_idempotency() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = create_suite_session(
        &conn,
        &CreateSuiteCommand {
            flow_mode: Some("simulation".into()),
            frequency_scope: Some("custom".into()),
            seed: None,
            sequence: suite_sequence(),
            timer: None,
            idempotency_key: Some("suite-rollback".into()),
        },
    )
    .unwrap();
    conn.execute_batch(&format!(
        "CREATE TRIGGER fail_suite_items BEFORE UPDATE ON reading_suite_items
         WHEN NEW.suite_id = '{}'
         BEGIN SELECT RAISE(ABORT, 'inject suite item failure'); END;",
        session.session_id.replace('\'', "''")
    ))
    .unwrap();

    let attempt_id = format!("reading-{}-p1", session.session_id);
    let result = submit_suite_passage(
        &conn,
        &suite_submit_command(&session.session_id, "p1", "suite-submit-rollback"),
    );
    assert!(result.is_err());
    let attempt_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE id = ?1",
            [&attempt_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(attempt_count, 0);
    let restored = get_suite_session(&conn, &session.session_id).unwrap();
    assert_eq!(restored.current_index, 0);
    assert_eq!(restored.sequence[0].status, session.sequence[0].status);
    assert!(restored.sequence[0].attempt_id.is_none());
    let idempotency_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM mode_idempotency
             WHERE scope = 'suite.submit' AND idempotency_key = 'suite-submit-rollback'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(idempotency_count, 0);
    conn.execute_batch("DROP TRIGGER fail_suite_items;")
        .unwrap();
}

#[test]
fn endless_submit_rolls_back_attempt_session_and_idempotency() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["a", "b", "c"]);
    let session = create_endless_session(
        &conn,
        &CreateEndlessCommand {
            pool_policy: None,
            seed: Some("endless-rollback".into()),
            idempotency_key: Some("endless-rollback".into()),
        },
    )
    .unwrap();
    let first_asset = session.current_asset_id.clone().unwrap();
    let attempts_before: i64 = conn
        .query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
        .unwrap();
    conn.execute_batch(&format!(
        "CREATE TRIGGER fail_endless_session BEFORE UPDATE ON endless_sessions
         WHEN OLD.id = '{}'
         BEGIN SELECT RAISE(ABORT, 'inject endless failure'); END;",
        session.id.replace('\'', "''")
    ))
    .unwrap();

    let result = submit_endless_passage(
        &conn,
        &endless_submit_command(&session.id, &first_asset, "endless-submit-rollback"),
    );
    assert!(result.is_err());
    let attempts_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
        .unwrap();
    assert_eq!(attempts_after, attempts_before);
    let restored = get_endless_session(&conn, &session.id).unwrap();
    assert_eq!(
        restored.current_asset_id.as_deref(),
        Some(first_asset.as_str())
    );
    assert!(restored.current_attempt_id.is_none());
    assert!(restored.completed_asset_ids.is_empty());
    let idempotency_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM mode_idempotency
             WHERE scope = 'endless.submit' AND idempotency_key = 'endless-submit-rollback'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(idempotency_count, 0);
    conn.execute_batch("DROP TRIGGER fail_endless_session;")
        .unwrap();
}

#[test]
fn endless_pool_and_advance() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["a", "b", "c"]);
    let session = create_endless_session(
        &conn,
        &CreateEndlessCommand {
            pool_policy: None,
            seed: Some("endless-seed".into()),
            idempotency_key: Some("e1".into()),
        },
    )
    .unwrap();
    let first_asset = session.current_asset_id.clone().unwrap();

    let r = submit_endless_passage(
        &conn,
        &SubmitEndlessCommand {
            session_id: session.id.clone(),
            asset_id: first_asset.clone(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(5_000),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "e-sub-1".into(),
        },
    )
    .unwrap();
    assert!(r
        .next_asset_id
        .as_deref()
        .is_some_and(|id| id != first_asset));
    assert_eq!(remaining_pool(&r.session).len(), 2);
    assert_eq!(r.submission.attempt.mode, AttemptMode::Endless);
    assert_eq!(
        r.submission.attempt.suite_id.as_deref(),
        Some(session.id.as_str())
    );

    let replay = submit_endless_passage(
        &conn,
        &SubmitEndlessCommand {
            session_id: session.id.clone(),
            asset_id: first_asset.clone(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "FALSE" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "e-sub-1".into(),
        },
    )
    .unwrap();
    assert_eq!(
        replay.submission.score.accuracy,
        r.submission.score.accuracy
    );
    assert!(replay.submission.idempotent_replay);
    assert_eq!(
        replay.session.current_attempt_id,
        r.session.current_attempt_id
    );
    conn.execute(
        "DELETE FROM mode_idempotency WHERE scope = 'endless.submit' AND idempotency_key = 'e-sub-1'",
        [],
    )
    .unwrap();
    let recovered = submit_endless_passage(
        &conn,
        &SubmitEndlessCommand {
            session_id: session.id.clone(),
            asset_id: first_asset,
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "FALSE" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1),
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "e-sub-1".into(),
        },
    )
    .unwrap_err();
    assert!(recovered
        .to_string()
        .contains("already completed in this session"));
    let persisted_attempts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE suite_id = ?1",
            [&session.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(persisted_attempts, 1);

    let advanced = advance_endless(
        &conn,
        &AdvanceEndlessCommand {
            session_id: session.id.clone(),
        },
    )
    .unwrap_err();
    assert!(advanced.to_string().contains("endless_advance is retired"));
    let unchanged = get_endless_session(&conn, &session.id).unwrap();
    assert_eq!(unchanged.current_asset_id, r.next_asset_id);
    let cancelled = cancel_endless(&conn, &session.id).unwrap();
    assert_eq!(cancelled.status, ielts_db::EndlessStatus::Cancelled);
    assert!(cancelled.current_asset_id.is_none());
}

#[test]
fn endless_submit_accepts_only_the_current_uncompleted_asset() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["a", "b", "c"]);
    let session = create_endless_session(
        &conn,
        &CreateEndlessCommand {
            pool_policy: None,
            seed: Some("endless-current-only".into()),
            idempotency_key: Some("endless-current-only".into()),
        },
    )
    .unwrap();
    let first_asset = session.current_asset_id.clone().unwrap();
    let submitted = submit_endless_passage(
        &conn,
        &endless_submit_command(&session.id, &first_asset, "endless-current-first"),
    )
    .unwrap();
    let current_asset = submitted.next_asset_id.clone().unwrap();
    let another_pending_asset = session
        .pool
        .iter()
        .find(|asset_id| **asset_id != first_asset && **asset_id != current_asset)
        .unwrap()
        .clone();

    let wrong_current = submit_endless_passage(
        &conn,
        &endless_submit_command(&session.id, &another_pending_asset, "endless-wrong-current"),
    )
    .unwrap_err();
    assert!(wrong_current
        .to_string()
        .contains("must target the current asset"));

    let repeated = submit_endless_passage(
        &conn,
        &endless_submit_command(&session.id, &first_asset, "endless-repeated-completed"),
    )
    .unwrap_err();
    assert!(repeated
        .to_string()
        .contains("already completed in this session"));

    let persisted = get_endless_session(&conn, &session.id).unwrap();
    assert_eq!(
        persisted.current_asset_id.as_deref(),
        Some(current_asset.as_str())
    );
    assert_eq!(persisted.completed_asset_ids, vec![first_asset]);
    let attempt_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE suite_id = ?1",
            [&session.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(attempt_count, 1);
}

#[test]
fn memorize_excluded_from_history() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["normal-asset"]);
    let mem = create_memorize_session(
        &conn,
        &CreateMemorizeCommand {
            asset_id: "normal-asset".into(),
            title_snapshot: Some("Mem".into()),
            idempotency_key: Some("m1".into()),
        },
    )
    .unwrap();
    assert!(mem.read_only);
    assert!(!mem.enters_history);

    submit_reading_attempt(
        &conn,
        &ReadingSubmitCommand {
            attempt_id: "normal-1".into(),
            asset_id: "normal-asset".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1000),
            title_snapshot: Some("N".into()),
            idempotency_key: "n1".into(),
        },
    )
    .unwrap();

    let page = list_history(
        &conn,
        &ListHistoryQuery {
            activity: Some(Activity::Reading),
            search: None,
            start_date: None,
            end_date: None,
            min_score: None,
            max_score: None,
            score_scale: None,
            task_type: None,
            limit: 50,
            offset: 0,
            cursor: None,
        },
    )
    .unwrap();
    assert!(page.items.iter().all(|i| i.id != mem.attempt.id));
    assert!(page.items.iter().any(|i| i.id == "normal-1"));

    finish_memorize_session(&conn, &mem.attempt.id).unwrap();
}

#[test]
fn generic_reading_writes_cannot_mutate_a_memorize_attempt() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["normal-asset"]);
    let memorize = create_memorize_session(
        &conn,
        &CreateMemorizeCommand {
            asset_id: "normal-asset".into(),
            title_snapshot: None,
            idempotency_key: Some("memorize-identity".into()),
        },
    )
    .unwrap();
    let attempt_id = memorize.attempt.id.clone();

    assert!(patch_reading_answer(&conn, &attempt_id, "q1", &json!("TRUE"), false).is_err());
    assert!(save_reading_draft(
        &conn,
        &ReadingDraftCommand {
            attempt_id: attempt_id.clone(),
            asset_id: "normal-asset".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE" }),
            marked_questions: vec![],
            question_timeline: vec![],
            title_snapshot: None,
            timer_snapshot: None,
            idempotency_key: "illegal-memorize-draft".into(),
        },
    )
    .is_err());
    assert!(submit_reading_attempt(
        &conn,
        &ReadingSubmitCommand {
            attempt_id: attempt_id.clone(),
            asset_id: "normal-asset".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "TRUE", "q2": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1_000),
            title_snapshot: None,
            idempotency_key: "illegal-memorize-submit".into(),
        },
    )
    .is_err());

    let persisted: (String, Option<String>, String) = conn
        .query_row(
            "SELECT mode, suite_id, status FROM attempts WHERE id = ?1",
            [&attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(persisted.0, "memorize");
    assert_eq!(persisted.1, None);
    assert_eq!(persisted.2, "active");
}

/// Reload contract for endless mode: the open draft is found through the
/// endless session scope and carries that session id as its owner (`suite_id`),
/// which is what the UI checks before hydrating answers. A later autosave with
/// the hydrated (full) answer map keeps earlier answers.
#[test]
fn endless_draft_resumes_under_its_session_owner_after_reload() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["a", "b"]);
    let session = create_endless_session(
        &conn,
        &CreateEndlessCommand {
            pool_policy: None,
            seed: Some("endless-reload".into()),
            idempotency_key: Some("e-reload".into()),
        },
    )
    .unwrap();
    let asset = session.current_asset_id.clone().unwrap();
    let draft = |answers: serde_json::Value, key: &str| SaveEndlessPassageDraftCommand {
        session_id: session.id.clone(),
        asset_id: asset.clone(),
        asset_revision: None,
        asset_fingerprint: None,
        answers,
        marked_questions: vec![],
        question_timeline: vec![],
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: key.into(),
    };
    save_endless_passage_draft(&conn, &draft(json!({ "q1": "TRUE" }), "d1")).unwrap();

    let restored = get_open_reading_draft_with_timer(&conn, &asset, None, Some(&session.id))
        .unwrap()
        .expect("endless draft must be resumable");
    assert_eq!(restored.attempt.mode, AttemptMode::Endless);
    assert_eq!(
        restored.attempt.suite_id.as_deref(),
        Some(session.id.as_str())
    );
    assert!(restored
        .attempt
        .answers
        .iter()
        .any(|a| a.question_id == "q1" && a.answer == json!("TRUE")));
    // Single-passage scope never sees the endless draft.
    assert!(get_open_reading_draft_with_timer(&conn, &asset, None, None)
        .unwrap()
        .is_none());

    // After hydration the UI autosaves the merged map; the earlier answer survives.
    save_endless_passage_draft(&conn, &draft(json!({ "q1": "TRUE", "q2": "A" }), "d2")).unwrap();
    let merged = get_open_reading_draft_with_timer(&conn, &asset, None, Some(&session.id))
        .unwrap()
        .unwrap();
    assert_eq!(merged.attempt.id, restored.attempt.id);
    let ids: Vec<&str> = merged
        .attempt
        .answers
        .iter()
        .map(|a| a.question_id.as_str())
        .collect();
    assert_eq!(ids, vec!["q1", "q2"]);
}

fn draft_cmd(attempt_id: &str, asset_id: &str) -> ReadingDraftCommand {
    ReadingDraftCommand {
        attempt_id: attempt_id.into(),
        asset_id: asset_id.into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({ "q1": "TRUE" }),
        marked_questions: vec![],
        question_timeline: vec![],
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: format!("draft-{attempt_id}"),
    }
}

#[test]
fn idictation_reading_is_draftable_but_never_picked_from_the_pool() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1-a", "idictation-reading-x"]);

    save_reading_draft(&conn, &draft_cmd("r-idict", "idictation-reading-x")).unwrap();
    for n in 0..40 {
        let cmd = PickReadingPracticeAssetCommand { category: None, seed: Some(format!("s{n}")) };
        assert_eq!(pick_reading_practice_asset(&conn, &cmd).unwrap().asset_id, "p1-a");
    }
}

#[test]
fn draft_is_rejected_for_a_stub_row_without_content() {
    let (_dir, conn) = open_db();
    ielts_db::ensure_asset_stub(&conn, "stub-1", Activity::Reading, "Stub", None).unwrap();
    let err = save_reading_draft(&conn, &draft_cmd("r-stub", "stub-1")).unwrap_err();
    assert!(err.to_string().contains("not answerable"), "{err}");
}

include!("../../../developer/tests/rust/storage_growth.rs");
