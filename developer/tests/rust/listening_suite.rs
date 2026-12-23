//! Listening suites (4 parts) on the shared suite workflow, and source-graded
//! suites of both subjects booked through `record_graded_suite_part`.

use ielts_db::reading::{fingerprint_payload, upsert_practice_asset};
use ielts_db::*;
use ielts_domain::domain::{Activity, AssetSourceKind, AttemptMode, AttemptStatus, ScoreScale, SuiteStatus};
use ielts_domain::dto::{AttemptRecord, PracticeAssetV2};
use rusqlite::Connection;
use serde_json::{json, Value};
use tempfile::TempDir;

fn open_db() -> (TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

/// Ten questions; a source-graded paper ships without its key.
fn payload(id: &str, part: u8, with_key: bool) -> Value {
    let ids: Vec<String> = (1..=10).map(|n| format!("q{n}")).collect();
    let key: serde_json::Map<String, Value> = if with_key {
        ids.iter().map(|q| (q.clone(), json!("A"))).collect()
    } else {
        Default::default()
    };
    json!({
        "schemaVersion": 1,
        "examId": id,
        "meta": { "title": id, "category": format!("P{part}") },
        "questionCount": 10,
        "questionOrder": ids,
        "questionGroups": [{ "groupId": "g", "section": part, "kind": "single_choice", "questionIds": ids }],
        "answerKey": key,
    })
}

struct Paper {
    id: String,
    activity: Activity,
    part: u8,
}

fn asset(conn: &Connection, paper: &Paper, content_ref: Option<String>, metadata: Option<Value>, body: &Value) {
    upsert_practice_asset(conn, &PracticeAssetV2 {
        schema_version: PracticeAssetV2::SCHEMA_VERSION,
        id: paper.id.clone(),
        activity: paper.activity,
        source_kind: AssetSourceKind::Imported,
        source_key: None,
        title: paper.id.clone(),
        category: Some(format!("P{}", paper.part)),
        difficulty: None,
        frequency: None,
        content_ref,
        fingerprint: fingerprint_payload(body),
        pdf_only: false,
        metadata,
    })
    .unwrap();
}

/// Listening papers this machine grades itself.
fn local_listening(conn: &Connection, dir: &TempDir) -> Vec<String> {
    (1..=4u8)
        .map(|part| {
            let paper = Paper { id: format!("local-l{part}"), activity: Activity::Listening, part };
            let body = payload(&paper.id, part, true);
            let path = dir.path().join(format!("{}.json", paper.id));
            std::fs::write(&path, serde_json::to_vec(&body).unwrap()).unwrap();
            asset(conn, &paper, Some(path.to_string_lossy().into_owned()), None, &body);
            paper.id
        })
        .collect()
}

/// Papers only their source can grade: no file, no key, payload in the cache.
fn sourced(conn: &Connection, activity: Activity, parts: u8) -> Vec<String> {
    (1..=parts)
        .map(|part| {
            let paper = Paper { id: format!("jiufen-native-{parts}-{part}"), activity, part };
            let body = payload(&paper.id, part, false);
            asset(conn, &paper, None, Some(json!({"remoteProvider":"jiufen","jiufenOwner":"owner"})), &body);
            ielts_db::transient_assets::put(conn, "jiufen", &paper.id, body).unwrap();
            paper.id
        })
        .collect()
}

fn prepare(conn: &Connection, ids: &[String]) -> DbResult<PreparedSuite> {
    prepare_suite(conn, &PrepareSuiteCommand {
        frequency_scope: "all".into(),
        source_scope: "all".into(),
        seed: None,
        sequence: ids
            .iter()
            .map(|id| SuiteAssetSeed { asset_id: id.clone(), title: None, category: None })
            .collect(),
    })
}

fn start(conn: &Connection, ids: &[String], mode: &str, key: &str) -> ReadingSuiteSession {
    let prepared = prepare(conn, ids).unwrap();
    let fingerprints = prepared
        .passages
        .iter()
        .map(|p| (p.asset_id.clone(), p.fingerprint.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    start_suite(conn, &serde_json::from_value::<StartSuiteCommand>(json!({
        "flowMode": mode, "frequencyScope": "all", "selectionMode": "custom", "sourceScope": "all",
        "sequence": prepared.sequence, "fingerprints": fingerprints, "idempotencyKey": key,
    })).unwrap())
    .unwrap()
}

fn draft(conn: &Connection, session: &ReadingSuiteSession, asset_id: &str, position: Option<Value>, key: &str) -> SaveSuitePassageDraftResult {
    save_suite_passage_draft(conn, &SaveSuitePassageDraftCommand {
        position,
        suite_id: session.session_id.clone(),
        asset_id: asset_id.into(),
        asset_revision: None,
        asset_fingerprint: None,
        answers: json!({ "q1": "A", "q2": "B" }),
        marked_questions: vec!["q2".into()],
        question_timeline: vec![],
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: key.into(),
    })
    .unwrap()
}

fn at(part: u8, audio_ms: u64) -> Value {
    json!({ "part": part, "questionId": "q1", "audioPositionMs": audio_ms })
}

/// What a source hands back after grading: one of ten correct.
fn graded(session: &ReadingSuiteSession, index: usize) -> (AttemptRecord, String) {
    let entry = &session.sequence[index];
    let subject = session.subject();
    let now = "2026-12-23T10:00:00Z".to_string();
    let record = AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: suite_attempt_id(subject, &session.session_id, index),
        activity: subject,
        asset_id: Some(entry.asset_id.clone()),
        mode: AttemptMode::Suite,
        suite_id: Some(session.session_id.clone()),
        status: AttemptStatus::Completed,
        started_at: now.clone(),
        submitted_at: Some(now.clone()),
        completed_at: Some(now),
        duration_ms: 999_000,
        score_value: Some(0.1),
        score_scale: Some(ScoreScale::Ratio),
        correct_count: Some(1.0),
        question_count: Some(10),
        title_snapshot: Some(entry.title.clone()),
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers: vec![],
        annotations: vec![],
    };
    let fingerprint = session.workflow.as_ref().unwrap().passages[index].fingerprint.clone();
    (record, fingerprint)
}

#[test]
fn a_listening_suite_needs_four_parts_of_one_subject_in_order() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    assert!(prepare(&conn, &ids[..3]).is_err());
    let mut swapped = ids.clone();
    swapped.swap(0, 1);
    assert!(prepare(&conn, &swapped).is_err());
    let mut mixed = ids.clone();
    mixed[3] = sourced(&conn, Activity::Reading, 3)[0].clone();
    assert!(prepare(&conn, &mixed).is_err());

    let legacy = serde_json::from_value(json!({
        "sequence": prepare(&conn, &ids).unwrap().sequence, "flowMode": "simulation"
    })).unwrap();
    assert!(create_suite_session(&conn, &legacy).is_err());
    let session = start(&conn, &ids, "simulation", "shape");
    assert_eq!(session.activity, "listening");
    assert_eq!(session.total_passages, 4);
    assert_eq!(session.timer.limit_seconds, Some(LISTENING_SIMULATION_SECONDS));
    assert_eq!(LISTENING_SIMULATION_SECONDS, 1920);
    let passages = &session.workflow.as_ref().unwrap().passages;
    assert_eq!(passages[0].display_map["q1"], "1");
    assert_eq!(passages[3].display_map["q10"], "40");
}

#[test]
fn suite_and_standalone_listening_drafts_stay_apart_and_audio_never_rewinds() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    let session = start(&conn, &ids, "simulation", "audio");
    let unopened = suite_attempt_id(Activity::Listening, &session.session_id, 3);
    assert!(in_active_simulation(&conn, &unopened).unwrap());
    assert!(!in_active_simulation(&conn, &format!("listening-other-{}-p4", session.session_id)).unwrap());
    assert!(save_listening_draft(&conn, &serde_json::from_value(json!({
        "assetId": ids[3], "attemptId": unopened, "idempotencyKey": "single"
    })).unwrap()).is_err());
    let saved = draft(&conn, &session, &ids[0], Some(at(1, 9_000)), "a");
    assert_eq!(saved.attempt.id, suite_attempt_id(Activity::Listening, &session.session_id, 0));
    assert!(get_open_listening_draft(&conn, &ids[0]).unwrap().is_none());
    assert!(get_open_listening_draft_for_scope(&conn, &ids[0], Some(&session.session_id)).unwrap().is_some());

    let rewound = draft(&conn, &session, &ids[0], Some(at(1, 100)), "b");
    assert_eq!(rewound.suite_session.workflow.unwrap().passages[0].position["audioPositionMs"], 9_000);
    let progressed = save_suite_progress(&conn, &SuiteProgressCommand {
        suite_id: session.session_id.clone(),
        asset_id: ids[0].clone(),
        timer_snapshot: session.timer.clone(),
        next_index: Some(1),
        position: Value::Null,
    })
    .unwrap();
    assert_eq!(progressed.workflow.unwrap().passages[0].position["audioPositionMs"], 9_000);
}

