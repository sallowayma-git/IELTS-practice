use super::*;
use ielts_domain::domain::Activity;

#[test]
fn restoring_a_single_reason_keeps_its_search_label_and_preview_does_not_publish_it() {
    let db = || {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn
    };
    let source = db();
    let key = json!(["earlier", "q1"]).to_string();
    upsert_setting(&source, ENTRIES, &key, &json!({"reasonId":"single", "note":"Legacy"})).unwrap();
    upsert_setting(&source, REASONS, "single", &json!("Previous reason")).unwrap();
    let package = crate::create_backup_package(&source, "test").unwrap();
    let destination = db();
    let hits = || crate::recall::search_recall(&destination, "Previous reason", &["mistake".into()], 10).unwrap();
    assert!(crate::import_backup(&destination, &package, true).unwrap().ok);
    assert!(hits().is_empty());
    assert!(crate::import_backup(&destination, &package, false).unwrap().ok);
    assert_eq!(hits()[0].ref_id, key);
}

#[test]
fn listening_fills_keep_completed_nonempty_attempts_and_use_matching_controls() {
    let mut conn = Connection::open_in_memory().unwrap();
    crate::migrate(&mut conn).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("listening.json");
    std::fs::write(&path, json!({
        "questionGroups": [{
            "section": 3,
            "questionIds": ["q1", "q2", "q3", "q4", "q5"],
            "bodyHtml": "<input name='q1' type='text'><select name='q2'></select><textarea name='q3'></textarea><input name='q4' type='text'><input name='q5' type='number'>"
        }],
        "questionDisplayMap": { "q1": "21", "q3": 23 }
    }).to_string()).unwrap();
    crate::ensure_asset_stub(&conn, "fill-paper", Activity::Listening, "Fills", None).unwrap();
    conn.execute(
        "UPDATE practice_assets SET fingerprint='old-version', content_ref=?1 WHERE id='fill-paper'",
        [path.to_str().unwrap()],
    ).unwrap();
    conn.execute_batch(
        "INSERT INTO attempts (id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at,submitted_asset_fingerprint)
         VALUES ('latest','listening','fill-paper','single','completed','2025-02-03','2025-02-03',1,'now','now','old-version'),
                ('earlier','listening','fill-paper','single','completed','2025-02-02','2025-02-02',1,'now','now','old-version'),
                ('lost','listening',NULL,'single','completed','2025-02-01','2025-02-01',1,'now','now','expired'),
                ('unfinished','listening','fill-paper','single','draft','2025-02-03',NULL,1,'now','now','old-version');
         INSERT INTO attempt_answers (attempt_id,question_id,answer_json,is_correct,question_kind)
         VALUES ('latest','q1','\"missed word\"',0,'sentence_completion'),
                ('latest','q2','\"B\"',0,'sentence_completion'),
                ('latest','q3','\"old bridge\"',0,'map_labelling'),
                ('latest','q4','\"A\"',0,'matching'),
                ('latest','q5','0',0,'diagram_completion'),
                ('latest','q6','\"   \"',0,'sentence_completion'),
                ('latest','q7','\"\u{3000}\"',0,'sentence_completion'),
                ('latest','q8','\"correct\"',1,'sentence_completion'),
                ('latest','q9','\"unknown grade\"',NULL,'sentence_completion'),
                ('earlier','q1','\"word\"',0,'sentence_completion'),
                ('lost','q1','\"previous attempt\"',0,'notes_completion'),
                ('unfinished','q1','\"draft answer\"',0,'sentence_completion');"
    ).unwrap();
    let rows = get_listening_fills(&conn).unwrap().occurrences;
    assert_eq!(rows.iter().map(|row| (row.attempt_id.as_str(), row.question_id.as_str())).collect::<Vec<_>>(),
        [("latest", "q1"), ("latest", "q3"), ("latest", "q5"), ("earlier", "q1"), ("lost", "q1")]);
    assert_eq!(rows[0].question_label.as_deref(), Some("21"));
    assert_eq!(rows[1].question_label.as_deref(), Some("23"));
    assert_eq!(rows[2].answer, json!(0));
    assert_eq!(rows[4].answer, json!("previous attempt"));
    assert!(get(&conn, None).unwrap().occurrences.iter().any(|row| row.question_id == "q2"));
    assert!(save_entry(&conn, None, SaveMistakeEntry {
        attempt_id: "lost".into(), question_id: "q1".into(), reason_ids: vec![], note: "Keep this".into()
    }).unwrap());

    conn.execute("UPDATE practice_assets SET fingerprint='new-version' WHERE id='fill-paper'", []).unwrap();
    let changed = get_listening_fills(&conn).unwrap().occurrences;
    assert!(!changed.iter().any(|row| row.question_id == "q3"));
    assert!(changed.iter().all(|row| row.question_label.is_none()));
    assert_eq!(changed.last().unwrap().note, "Keep this");
}

