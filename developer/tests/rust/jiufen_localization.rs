use super::*;

#[test]
fn completed_provider_attempt_is_atomic_and_keeps_grade_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let conn = ielts_db::open_and_migrate(temp.path().join("test.db")).unwrap();
    let converted =
        crate::jiufen::convert::convert(crate::jiufen::EXAM, crate::jiufen::REVIEW).unwrap();
    let mut attempt = converted.attempt;
    let id = "jiufen-native-transaction-fixture";
    attempt.asset_id = Some(id.into());
    let mut payload = converted.payload;
    payload["examId"] = json!(id);
    payload["reviewExplanations"] = json!({"questionExplanations":[{"items":[{"questionId":"q1","text":"verified official explanation"}]}]});
    let asset: ielts_domain::PracticeAssetV2 = serde_json::from_value(json!({
        "schemaVersion":2,"id":id,"activity":"reading","sourceKind":"imported",
        "title":"fixture","fingerprint":"submitted-revision","pdfOnly":false,
        "metadata":{"remoteProvider":"jiufen"}
    }))
    .unwrap();
    ielts_db::upsert_practice_asset(&conn, &asset).unwrap();
    assert!(ielts_db::persist_completed_attempt(&conn, &attempt, &asset.fingerprint).is_err());
    {
        let tx = conn.unchecked_transaction().unwrap();
        ielts_db::persist_completed_attempt(&tx, &attempt, &asset.fingerprint).unwrap();
        tx.rollback().unwrap();
    }
    let count: i64 = conn
        .query_row("SELECT count(*) FROM attempts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
    for _ in 0..2 {
        let tx = conn.unchecked_transaction().unwrap();
        ielts_db::persist_completed_attempt(&tx, &attempt, &asset.fingerprint).unwrap();
        tx.commit().unwrap();
    }
    assert_eq!(
        conn.query_row("SELECT count(*) FROM learning_events", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        attempt.answers.len() + 1
    );
    let thread = ielts_db::ensure_coach_thread(
        &conn,
        &ielts_db::EnsureCoachThreadCommand {
            thread_id: None,
            attempt_id: Some(attempt.id.clone()),
            asset_id: Some(id.into()),
            kind: "chat".into(),
        },
    )
    .unwrap();
    let context = ielts_db::resolve_provider_coach_context(
        &conn,
        &thread.id,
        None,
        &payload,
        &asset.fingerprint,
    )
    .unwrap();
    assert!(context.evidence["result"]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| !a["correctAnswer"].is_null()));
    assert!(ielts_db::resolve_provider_coach_context(
        &conn,
        &thread.id,
        Some(&json!({"sessionId":"other"})),
        &payload,
        &asset.fingerprint
    )
    .is_err());
    assert!(ielts_db::resolve_provider_coach_context(
        &conn,
        &thread.id,
        None,
        &payload,
        "different-revision"
    )
    .is_err());
    payload["answerKey"] = json!({});
    assert!(ielts_db::resolve_provider_coach_context(
        &conn,
        &thread.id,
        None,
        &payload,
        &asset.fingerprint
    )
    .is_err());
}
