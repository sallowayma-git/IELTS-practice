use ielts_domain::dto::UpsertWritingTopicCommand;

#[test]
fn compose_cleanup_requires_the_saved_essay_and_chart_in_the_same_transaction() {
    use ielts_db::save_writing_draft_if_unchanged;

    let (_dir, conn) = open_db();
    let slot = "compose-compose-essay";
    let mut edit = draft_cmd(slot, "Original essay.", "compose-a");
    edit.mode = AttemptMode::Freeform;
    edit.task_type = Some(WritingTaskType::Task1);
    edit.chart_facts = Some("Rail | 30".into());
    let mut clear = edit.clone();
    clear.content_text = Some(String::new());
    clear.chart_facts = None;
    clear.prompt_snapshot = None;
    clear.idempotency_key = "clear-a".into();
    let cleanup = |expected| save_writing_draft_if_unchanged(&conn, &clear, false, Some(expected));

    let original = save_writing_draft(&conn, &edit).unwrap();
    edit.chart_facts = Some("Rail | 45".into());
    edit.idempotency_key = "chart-only".into();
    let changed_chart = save_writing_draft(&conn, &edit).unwrap();
    assert_eq!(original.updated_at, changed_chart.updated_at);
    assert!(cleanup(&original).is_err());
    assert_eq!(get_writing_draft(&conn, slot).unwrap().unwrap(), changed_chart);

    edit.content_text = Some("Original essay. New sentence.".into());
    edit.idempotency_key = "compose-b".into();
    let changed_text = save_writing_draft(&conn, &edit).unwrap();
    assert!(cleanup(&changed_chart).is_err());
    assert_eq!(get_writing_draft(&conn, slot).unwrap().unwrap(), changed_text);
    assert!(cleanup(&changed_text).unwrap().content_text.is_empty());
}

const CHART_A: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aZ1sAAAAASUVORK5CYII=";
const CHART_B: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

fn chart_topic(id: &str, image_path: &str, chart_facts: Option<&str>) -> UpsertWritingTopicCommand {
    UpsertWritingTopicCommand {
        id: Some(id.into()),
        task_type: WritingTaskType::Task1,
        category: "Economy".into(),
        difficulty: 2,
        title_json: "The chart shows the share of trips completed by rail.".into(),
        image_path: Some(image_path.into()),
        chart_facts: chart_facts.map(str::to_owned),
        is_official: Some(false),
    }
}

fn open_chart_draft(conn: &rusqlite::Connection, attempt: &str, topic: &str) {
    let mut cmd = draft_cmd(
        attempt,
        "Rail accounted for the largest transport share.",
        attempt,
    );
    cmd.asset_id = Some(topic.into());
    cmd.task_type = Some(WritingTaskType::Task1);
    save_writing_draft(conn, &cmd).unwrap();
}

#[test]
fn historical_chart_stays_paired_after_topic_edit_and_delete() {
    let (_dir, conn) = open_db();
    let topic = "history-chart";
    let attempt = "chart-attempt";
    let facts_a = "Line graph:
Rail | 30";
    let facts_b = "Line graph:
Rail | 45";
    ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_A, Some(facts_a))).unwrap();
    open_chart_draft(&conn, attempt, topic);
    let submit = SubmitAttemptCommand {
        attempt_id: attempt.into(),
        idempotency_key: "chart-submit".into(),
    };
    submit_writing_attempt(&conn, &submit).unwrap();

    ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_B, Some(facts_b))).unwrap();
    submit_writing_attempt(&conn, &submit).unwrap();
    let prepared = prepare_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: attempt.into(),
            idempotency_key: "chart-evaluate".into(),
            task_type: Some("task1".into()),
            retry_of: None,
        },
        "deterministic",
        "local-v1",
    )
    .unwrap();
    assert_eq!(prepared.chart_facts.as_deref(), Some(facts_a));

    let detail = get_history_detail(&conn, attempt).unwrap();
    assert_eq!(detail.chart_facts.as_deref(), Some(facts_a));
    assert_eq!(detail.chart_image.as_deref(), Some(CHART_A));
    assert!(ielts_db::delete_writing_topic(&conn, topic).unwrap());
    let detail = get_history_detail(&conn, attempt).unwrap();
    assert_eq!(detail.chart_facts.as_deref(), Some(facts_a));
    assert_eq!(detail.chart_image.as_deref(), Some(CHART_A));

    let (_restore_dir, target) = open_db();
    let package = ielts_db::create_backup_package(&conn, "chart-snapshot").unwrap();
    assert!(
        ielts_db::import_backup(&target, &package, false)
            .unwrap()
            .ok
    );
    let restored = get_history_detail(&target, attempt).unwrap();
    assert_eq!(restored.chart_facts.as_deref(), Some(facts_a));
    assert_eq!(restored.chart_image.as_deref(), Some(CHART_A));
}

