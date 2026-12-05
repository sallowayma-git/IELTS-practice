#[tokio::test]
async fn lexical_regeneration_calls_only_vocabulary_and_keeps_cached_content_after_force_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(
        dir.path().join("regenerate-lexical.db"),
    ))
    .unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let prepared = prepare_lexical_attempt(&conn, "A good idea can improve public transport.");
    let score = DeterministicProvider
        .score(&prepared.essay, None, prepared.task_type)
        .unwrap();
    let feedback = DeterministicProvider
        .review(&prepared.essay, &score)
        .unwrap();
    let completed = ielts_db::finish_evaluation(
        &conn,
        &prepared,
        Ok(score),
        None,
        Some(feedback),
        None,
        None,
    )
    .unwrap()
    .evaluation;

    let ielts_db::LexicalPreparation::Pending(replacement) =
        ielts_db::prepare_lexical_replacement(&conn, "lexical-attempt", false).unwrap()
    else {
        panic!("initially missing lexical")
    };
    let bank = WritingEvaluationService::generate_lexical(
        &replacement,
        EvaluationBackend::<ScriptedModel>::Deterministic,
        None,
    )
    .await
    .unwrap();
    assert_eq!(bank.source, ielts_domain::dto::LexicalSource::BankOnly);
    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "synonyms": [lexical_synonym("good", 1)],
        "upgrades": [],
        "topics": []
    }).to_string()));
    let lexical = WritingEvaluationService::generate_lexical(
        &replacement,
        EvaluationBackend::Language(model.clone()),
        None,
    )
    .await
    .unwrap();
    assert!(
        model.requests.lock().unwrap().is_empty(),
        "no scoring or review"
    );
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
    assert!(ielts_db::replace_lexical_for_attempt(&conn, &replacement, &lexical).unwrap());

    let ielts_db::LexicalPreparation::Cached(cached) =
        ielts_db::prepare_lexical_replacement(&conn, "lexical-attempt", false).unwrap()
    else {
        panic!("nonforce must be cached")
    };
    assert_eq!(cached, lexical);
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
    let ielts_db::LexicalPreparation::Pending(forced) =
        ielts_db::prepare_lexical_replacement(&conn, "lexical-attempt", true).unwrap()
    else {
        panic!("force must bypass the cache")
    };
    assert_eq!(lexical.synonyms[0].term, "good");
    let failure = ScriptedModel::new(vec![]).with_lexical_reply(Ok(empty_lexical_reply()));
    let error = WritingEvaluationService::generate_lexical(
        &forced,
        EvaluationBackend::Language(failure.clone()),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code, "writing.lexical_failed");
    assert!(error.retryable);
    assert_eq!(failure.lexical_requests.lock().unwrap().len(), 1);
    assert!(failure.requests.lock().unwrap().is_empty());

    let stored = ielts_db::load_evaluation_for_attempt(&conn, "lexical-attempt")
        .unwrap()
        .unwrap();
    assert_eq!(stored.id, completed.id);
    assert_eq!(stored.feedback, completed.feedback);
    assert_eq!(stored.score, completed.score);
    assert_eq!(stored.lexical, Some(lexical));
}