#[test]
fn native_and_online_mistakes_link_to_their_source_and_keep_notes() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    crate::migrate(&mut conn).unwrap();
    crate::ensure_asset_stub(
        &conn,
        "reading-test",
        Activity::Reading,
        "Reading test",
        None,
    )
    .unwrap();
    crate::ensure_asset_stub(
        &conn,
        "listening-test",
        Activity::Listening,
        "Listening test",
        None,
    )
    .unwrap();
    conn.execute_batch(
        "INSERT INTO attempts (id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at,submitted_asset_fingerprint)
         VALUES ('native','reading','reading-test','single','completed','2025-01-01','2025-01-01',1,'now','now','original'),
                ('listen','listening','listening-test','single','completed','2025-01-02','2025-01-02',1,'now','now',NULL),
                ('memory','reading','reading-test','memorize','completed','2025-01-01','2025-01-01',1,'now','now',NULL),
                ('unfinished','reading','reading-test','single','draft','2025-01-01',NULL,1,'now','now',NULL);
         INSERT INTO attempt_answers (attempt_id,question_id,answer_json,is_correct,question_kind)
         VALUES ('native','q1','\"my answer\"',0,'completion'), ('native','q2','null',NULL,NULL),
                ('listen','q1','[\"A\",\"D\"]',0,'matching'), ('memory','q1','null',0,NULL),
                ('unfinished','q1','null',0,NULL);
         INSERT INTO remote_reading_suites (id,owner,request_id,created_at,completed_at)
         VALUES ('online','owner','request','2025-01-03','2025-01-03'),
                ('pending','owner','request2','2025-01-03',NULL),
                ('another','another-owner','request','2025-01-03','2025-01-03');
         INSERT INTO remote_reading_suite_snapshots (id,asset_id,fingerprint,payload_json)
         VALUES ('snapshot','remote-test','snapshot-fp','{\"questionGroups\":[{\"kind\":\"completion\",\"questionIds\":[\"q1\"]}]}'),
                ('unshared','remote-other','other-fp','{}');
         INSERT INTO remote_reading_suite_parts (suite_id,part,provider,unit_id,title,submission_id,snapshot_id,receipt_id,correct_count,total_count,review_json)
         VALUES ('online',2,'jiufen','remote-test','Remote title','online-submission','snapshot','receipt',0,1,
                 '{\"rows\":[{\"questionId\":\"q1\",\"isCorrect\":false,\"userAnswer\":\"raw\",\"correctAnswer\":\"expected\"}]}'),
                ('online',3,'local','remote-other','Other title','online-part3','unshared',NULL,1,1,
                 '{\"rows\":[{\"questionId\":\"q1\",\"isCorrect\":true}]}'),
                ('pending',1,'local','remote-test','Remote title','pending-submission','snapshot',NULL,0,1,
                 '{\"rows\":[{\"questionId\":\"q1\",\"isCorrect\":false}]}'),
                ('another',1,'local','remote-test','Remote title','another-submission','snapshot',NULL,0,1,
                 '{\"rows\":[{\"questionId\":\"q1\",\"isCorrect\":false}]}');
         INSERT INTO settings VALUES ('jiufen.online','suite-submit-v1-online-submission','{}','now');",
    ).unwrap();

    let book = get(&conn, Some("owner")).unwrap();
    assert_eq!(
        book.occurrences
            .iter()
            .map(|row| row.attempt_id.as_str())
            .collect::<Vec<_>>(),
        ["online-submission", "listen", "native"]
    );
    assert_eq!(book.occurrences[0].online_suite_part.as_deref(), Some("P2"));
    assert_eq!(
        book.occurrences[0].question_kind.as_deref(),
        Some("completion")
    );
    assert_eq!(book.occurrences[0].correct_answer, json!("expected"));
    assert_eq!(book.occurrences[1].answer, json!(["A", "D"]));
    assert_eq!(
        book.occurrences[2].asset_fingerprint.as_deref(),
        Some("original")
    );
    assert_eq!(get(&conn, Some("other")).unwrap().occurrences.len(), 2);

    let reading_detail =
        serde_json::to_value(crate::get_history_detail(&conn, "native").unwrap()).unwrap();
    assert_eq!(reading_detail["submittedAssetFingerprint"], "original");
    let listening_detail =
        serde_json::to_value(crate::get_history_detail(&conn, "listen").unwrap()).unwrap();
    assert!(listening_detail["submittedAssetFingerprint"].is_null());
    let mut legacy = reading_detail;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("submittedAssetFingerprint");
    let legacy: ielts_domain::dto::HistoryDetailResponse = serde_json::from_value(legacy).unwrap();
    assert!(legacy.submitted_asset_fingerprint.is_none());

    let reason = save_reason(
        &conn,
        SaveMistakeReason {
            id: None,
            label: " 同义替换 ".into(),
        },
    )
    .unwrap();
    assert_eq!(reason.label, "同义替换");
    for attempt_id in ["native", "online-submission"] {
        save_entry(
            &conn,
            Some("owner"),
            SaveMistakeEntry {
                attempt_id: attempt_id.into(),
                question_id: "q1".into(),
                reason_ids: vec![reason.id.clone(), "location".into(), reason.id.clone()],
                note: "我写的笔记".into(),
            },
        )
        .unwrap();
    }
    assert_eq!(
        get(&conn, Some("owner")).unwrap().occurrences[0]
            .reason_ids.len(),
        2
    );
    assert!(save_entry(
        &conn,
        Some("other"),
        SaveMistakeEntry {
            attempt_id: "online-submission".into(),
            question_id: "q1".into(),
            reason_ids: vec![],
            note: "overwrite attempt".into(),
        }
    )
    .is_err());

    let backup = crate::create_backup_package(&conn, "test").unwrap();
    let mut restored = Connection::open_in_memory().unwrap();
    crate::migrate(&mut restored).unwrap();
    let report = crate::import_backup(&restored, &backup, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let restored_book = get(&restored, Some("owner")).unwrap();
    assert_eq!(restored_book.occurrences[0].note, "我写的笔记");
    assert!(restored_book.reasons.iter().any(|r| r.id == reason.id));
    assert_eq!(restored_book.occurrences[0].reason_ids.len(), 2);
    for term in ["定位错误", "同义替换", "我写的笔记"] {
        let hits = crate::recall::search_recall(&restored, term, &["mistake".into()], 10).unwrap();
        assert_eq!(hits.len(), 2, "{term}");
    }

    delete_reason(&conn, DeleteMistakeReason { id: reason.id }).unwrap();
    let book = get(&conn, Some("owner")).unwrap();
    assert_eq!(book.reasons.len(), PRESETS.len());
    assert_eq!(book.occurrences[0].note, "我写的笔记");
    assert_eq!(book.occurrences[0].reason_ids, ["location"]);
    delete_reason(&conn, DeleteMistakeReason { id: "location".into() }).unwrap();
    assert!(get(&conn, Some("owner")).unwrap().occurrences[0].reason_ids.is_empty());
    crate::delete_history_attempts(&conn, &["native".into()]).unwrap();
    assert_eq!(list_settings(&conn, Some(ENTRIES)).unwrap().len(), 1);
    assert_eq!(
        crate::count_clearable_history_with_online(&conn, Some(Activity::Reading), Some("owner"))
            .unwrap(),
        1
    );
    assert_eq!(
        crate::clear_history_with_online(&conn, Some(Activity::Reading), Some("owner")).unwrap(),
        1
    );
    assert!(list_settings(&conn, Some(ENTRIES)).unwrap().is_empty());
    assert!(
        crate::get_setting(&conn, "jiufen.online", "suite-submit-v1-online-submission")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        crate::modes::remote_suite::list(&conn, "owner")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        crate::modes::remote_suite::list(&conn, "another-owner")
            .unwrap()
            .len(),
        1
    );
    let remaining_snapshots: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM remote_reading_suite_snapshots WHERE id = 'snapshot'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(remaining_snapshots, 1);
    let snapshot_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM remote_reading_suite_snapshots",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(snapshot_count, 1);
}