#[test]
fn chart_without_facts_is_frozen_on_direct_evaluation_start() {
    let (_dir, conn) = open_db();
    let topic = "chart-without-facts";
    let attempt = "chart-image-only";
    ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_A, None)).unwrap();
    open_chart_draft(&conn, attempt, topic);
    let prepared = prepare_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: attempt.into(),
            idempotency_key: "chart-image-only-eval".into(),
            task_type: Some("task1".into()),
            retry_of: None,
        },
        "deterministic",
        "local-v1",
    )
    .unwrap();
    assert_eq!(prepared.chart_facts, None);
    ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_B, Some("Rail | 45"))).unwrap();
    let detail = get_history_detail(&conn, attempt).unwrap();
    assert_eq!(detail.chart_facts, None);
    assert_eq!(detail.chart_image.as_deref(), Some(CHART_A));
}

fn submit_chart_for_clone(
    conn: &rusqlite::Connection,
    topic: &str,
    attempt: &str,
    facts: Option<&str>,
) -> String {
    let source = chart_topic(topic, CHART_A, facts);
    ielts_db::upsert_writing_topic(conn, &source).unwrap();
    let mut cmd = draft_cmd(attempt, "Rail accounted for 30% of journeys.", attempt);
    cmd.asset_id = Some(topic.into());
    cmd.task_type = Some(WritingTaskType::Task1);
    cmd.prompt_snapshot = Some(source.title_json.clone());
    save_writing_draft(conn, &cmd).unwrap();
    submit_writing_attempt(
        conn,
        &SubmitAttemptCommand {
            attempt_id: attempt.into(),
            idempotency_key: format!("{attempt}-submit"),
        },
    )
    .unwrap();
    source.title_json
}

fn clone_chart(conn: &rusqlite::Connection, source: &str, key: &str) -> ielts_db::WritingDraft {
    clone_writing_draft(
        conn,
        &CloneWritingDraftCommand {
            source_attempt_id: source.into(),
            idempotency_key: key.into(),
        },
    )
    .unwrap()
}

#[test]
fn cloned_chart_survives_topic_edit_and_essay_only_autosave() {
    let (_dir, conn) = open_db();
    let topic = "clone-chart";
    let original = "clone-chart-original";
    let original_prompt = submit_chart_for_clone(&conn, topic, original, Some("Rail | 30"));
    let mut edited = chart_topic(topic, CHART_B, Some("Rail | 45"));
    edited.title_json = "The table shows changes in city bus demand.".into();
    ielts_db::upsert_writing_topic(&conn, &edited).unwrap();

    let clone = clone_chart(&conn, original, "cloned-chart");
    let mut save = draft_cmd(
        &clone.attempt_id,
        "Rail represented 30% of journeys.",
        "clone-edits",
    );
    save.asset_id = clone.asset_id;
    save.prompt_snapshot = clone.prompt_snapshot;
    save.task_type = Some(WritingTaskType::Task1);
    for (key, body) in [
        ("clone-essay-first", "Rail represented 30% of journeys."),
        (
            "clone-essay-second",
            "Rail represented nearly a third of journeys.",
        ),
    ] {
        save.idempotency_key = key.into();
        save.content_text = Some(body.into());
        if key == "clone-essay-second" {
            save.prompt_snapshot = Some(editor_chart_prompt(topic, &original_prompt));
        }
        let saved = save_writing_draft(&conn, &save).unwrap();
        assert_eq!(saved.chart_facts.as_deref(), Some("Rail | 30"));
        assert_eq!(
            saved.prompt_snapshot.as_deref(),
            Some(original_prompt.as_str())
        );
        assert_eq!(
            get_history_detail(&conn, &clone.attempt_id)
                .unwrap()
                .chart_image
                .as_deref(),
            Some(CHART_A)
        );
    }
    submit_writing_attempt(
        &conn,
        &SubmitAttemptCommand {
            attempt_id: clone.attempt_id.clone(),
            idempotency_key: "submit-cloned-chart".into(),
        },
    )
    .unwrap();

    let history = get_history_detail(&conn, &clone.attempt_id).unwrap();
    assert_eq!(
        history.attempt.prompt_snapshot.as_deref(),
        Some(original_prompt.as_str())
    );
    assert_eq!(history.chart_facts.as_deref(), Some("Rail | 30"));
    assert_eq!(history.chart_image.as_deref(), Some(CHART_A));
}

