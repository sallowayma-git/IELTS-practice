#[test]
fn chart_facts_round_trip_through_upsert_import_and_queries() {
    use ielts_db::{get_writing_topic, import_writing_topics};
    use ielts_domain::dto::ImportWritingTopicsCommand;

    let db = open_db();
    let conn = &db.conn;
    let facts = "Unit: % of households.\nCar ownership: 55% in 2000, 68% in 2020.";
    let mut topic = command("chart-upsert");
    topic.task_type = WritingTaskType::Task1;
    topic.chart_facts = Some(format!(" {facts} "));
    let saved = upsert_writing_topic(conn, &topic).unwrap();
    assert_eq!(saved.chart_facts.as_deref(), Some(facts));

    let mut imported = topic.clone();
    imported.id = Some("chart-import".into());
    imported.chart_facts = Some("Revenue in 2020: $20 million.".into());
    let report = import_writing_topics(
        conn,
        &ImportWritingTopicsCommand {
            topics: vec![imported.clone()],
        },
    )
    .unwrap();
    assert_eq!(report.created, 1);
    assert_eq!(
        get_writing_topic(conn, "chart-import")
            .unwrap()
            .unwrap()
            .chart_facts,
        imported.chart_facts
    );
    let listed = list_all(conn).items;
    assert_eq!(
        listed
            .iter()
            .find(|row| row.id == "chart-upsert")
            .unwrap()
            .chart_facts
            .as_deref(),
        Some(facts)
    );
    assert_eq!(
        listed
            .iter()
            .find(|row| row.id == "chart-import")
            .unwrap()
            .chart_facts,
        imported.chart_facts
    );

    topic.chart_facts = Some("   ".into());
    assert_eq!(
        upsert_writing_topic(conn, &topic).unwrap().chart_facts,
        None
    );

    topic.chart_facts = Some("é".repeat(2_000));
    assert_eq!(
        upsert_writing_topic(conn, &topic).unwrap().chart_facts,
        topic.chart_facts
    );
    topic.chart_facts.as_mut().unwrap().push('é');
    let error = upsert_writing_topic(conn, &topic).unwrap_err();
    assert!(error.to_string().contains("2000"));
    let mut untouched = imported;
    untouched.id = Some("chart-import-atomicity".into());
    let error = import_writing_topics(
        conn,
        &ImportWritingTopicsCommand {
            topics: vec![untouched, topic],
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("2000"));
    assert!(get_writing_topic(conn, "chart-import-atomicity")
        .unwrap()
        .is_none());
}

#[test]
fn linked_chart_facts_freeze_at_submit_and_survive_topic_edits_and_retries() {
    use ielts_db::{
        get_writing_draft, prepare_evaluation, save_writing_draft, submit_writing_attempt,
        StartEvaluationCommand,
    };
    use ielts_domain::domain::AttemptMode;
    use ielts_domain::dto::{SaveDraftCommand, SubmitAttemptCommand};

    let db = open_db();
    let conn = &db.conn;
    let mut topic = command("chart-bank");
    topic.task_type = WritingTaskType::Task1;
    topic.image_path = Some("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+j2ioAAAAASUVORK5CYII=".into());

    for (attempt_id, original_facts) in [
        ("bank-with-facts", Some("Cars: 20%.")),
        ("bank-no-facts", None),
    ] {
        topic.chart_facts = original_facts.map(str::to_owned);
        upsert_writing_topic(conn, &topic).unwrap();
        save_writing_draft(
            conn,
            &SaveDraftCommand {
                duration_ms: None,
                attempt_id: attempt_id.into(),
                activity: Activity::Writing,
                mode: AttemptMode::Bank,
                asset_id: topic.id.clone(),
                content_text: Some("The chart presents the share of cars.".into()),
                prompt_snapshot: Some("Summarise the chart.".into()),
                chart_facts: Some("The submitted draft cannot override linked facts.".into()),
                task_type: Some(WritingTaskType::Task1),
                idempotency_key: format!("draft-{attempt_id}"),
            },
        )
        .unwrap();
        submit_writing_attempt(
            conn,
            &SubmitAttemptCommand {
                attempt_id: attempt_id.into(),
                idempotency_key: format!("submit-{attempt_id}"),
            },
        )
        .unwrap();
        topic.chart_facts = Some("Cars: 70%.".into());
        upsert_writing_topic(conn, &topic).unwrap();
        let mut start = StartEvaluationCommand {
            attempt_id: attempt_id.into(),
            idempotency_key: format!("start-{attempt_id}"),
            task_type: Some("task1".into()),
            retry_of: None,
        };
        let prepared = prepare_evaluation(conn, &start, "fake", "fake").unwrap();
        assert_eq!(prepared.chart_facts.as_deref(), original_facts);
        start.retry_of = Some(prepared.evaluation_id);
        start.idempotency_key = format!("retry-{attempt_id}");
        let retry = prepare_evaluation(conn, &start, "fake", "fake").unwrap();
        assert_eq!(retry.chart_facts.as_deref(), original_facts);
        let detail = ielts_db::get_history_detail(conn, attempt_id).unwrap();
        assert_eq!(detail.chart_facts.as_deref(), original_facts);
        assert_eq!(detail.chart_image.as_deref(), topic.image_path.as_deref());
        assert_eq!(
            get_writing_draft(conn, attempt_id)
                .unwrap()
                .unwrap()
                .chart_facts
                .as_deref(),
            original_facts
        );
    }
}

#[test]
fn custom_chart_facts_survive_draft_and_direct_evaluation_start() {
    use ielts_db::{
        get_writing_draft, prepare_evaluation, save_writing_draft, StartEvaluationCommand,
    };
    use ielts_domain::domain::AttemptMode;
    use ielts_domain::dto::SaveDraftCommand;

    let db = open_db();
    let conn = &db.conn;
    let mut draft = SaveDraftCommand {
        duration_ms: None,
        attempt_id: "custom-chart".into(),
        activity: Activity::Writing,
        mode: AttemptMode::Freeform,
        asset_id: None,
        content_text: Some("The chart presents the share of cars.".into()),
        prompt_snapshot: Some("Summarise the chart.".into()),
        chart_facts: Some("Cars: 20%.".into()),
        task_type: Some(WritingTaskType::Task1),
        idempotency_key: "draft-custom-chart".into(),
    };
    save_writing_draft(conn, &draft).unwrap();
    let saved = get_writing_draft(conn, &draft.attempt_id).unwrap().unwrap();
    assert_eq!(saved.chart_facts.as_deref(), Some("Cars: 20%."));

    draft.chart_facts = Some("a".repeat(2_001));
    assert!(save_writing_draft(conn, &draft)
        .unwrap_err()
        .to_string()
        .contains("2000"));

    let prepared = prepare_evaluation(
        conn,
        &StartEvaluationCommand {
            attempt_id: draft.attempt_id,
            idempotency_key: "start-custom-chart".into(),
            task_type: Some("task1".into()),
            retry_of: None,
        },
        "fake",
        "fake",
    )
    .unwrap();
    assert_eq!(prepared.chart_facts.as_deref(), Some("Cars: 20%."));
}
