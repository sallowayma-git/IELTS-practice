fn model_score(
    conn: &rusqlite::Connection,
    request: &StartEvaluationCommand,
    overall: f64,
) -> ielts_db::EvaluationRunResult {
    let prepared = prepare_evaluation(conn, request, "openai-compatible", "fixture-model").unwrap();
    let score = WritingScoreV4 {
        overall, task_response: 6.0, coherence: 7.0, lexical: 5.5, grammar: 7.0,
    };
    finish_evaluation(conn, &prepared, Ok(score), None, Some(Default::default()), None, None).unwrap()
}

#[test]
fn offline_essays_are_practice_but_not_band_evidence_even_after_a_retry() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("offline.db"))).unwrap();
    migrate(&mut conn).unwrap();
    let request = |id: &str, key: &str, retry_of: Option<String>| StartEvaluationCommand {
        attempt_id: id.into(),
        idempotency_key: key.into(),
        task_type: Some("task2".into()),
        retry_of,
    };
    for id in ["offline-a", "offline-b", "model"] {
        let draft = SaveDraftCommand {
            duration_ms: None,
            attempt_id: id.into(),
            activity: Activity::Writing,
            mode: AttemptMode::Bank,
            asset_id: None,
            content_text: Some("word ".repeat(55)),
            prompt_snapshot: Some("Discuss both views.".into()),
            chart_facts: None,
            task_type: Some(WritingTaskType::Task2),
            idempotency_key: format!("draft-{id}"),
        };
        save_writing_draft(&conn, &draft).unwrap();
    }
    let first = start_evaluation(&conn, &request("offline-a", "first", None), &DeterministicProvider).unwrap();
    start_evaluation(&conn, &request("offline-b", "second", None), &DeterministicProvider).unwrap();
    // A synced evaluation can lack provider columns, while a legacy event can
    // have its provider only on the evaluation row. Keep both identifiable.
    conn.execute("UPDATE writing_evaluations SET provider_id=NULL, model=NULL WHERE attempt_id='offline-a'", []).unwrap();
    conn.execute(
        "UPDATE learning_events SET payload_json=json_remove(payload_json, '$.providerId', '$.model')
         WHERE attempt_id='offline-b' AND event_type='writing_evaluation_completed'", [],
    ).unwrap();
    let now = Utc::now();
    let (start, end) = (now - Duration::days(1), now + Duration::days(1));
    let offset = FixedOffset::east_opt(0).unwrap();
    let report = || build_weekly_report(
        &conn, "local", &ielts_db::WeeklyWindow::new("mixed", start, end), offset,
        ielts_domain::WeeklyReportState::Live, now,
    ).unwrap();
    let offline = report();
    assert_eq!(offline.facts["volume.writing"].value, 2);
    assert_eq!(offline.facts["volume.offlineEstimates"].value, 2);
    assert!(!offline.facts.contains_key("writing.average"));
    assert!(!offline.blocks.iter().any(|block| block.id == "writing_bands"));
    let pack = weekly_pack(&conn, "local", start, end).unwrap();
    assert_eq!(pack.observation_count, 0);
    assert_eq!(weekly_observation_count(&conn, "local", start, end).unwrap(), 0);
    assert!(pack.evidence_ids().is_empty());
    assert_eq!(pack.header["writing"]["attempts"], 2);
    assert_eq!(pack.header["writing"]["scoredEssays"], 0);
    let offline_ids = week_facts(&conn, "local", start, end, offset).unwrap().writing;
    assert_eq!(offline_ids.len(), 2);
    assert!(offline_ids.iter().all(|w| w.is_estimate && w.band == 8.0 && w.criteria.len() == 4));
    let projected: i64 = conn.query_row(
        "SELECT count(*) FROM learner_observations
         WHERE observation_type IN ('writing.evaluation.overall_band','writing.evaluation.criterion_score')
           AND confidence=0 AND evidence_strength=0
           AND json_extract(payload_json, '$.providerId')='deterministic'
           AND json_extract(payload_json, '$.isEstimate')=1", [], |row| row.get(0),
    ).unwrap();
    assert_eq!(projected, 10);

    model_score(&conn, &request("model", "third", None), 6.0);
    for (expected, average) in [(1usize, 6.0), (2, 6.5)] {
        if expected == 2 {
            model_score(&conn, &request("offline-a", "retry", Some(first.session.evaluation_id.clone())), 7.0);
        }
        let current = report();
        assert_eq!(current.facts["volume.writing"].value, 3);
        assert_eq!(current.facts["volume.offlineEstimates"].value, 3 - expected);
        assert_eq!(current.facts["writing.count"].value, expected);
        assert_eq!(current.facts["writing.average"].value, average);
        let bands = &current.blocks.iter().find(|b| b.id == "writing_bands").unwrap().data;
        assert_eq!(bands["weakest"]["criterion"], "lexical");
        assert_eq!(bands["essays"].as_array().unwrap().len(), expected);
        let pack = weekly_pack(&conn, "local", start, end).unwrap();
        assert_eq!(pack.header["writing"]["attempts"], 3);
        assert_eq!(pack.header["writing"]["scoredEssays"], expected);
        assert_eq!(pack.header["writing"]["offlineEstimates"], 3 - expected);
        assert_eq!(pack.header["writing"]["lowestCriteria"]["lexical"], expected);
        assert!(pack.header["writing"]["lowestCriteria"].get("grammar").is_none());
        assert_eq!(pack.observation_count, expected);
        assert_eq!(weekly_observation_count(&conn, "local", start, end).unwrap(), expected);
        assert_eq!(pack.lines.iter().filter(|line| line.kind == "writing").count(), expected);
        assert!(offline_ids.iter().all(|w| !pack.evidence_ids().contains(&w.obs_id)));
        assert!(ielts_db::learning_observations_verify(&conn).unwrap().consistent);
    }
}