#[test]
fn direct_clone_evaluation_preserves_source_with_or_without_facts_after_deletion() {
    for facts in [None, Some("Rail | 30")] {
        let (_dir, conn) = open_db();
        let topic = "deleted-clone-chart";
        let original = "deleted-clone-source";
        let original_prompt = submit_chart_for_clone(&conn, topic, original, facts);
        assert!(ielts_db::delete_writing_topic(&conn, topic).unwrap());

        let clone = clone_chart(&conn, original, "direct-chart-clone");
        let prepared = prepare_evaluation(
            &conn,
            &StartEvaluationCommand {
                attempt_id: clone.attempt_id.clone(),
                idempotency_key: "eval-cloned-chart".into(),
                task_type: Some("task1".into()),
                retry_of: None,
            },
            "deterministic",
            "local-v1",
        )
        .unwrap();
        assert_eq!(prepared.prompt.as_deref(), Some(original_prompt.as_str()));
        assert_eq!(prepared.chart_facts.as_deref(), facts);
        let history = get_history_detail(&conn, &clone.attempt_id).unwrap();
        assert_eq!(
            history.attempt.prompt_snapshot.as_deref(),
            Some(original_prompt.as_str())
        );
        assert_eq!(history.chart_facts.as_deref(), facts);
        assert_eq!(history.chart_image.as_deref(), Some(CHART_A));
    }
}

#[test]
fn cloned_draft_with_new_topic_prompt_captures_new_chart_on_submit() {
    let (_dir, conn) = open_db();
    let topic = "new-source-chart";
    let original = "new-source-original";
    submit_chart_for_clone(&conn, topic, original, None);
    let clone = clone_chart(&conn, original, "change-chart-source");

    let mut edited = chart_topic(topic, CHART_B, Some("Bus | 45"));
    edited.title_json = "The table shows city bus usage.".into();
    ielts_db::upsert_writing_topic(&conn, &edited).unwrap();

    let mut save = draft_cmd(
        &clone.attempt_id,
        "Bus travel accounted for 45%.",
        "chart-prompt-edit",
    );
    save.asset_id = clone.asset_id;
    save.prompt_snapshot = Some(edited.title_json.clone());
    save.task_type = Some(WritingTaskType::Task1);
    save_writing_draft(&conn, &save).unwrap();
    submit_writing_attempt(
        &conn,
        &SubmitAttemptCommand {
            attempt_id: clone.attempt_id.clone(),
            idempotency_key: "submit-new-chart-source".into(),
        },
    )
    .unwrap();

    let history = get_history_detail(&conn, &clone.attempt_id).unwrap();
    assert_eq!(
        history.attempt.prompt_snapshot.as_deref(),
        Some(edited.title_json.as_str())
    );
    assert_eq!(history.chart_facts.as_deref(), Some("Bus | 45"));
    assert_eq!(history.chart_image.as_deref(), Some(CHART_B));
    let replay = clone_chart(&conn, original, "change-chart-source");
    assert_eq!(replay.attempt_id, clone.attempt_id);
}

fn editor_chart_prompt(topic: &str, text: &str) -> String {
    serde_json::json!({
        "task_type": "task1",
        "topic_mode": "bank",
        "topic_id": topic,
        "topic_text": text,
        "category": "Economy",
    })
    .to_string()
}

