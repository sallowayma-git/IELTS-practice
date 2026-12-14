fn storage_payload(c: &rusqlite::Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn storage_unchanged_draft_does_not_write_and_clearing_removes_only_one_answer() {
    let (dir, c) = open_db();
    seed_asset(&c, &dir, "p1", "high");
    let mut cmd = draft_cmd("edit", "p1");
    cmd.answers = json!({"q1":"TRUE","q2":"B"});
    save_reading_draft(&c, &cmd).unwrap();
    let writes = c.total_changes();
    save_reading_draft(&c, &cmd).unwrap();
    assert_eq!(c.total_changes(), writes);
    c.execute_batch(
        "CREATE TEMP TRIGGER guard_q1 BEFORE DELETE ON attempt_answers WHEN old.question_id='q1'
        BEGIN SELECT RAISE(ABORT,'unchanged q1 deleted'); END;",
    )
    .unwrap();
    cmd.answers = json!({"q1":"TRUE"});
    save_reading_draft(&c, &cmd).unwrap();
    assert_eq!(
        storage_payload(&c, "SELECT count(*) FROM attempt_answers"),
        1
    );
}

fn storage_pool(n: usize) -> i64 {
    let (dir, c) = open_db();
    for i in 0..n {
        seed_asset(&c, &dir, &format!("p1-{i:04}"), "high");
    }
    let session = create_endless_session(
        &c,
        &CreateEndlessCommand {
            pool_policy: None,
            seed: Some("growth".into()),
            idempotency_key: None,
        },
    )
    .unwrap();
    let mut bytes_before = 0;
    let mut first = None;
    for (i, id) in session.pool.iter().enumerate() {
        let cmd = endless_submit_command(&session.id, id, &format!("key-{i:04}"));
        let result = submit_endless_passage(&c, &cmd).unwrap();
        bytes_before += serde_json::to_vec(&result).unwrap().len();
        if i == 0 {
            first = Some((cmd, result));
        }
    }
    let (cmd, mut original) = first.unwrap();
    original.submission.idempotent_replay = true;
    let retry = submit_endless_passage(&c, &cmd).unwrap();
    assert_eq!(json!(original), json!(retry));
    assert_eq!(storage_payload(&c, "SELECT count(*) FROM receipt_pools"), 1);
    let bytes = storage_payload(
        &c,
        "SELECT (SELECT sum(length(response_json)) FROM mode_idempotency)
        + (SELECT sum(length(pool_json)) FROM receipt_pools)",
    );
    println!("POOL n={n} legacy={bytes_before} compact={bytes}");
    assert!(bytes < bytes_before as i64);
    if n <= 10 {
        let package = ielts_db::create_backup_package(&c, "test").unwrap();
        let (_other, target) = open_db();
        let report = ielts_db::import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(
            json!(submit_endless_passage(&target, &cmd).unwrap()),
            json!(original)
        );
    }
    bytes
}
#[test]
fn storage_first_receipt_survives_pool_completion_and_restore() {
    storage_pool(4);
}
#[test]
#[ignore = "long-running storage audit"]
fn storage_pool_scale() {
    let mut previous = 0;
    for n in [100, 250, 500, 1000] {
        let bytes = storage_pool(n);
        if n >= 500 {
            assert!(bytes * 10 < previous * 22);
        }
        previous = bytes;
    }
}
#[test]
#[ignore = "long-running storage audit"]
fn storage_reading_scale() {
    let (dir, c) = open_db();
    seed_asset(&c, &dir, "p1", "high");
    let draft = draft_cmd("edit", "p1");
    save_reading_draft(&c, &draft).unwrap();
    let writes = c.total_changes();
    let mut timings = vec![];
    for _ in 0..10000 {
        let start = std::time::Instant::now();
        save_reading_draft(&c, &draft).unwrap();
        timings.push(start.elapsed().as_micros());
    }
    timings.sort_unstable();
    assert_eq!(writes, c.total_changes());
    println!("DRAFT n=10000 writes=0 p95_us={}", timings[9499]);
    let mut legacy = 0;
    for i in 0..10000 {
        let cmd: ReadingSubmitCommand = serde_json::from_value(json!({
            "attemptId":format!("read-{i:05}"),"assetId":"p1","answers":{"q1":"TRUE","q2":"B"},
            "idempotencyKey":format!("key-{i:05}")
        }))
        .unwrap();
        let result = submit_reading_attempt(&c, &cmd).unwrap();
        legacy += serde_json::to_vec(&result).unwrap().len();
    }
    let compact = storage_payload(
        &c,
        "SELECT sum(length(response_json)) FROM attempt_idempotency",
    );
    println!(
        "READING n=10000 legacy={legacy} compact={compact} db={}",
        storage_payload(
            &c,
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count"
        )
    );
    assert!(compact < legacy as i64);
}
#[test]
#[ignore = "long-running storage audit"]
fn storage_vocab_scale() {
    let (_dir, c) = open_db();
    let item = ielts_db::upsert_vocab(
        &c,
        &serde_json::from_value(json!({"id":"word","term":"abandon"})).unwrap(),
    )
    .unwrap();
    for _ in 0..100000 {
        let cmd = ielts_domain::dto::RecordVocabAnswerCommand {
            request_id: uuid::Uuid::new_v4().to_string(),
            item_id: item.id.clone(),
            list_id: None,
            session_id: Some("session-1".into()),
            recognition: 2,
            grade: 2,
            spelling_answer: Some("abandon".into()),
            spelling_misses: 0,
            skipped: false,
            cycle_type: Some("normal".into()),
            intra_cycles: 1,
            answered_at: None,
            is_final: false,
            intra_grades: None,
        };
        ielts_db::record_vocab_answer(&c, &cmd).unwrap();
        assert!(!ielts_db::record_vocab_answer(&c, &cmd).unwrap().scheduled);
    }
    assert_eq!(
        storage_payload(&c, "SELECT count(*) FROM vocabulary_answer_log"),
        100000
    );
    println!(
        "VOCAB n=100000 db={}",
        storage_payload(
            &c,
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count"
        )
    );
}
