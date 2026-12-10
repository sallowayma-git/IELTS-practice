#[test]
fn writing_progress_is_replayable_before_completion_and_stops_on_cancel() {
    let (dir, conn) = open_db();
    let observer = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    save_writing_draft(
        &conn,
        &draft_cmd("live", &"Writing report. ".repeat(30), "draft-live"),
    )
    .unwrap();
    let prepared = prepare_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: "live".into(),
            task_type: Some("task2".into()),
            idempotency_key: "eval-live".into(),
            retry_of: None,
        },
        "test",
        "model",
    )
    .unwrap();
    let id = &prepared.evaluation_id;
    let mut snapshot = ielts_db::EvaluationProgress {
        completed: 0,
        total: 7,
        activity: ielts_db::EvaluationActivity::Waiting,
        received: None,
        review_completed: None,
        review_total: None,
    };
    let started =
        ielts_db::record_evaluation_progress(&conn, id, EvaluationStage::Scoring, &snapshot)
            .unwrap()
            .unwrap();
    let evaluation = load_evaluation_for_attempt(&observer, "live")
        .unwrap()
        .unwrap();
    assert_eq!(evaluation.status, EvaluationStatus::Running);
    assert_eq!(evaluation.stage, EvaluationStage::Scoring);

    snapshot.activity = ielts_db::EvaluationActivity::Receiving;
    snapshot.received = Some(1);
    let streamed =
        ielts_db::record_evaluation_progress(&conn, id, EvaluationStage::Scoring, &snapshot)
            .unwrap()
            .unwrap();
    let replay = list_events(&observer, id, started.sequence).unwrap();
    assert_eq!(replay.len(), 1);
    assert_eq!(replay[0].sequence, streamed.sequence);
    assert_eq!(
        replay[0].payload,
        serde_json::json!({
            "activity": "receiving", "received": 1, "completed": 0, "total": 7,
        })
    );

    assert!(request_cancel(&observer, id).unwrap());
    assert!(
        ielts_db::record_evaluation_progress(&conn, id, EvaluationStage::Reviewing, &snapshot,)
            .unwrap()
            .is_none()
    );
    let after_cancel = list_events(&observer, id, streamed.sequence).unwrap();
    assert_eq!(after_cancel.len(), 1);
    assert_eq!(after_cancel[0].event_type, "cancelled");
}

#[test]
fn writing_finish_keeps_partial_review_without_replaying_stages() {
    let (_dir, conn) = open_db();
    let essay = "Writing report. ".repeat(30);
    save_writing_draft(&conn, &draft_cmd("partial", &essay, "draft-partial")).unwrap();
    let prepared = prepare_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: "partial".into(),
            task_type: Some("task2".into()),
            idempotency_key: "eval-partial".into(),
            retry_of: None,
        },
        "test",
        "model",
    )
    .unwrap();
    let id = &prepared.evaluation_id;
    let snapshot = ielts_db::EvaluationProgress {
        completed: 6,
        total: 7,
        activity: ielts_db::EvaluationActivity::Working,
        received: None,
        review_completed: Some(2),
        review_total: Some(2),
    };
    let live =
        ielts_db::record_evaluation_progress(&conn, id, EvaluationStage::Finalizing, &snapshot)
            .unwrap()
            .unwrap();
    let provider = DeterministicProvider;
    let score = provider
        .score(&essay, None, Some(WritingTaskType::Task2))
        .unwrap();
    let feedback = provider.review(&essay, &score).unwrap();
    let expected = feedback.clone();
    let result = finish_evaluation(
        &conn,
        &prepared,
        Ok(score),
        None,
        Some(feedback),
        Some(ielts_db::WritingReviewFailure {
            error: ProviderError {
                message: "batch failed".into(),
                retryable: true,
                recovery: None,
            },
            missing: vec!["annotations_partial".into()],
        }),
        None,
    )
    .unwrap();
    assert_eq!(result.evaluation.status, EvaluationStatus::Degraded);
    assert_eq!(
        serde_json::to_value(result.evaluation.feedback).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert_eq!(
        result.evaluation.degradation.unwrap().missing,
        vec!["annotations_partial"]
    );
    let types: Vec<_> = result
        .events
        .iter()
        .map(|event| event.event_type.as_str())
        .collect();
    assert_eq!(types, ["score", "review", "degraded", "completed"]);
    assert!(result
        .events
        .iter()
        .all(|event| event.sequence > live.sequence));
}