#[test]
fn stale_suite_writes_cannot_replace_answers_or_move_the_active_part() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    let session = start(&conn, &ids, "simulation", "concurrent");
    let saved = draft(&conn, &session, &ids[0], Some(at(1, 9000)), "saved");
    let id = &session.session_id;
    let attempt = serde_json::from_value(json!({
        "suiteId": id, "assetId": ids[0], "answers": {"q1":"B"}, "idempotencyKey":"stale"
    })).unwrap();
    let stale = save_suite_passage_draft_at(&conn, &attempt, Some("stale"));
    assert!(matches!(stale, Err(DbError::Conflict(_))));
    let progress = SuiteProgressCommand {
        suite_id: id.clone(), asset_id: ids[0].clone(), next_index: Some(1),
        timer_snapshot: session.timer.clone(), position: Value::Null,
    };
    let moved = save_suite_progress_at(&conn, &progress, Some("stale"));
    assert!(matches!(moved, Err(DbError::Conflict(_))));
    let current = get_suite_session(&conn, id).unwrap();
    assert_eq!(current.current_index, 0);
    assert_eq!(current.updated_at, saved.suite_session.updated_at);
    let draft = get_open_listening_draft_for_scope(&conn, &ids[0], Some(id)).unwrap().unwrap();
    assert_eq!(draft.answers.iter().find(|a| a.question_id == "q1").unwrap().answer, json!("A"));
    assert!(save_suite_progress_at(&conn, &progress, Some(&current.updated_at)).is_ok());
}

