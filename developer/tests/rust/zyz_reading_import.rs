use std::path::Path;

use serde_json::json;

use super::*;

const FIXTURE: &str = include_str!("../fixtures/zyz-reading-history-v2.synthetic.json");
const SUITE_FIXTURE: &str = include_str!("../fixtures/zyz-reading-suite-v2.synthetic.json");

fn db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    crate::migrate(&mut conn).unwrap();
    for exam_id in ["p1-low-11", "p1-high-01", "p2-high-09", "p3-high-03"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/resource-pack/reading/payloads")
            .join(format!("{exam_id}.json"));
        crate::import_asset_payload_file(&conn, &path).unwrap();
    }
    conn
}

fn changed_fixture(edit: impl FnOnce(&mut Value)) -> String {
    changed(FIXTURE, edit)
}

fn changed(payload: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(payload).unwrap();
    edit(&mut value);
    for store in STORES {
        for row in value["entities"][store].as_array_mut().unwrap() {
            row["checksum"] = json!(checksum::value_checksum(&row["data"]));
        }
    }
    value["checksum"] = json!(checksum::snapshot_checksum(
        &value["entities"],
        &value["envelopes"]
    ));
    value.to_string()
}

#[test]
fn current_zyz_fixture_imports_in_one_transaction_and_retries_without_duplicate_attempts() {
    let conn = db();
    let before = preview(&conn, FIXTURE).unwrap();
    assert_eq!(
        before.counts.ready,
        2,
        "{}",
        serde_json::to_string(&before).unwrap()
    );
    assert!(before.rows.iter().all(|row| row.score_available));
    let inserted = commit(&conn, FIXTURE, &before.plan_id).unwrap();
    assert_eq!(inserted.imported, 2);
    let retry = commit(&conn, FIXTURE, &before.plan_id).unwrap();
    assert_eq!((retry.imported, retry.duplicate), (0, 2));
    let id = format!(
        "zyz-reading:{}",
        hex::encode(Sha256::digest(b"zyz-fixture-p1-low-11"))
    );
    let detail = crate::get_history_detail(&conn, &id).unwrap();
    assert!(detail.submitted_asset_fingerprint.is_none());
    let current = crate::reading::get_practice_asset(&conn, "p1-low-11").unwrap();
    assert_eq!(
        detail.attempt.annotations[0].anchor["matchedFingerprint"],
        current.fingerprint
    );
    assert_eq!(detail.attempt.duration_ms, 123_000);
    assert_eq!(detail.attempt.correct_count, Some(1.0));
    assert!(detail
        .attempt
        .answers
        .iter()
        .any(|answer| answer.answer == "合成错答 😀"));
}

#[test]
fn source_checksum_and_entity_scope_fail_before_writing() {
    let conn = db();
    let corrupted = FIXTURE.replace("合成错答 😀", "非法替换 😀");
    assert!(preview(&conn, &corrupted).is_err());
    let wrong_layers = changed_fixture(|value| {
        value["entities"]["practiceAnnotations"]
            .as_array_mut()
            .unwrap()
            .pop();
    });
    assert!(preview(&conn, &wrong_layers).is_err());
    let forged_identity = changed_fixture(|value| {
        value["entities"]["practiceDetails"][0]["data"]["recordId"] = json!("forge");
    });
    assert!(preview(&conn, &forged_identity).is_err());
}

