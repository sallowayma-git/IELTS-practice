use super::*;
use ielts_db::{prepare_suite, start_suite, submit_suite_all, PrepareSuiteCommand, StartSuiteCommand, SubmitSuiteCommand};

fn start(conn: &rusqlite::Connection, mode: &str, key: &str) -> ielts_db::ReadingSuiteSession {
    let prepared = prepare_suite(conn, &PrepareSuiteCommand {
        frequency_scope: "all".into(), source_scope: "imported".into(), seed: Some("fixed".into()), sequence: vec![],
    }).unwrap();
    let mut session = start_suite(conn, &serde_json::from_value::<StartSuiteCommand>(json!({
        "flowMode": mode, "frequencyScope":"all", "selectionMode":"random", "sourceScope":"imported",
        "sequence":prepared.sequence, "fingerprints":prepared.passages.iter().map(|p| (p.asset_id.clone(), p.fingerprint.clone())).collect::<std::collections::BTreeMap<_,_>>(),
        "idempotencyKey": key
    })).unwrap()).unwrap();
    // Fixed elapsed snapshots must be in the past relative to the real clock.
    session.timer.anchor_ms -= 60_000;
    session.timer.effective_start_time_ms = session.timer.anchor_ms;
    conn.execute("UPDATE reading_timer_states SET state_json=?1 WHERE suite_id=?2", rusqlite::params![serde_json::to_string(&session.timer).unwrap(),session.session_id]).unwrap();
    session
}

fn save(conn: &rusqlite::Connection, session: &ielts_db::ReadingSuiteSession, asset_id: &str, seconds: i64) -> ielts_db::ReadingSuiteSession {
    let mut timer = session.timer.clone();
    timer.running = false;
    timer.paused_at_ms = Some(timer.anchor_ms + seconds * 1000);
    save_suite_passage_draft(conn, &SaveSuitePassageDraftCommand {
        position: None,
        suite_id: session.session_id.clone(), asset_id: asset_id.into(), asset_revision: None, asset_fingerprint: None,
        answers: json!({ "q1":"TRUE", "q2":"A" }), marked_questions: vec!["q1".into()], question_timeline: vec![],
        title_snapshot: None, timer_snapshot: Some(timer), idempotency_key: format!("draft-{asset_id}"),
    }).unwrap().suite_session
}

#[test]
fn simulation_cross_passage_atomic_submit_history_and_archive() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session = start(&conn, "simulation", "simulation");
    assert_eq!(session.timer.limit_seconds, Some(3600));
    assert!(submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p1", "forbidden")).is_err());
    let session = save(&conn, &session, "p3", 10);
    let session = save(&conn, &session, "p1", 20);
    let session = save(&conn, &session, "p2", 30);
    assert_eq!(session.workflow.as_ref().unwrap().elapsed_ms, 30_000);
    assert!(session.workflow.as_ref().unwrap().passages.iter().all(|p| p.answered_count == 2));
    let cmd = SubmitSuiteCommand { suite_id: session.session_id.clone(), idempotency_key:"final".into() };
    let completed = submit_suite_all(&conn, &cmd).unwrap();
    assert_eq!(completed.status, SuiteStatus::Completed);
    assert_eq!(completed.aggregate.correct, 6.0);
    assert_eq!(completed.aggregate.duration, 30);
    assert_eq!(submit_suite_all(&conn, &cmd).unwrap(), completed);
    let q: ListHistoryQuery = serde_json::from_value(json!({"limit":20,"offset":0})).unwrap();
    assert_eq!(list_history(&conn, &q).unwrap().total, 3);
    let records = ielts_db::list_history_records(&conn, &q).unwrap();
    assert_eq!(records.total, 1);
    assert_eq!(records.items[0].id, completed.session_id);
    assert_eq!(records.items[0].duration_ms, 30_000);
    let archive = ielts_db::export_reading_archive(&conn).unwrap();
    assert_eq!(archive.schema_version, "practice-history-archive.v3");
    assert_eq!(archive.suites.len(), 1);
    let (_other_dir, other) = open_db();
    let imported = ielts_db::import_reading_archive_value(&other, &serde_json::to_value(&archive).unwrap()).unwrap();
    assert!(imported.committed, "{:?}", imported.report);
    assert_eq!(ielts_db::list_history_records(&other, &q).unwrap().total, 1);
    assert_eq!(ielts_db::count_deletable_history_attempts(&conn, &[completed.session_id.clone()]).unwrap(), 3);
    assert_eq!(ielts_db::delete_history_attempts(&conn, &[completed.session_id]).unwrap(), 3);
    assert_eq!(ielts_db::list_history_records(&conn, &q).unwrap().total, 0);
}

