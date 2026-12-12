use ielts_db::*;
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::PathBuf};

fn current() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/resource-pack/reading")
}

#[test]
fn active_suite_and_endless_keep_old_sources_until_finished() {
    let (dir, conn, ids) = old_install();
    let papers = ["p1-high-24", "p2-medium-213", "p3-low-166"];
    let mut fingerprints = std::collections::BTreeMap::new();
    for id in papers {
        fingerprints.insert(id, get_practice_asset(&conn, id).unwrap().fingerprint);
    }
    let suite = start_suite(
        &conn,
        &serde_json::from_value(json!({
            "flowMode":"simulation","selectionMode":"custom","idempotencyKey":"s",
            "sequence":papers.map(|id|json!({"assetId":id})),"fingerprints":fingerprints
        }))
        .unwrap(),
    )
    .unwrap();
    save_suite_passage_draft(&conn,&serde_json::from_value(json!({
        "suiteId":suite.session_id,"assetId":papers[0],"answers":{"q1":"FALSE"},"idempotencyKey":"sd"
    })).unwrap()).unwrap();
    let endless =
        create_endless_session(&conn, &serde_json::from_value(json!({})).unwrap()).unwrap();
    let active = endless.current_asset_id.unwrap();
    let original = get_practice_asset(&conn, &active).unwrap().fingerprint;
    save_endless_passage_draft(&conn,&serde_json::from_value(json!({
        "sessionId":endless.id,"assetId":active,"answers":{},"markedQuestions":["q1"],"idempotencyKey":"ed"
    })).unwrap()).unwrap();
    for id in ids {
        fs::remove_file(dir.path().join(format!("{id}.json"))).unwrap();
    }
    seed_builtin_reading_pack(&conn, &current()).unwrap();
    assert_eq!(
        load_verified_reading_payload(&conn, &active)
            .unwrap()
            .asset
            .fingerprint,
        original
    );
    assert_eq!(
        list_active_endless_sessions(&conn).unwrap()[0].id,
        endless.id
    );
    cancel_endless(&conn, &endless.id).unwrap();
    for id in papers {
        assert_eq!(
            load_verified_reading_payload(&conn, id)
                .unwrap()
                .asset
                .fingerprint,
            fingerprints[id]
        );
    }
    let finished = submit_suite_all(
        &conn,
        &SubmitSuiteCommand {
            suite_id: suite.session_id.clone(),
            idempotency_key: "grade".into(),
        },
    )
    .unwrap();
    assert_eq!(finished.aggregate.submitted_passages, 3);
    assert_eq!(finished.aggregate.correct, 1.0);
    seed_builtin_reading_pack(&conn, &current()).unwrap();
    let review = get_suite_review(&conn, &suite.session_id).unwrap();
    for p in review["passages"].as_array().unwrap() {
        assert_eq!(p["resourceAvailable"], true);
        assert_ne!(
            get_practice_asset(&conn, p["entry"]["assetId"].as_str().unwrap())
                .unwrap()
                .fingerprint,
            p["detail"]["submittedAssetFingerprint"]
        );
    }
    let redo = restart_suite(
        &conn,
        &RestartSuiteCommand {
            suite_id: suite.session_id,
            flow_mode: "simulation".into(),
            idempotency_key: "redo".into(),
        },
    );
    assert!(redo.unwrap_err().to_string().contains("原卷已更新"));
}

// Recreate the shipped 0.1 files, not an imported asset with a synthetic ID.
fn old_install() -> (tempfile::TempDir, Connection, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("upgrade.db"))).unwrap();
    migrate(&mut conn).unwrap();
    let mut archive = zip::ZipArchive::new(
        fs::File::open(current().join("../../generated/reading-0.1.zip")).unwrap(),
    )
    .unwrap();
    let mut entries = Vec::new();
    let mut ids = Vec::new();
    for i in 0..archive.len() {
        let mut raw = Vec::new();
        archive.by_index(i).unwrap().read_to_end(&mut raw).unwrap();
        let value: Value = serde_json::from_slice(&raw).unwrap();
        let id = value["examId"].as_str().unwrap();
        let file = format!("{id}.json");
        fs::write(dir.path().join(&file), &raw).unwrap();
        entries.push(
            json!({"examId":id, "file":file, "title":value["meta"]["title"],
            "category":value["meta"]["category"], "sha256":hex::encode(Sha256::digest(&raw))}),
        );
        ids.push(id.to_string());
    }
    fs::write(
        dir.path().join("manifest.json"),
        json!({"schemaVersion":1,
        "packId":"ielts-reading-builtin-v1","assetCount":entries.len(),"entries":entries})
        .to_string(),
    )
    .unwrap();
    seed_builtin_reading_pack(&conn, dir.path()).unwrap();
    (dir, conn, ids)
}