#[test]
fn explicit_current_catalog_chart_works_before_or_after_an_autosave_with_same_prompt() {
    for autosave in [false, true] {
        let (_dir, conn) = open_db();
        let topic = "current-catalog-chart";
        let original = "original-catalog-chart";
        let prompt = submit_chart_for_clone(&conn, topic, original, Some("Rail | 30"));
        let clone = clone_chart(&conn, original, "current-catalog-clone");
        ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_B, Some("Rail | 45")))
            .unwrap();
        let mut save = draft_cmd(
            &clone.attempt_id,
            "Rail represented 45% of trips.",
            "write-current",
        );
        save.asset_id = clone.asset_id;
        save.task_type = Some(WritingTaskType::Task1);
        if autosave {
            save.prompt_snapshot = Some(editor_chart_prompt(topic, &prompt));
            ielts_db::save_writing_draft_with_chart_selection(&conn, &save, true).unwrap();
            save.idempotency_key = "write-after-autosave".into();
        }
        save.prompt_snapshot = Some(prompt.clone());
        ielts_db::save_writing_draft_with_chart_selection(&conn, &save, true).unwrap();
        submit_writing_attempt(
            &conn,
            &SubmitAttemptCommand {
                attempt_id: clone.attempt_id.clone(),
                idempotency_key: "submit-current-chart".into(),
            },
        )
        .unwrap();
        let history = get_history_detail(&conn, &clone.attempt_id).unwrap();
        assert_eq!(
            history.attempt.prompt_snapshot.as_deref(),
            Some(prompt.as_str())
        );
        assert_eq!(history.chart_facts.as_deref(), Some("Rail | 45"));
        assert_eq!(history.chart_image.as_deref(), Some(CHART_B));
    }
}

#[test]
fn invalid_chart_images_are_rejected_before_backup_restore() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use ielts_domain::dto::BackupSqlValue;
    use sha2::{Digest, Sha256};

    let (_dir, conn) = open_db();
    submit_chart_for_clone(&conn, "backup-invalid-chart", "backup-invalid-source", None);
    let package = ielts_db::create_backup_package(&conn, "invalid-chart-restore").unwrap();
    let (_target_dir, target) = open_db();
    save_writing_draft(
        &target,
        &draft_cmd("keep-existing", "Keep existing data.", "keep"),
    )
    .unwrap();

    let too_large = STANDARD.encode(vec![0; 5 * 1024 * 1024 + 1]);
    for invalid in [
        BackupSqlValue::Text("https://example.invalid/chart.png".into()),
        BackupSqlValue::Text("data:image/svg+xml;base64,AAAA".into()),
        BackupSqlValue::Text("data:image/png;base64,not_base64".into()),
        BackupSqlValue::Text(format!("data:image/png;base64,{too_large}")),
        BackupSqlValue::Blob(vec![0, 1, 2]),
    ] {
        let mut changed = package.clone();
        let attempts = changed
            .database
            .iter_mut()
            .find(|table| table.name == "attempts")
            .unwrap();
        let column = attempts
            .columns
            .iter()
            .position(|name| name == "chart_image_snapshot")
            .unwrap();
        attempts.rows[0][column] = invalid;
        changed.manifest.checksum_sha256.clear();
        changed.manifest.checksum_sha256 =
            hex::encode(Sha256::digest(serde_json::to_vec(&changed).unwrap()));

        let report = ielts_db::import_backup(&target, &changed, false).unwrap();
        assert!(!report.ok);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("chart_image_snapshot")),
            "{report:?}"
        );
        assert!(get_writing_draft(&target, "keep-existing")
            .unwrap()
            .is_some());
    }
}

#[test]
fn detached_clone_uses_edited_freeform_prompt_and_facts_without_old_image() {
    let (_dir, conn) = open_db();
    let original = "detached-catalog-original";
    submit_chart_for_clone(&conn, "detach-catalog-chart", original, Some("Rail | 30"));
    let clone = clone_chart(&conn, original, "detached-catalog-clone");
    let mut save = draft_cmd(
        &clone.attempt_id,
        "Buses represented 40% of trips.",
        "detached-draft",
    );
    save.mode = AttemptMode::Freeform;
    save.task_type = Some(WritingTaskType::Task1);
    save.prompt_snapshot = Some("Describe the changes in bus use.".into());
    save.chart_facts = Some("Bus | 40".into());
    ielts_db::save_writing_draft_with_chart_selection(&conn, &save, true).unwrap();
    submit_writing_attempt(
        &conn,
        &SubmitAttemptCommand {
            attempt_id: clone.attempt_id.clone(),
            idempotency_key: "submit-detached-draft".into(),
        },
    )
    .unwrap();
    let history = get_history_detail(&conn, &clone.attempt_id).unwrap();
    assert_eq!(history.attempt.asset_id, None);
    assert_eq!(history.attempt.prompt_snapshot, save.prompt_snapshot);
    assert_eq!(history.chart_facts, save.chart_facts);
    assert_eq!(history.chart_image, None);
}