#[test]
fn saving_progress_after_a_draft_does_not_delete_suite_items() {
    let (dir, conn) = open_db();
    seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start(&conn, "simulation", "save-progress");
    let session = save(&conn, &session, "p1", 10);
    conn.execute_batch(
        "CREATE TEMP TRIGGER reject_suite_item_delete BEFORE DELETE ON reading_suite_items
         BEGIN SELECT RAISE(ABORT, 'progress must preserve suite items'); END;",
    )
    .unwrap();

    let mut timer = session.timer.clone();
    timer.paused_at_ms = Some(timer.anchor_ms + 12_000);
    let position = json!({ "passage": 120, "questions": 45 });
    let updated = ielts_db::save_suite_progress(
        &conn,
        &ielts_db::SuiteProgressCommand {
            suite_id: session.session_id.clone(),
            asset_id: "p1".into(),
            timer_snapshot: timer,
            next_index: Some(1),
            position: position.clone(),
        },
    )
    .unwrap();

    assert_eq!(updated.current_index, 1);
    assert_eq!(updated.sequence, session.sequence);
    let workflow = updated.workflow.as_ref().unwrap();
    assert_eq!(workflow.elapsed_ms, 12_000);
    assert_eq!(workflow.passages[0].duration_ms, 12_000);
    assert_eq!(workflow.passages[0].position, position);
    assert_eq!(
        get_suite_session(&conn, &session.session_id).unwrap(),
        updated
    );
}

#[test]
fn whole_submit_rolls_back_and_retains_every_draft() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session = start(&conn, "simulation", "rollback");
    let session = save(&conn, &session, "p1", 10);
    conn.execute_batch("CREATE TRIGGER fail_third BEFORE INSERT ON attempt_answers WHEN NEW.attempt_id LIKE '%-p3' BEGIN SELECT RAISE(ABORT,'failed-third'); END;").unwrap();
    let cmd = SubmitSuiteCommand { suite_id: session.session_id.clone(), idempotency_key:"retry".into() };
    assert!(submit_suite_all(&conn, &cmd).is_err());
    assert_eq!(get_suite_session(&conn, &session.session_id).unwrap().aggregate.submitted_passages, 0);
    assert!(get_open_reading_draft_for_scope(&conn, "p1", Some(&session.session_id)).unwrap().is_some());
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM attempts WHERE status='completed'", [], |r|r.get::<_,i64>(0)).unwrap(), 0);
    conn.execute_batch("DROP TRIGGER fail_third;").unwrap();
    assert_eq!(submit_suite_all(&conn, &cmd).unwrap().aggregate.submitted_passages, 3);
}

#[test]
fn training_timer_is_not_cumulative_per_passage_and_stationary_is_sequential() {
    for mode in ["classic", "stationary"] {
        let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
        let mut session = start(&conn, mode, mode);
        assert_eq!(session.timer.mode, TimerMode::Elapsed);
        if mode == "stationary" {
            assert!(submit_suite_passage(&conn, &suite_submit_command(&session.session_id,"p3","early")).is_err());
        }
        for (i,id) in ["p1","p2","p3"].iter().enumerate() {
            session = save(&conn, &session, id, (i as i64+1)*10);
            session = submit_suite_passage(&conn, &suite_submit_command(&session.session_id,id,&format!("{mode}-{id}"))).unwrap().suite_session;
        }
        assert_eq!(session.aggregate.duration,30);
        assert_eq!(session.status,SuiteStatus::Completed);
    }
}

#[test]
fn weighted_bundled_checkboxes_share_scoring_and_numbering() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p2"]);
    for id in ["p1-medium-57", "p3-low-219"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/resource-pack/reading/payloads").join(format!("{id}.json"));
        import_asset_payload_file(&conn, &path).unwrap();
    }
    let session = start(&conn, "simulation", "weighted");
    let passages = &session.workflow.as_ref().unwrap().passages;
    assert_eq!(passages[0].question_count, 13);
    assert_eq!(passages[0].display_map["q11"], "11–13");
    assert_eq!(passages[2].question_count, 14);
    assert_eq!(passages[2].display_map["q12"], "27–29");
    let completed = submit_suite_all(&conn, &SubmitSuiteCommand { suite_id: session.session_id, idempotency_key: "weighted-submit".into() }).unwrap();
    assert_eq!(completed.aggregate.total_questions, 29.0);
}

