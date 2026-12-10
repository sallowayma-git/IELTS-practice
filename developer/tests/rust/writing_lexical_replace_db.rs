use ielts_db::{prepare_lexical_replacement, replace_lexical_for_attempt, LexicalPreparation};
use ielts_domain::dto::{LexicalSource, WritingLexicalV1};

fn empty_bank_lexical() -> WritingLexicalV1 {
    WritingLexicalV1 {
        synonyms: vec![],
        upgrades: vec![],
        topics: vec![],
        source: LexicalSource::BankOnly,
    }
}

fn complete_for_lexical_replace(
    conn: &rusqlite::Connection,
    attempt: &str,
) -> StartEvaluationCommand {
    let essay = "Rail use rose by 20 percent.";
    let mut draft = draft_cmd(attempt, essay, "seed-draft");
    draft.mode = AttemptMode::Freeform;
    draft.task_type = Some(WritingTaskType::Task1);
    draft.chart_facts = Some("Rail use rose by 20%.".into());
    save_writing_draft(conn, &draft).unwrap();
    submit_writing_attempt(
        conn,
        &SubmitAttemptCommand {
            attempt_id: attempt.into(),
            idempotency_key: "seed-submit".into(),
        },
    )
    .unwrap();
    let command = StartEvaluationCommand {
        attempt_id: attempt.into(),
        idempotency_key: "seed-evaluation".into(),
        task_type: Some("task1".into()),
        retry_of: None,
    };
    start_evaluation(conn, &command, &DeterministicProvider).unwrap();
    command
}

