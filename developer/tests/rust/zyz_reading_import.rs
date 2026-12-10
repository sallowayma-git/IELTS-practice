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