#[test]
fn portable_partial_archive_never_leaves_a_dangling_suite_owner() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start(&conn, "classic", "partial-export");
    submit_suite_passage(&conn, &suite_submit_command(&session.session_id, "p1", "partial")).unwrap();
    let archive = ielts_db::export_reading_archive(&conn).unwrap();
    assert_eq!(archive.count, 0, "unfinished papers remain resumable in full backups, not finished-history archives");
    let legacy = create_suite_session(&conn, &CreateSuiteCommand {flow_mode:Some("classic".into()),frequency_scope:None,seed:None,sequence:suite_sequence(),timer:None,idempotency_key:None}).unwrap();
    submit_suite_passage(&conn, &suite_submit_command(&legacy.session_id,"p1","legacy-partial")).unwrap();
    let archive = ielts_db::export_reading_archive(&conn).unwrap();
    assert_eq!(archive.count, 1);
    let (_other_dir, other) = open_db();
    let imported = ielts_db::import_reading_archive_value(&other, &serde_json::to_value(archive).unwrap()).unwrap();
    assert!(imported.committed, "{:?}", imported.report);
    ielts_db::create_backup_package(&other, "portable").unwrap();
}

#[test]
fn restarting_a_running_suite_recovers_only_the_last_durable_checkpoint() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1", "p2", "p3"]);
    let session = start(&conn, "simulation", "crash-checkpoint");
    let session = save(&conn, &session, "p3", 12);
    let mut stored_timer = session.timer.clone();
    stored_timer.running = true;
    stored_timer.paused_at_ms = None;
    conn.execute("UPDATE reading_timer_states SET state_json=?1 WHERE suite_id=?2", rusqlite::params![serde_json::to_string(&stored_timer).unwrap(),session.session_id]).unwrap();
    let recovered = get_suite_session(&conn, &session.session_id).unwrap();
    assert!(!recovered.timer.running);
    assert_eq!(recovered.timer.elapsed_ms(chrono::Utc::now().timestamp_millis()+86_400_000),12_000);
    assert_eq!(recovered.workflow.as_ref().unwrap().passages[2].duration_ms,12_000);
    let draft = get_open_reading_draft_for_scope(&conn,"p3",Some(&session.session_id)).unwrap().unwrap();
    assert_eq!(draft.answers.iter().find(|a|a.question_id=="q1").unwrap().answer,json!("TRUE"));
}

#[test]
fn history_includes_one_active_suite_and_legacy_archive_retains_owner() {
    let (dir,conn)=open_db();seed_assets(&conn,&dir,&["p1","p2","p3"]);
    let s=create_suite_session(&conn,&CreateSuiteCommand{flow_mode:Some("classic".into()),frequency_scope:None,sequence:suite_sequence(),seed:None,timer:None,idempotency_key:None}).unwrap();
    let q:ListHistoryQuery=serde_json::from_value(json!({"limit":1,"offset":0})).unwrap();
    let page=ielts_db::list_history_records(&conn,&q).unwrap();
    assert_eq!(page.total,1);assert_eq!(page.items[0].status,ielts_domain::AttemptStatus::Active);
    assert_eq!(page.items[0].score_value,None);assert_eq!(page.items[0].suite_progress,Some(0));
    for (i,id) in ["p1","p2","p3"].iter().enumerate(){submit_suite_passage(&conn,&suite_submit_command(&s.session_id,id,&format!("legacy-{i}"))).unwrap();}
    let review=ielts_db::get_suite_review(&conn,&s.session_id).unwrap();
    assert_eq!(review["passages"][1]["displayMap"]["q1"],"3");
    assert_eq!(ielts_db::list_history_records(&conn,&q).unwrap().total,1);
    let archive=ielts_db::export_reading_archive(&conn).unwrap();assert_eq!(archive.suites.len(),1);
    let (_d,other)=open_db();let import=ielts_db::import_reading_archive_value(&other,&serde_json::to_value(archive).unwrap()).unwrap();
    assert!(import.committed,"{:?}",import.report);
    assert_eq!(ielts_db::list_history_records(&other,&q).unwrap().total,1);
    ielts_db::create_backup_package(&other,"legacy-suite").unwrap();
}

