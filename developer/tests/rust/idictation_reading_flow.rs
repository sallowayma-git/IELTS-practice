use super::*;
use ielts_db::coach::{ensure_coach_thread, EnsureCoachThreadCommand};

#[test]
fn manual_reading_survives_interruptions_before_dispatch_after_send_and_before_history_commit() {
    let source: Value = serde_json::from_str(include_str!("../fixtures/idictation/observed-exams.json")).unwrap();
    let sample: Value = serde_json::from_str(include_str!("../fixtures/idictation/observed-reading-result.json")).unwrap();
    let raw = &source["reading"];
    let exam = exam::convert(Subject::Reading, "2101", raw).unwrap();
    let asset_id = format!("{PREFIX}{}", digest(&json!(["7", "2101", exam.fingerprint])));
    let dir = tempfile::tempdir().unwrap();
    let options = ielts_db::DbOpenOptions::create(dir.path().join("manual.sqlite"));
    let mut conn = ielts_db::open_connection(&options).unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let path = dir.path().join("exam.json");
    let payload = stored_reading_payload(&asset_id, &exam);
    std::fs::write(&path, payload.to_string()).unwrap();
    let asset = reading::import_asset_payload(&conn, &payload, Some(path.to_string_lossy().into_owned())).unwrap();
    assert_eq!(saved_test_id(&conn, &asset_id).unwrap(), "2101");
    assert!(saved_test_id(&conn, "ordinary-local-asset").is_err());
    let frozen = frozen_exam(&conn, "7", "2101", &asset_id).unwrap();
    assert_eq!(frozen.fingerprint, exam.fingerprint);
    assert_eq!(frozen.official_answers, exam.official_answers);
    assert!(frozen_exam(&conn, "8", "2101", &asset_id).is_err());
    assert!(frozen_exam(&conn, "7", "other", &asset_id).is_err());
    let (answers, marks) = resume_answers(&exam, "7", &sample["result"]).unwrap();
    let active = Active {
        asset_id: asset_id.clone(), exam, revision: revision(raw),
        round: sample["request"]["key"].as_u64().unwrap(),
    };
    let mut cmd = ReadingSubmitCommand {
        attempt_id: "manual-test-attempt".into(), asset_id: asset_id.clone(),
        answers: json!(answers), marked_questions: marks, question_timeline: vec![],
        asset_revision: Some(asset.schema_version), asset_fingerprint: Some(asset.fingerprint),
        duration_ms: Some(329000), title_snapshot: None, idempotency_key: "manual".into(),
    };
    let key = pending_key("7", "2101");
    cmd.answers["q1"] = json!("wrong");
    let first = submission::prepare(&conn, &key, &active, raw, &cmd).unwrap();
    let denied = submission::claim_dispatch(&conn, &key, &first).unwrap();
    submission::reject(&conn, &key, &denied).unwrap();
    cmd.answers["q1"] = json!("mining");
    let prepared = submission::prepare(&conn, &key, &active, raw, &cmd).unwrap();
    assert_eq!(prepared.request["key"], first.request["key"]);
    assert_ne!(prepared.request["answer"], first.request["answer"]);
    assert!(submission::claim_dispatch(&conn, &key, &first).is_err());
    assert_eq!(prepared.phase, submission::Phase::Prepared);
    assert!(submission::get(&conn, &pending_key("other", "2101")).unwrap().is_none());
    assert_eq!(submission::state(&conn, &asset_id, None).unwrap()["phase"], "prepared");
    drop(conn);
    let conn = ielts_db::open_connection(&options).unwrap();
    cmd.answers["q1"] = json!("later edit");
    let restored = submission::prepare(&conn, &key, &active, raw, &cmd).unwrap();
    assert_eq!(restored.request, prepared.request);
    let sent = submission::claim_dispatch(&conn, &key, &restored).unwrap();
    assert!(submission::claim_dispatch(&conn, &key, &restored).is_err());
    drop(conn);
    let conn = ielts_db::open_connection(&options).unwrap();
    let unknown = submission::prepare(&conn, &key, &active, raw, &cmd).unwrap();
    assert_eq!(unknown, sent);
    assert_eq!(submission::state(&conn, &asset_id, None).unwrap()["phase"], "unknown");
    assert!(submission::claim_dispatch(&conn, &key, &unknown).is_err());
    let mut draft = reading::get_open_reading_draft(&conn, &asset_id).unwrap().unwrap();
    assert_eq!(draft.answers.iter().find(|a| a.question_id == "q1").unwrap().answer, "mining");
    draft.answers.iter_mut().find(|a| a.question_id == "q1").unwrap().answer = json!("synced edit");
    ielts_db::upsert_attempt(&conn, &draft).unwrap();
    cmd.attempt_id = "another-attempt".into();
    assert!(submission::prepare(&conn, &key, &active, raw, &cmd).is_err());
    let mut wrong_round = sample["result"].clone();
    wrong_round["key"] = json!("8");
    assert!(exam::result::verify_reading(&active.exam, "7", &asset_id, &sent.request, &wrong_round).is_err());
    let mut verified = exam::result::verify_reading(
        &active.exam, "7", &asset_id, &sent.request, &sample["result"],
    ).unwrap();
    let saved = submission::remember_receipt(&conn, &key, &sent, &sample["result"]).unwrap();
    assert!(submission::reject(&conn, &key, &sent).is_err());
    conn.execute_batch("CREATE TEMP TRIGGER fail_manual BEFORE UPDATE OF status ON attempts
        WHEN NEW.status='completed' BEGIN SELECT RAISE(ABORT,'injected failure'); END").unwrap();
    assert!(submission::finish(&conn, &key, &saved, &mut verified).is_err());
    drop(conn);
    let conn = ielts_db::open_connection(&options).unwrap();
    let restored = submission::get(&conn, &key).unwrap().unwrap();
    let mut verified = exam::result::verify_reading(
        &frozen, "7", &asset_id, &restored.request, restored.receipt.as_ref().unwrap(),
    ).unwrap();
    let recovered = submission::finish(&conn, &key, &restored, &mut verified).unwrap().unwrap();
    let edited = ielts_db::get_history_detail(&conn, &recovered).unwrap().attempt;
    assert_eq!(edited.answers.iter().find(|a| a.question_id == "q1").unwrap().answer, "synced edit");
    assert_eq!(verified.attempt.answers.iter().find(|a| a.question_id == "q1").unwrap().answer, "mining");
    assert!(submission::get(&conn, &key).unwrap().is_none());
    let completed = submission::state(&conn, &asset_id, Some(&draft.id)).unwrap();
    assert_eq!(completed["phase"], "completed");
    assert_eq!(completed["recoveredDraftId"], recovered);
    assert!(submission::finish(&conn, &key, &restored, &mut verified).is_err());
    assert_eq!(settings::get_setting(&conn, PENDING, &format!("receipt:{}", draft.id))
        .unwrap().unwrap().value["resultId"], sample["result"]["id"]);
}

#[test]
fn legacy_pending_cannot_send_and_only_an_explicit_rejection_unlocks_the_draft() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let key = pending_key("7", "2101");
    let old = json!({"assetId":"idictation-reading-legacy","attemptId":"old","request":{"key":9}});
    settings::upsert_setting(&conn, PENDING, &key, &old).unwrap();
    let uncertain = submission::get(&conn, &key).unwrap().unwrap();
    assert_eq!(uncertain.phase, submission::Phase::Unknown);
    assert!(submission::claim_dispatch(&conn, &key, &uncertain).is_err());
    submission::reject(&conn, &key, &uncertain).unwrap();
    let state = submission::state(&conn, "idictation-reading-legacy", Some("old")).unwrap();
    assert_eq!(state["phase"], "rejected");
    assert!(state.get("request").is_none());
}