#[test]
fn catalog_submission_rejects_stale_chart_revisions_and_can_reselect() {
    use ielts_db::{submit_writing_attempt_with_catalog_chart, DbError, ExpectedCatalogChart};
    let (_dir, conn) = open_db();
    let topic = "revision-check-topic";
    let attempt = "revision-check-attempt";
    let original = chart_topic(topic, CHART_A, Some("Rail | 30"));
    let shown = ielts_db::upsert_writing_topic(&conn, &original).unwrap();
    open_chart_draft(&conn, attempt, topic);

    let mut edited = original.clone();
    edited.image_path = Some(CHART_B.into());
    let chart_only = ielts_db::upsert_writing_topic(&conn, &edited).unwrap();
    assert_ne!(
        chart_only.updated_at, shown.updated_at,
        "an image-only edit must change the visible revision"
    );

    let submit = SubmitAttemptCommand {
        attempt_id: attempt.into(),
        idempotency_key: "revision-check-submit".into(),
    };
    let old = ExpectedCatalogChart {
        topic_id: topic.into(),
        updated_at: shown.updated_at,
    };
    assert!(matches!(
        submit_writing_attempt_with_catalog_chart(&conn, &submit, Some(&old)),
        Err(DbError::WritingTopicChanged)
    ));
    let draft = get_history_detail(&conn, attempt).unwrap();
    assert_eq!(draft.attempt.status, AttemptStatus::Draft);
    assert_eq!(draft.chart_image, None);
    assert_eq!(draft.chart_facts, None);

    edited.chart_facts = Some("Rail | 45".into());
    let facts_only = ielts_db::upsert_writing_topic(&conn, &edited).unwrap();
    assert_ne!(
        facts_only.updated_at, chart_only.updated_at,
        "a facts-only edit must change the visible revision"
    );
    let old = ExpectedCatalogChart {
        topic_id: topic.into(),
        updated_at: chart_only.updated_at,
    };
    assert!(matches!(
        submit_writing_attempt_with_catalog_chart(&conn, &submit, Some(&old)),
        Err(DbError::WritingTopicChanged)
    ));
    let latest = ExpectedCatalogChart {
        topic_id: topic.into(),
        updated_at: facts_only.updated_at,
    };
    submit_writing_attempt_with_catalog_chart(&conn, &submit, Some(&latest)).unwrap();
    let submitted = get_history_detail(&conn, attempt).unwrap();
    assert_eq!(submitted.attempt.status, AttemptStatus::Submitted);
    assert_eq!(submitted.chart_image.as_deref(), Some(CHART_B));
    assert_eq!(submitted.chart_facts.as_deref(), Some("Rail | 45"));
}

#[test]
fn expected_catalog_chart_rejects_deleted_or_mismatched_topic() {
    use ielts_db::{submit_writing_attempt_with_catalog_chart, DbError, ExpectedCatalogChart};
    let (_dir, conn) = open_db();
    let topic = "guarded-deleted-topic";
    let attempt = "guarded-deleted-attempt";
    let shown = ielts_db::upsert_writing_topic(&conn, &chart_topic(topic, CHART_A, None)).unwrap();
    open_chart_draft(&conn, attempt, topic);
    let submit = SubmitAttemptCommand {
        attempt_id: attempt.into(),
        idempotency_key: "guarded-delete-submit".into(),
    };
    let mismatched = ExpectedCatalogChart {
        topic_id: "different-topic".into(),
        updated_at: shown.updated_at.clone(),
    };
    assert!(matches!(
        submit_writing_attempt_with_catalog_chart(&conn, &submit, Some(&mismatched)),
        Err(DbError::WritingTopicChanged)
    ));
    ielts_db::delete_writing_topic(&conn, topic).unwrap();
    let deleted = ExpectedCatalogChart {
        topic_id: topic.into(),
        updated_at: shown.updated_at,
    };
    assert!(matches!(
        submit_writing_attempt_with_catalog_chart(&conn, &submit, Some(&deleted)),
        Err(DbError::WritingTopicChanged)
    ));
    assert_eq!(
        get_history_detail(&conn, attempt).unwrap().attempt.status,
        AttemptStatus::Draft
    );
}