#[test]
fn whole_suite_redo_is_new_idempotent_and_compares_without_changing_original() {
    let (dir,conn)=open_db();seed_assets(&conn,&dir,&["p1","p2","p3"]);
    let s=start(&conn,"simulation","redo-source");
    let completed=submit_suite_all(&conn,&SubmitSuiteCommand{suite_id:s.session_id.clone(),idempotency_key:"source-submit".into()}).unwrap();
    let cmd=ielts_db::RestartSuiteCommand{suite_id:s.session_id.clone(),flow_mode:"simulation".into(),idempotency_key:"redo-one".into()};
    let redo=ielts_db::restart_suite(&conn,&cmd).unwrap();
    assert_ne!(redo.session_id,s.session_id);assert_eq!(redo.workflow.as_ref().unwrap().parent_suite_id.as_deref(),Some(s.session_id.as_str()));
    assert_eq!(ielts_db::restart_suite(&conn,&cmd).unwrap().session_id,redo.session_id);
    submit_suite_all(&conn,&SubmitSuiteCommand{suite_id:redo.session_id,idempotency_key:"redo-submit".into()}).unwrap();
    assert_eq!(ielts_db::compare_suites(&conn,&s.session_id).unwrap()["attempts"].as_array().unwrap().len(),2);
    assert_eq!(get_suite_session(&conn,&s.session_id).unwrap(),completed);
    conn.execute("UPDATE practice_assets SET fingerprint='changed' WHERE id='p2'",[]).unwrap();
    assert!(ielts_db::restart_suite(&conn,&ielts_db::RestartSuiteCommand{idempotency_key:"changed".into(),..cmd}).is_err());
    let review=ielts_db::get_suite_review(&conn,&s.session_id).unwrap();assert_eq!(review["passages"][1]["resourceAvailable"],false);
    assert!(!review["passages"][1]["detail"].is_null());
}

#[test]
fn suite_ai_context_contains_three_bound_attempts_and_canonical_question_ids() {
    let (dir,conn)=open_db();seed_assets(&conn,&dir,&["p1","p2","p3"]);
    let s=start(&conn,"simulation","ai-source");
    assert!(ielts_db::suite_ai_review(&conn,&s.session_id).is_err());
    submit_suite_all(&conn,&SubmitSuiteCommand{suite_id:s.session_id.clone(),idempotency_key:"ai-submit".into()}).unwrap();
    let state=ielts_db::suite_ai_review(&conn,&s.session_id).unwrap();
    let thread=state["thread"]["id"].as_str().unwrap();
    let context=ielts_db::resolve_reading_coach_context(&conn,thread,Some(&json!({"sessionId":s.session_id,"activity":"reading"}))).unwrap();
    assert_eq!(context.evidence["passages"].as_array().unwrap().len(),3);
    assert_eq!(context.evidence["passages"][1]["result"]["answers"][0]["questionId"],"q1");
    assert_eq!(context.evidence["passages"][1]["displayMap"]["q1"],"3");
    assert!(!context.evidence["passages"].to_string().contains("annotations"));
    // The tools' per-part sources ride beside the prompt evidence, in part order, with whole-suite labels.
    let sources=context.evidence["toolSources"].as_array().unwrap();
    assert_eq!(sources.len(),3);
    assert_eq!(sources[1]["questionDisplayMap"]["q1"],"3");
    assert!(sources[1]["questionGroups"].is_array(), "the fixture asset has no passage; real ones share the single-attempt source shape");
    assert!(ielts_db::resolve_reading_coach_context(&conn,thread,Some(&json!({"sessionId":"foreign-suite"}))).is_err());
    let duplicate=ielts_db::suite_ai_review(&conn,&s.session_id).unwrap();assert_eq!(duplicate["thread"]["id"],state["thread"]["id"]);
}

#[test]
fn redo_owner_failure_rolls_back_the_created_suite_and_creation_receipt() {
    let (dir,conn)=open_db();seed_assets(&conn,&dir,&["p1","p2","p3"]);
    let source=start(&conn,"simulation","rollback-redo-source");
    submit_suite_all(&conn,&SubmitSuiteCommand{suite_id:source.session_id.clone(),idempotency_key:"rollback-redo-finish".into()}).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_redo_owner BEFORE UPDATE ON reading_suites WHEN json_extract(NEW.workflow_json,'$.parentSuiteId') IS NOT NULL BEGIN SELECT RAISE(ABORT,'reject redo owner'); END;").unwrap();
    let cmd=ielts_db::RestartSuiteCommand{suite_id:source.session_id,flow_mode:"simulation".into(),idempotency_key:"rollback-redo".into()};
    assert!(ielts_db::restart_suite(&conn,&cmd).is_err());
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM reading_suites",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM mode_idempotency WHERE idempotency_key='rollback-redo'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    conn.execute_batch("DROP TRIGGER reject_redo_owner").unwrap();
    assert!(ielts_db::restart_suite(&conn,&cmd).is_ok());
}