#[test]
fn official_reading_result_survives_reopen_and_resolves_through_local_coach() {
    let source: Value =
        serde_json::from_str(include_str!("../fixtures/idictation/observed-exams.json")).unwrap();
    let sample: Value = serde_json::from_str(include_str!(
        "../fixtures/idictation/observed-reading-result.json"
    ))
    .unwrap();
    let exam = exam::convert(Subject::Reading, "2101", &source["reading"]).unwrap();
    let asset_id = format!("{PREFIX}fixture");
    let dir = tempfile::tempdir().unwrap();
    let options = ielts_db::DbOpenOptions::create(dir.path().join("reading.sqlite"));
    let mut conn = ielts_db::open_connection(&options).unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let path = dir.path().join("exam.json");
    let payload = stored_reading_payload(&asset_id, &exam);
    std::fs::write(&path, payload.to_string()).unwrap();
    let asset =
        reading::import_asset_payload(&conn, &payload, Some(path.to_string_lossy().into_owned()))
            .unwrap();
    assert_eq!(
        reading::load_practice_asset_payload_for_view(&conn, &asset_id)
            .unwrap()
            .payload["answerKey"],
        json!({})
    );
    let (answers, marks) = resume_answers(&exam, "7", &sample["result"]).unwrap();
    assert_eq!(answers["q1"], "mining");
    assert_eq!(answers["q8"], "T");
    assert!(marks.is_empty());
    let draft = ReadingDraftCommand {
        attempt_id: "source-fixture-attempt".into(),
        asset_id: asset_id.clone(),
        answers: json!(answers),
        marked_questions: marks,
        question_timeline: vec![],
        asset_revision: Some(asset.schema_version),
        asset_fingerprint: Some(asset.fingerprint.clone()),
        title_snapshot: None,
        timer_snapshot: None,
        idempotency_key: "draft-fixture".into(),
    };
    reading::save_reading_draft(&conn, &draft).unwrap();
    let local_submit = ReadingSubmitCommand {
        attempt_id: draft.attempt_id.clone(),
        asset_id: asset_id.clone(),
        answers: draft.answers.clone(),
        marked_questions: vec![],
        question_timeline: vec![],
        asset_revision: draft.asset_revision,
        asset_fingerprint: draft.asset_fingerprint.clone(),
        duration_ms: None,
        title_snapshot: None,
        idempotency_key: "local-submit".into(),
    };
    assert!(reading::submit_reading_attempt(&conn, &local_submit)
        .unwrap_err()
        .to_string()
        .contains("官方交卷"));
    let mut verified =
        exam::result::verify_reading(&exam, "7", &asset_id, &sample["request"], &sample["result"])
            .unwrap();
    verified.attempt.id = draft.attempt_id.clone();
    let tx = conn.transaction().unwrap();
    ielts_db::persist_completed_attempt(&tx, &verified.attempt, &asset.fingerprint).unwrap();
    tx.commit().unwrap();
    drop(conn);
    let conn = ielts_db::open_connection(&options).unwrap();
    let detail = ielts_db::get_history_detail(&conn, &draft.attempt_id).unwrap();
    assert_eq!(detail.attempt.correct_count, Some(2.0));
    assert!(reading::get_open_reading_draft(&conn, &asset_id)
        .unwrap()
        .is_none());
    let thread = ensure_coach_thread(
        &conn,
        &EnsureCoachThreadCommand {
            thread_id: None,
            attempt_id: Some(draft.attempt_id),
            asset_id: Some(asset_id),
            kind: "chat".into(),
        },
    )
    .unwrap();
    let coach = ielts_db::coach::resolve_reading_coach_context(&conn, &thread.id, None).unwrap();
    assert_eq!(coach.evidence["result"]["correctCount"], 2.0);
    assert!(coach.evidence["result"]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["correctAnswer"] == "mining"));
    assert!(!coach.evidence["evidenceLimitations"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn grouped_draft_digest_includes_each_selection_and_group_identity() {
    let mut rows = json!([
        {"type":7,"id":0,"group_id":7,"answer":["A","D"],"mark":false},
        {"type":7,"id":0,"group_id":8,"answer":["B","C"],"mark":false}
    ]);
    let digest = answer_digest(&rows);
    rows.as_array_mut().unwrap().reverse();
    rows[1]["answer"] = json!(["D","A"]);
    assert_eq!(digest, answer_digest(&rows));
    rows[1]["answer"] = json!(["B","D"]);
    assert_ne!(digest, answer_digest(&rows));
}

#[test]
fn preview_paper_keeps_a_local_draft_that_owns_its_highlights_and_flags() {
    let source: Value = serde_json::from_str(include_str!("../fixtures/idictation/observed-exams.json")).unwrap();
    let raw = &source["reading"];
    let mut preview = raw.clone();
    preview["parts"][0]["question"][0]["type"] = json!(99);
    let exam = exam::convert(Subject::Reading, "2101", &preview).unwrap();
    let asset_id = reading_asset_id("7", &exam);
    let dir = tempfile::tempdir().unwrap();
    let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(dir.path().join("preview.sqlite"))).unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let path = dir.path().join("exam.json");
    let payload = stored_reading_payload(&asset_id, &exam);
    std::fs::write(&path, payload.to_string()).unwrap();
    reading::import_asset_payload(&conn, &payload, Some(path.to_string_lossy().into_owned())).unwrap();
    let cmd: ReadingDraftCommand = serde_json::from_value(json!({
        "attemptId":"preview-attempt","assetId":asset_id,"answers":{"q1":"mining"},
        "markedQuestions":["q1"],"idempotencyKey":"preview"
    })).unwrap();
    let ordinary = Active { asset_id: asset_id.clone(), exam: exam::convert(Subject::Reading, "2101", raw).unwrap(), round: 1, revision: revision(raw) };
    assert!(save_preview_draft(&conn, Some(&ordinary), &cmd).unwrap().is_none(), "ordinary papers still sync");

    assert!(exam.preview_only());
    let active = Active { asset_id: asset_id.clone(), exam, round: 1, revision: revision(&preview) };
    save_preview_draft(&conn, Some(&active), &cmd).unwrap().expect("preview draft stays local");
    let annotation = serde_json::from_value(json!({
        "attemptId":"preview-attempt","assetId":asset_id,"scope":"passage","anchor":{"text":"mining"}
    })).unwrap();
    ielts_db::upsert_annotation(&conn, &annotation).unwrap();
    let draft = reading::get_open_reading_draft(&conn, &asset_id).unwrap().unwrap();
    assert_eq!(draft.status, ielts_domain::AttemptStatus::Draft);
    assert!(draft.answers.iter().any(|a| a.question_id == "q1" && a.marked));
    assert!(settings::get_setting(&conn, PENDING, &draft_key(&asset_id)).unwrap().is_none(), "nothing waits for the site");
}