#[test]
fn lexical_replace_reads_old_attempt_without_draft_and_preserves_unrelated_result_fields() {
    use serde_json::{json, Value};
    let (_dir, conn) = open_db();
    let command = complete_for_lexical_replace(&conn, "lexical-old");
    ielts_db::with_delete_gate(&conn, || {
        conn.execute(
            "DELETE FROM writing_drafts WHERE attempt_id = ?1",
            [&command.attempt_id],
        )?;
        Ok(())
    })
    .unwrap();
    let (id, raw, prompt_version, rubric_version, completed_at): (
        String,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT id, result_json, prompt_version, rubric_version, completed_at
             FROM writing_evaluations WHERE attempt_id = ?1",
            [&command.attempt_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    let mut old: Value = serde_json::from_str(&raw).unwrap();
    old["schemaVersion"] = 4.into();
    old["status"] = "degraded".into();
    old["feedback"]["overall"] = "Legacy writing feedback.".into();
    old["unrelated"] = json!({"still": "retained"});
    old["degradation"] = json!({"stage": "reviewing", "reason": "both", "missing": ["lexical", "feedback"], "unknown": 7});
    conn.execute(
        "UPDATE writing_evaluations SET status = 'degraded', result_json = ?1,
         degradation_json = ?2 WHERE id = ?3",
        rusqlite::params![old.to_string(), old["degradation"].to_string(), id],
    )
    .unwrap();

    let LexicalPreparation::Pending(prepared) =
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap()
    else {
        panic!("legacy result needs lexical analysis");
    };
    assert_eq!(prepared.essay, "Rail use rose by 20 percent.");
    assert_eq!(prepared.prompt.as_deref(), Some("Discuss both views."));
    assert_eq!(
        prepared.chart_facts.as_deref(),
        Some("Rail use rose by 20%.")
    );
    assert_eq!(prepared.task_type, Some(WritingTaskType::Task1));
    let lexical = empty_bank_lexical();
    assert!(replace_lexical_for_attempt(&conn, &prepared, &lexical).unwrap());
    let (new_json, new_degradation, new_prompt, new_rubric, new_completed): (
        String,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT result_json, degradation_json, prompt_version, rubric_version, completed_at
             FROM writing_evaluations WHERE id = ?1",
            [&id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    old["lexical"] = serde_json::to_value(&lexical).unwrap();
    old["degradation"]["missing"] = json!(["feedback"]);
    assert_eq!(serde_json::from_str::<Value>(&new_json).unwrap(), old);
    assert_eq!(
        serde_json::from_str::<Value>(&new_degradation).unwrap(),
        old["degradation"]
    );
    assert_eq!(
        (new_prompt, new_rubric, new_completed),
        (prompt_version, rubric_version, completed_at)
    );
    assert!(matches!(
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap(),
        LexicalPreparation::Cached(cached) if cached == lexical
    ));
    assert!(matches!(
        prepare_lexical_replacement(&conn, &command.attempt_id, true).unwrap(),
        LexicalPreparation::Pending(_)
    ));
}

#[test]
fn lexical_replacement_rejects_a_changed_row_and_newer_queued_retry() {
    let (_dir, conn) = open_db();
    let mut command = complete_for_lexical_replace(&conn, "lexical-race");
    let latest = load_evaluation_for_attempt(&conn, &command.attempt_id)
        .unwrap()
        .unwrap();
    let LexicalPreparation::Pending(prepared) =
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap()
    else {
        panic!("initially uncached")
    };
    conn.execute(
        "UPDATE writing_evaluations SET result_json = json_set(result_json, '$.external', 1)
         WHERE id = ?1",
        [&latest.id],
    )
    .unwrap();
    assert!(!replace_lexical_for_attempt(&conn, &prepared, &empty_bank_lexical()).unwrap());

    let LexicalPreparation::Pending(prepared) =
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap()
    else {
        panic!("the concurrent edit did not generate lexical")
    };
    command.retry_of = Some(latest.id.clone());
    command.idempotency_key = "queued-lexical-retry".into();
    let retry = prepare_evaluation(&conn, &command, "fake", "fake").unwrap();
    assert_eq!(retry.handle.status, EvaluationStatus::Queued);
    assert!(prepare_lexical_replacement(&conn, &command.attempt_id, false).is_err());
    assert!(!replace_lexical_for_attempt(&conn, &prepared, &empty_bank_lexical()).unwrap());
}

#[test]
fn lexical_replacement_clears_only_lexical_degradation() {
    let (_dir, conn) = open_db();
    let command = complete_for_lexical_replace(&conn, "lexical-clear");
    let degradation = serde_json::json!({
        "stage": "finalizing", "reason": "Vocabulary unavailable", "missing": ["lexical"]
    })
    .to_string();
    conn.execute(
        "UPDATE writing_evaluations SET
            result_json = json_set(result_json, '$.degradation', json(?1)), degradation_json = ?1
         WHERE attempt_id = ?2",
        rusqlite::params![degradation, command.attempt_id],
    )
    .unwrap();
    let LexicalPreparation::Pending(prepared) =
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap()
    else {
        panic!("initially uncached")
    };
    assert!(replace_lexical_for_attempt(&conn, &prepared, &empty_bank_lexical()).unwrap());
    let updated = load_evaluation_for_attempt(&conn, &command.attempt_id)
        .unwrap()
        .unwrap();
    assert_eq!(updated.status, EvaluationStatus::Completed);
    assert!(updated.degradation.is_none());
    let degradation_json: Option<String> = conn
        .query_row(
            "SELECT degradation_json FROM writing_evaluations WHERE attempt_id = ?1",
            [&command.attempt_id],
            |row| row.get(0),
        )
        .unwrap();
    assert!(degradation_json.is_none());
}

#[test]
fn writing_history_reports_scoring_provider_after_offline_lexical_backfill() {
    let (_dir, conn) = open_db();
    let command = complete_for_lexical_replace(&conn, "history-score-provider");
    let detail = ielts_db::get_history_detail(&conn, &command.attempt_id).unwrap();
    assert_eq!(detail.evaluation_provider.as_deref(), Some("deterministic"));

    conn.execute(
        "UPDATE writing_evaluations SET provider_id = 'openai-compatible' WHERE attempt_id = ?1",
        [&command.attempt_id],
    )
    .unwrap();
    let LexicalPreparation::Pending(prepared) =
        prepare_lexical_replacement(&conn, &command.attempt_id, false).unwrap()
    else {
        panic!("initially uncached")
    };
    assert!(replace_lexical_for_attempt(&conn, &prepared, &empty_bank_lexical()).unwrap());

    let detail = ielts_db::get_history_detail(&conn, &command.attempt_id).unwrap();
    assert_eq!(
        detail.evaluation_provider.as_deref(),
        Some("openai-compatible")
    );
    assert_eq!(
        detail.evaluation.as_ref().unwrap().lexical.as_ref().unwrap().source,
        LexicalSource::BankOnly
    );
    let json = serde_json::to_value(detail).unwrap();
    assert_eq!(json["evaluationProvider"], "openai-compatible");
}

#[test]
fn lexical_guidance_is_stamped_only_for_model_made_results() {
    let (_dir, conn) = open_db();
    let command = complete_for_lexical_replace(&conn, "lexical-stamp");
    ielts_db::prompt_profile_item_save(&conn, ielts_domain::WRITING_LEXICAL, "GUIDE").unwrap();
    let version = || -> String {
        conn.query_row(
            "SELECT prompt_version FROM writing_evaluations WHERE attempt_id = ?1",
            [&command.attempt_id],
            |row| row.get(0),
        )
        .unwrap()
    };
    let base = version();
    let prepare = || match prepare_lexical_replacement(&conn, &command.attempt_id, true).unwrap() {
        LexicalPreparation::Pending(prepared) => prepared,
        _ => panic!("forced regeneration is always pending"),
    };

    assert!(replace_lexical_for_attempt(&conn, &prepare(), &empty_bank_lexical()).unwrap());
    assert_eq!(version(), base, "bank-only output must not claim guidance");

    let mut ai = empty_bank_lexical();
    ai.source = LexicalSource::Ai;
    assert!(replace_lexical_for_attempt(&conn, &prepare(), &ai).unwrap());
    assert!(version().contains("+lexical:"), "model output records the guidance");

    assert!(replace_lexical_for_attempt(&conn, &prepare(), &empty_bank_lexical()).unwrap());
    assert_eq!(version(), base, "a later bank-only result clears the stamp");
}