#[test]
fn a_replaced_listening_pack_cannot_supply_another_versions_answer_key() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    conn.execute(
        "UPDATE practice_assets SET metadata_json=json_object('sha256', fingerprint) WHERE id=?1",
        [&ids[0]],
    ).unwrap();
    assert!(load_listening_payload(&conn, &ids[0]).is_ok());
    let mut replacement = payload(&ids[0], 1, true);
    replacement["answerKey"]["q1"] = json!("B");
    let path = dir.path().join(format!("{}.json", ids[0]));
    std::fs::write(path, serde_json::to_vec(&replacement).unwrap()).unwrap();
    assert!(load_listening_payload(&conn, &ids[0]).is_err());
}

#[test]
fn local_listening_suite_submits_reviews_and_redoes() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    let session = start(&conn, &ids, "simulation", "local");
    for id in &ids {
        draft(&conn, &session, id, None, id);
    }
    let done = submit_suite_all(&conn, &SubmitSuiteCommand {
        suite_id: session.session_id.clone(),
        idempotency_key: "all".into(),
    })
    .unwrap();
    assert_eq!(done.status, SuiteStatus::Completed);
    assert_eq!((done.aggregate.correct, done.aggregate.total_questions), (4.0, 40.0));

    let review = get_suite_review(&conn, &session.session_id).unwrap();
    assert_eq!(review["passages"].as_array().unwrap().len(), 4);
    assert_eq!(review["passages"][3]["displayMap"]["q10"], "40");
    assert_eq!(review["passages"][3]["resourceAvailable"], true);
    assert_eq!(review["passages"][3]["detail"]["attempt"]["answers"].as_array().unwrap().len(), 10);
    assert!(suite_ai_review(&conn, &session.session_id).is_err());

    let redo = restart_suite(&conn, &RestartSuiteCommand {
        suite_id: session.session_id.clone(),
        flow_mode: "simulation".into(),
        idempotency_key: "redo".into(),
    })
    .unwrap();
    assert_eq!((redo.total_passages, redo.activity.as_str()), (4, "listening"));
    assert_eq!(compare_suites(&conn, &session.session_id).unwrap()["attempts"].as_array().unwrap().len(), 1);
}

