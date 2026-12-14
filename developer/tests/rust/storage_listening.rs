#[test]
#[ignore = "long-running storage audit"]
fn storage_listening_scale() {
    let (_dir, c, _pack, sha) = seeded();
    let mut legacy = 0;
    for i in 0..5000 {
        let cmd = ListeningSubmitCommand {
            attempt_id: format!("listen-{i:05}"),
            asset_id: "l1-test".into(),
            asset_revision: Some(2),
            asset_fingerprint: Some(sha.clone()),
            answers: json!({"q1":"waterproof","q4":["A","C"]}),
            marked_questions: vec![],
            question_timeline: timeline(),
            duration_ms: Some(600000),
            title_snapshot: None,
            idempotency_key: format!("key-{i:05}"),
        };
        let mut result = submit_listening_attempt(&c, &cmd).unwrap();
        legacy += serde_json::to_vec(&result).unwrap().len();
        result.idempotent_replay = true;
        assert_eq!(
            json!(result),
            json!(submit_listening_attempt(&c, &cmd).unwrap())
        );
    }
    let compact: i64 = c
        .query_row(
            "SELECT sum(length(response_json)) FROM attempt_idempotency",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!(
        "LISTENING n=5000 legacy={legacy} compact={compact} db={}",
        c.query_row(
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap()
    );
    assert!(compact < legacy as i64);
}