#[test]
fn mismatches_are_skipped_and_confirmations_expire_when_the_target_changes() {
    let conn = db();
    let changed = changed_fixture(|value| {
        value["entities"]["practiceSummaries"][0]["data"]["examId"] = json!("unknown-app-asset");
        let found = value["entities"]["practiceDetails"][1]["data"]["correctAnswerMap"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        *found = json!("不同版本的答案");
    });
    let mismatches = preview(&conn, &changed).unwrap();
    assert_eq!(mismatches.counts.skipped, 2);
    assert!(mismatches
        .rows
        .iter()
        .any(|row| row.status == ZyzImportStatus::QuestionMismatch));
    assert!(mismatches
        .rows
        .iter()
        .any(|row| row.status == ZyzImportStatus::UnknownAsset));
    let original = preview(&conn, FIXTURE).unwrap();
    let mut revised = crate::reading::load_practice_asset_payload(&conn, "p1-low-11")
        .unwrap()
        .payload;
    revised["meta"]["title"] = json!("仅修改题面元数据的版本");
    let replacement = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(replacement.path(), revised.to_string()).unwrap();
    crate::import_asset_payload_file(&conn, replacement.path()).unwrap();
    let current = preview(&conn, FIXTURE).unwrap();
    assert_eq!(current.counts.ready, 2);
    assert_ne!(original.plan_id, current.plan_id);
    assert!(commit(&conn, FIXTURE, &original.plan_id).is_err());
    let id = format!(
        "zyz-reading:{}",
        hex::encode(Sha256::digest(b"zyz-fixture-p1-low-11"))
    );
    let mut conflict = plan(&conn, FIXTURE)
        .unwrap()
        .inserts
        .into_iter()
        .find(|attempt| attempt.id == id)
        .unwrap();
    conflict.duration_ms = 321;
    crate::upsert_attempt(&conn, &conflict).unwrap();
    assert!(commit(&conn, FIXTURE, &current.plan_id).is_err());
    let reloaded = preview(&conn, FIXTURE).unwrap();
    assert_eq!((reloaded.counts.ready, reloaded.counts.conflict), (1, 1));
    assert_eq!(
        commit(&conn, FIXTURE, &reloaded.plan_id).unwrap().imported,
        1
    );
    assert_eq!(
        crate::get_history_detail(&conn, &id)
            .unwrap()
            .attempt
            .duration_ms,
        321
    );
}

#[test]
fn unknown_grade_is_not_manufactured_but_explicit_zero_is_preserved() {
    let conn = db();
    let changed = changed_fixture(|value| {
        value["entities"]["practiceSummaries"][0]["data"]["graded"] = json!(false);
        value["entities"]["practiceSummaries"][1]["data"]["browseScore"]["earned"] = json!(0);
    });
    let result = plan(&conn, &changed).unwrap();
    assert_eq!(result.preview.counts.ready, 2);
    let ungraded = result
        .inserts
        .iter()
        .find(|attempt| attempt.asset_id.as_deref() == Some("p1-low-11"))
        .unwrap();
    assert!(ungraded.score_value.is_none());
    assert!(ungraded
        .answers
        .iter()
        .all(|answer| answer.is_correct.is_none()));
    let graded = result
        .inserts
        .iter()
        .find(|attempt| attempt.asset_id.as_deref() == Some("p1-high-01"))
        .unwrap();
    assert_eq!(graded.correct_count, Some(0.0));
}

#[test]
fn a_grade_for_a_different_saved_answer_is_not_applied_to_the_preferred_answer() {
    let conn = db();
    let inconsistent = changed_fixture(|value| {
        let detail = &mut value["entities"]["practiceDetails"][0]["data"];
        detail["answers"]["q1"] = json!("  合成错答 😀  ");
        detail["answers"]["q2"] = json!("不一致的原始作答");
    });
    let planned = plan(&conn, &inconsistent).unwrap();
    let row = planned
        .preview
        .rows
        .iter()
        .find(|row| row.exam_id.as_deref() == Some("p1-low-11"))
        .unwrap();
    assert!(row.unknown_question_grades);
    let attempt = planned
        .inserts
        .iter()
        .find(|attempt| attempt.asset_id.as_deref() == Some("p1-low-11"))
        .unwrap();
    let first = attempt
        .answers
        .iter()
        .find(|answer| answer.question_id == "q1")
        .unwrap();
    assert_eq!(first.is_correct, Some(false));
    let second = attempt
        .answers
        .iter()
        .find(|answer| answer.question_id == "q2")
        .unwrap();
    assert_eq!(second.answer, "不一致的原始作答");
    assert_eq!(second.is_correct, None);
}

#[test]
fn source_suite_children_keep_provenance_and_do_not_duplicate_standalone_work() {
    let conn = db();
    let suite = preview(&conn, SUITE_FIXTURE).unwrap();
    assert_eq!(
        (
            suite.counts.ready,
            suite.counts.duplicate,
            suite.counts.skipped,
            suite.counts.conflict
        ),
        (2, 1, 1, 0),
        "{}",
        serde_json::to_string(&suite).unwrap()
    );
    assert!(suite.rows.iter().any(
        |row| row.part_index == Some(3) && row.status == ZyzImportStatus::IncompleteSuiteChild
    ));
    let committed = commit(&conn, SUITE_FIXTURE, &suite.plan_id).unwrap();
    assert_eq!((committed.imported, committed.duplicate), (2, 1));
    let retried = commit(&conn, SUITE_FIXTURE, &suite.plan_id).unwrap();
    assert_eq!((retried.imported, retried.duplicate), (0, 3));
    let id = format!(
        "zyz-reading:{}",
        hex::encode(Sha256::digest(b"record_zyz-fixture-suite-session-2"))
    );
    let detail = crate::get_history_detail(&conn, &id).unwrap();
    assert_eq!(detail.attempt.mode, AttemptMode::Single);
    assert!(detail.attempt.suite_id.is_none());
    assert_eq!(
        detail.attempt.annotations[0].anchor["parentRecordId"],
        "zyz-fixture-source-suite"
    );
    assert_eq!(detail.attempt.annotations[0].anchor["partIndex"], 2);
}

#[test]
fn suite_entry_session_id_alone_matches_pre_normalization_imports() {
    let conn = db();
    let legacy = changed(SUITE_FIXTURE, |snapshot| {
        let entities = &mut snapshot["entities"];
        let part = &mut entities["practiceDetails"][1]["data"]["suiteEntries"][1];
        part["suiteEntrySessionId"] = part["sessionId"].take();
        part["submissionId"] = Value::Null;
        entities["practiceSummaries"][1]["data"]["suiteEntrySummaries"][1]["sessionId"] = Value::Null;
    });

    // Seed the record_<session> identity produced by the previous importer.
    let old = plan(&conn, SUITE_FIXTURE).unwrap();
    let id = format!(
        "zyz-reading:{}",
        hex::encode(Sha256::digest(b"record_zyz-fixture-suite-session-2"))
    );
    let previous = old.inserts.iter().find(|a| a.id == id).unwrap();
    upsert_attempt(&conn, previous).unwrap();
    for preview in [preview(&conn, &legacy), preview_history(&conn, &legacy)] {
        let plan = preview.unwrap();
        let part = plan.rows.iter().find(|r| r.part_index == Some(2)).unwrap();
        assert_eq!(part.record_id, "record_zyz-fixture-suite-session-2");
        assert!(matches!(part.status, ZyzImportStatus::Duplicate));
    }
}

#[test]
fn separate_files_dedupe_source_aliases_and_conflicting_submissions_do_not_overwrite() {
    let conn = db();
    let original = preview(&conn, FIXTURE).unwrap();
    assert_eq!(
        commit(&conn, FIXTURE, &original.plan_id).unwrap().imported,
        2
    );

    let suite = preview(&conn, SUITE_FIXTURE).unwrap();
    assert_eq!((suite.counts.ready, suite.counts.duplicate), (1, 2));
    assert_eq!(
        commit(&conn, SUITE_FIXTURE, &suite.plan_id)
            .unwrap()
            .imported,
        1
    );

    let conflict = changed(SUITE_FIXTURE, |value| {
        let rows = value["entities"]["practiceDetails"].as_array_mut().unwrap();
        let aggregate = rows
            .iter_mut()
            .find(|row| row["data"]["suiteMode"] == true)
            .unwrap();
        aggregate["data"]["suiteEntries"][1]["submissionId"] = json!("unrelated-submission");
    });
    let preview = preview(&conn, &conflict).unwrap();
    assert_eq!((preview.counts.ready, preview.counts.conflict), (0, 1));
}

#[test]
fn reading_and_listening_imports_use_the_desktop_clock_and_dedupe_old_date_only_rows() {
    use chrono::{Local, TimeZone};
    let local = Local.with_ymd_and_hms(2024, 9, 30, 0, 10, 57).earliest().unwrap();
    assert_eq!(timestamp(&json!("2024-09-30 00:10:57")), Some(local.to_utc()));
    assert_eq!(timestamp(&json!("2024-09-30T00:10:57")), Some(local.to_utc()));
    assert_eq!(timestamp(&json!("2024-09-30T00:10:57-07:00")).unwrap().to_rfc3339(),
               "2024-09-30T07:10:57+00:00");
    let conn = db();
    for subject in ["reading", "listening"] {
        let raw = json!([{"id":subject, "type":subject, "date":"2024-09-30", "answers":{"1":"A"}}]).to_string();
        let plan = plan_for(&conn, &raw, true).unwrap();
        let row = &plan.inserts[0];
        let midnight = Local.with_ymd_and_hms(2024, 9, 30, 0, 0, 0).earliest().unwrap();
        assert_eq!(row.submitted_at.as_ref(), Some(&iso(midnight.to_utc())));
        commit_history(&conn, &raw, &plan.preview.plan_id).unwrap();
        let previous = "2024-09-30T00:00:00.000Z";
        conn.execute("UPDATE attempts SET started_at=?1,submitted_at=?1,completed_at=?1 WHERE id=?2",
                     params![previous,row.id]).unwrap();
        assert_eq!(preview_history(&conn, &raw).unwrap().counts.duplicate, 1);
        assert_eq!(get_history_detail(&conn, &row.id).unwrap().attempt.submitted_at.as_deref(), Some(previous));
    }
}

#[test]
fn history_only_aliases_survive_restore_and_expire_with_the_attempt() {
    for activity in ["reading", "listening"] {
        let conn = db();
        let record = |id: &str, submission: &str| json!([{
            "id":id, "sessionId":"same-session", "submissionId":submission,
            "type":activity, "date":"2024-09-30", "answers":{"1":"A"}
        }]).to_string();
        let raw = record("first", "original");
        let plan = preview_history(&conn, &raw).unwrap();
        assert_eq!(plan.counts.history_only, 1);
        commit_history(&conn, &raw, &plan.plan_id).unwrap();
        let package = crate::create_backup_package(&conn, "test").unwrap();
        let restored = db();
        assert!(crate::import_backup(&restored, &package, false).unwrap().ok);
        let next = record("second", "original");
        assert_eq!(preview_history(&restored, &next).unwrap().counts.duplicate, 1);
        let other = record("third", "changed");
        assert_eq!(preview_history(&restored, &other).unwrap().counts.conflict, 1);
        assert_eq!(crate::clear_history(&restored, None).unwrap(), 1);
        assert_eq!(preview_history(&restored, &next).unwrap().counts.ready, 1);
    }
}

const LEGACY: &str = include_str!("../e2e/fixtures/data-integrity-import-sample.json");

#[test]
fn atlas_full_export_survives_evo_backup_and_recognizes_the_original_v1() {
    // Atlas app.practice.completeAttempt(LEGACY record) -> app.backups.export().
    let payload = include_str!("../fixtures/atlas-export-v2.synthetic.json");
    let conn = db();
    let plan = plan_for(&conn, payload, true).unwrap();
    assert_eq!(plan.preview.counts.history_only, 1);
    commit_history(&conn, payload, &plan.preview.plan_id).unwrap();
    let package = crate::create_backup_package(&conn, "test").unwrap();
    let restored = db();
    let report = crate::import_backup(&restored, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let saved = crate::get_history_detail(&restored, &plan.inserts[0].id).unwrap();
    assert_eq!(saved.attempt, plan.inserts[0]);
    assert_eq!(preview_history(&restored, LEGACY).unwrap().counts.duplicate, 1);
}

#[test]
fn legacy_listening_wrappers_share_one_attempt_and_keep_the_original_score() {
    let conn = db();
    let plan = plan_for(&conn, LEGACY, true).unwrap();
    assert_eq!(plan.preview.counts.history_only, 1);
    let id = &plan.inserts[0].id;
    assert!(id.starts_with("atlas-listening:"));
    commit_history(&conn, LEGACY, &plan.preview.plan_id).unwrap();
    let saved = crate::get_history_detail(&conn, id).unwrap().attempt;
    assert_eq!(saved.asset_id, None);
    assert_eq!(saved.duration_ms, 600000);
    assert_eq!(saved.score_value, Some(0.7));
    assert_eq!(saved.answers.len(), 10);
    assert_eq!(
        saved.submitted_at.as_deref(),
        Some("2024-09-30T09:25:00.000Z")
    );
    let rows = &serde_json::from_str::<Value>(LEGACY).unwrap()["data"]["practice_records"];
    for body in [
        rows.clone(),
        json!({"records":rows}),
        json!({"practiceRecords":rows}),
        json!({"practice_records":rows}),
        json!({"data":{"practiceRecords":{"data":rows}}}),
        json!({"exam_system_practice_records":{"data":rows}}),
        json!({"data":{"exam_system_practice_records":{"data":rows}}}),
    ] {
        assert_eq!(
            preview_history(&conn, &body.to_string())
                .unwrap()
                .counts
                .duplicate,
            1
        );
    }
}

#[test]
fn wrapped_v2_validates_before_import_and_deduplicates_against_the_reading_entry() {
    let conn = db();
    let data = serde_json::from_str::<Value>(FIXTURE).unwrap();
    let mut backup = json!({"version":2,"data":data,"checksum":data["checksum"]});
    let raw = backup.to_string();
    let plan = preview_history(&conn, &raw).unwrap();
    assert_eq!(
        commit_history(&conn, &raw, &plan.plan_id).unwrap().imported,
        2
    );
    assert_eq!(preview(&conn, FIXTURE).unwrap().counts.duplicate, 2);
    backup["checksum"] = json!("bad");
    assert!(preview_history(&conn, &backup.to_string()).is_err());
    assert!(preview_history(&conn, &raw.replace("合成错答 😀", "broken")).is_err());
}

#[test]
fn passage_records_personal_and_recovery_imports_respect_repair_fences() {
    let conn = db();
    let row = json!({"recordId":"a","type":"submitted","submittedAt":"2024-09-30T09:25:00Z",
        "passageIds":["unknown"],"elapsedSeconds":9,"score":{"correct":0,"total":1},
        "questionOutcomes":[{"questionNumber":1,"status":"incorrect"}]});
    let student = json!({"schemaVersion":"zyz-reading-student-records.v1","records":[row]});
    let mut removed = row.clone();
    removed["recordId"] = json!("b");
    let backup = json!({"schemaVersion":"zyz-reading-personal-backup.v1",
        "recordSchemaVersion":student["schemaVersion"],"records":[row,removed],
        "attemptSnapshotSchemaVersion":"zyz-reading-private-attempt-snapshot.v1","attemptSnapshots":[],
        "repairFences":{"schemaVersion":"passage-repair-fences.v1","attemptSessionIds":[],"recordIds":["b"]}});
    let transfer = json!({"schemaVersion":"passage-recovery-transfer.v1","backup":backup});
    let container = json!({"schemaVersion":"passage-self-contained-backup.v1","learning":transfer});
    for body in [student, backup, transfer, container] {
        let plan = plan_for(&conn, &body.to_string(), true).unwrap();
        assert_eq!(plan.inserts.len(), 1);
        assert_eq!(plan.inserts[0].score_value, Some(0.));
        assert_eq!(plan.inserts[0].duration_ms, 9000);
        assert_eq!(plan.inserts[0].answers.len(), 1);
    }
}

#[test]
fn second_insert_failure_rolls_back_all_history() {
    let conn = db();
    let raw=json!([{"recordId":"one","examType":"reading","date":"2024-01-01","answers":{"1":"A"}},
        {"sessionId":"two","type":"listening","date":"2024-01-01","realData":{"answerMap":{"2":"B"}}}]).to_string();
    let plan = preview_history(&conn, &raw).unwrap();
    assert_eq!(plan.counts.ready, 2);
    conn.execute_batch(
        "CREATE TRIGGER fail_second BEFORE INSERT ON attempts
        WHEN EXISTS(SELECT 1 FROM attempts) BEGIN SELECT RAISE(ABORT, 'test'); END;",
    )
    .unwrap();
    assert!(commit_history(&conn, &raw, &plan.plan_id).is_err());
    assert_eq!(preview_history(&conn, &raw).unwrap().counts.ready, 2);
}

// Synthetic self-contained backup from Atlas appDataV2.test.js.
#[test]
fn passage_mock_uses_verified_slots_and_the_latest_annotations() {
    let conn = db();
    let raw = include_str!("../fixtures/atlas-passage.synthetic.json");
    let plan = plan_for(&conn, raw, true).unwrap();
    assert_eq!(plan.preview.counts.history_only, 3);
    assert_eq!(plan.preview.counts.skipped, 2);
    assert_eq!(
        commit_history(&conn, raw, &plan.preview.plan_id)
            .unwrap()
            .imported,
        3
    );
    assert_eq!(preview_history(&conn, raw).unwrap().counts.duplicate, 3);
    let find = |score| {
        plan.inserts
            .iter()
            .find(|a| a.score_value == Some(score))
            .unwrap()
    };
    assert_eq!(find(0.).question_count, Some(13));
    assert!(find(0.25).content_text.as_ref().unwrap().contains("blue"));
    let ocean = find(1.);
    assert_eq!(ocean.answers[0].answer, "red");
    assert!(ocean.answers[0].marked);
    let notes = ocean.content_text.as_ref().unwrap();
    assert!(notes.contains("updated note") && notes.contains("ocean"));
    assert!(!notes.contains("previous note"));
}