#[test]
fn a_classic_listening_part_replays_its_receipt() {
    let (dir, conn) = open_db();
    let ids = local_listening(&conn, &dir);
    let session = start(&conn, &ids, "classic", "replay");
    let cmd: SubmitSuitePassageCommand = serde_json::from_value(json!({
        "suiteId": session.session_id, "assetId": ids[2], "answers": {"q1":"A"}, "idempotencyKey": "p3",
    }))
    .unwrap();
    let first = submit_suite_passage(&conn, &cmd).unwrap();
    let again = submit_suite_passage(&conn, &cmd).unwrap();
    assert!(again.submission.idempotent_replay);
    assert_eq!(first.submission.attempt.id, again.submission.attempt.id);
    assert_eq!(again.suite_session.aggregate.submitted_passages, 1);
    assert_eq!(first.submission.score.correct, 1.0);
}

#[test]
fn source_graded_suites_of_both_subjects_are_booked_part_by_part() {
    for (activity, parts, limit) in [
        (Activity::Reading, 3u8, READING_SIMULATION_SECONDS),
        (Activity::Listening, 4u8, LISTENING_SIMULATION_SECONDS),
    ] {
        let (_dir, conn) = open_db();
        let ids = sourced(&conn, activity, parts);
        let session = start(&conn, &ids, "simulation", "sourced");
        assert_eq!(session.timer.limit_seconds, Some(limit));
        draft(&conn, &session, &ids[0], None, "d");
        // No key on this machine, so local grading must not succeed.
        assert!(submit_suite_all(&conn, &SubmitSuiteCommand {
            suite_id: session.session_id.clone(),
            idempotency_key: "local".into(),
        })
        .is_err());

        let (record, fingerprint) = graded(&session, 0);
        assert!(record_graded_suite_part(&conn, &session.session_id, &record, "changed", None).is_err());
        let mut foreign = record.clone();
        foreign.id = "someone-else".into();
        assert!(record_graded_suite_part(&conn, &session.session_id, &foreign, &fingerprint, None).is_err());
        let after = record_graded_suite_part(&conn, &session.session_id, &record, &fingerprint, None).unwrap();
        assert_eq!(after.aggregate.submitted_passages, 1);
        assert_eq!(after.status, SuiteStatus::Active);
        // Suite timing wins over whatever the source reported.
        assert_eq!(after.aggregate.duration, 0);
        assert_eq!(
            record_graded_suite_part(&conn, &session.session_id, &record, &fingerprint, None)
                .unwrap()
                .aggregate
                .submitted_passages,
            1
        );

        let mut last = after;
        for index in 1..parts as usize {
            let (record, fingerprint) = graded(&session, index);
            last = record_graded_suite_part(&conn, &session.session_id, &record, &fingerprint, None).unwrap();
        }
        assert_eq!(last.status, SuiteStatus::Completed);
        assert_eq!(last.aggregate.correct, f64::from(parts));
        assert_eq!(get_suite_review(&conn, &session.session_id).unwrap()["passages"].as_array().unwrap().len(), parts as usize);
    }
}