#[test]
fn old_history_and_mistakes_resolve_the_exact_scored_paper() {
    let (dir, conn, ids) = old_install();
    assert_eq!(ids.len(), 210);
    let id = "p3-low-166";
    let old = load_verified_reading_payload(&conn, id).unwrap();
    let result = submit_reading_attempt(
        &conn,
        &serde_json::from_value(json!({
            "attemptId":"graded","assetId":id,"answers":{"q1":"YES"},"idempotencyKey":"submit"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result.attempt.answers[0].is_correct, Some(false));
    mistake_book::save_entry(
        &conn,
        None,
        mistake_book::SaveMistakeEntry {
            attempt_id: "graded".into(),
            question_id: "q1".into(),
            reason_id: None,
            note: "定位错误".into(),
        },
    )
    .unwrap();
    seed_builtin_reading_pack(&conn, &current()).unwrap();
    for key in &ids {
        let original: Value =
            serde_json::from_slice(&fs::read(dir.path().join(format!("{key}.json"))).unwrap())
                .unwrap();
        let fp = fingerprint_payload(&original);
        let archive = load_reading_revision(&conn, key, Some(&fp)).unwrap();
        assert_eq!(archive.payload, original);
        assert_ne!(get_practice_asset(&conn, key).unwrap().fingerprint, fp);
    }
    let detail = get_history_detail(&conn, "graded").unwrap();
    assert_eq!(detail.attempt.correct_count, result.attempt.correct_count);
    let item = mistake_book::get(&conn, None)
        .unwrap()
        .occurrences
        .into_iter()
        .find(|m| m.attempt_id == "graded" && m.question_id == "q1")
        .unwrap();
    assert_eq!(item.note, "定位错误");
    let view =
        load_reading_revision_for_view(&conn, id, item.asset_fingerprint.as_deref()).unwrap();
    assert_eq!(view.payload["answerKey"]["q1"], "NO");
    assert_ne!(
        load_practice_asset_payload(&conn, id).unwrap().payload["answerKey"]["q1"],
        "NO"
    );
    assert!(load_reading_revision(&conn, id, Some("unknown")).is_err());
    assert!(load_reading_revision(&conn, "p1-high-24", Some(&old.asset.fingerprint)).is_err());
    let thread = ensure_coach_thread(
        &conn,
        &EnsureCoachThreadCommand {
            thread_id: None,
            attempt_id: Some("graded".into()),
            asset_id: None,
            kind: "practice".into(),
        },
    )
    .unwrap();
    let coach = resolve_reading_coach_context(&conn, &thread.id, None).unwrap();
    assert_eq!(
        coach.evidence["identity"]["assetFingerprint"],
        old.asset.fingerprint
    );
}

#[test]
fn overwritten_installer_restores_mark_only_draft_and_releases_it_after_grading() {
    let (dir, conn, _) = old_install();
    let id = "p3-low-166";
    let old = load_verified_reading_payload(&conn, id).unwrap();
    save_reading_draft(
        &conn,
        &serde_json::from_value(json!({
            "attemptId":"draft","assetId":id,"answers":{},"idempotencyKey":"save"
        }))
        .unwrap(),
    )
    .unwrap();
    for (attempt, scope, kind) in [
        (Some("draft"), "passage", "highlight"),
        (None, "note", "note"),
    ] {
        upsert_annotation(
            &conn,
            &serde_json::from_value(json!({"assetId":id,"attemptId":attempt,
            "scope":scope,"kind":kind,"anchor":{"text":"READING PASSAGE","occurrence":0},
            "noteText":"原笔记"}))
            .unwrap(),
        )
        .unwrap();
    }
    fs::copy(
        current().join(format!("payloads/{id}.json")),
        dir.path().join(format!("{id}.json")),
    )
    .unwrap();
    seed_builtin_reading_pack(&conn, &current()).unwrap();
    let draft = get_open_reading_draft_with_timer(&conn, id, None, None)
        .unwrap()
        .unwrap();
    assert!(!draft.asset_version_unavailable);
    assert_eq!(
        load_verified_reading_payload(&conn, id).unwrap().payload,
        old.payload
    );
    let result = submit_reading_attempt(
        &conn,
        &serde_json::from_value(json!({
            "attemptId":"draft","assetId":id,"assetFingerprint":old.asset.fingerprint,
            "answers":{"q1":"NO"},"idempotencyKey":"submit"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(result.attempt.answers[0].is_correct, Some(true));
    seed_builtin_reading_pack(&conn, &current()).unwrap();
    assert_ne!(
        get_practice_asset(&conn, id).unwrap().fingerprint,
        old.asset.fingerprint
    );
    assert_eq!(list_annotations(&conn, id, Some("draft")).unwrap().len(), 2);
}