#[test]
fn current_frequency_source_and_completed_preference_are_authoritative() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1-new","p1-done","p2","p3"]);
    seed_asset(&conn,&dir,"p1-high-but-low","low");
    submit_reading_attempt(&conn,&ReadingSubmitCommand {
        attempt_id:"single-done".into(),asset_id:"p1-done".into(), asset_revision:None,asset_fingerprint:None,
        answers:json!({}),marked_questions:vec![],question_timeline:vec![],duration_ms:Some(10),title_snapshot:None,idempotency_key:"done".into()
    }).unwrap();
    let cmd = PrepareSuiteCommand { frequency_scope:"high".into(),source_scope:"imported".into(),seed:Some("x".into()),sequence:vec![] };
    let prepared=prepare_suite(&conn,&cmd).unwrap();
    assert_eq!(prepared.sequence[0].asset_id,"p1-new");
    assert!(prepared.repeated_categories.is_empty());
    assert!(prepare_suite(&conn,&PrepareSuiteCommand {source_scope:"builtin".into(),..cmd}).is_err());
}

#[test]
fn active_suite_survives_clear_and_rejects_single_or_bulk_delete() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session = start(&conn,"classic","protected");
    let result = submit_suite_passage(&conn,&suite_submit_command(&session.session_id,"p1","p1")).unwrap();
    let id = result.submission.attempt.id;
    assert!(ielts_db::delete_attempt(&conn,&id).is_err());
    assert!(ielts_db::delete_history_attempts(&conn,&[id.clone()]).is_err());
    assert_eq!(ielts_db::clear_history(&conn,Some(Activity::Reading)).unwrap(),0);
    assert_eq!(ielts_db::get_history_detail(&conn,&id).unwrap().attempt.id,id);
}

#[test]
fn training_refuses_asset_revision_change() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session = start(&conn,"classic","revision");
    let path=dir.path().join("p1.json");
    let mut payload=payload_with_frequency("p1","high"); payload["answerKey"]["q1"]=json!("FALSE");
    std::fs::write(&path,serde_json::to_vec(&payload).unwrap()).unwrap();
    let asset=import_asset_payload_file(&conn,&path).unwrap();
    let mut cmd=suite_submit_command(&session.session_id,"p1","changed");
    cmd.asset_fingerprint=Some(asset.fingerprint);
    assert!(submit_suite_passage(&conn,&cmd).is_err());
    assert_eq!(get_suite_session(&conn,&session.session_id).unwrap().aggregate.submitted_passages,0);
}

#[test]
fn legacy_classic_keeps_out_of_order_progress_without_premature_completion() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session=create_suite_session(&conn,&CreateSuiteCommand {flow_mode:Some("classic".into()),frequency_scope:None,seed:None,sequence:suite_sequence(),timer:None,idempotency_key:None}).unwrap();
    for (index,id) in ["p3","p1","p2"].iter().enumerate() {
        let result=submit_suite_passage(&conn,&suite_submit_command(&session.session_id,id,id)).unwrap();
        assert_eq!(result.suite_session.aggregate.submitted_passages,index as u32+1);
        assert_eq!(result.suite_session.status,if index==2 {SuiteStatus::Completed} else {SuiteStatus::Active});
    }
}

#[test]
fn completing_a_paper_keeps_all_previous_attempts() {
    let (dir, conn) = open_db(); seed_assets(&conn, &dir, &["p1","p2","p3"]);
    let session=start(&conn,"classic","retention");
    let first=submit_suite_passage(&conn,&suite_submit_command(&session.session_id,"p1","first")).unwrap();
    conn.execute("UPDATE attempts SET completed_at='2000-01-01T00:00:00Z',submitted_at='2000-01-01T00:00:00Z' WHERE id=?1",[first.submission.attempt.id]).unwrap();
    for i in 0..50 {
        submit_reading_attempt(&conn,&ReadingSubmitCommand {attempt_id:format!("single-{i}"),asset_id:"p1".into(),asset_revision:None,asset_fingerprint:None,answers:json!({}),marked_questions:vec![],question_timeline:vec![],duration_ms:Some(1),title_snapshot:None,idempotency_key:format!("single-{i}")}).unwrap();
    }
    submit_suite_passage(&conn,&suite_submit_command(&session.session_id,"p2","second")).unwrap();
    submit_suite_passage(&conn,&suite_submit_command(&session.session_id,"p3","third")).unwrap();
    let recovered=get_suite_session(&conn,&session.session_id).unwrap();
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM attempts WHERE id LIKE 'single-%'", [], |r| r.get::<_, i64>(0)).unwrap(), 50);
    assert_eq!(recovered.aggregate.submitted_passages,3);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM attempts WHERE suite_id=?1",[session.session_id],|r|r.get::<_,i64>(0)).unwrap(),3);
}
