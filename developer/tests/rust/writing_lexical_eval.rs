use serde_json::json as lexical_json;

fn fake_dictionary() -> BundledDictionary {
    BundledDictionary::from_bundle_js(
        r#"const dictionary = { entries: [
          {"w":"broaden","t":"扩大；拓宽","x":"3:broadens/d:broadened"},
          {"w":"good","t":"良好的；优秀的"},
          {"w":"ease","t":"减轻","x":"3:eases"},
          {"w":"effective","t":"有效的"},
          {"w":"unsound","t":"不妥的"}
        ] };"#,
    )
    .unwrap()
}

fn lexical_upgrade(source: &str, occurrence: usize, target: &str) -> serde_json::Value {
    lexical_json!({
        "source": source, "occurrence": occurrence, "target": target,
        "example": "The improved policy matters.", "reason": "语境表达更明确",
        "collocations": ["public policy", "PUBLIC POLICY", "local measure"]
    })
}

fn lexical_synonym(term: &str, occurrence: usize) -> serde_json::Value {
    lexical_json!({
        "term": term, "occurrence": occurrence, "pos": "adj.", "gloss": "",
        "alternatives": [term.to_uppercase(), "sound", "Sound", "effective", "suitable"]
    })
}

fn prepare_lexical_attempt(conn: &rusqlite::Connection, essay: &str) -> PreparedEvaluation {
    use ielts_domain::dto::SaveDraftCommand;
    use ielts_domain::{Activity, AttemptMode};

    ielts_db::save_writing_draft(
        conn,
        &SaveDraftCommand {
            duration_ms: None,
            attempt_id: "lexical-attempt".into(),
            activity: Activity::Writing,
            mode: AttemptMode::Freeform,
            asset_id: None,
            content_text: Some(essay.into()),
            prompt_snapshot: Some("Discuss the advantages.".into()),
            chart_facts: None,
            task_type: Some(WritingTaskType::Task2),
            idempotency_key: "draft-lexical".into(),
        },
    )
    .unwrap();
    ielts_db::prepare_evaluation(
        conn,
        &StartEvaluationCommand {
            attempt_id: "lexical-attempt".into(),
            idempotency_key: "evaluate-lexical".into(),
            task_type: Some("task2".into()),
            retry_of: None,
        },
        "openai-compatible",
        "fake",
    )
    .unwrap()
}

fn transport_lexical_reply() -> String {
    lexical_json!({
        "synonyms": [{
            "term": "public transport",
            "occurrence": 1,
            "pos": "phr.",
            "gloss": "公共交通",
            "alternatives": ["public transit", "mass transit", "municipal transit"]
        }],
        "upgrades": [],
        "topics": []
    }).to_string()
}

#[tokio::test]
async fn lexical_is_grounded_once_and_persists_with_review() {
    let dictionary = fake_dictionary();
    let dir = tempfile::tempdir().unwrap();
    let options = ielts_db::DbOpenOptions::create(dir.path().join("lexical.db"));
    let mut conn = ielts_db::open_connection(&options).unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let prepared = prepare_lexical_attempt(
        &conn,
        "😀 First sentence.  A good train and good bus help growth. A bad plan cuts costs. An idea broadens access, broaden skills, and broadened opportunities matter. A lot of effort and long policy discussion remain.",
    );
    let lexical_reply = lexical_json!({
        "synonyms": [
            lexical_synonym("good",1), lexical_synonym("good",2),
            lexical_synonym("good bus",1), lexical_synonym("Not in essay",1)
        ],
        "upgrades": [
            lexical_upgrade("good",2,"effective"),
            lexical_upgrade("bad",1,"unsound"),
            lexical_upgrade("long",1,"invented_target_xyz")
        ],
        "topics": []
    });
    let review = annotation_json(vec![
        lexical_json!({"paragraphIndex": 0, "quote": "good bus", "kind": "word_choice", "polarity": "issue", "severity": "better", "note": "可更具体", "fix": "reliable bus"}),
        lexical_json!({"paragraphIndex": 0, "quote": "bad plan", "kind": "word_choice", "polarity": "issue", "severity": "error", "note": "须纠正", "fix": "costly plan"}),
    ]);
    let score = score_json(7.0, 7.0, 7.0, 7.0);
    let model = ScriptedModel::new(vec![Ok(score.clone()), Ok(score), Ok(review_json())])
        .with_annotation_replies(vec![Ok(review)])
        .with_lexical_reply(Ok(lexical_reply.to_string()));
    let output = super::evaluate_language_model(&model, &prepared, Some(&dictionary), &|| false, &|_| {})
        .await
        .unwrap();
    {
        let requests = model.lexical_requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.temperature, 0.3);
        assert_eq!(request.max_tokens, 3072);
        assert_eq!(
            request.cache_key,
            Some(evaluation_cache_key(&request.messages[0].content))
        );
        assert!(request.messages[0]
            .content
            .contains("synonyms (6–10 items)"));
        let message = &request.messages[1].content;
        for candidate in [
            "good@1",
            "good@2",
            "broadens@1",
            "broaden@2",
            "broadened@1",
            "A lot of@1",
        ] {
            assert!(message.contains(candidate), "{candidate}");
        }
    }
    let lexical = output.lexical.as_ref().unwrap().as_ref().unwrap().clone();
    assert_eq!(lexical.synonyms.len(), 1);
    assert_eq!(lexical.synonyms[0].term, "good");
    assert_eq!(lexical.synonyms[0].gloss, "良好的");
    assert_eq!(lexical.synonyms[0].alternatives, ["sound", "effective", "suitable"]);
    assert_eq!(lexical.upgrades.len(), 1);
    let upgrade = &lexical.upgrades[0];
    assert_eq!(upgrade.source, "good");
    assert_eq!(upgrade.target, "effective");
    assert_eq!(upgrade.collocations, ["public policy", "local measure"]);
    assert_eq!(upgrade.sentence, "A good train and good bus help growth.");
    let sentence_start = upgrade.sentence_start.unwrap();
    let relative_start = (upgrade.start - sentence_start) as usize;
    let relative_end = (upgrade.end - sentence_start) as usize;
    let utf16: Vec<_> = upgrade.sentence.encode_utf16().collect();
    assert_eq!(relative_start, 17);
    assert_eq!(
        String::from_utf16(&utf16[relative_start..relative_end]).unwrap(),
        "good"
    );

    let result = ielts_db::finish_evaluation(
        &conn,
        &prepared,
        Ok(output.score),
        output.diagnosis,
        output.review.feedback,
        None,
        output.lexical,
    )
    .unwrap();
    assert_eq!(result.evaluation.status, EvaluationStatus::Completed);
    assert_eq!(result.evaluation.stage, EvaluationStage::Finalizing);
    assert_eq!(
        result
            .events
            .iter()
            .filter(|e| e.event_type == "stage")
            .map(|e| e.stage.unwrap())
            .collect::<Vec<_>>(),
        [
            EvaluationStage::Preparing,
            EvaluationStage::Scoring,
            EvaluationStage::Reviewing,
            EvaluationStage::Finalizing
        ]
    );
    let (rubric, prompts): (String, String) = conn
        .query_row(
            "SELECT rubric_version, prompt_version FROM writing_evaluations WHERE id=?1",
            [&prepared.evaluation_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(rubric, "rubric-v2");
    assert_eq!(
        prompts,
        format!("{}+review-v2+lexical-v1", prepared.prompt_version)
    );
    drop(conn);
    let conn = ielts_db::open_connection(&options).unwrap();
    assert_eq!(
        ielts_db::load_evaluation_for_attempt(&conn, "lexical-attempt")
            .unwrap()
            .unwrap()
            .lexical,
        Some(lexical)
    );
}

#[tokio::test]
async fn lexical_and_review_failures_do_not_discard_each_others_success() {
    for (lexical_failed, review_failed, expected_missing) in [
        (true, false, vec!["lexical"]),
        (false, true, vec!["feedback", "annotations"]),
        (true, true, vec!["feedback", "annotations", "lexical"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(
            dir.path().join("failure.db"),
        ))
        .unwrap();
        ielts_db::migrate(&mut conn).unwrap();
        let prepared = prepare_lexical_attempt(&conn, &long_essay().essay);
        let score = score_json(7.0, 7.0, 7.0, 7.0);
        let review_reply = if review_failed {
            Err(ModelError::new("review timeout", true))
        } else {
            Ok(review_json())
        };
        let response = if lexical_failed {
            "not JSON".into()
        } else {
            transport_lexical_reply()
        };
        let model = ScriptedModel::new(vec![Ok(score.clone()), Ok(score), review_reply])
            .with_lexical_reply(Ok(response));
        let model = if review_failed {
            model.with_annotation_replies(vec![Err(ModelError::new("annotations timeout", true))])
        } else {
            model
        };
        let output = evaluate_language_model(&model, &prepared, &|| false)
            .await
            .unwrap();
        let review_error = output.review.error.map(|error| ielts_db::WritingReviewFailure {
            error,
            missing: output.review.missing,
        });
        let result = ielts_db::finish_evaluation(
            &conn,
            &prepared,
            Ok(output.score),
            output.diagnosis,
            output.review.feedback,
            review_error,
            output.lexical,
        )
        .unwrap()
        .evaluation;
        assert_eq!(result.score.unwrap().overall, 7.0);
        assert_eq!(result.feedback.is_some(), !review_failed);
        assert_eq!(result.lexical.is_some(), !lexical_failed);
        assert_eq!(
            result.status,
            if review_failed {
                EvaluationStatus::Degraded
            } else {
                EvaluationStatus::Completed
            }
        );
        let degradation = result.degradation.unwrap();
        assert_eq!(degradation.missing, expected_missing);
        assert_eq!(
            degradation.stage,
            if review_failed {
                EvaluationStage::Reviewing
            } else {
                EvaluationStage::Finalizing
            }
        );
        assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
        assert_eq!(model.requests.lock().unwrap().len(), 4);
    }
}

#[tokio::test]
async fn lexical_starts_while_scoring_is_in_flight_then_review_follows() {
    let score = score_json(7.0, 7.0, 7.0, 7.0);
    let model = BlockingModel {
        inner: ScriptedModel::new(vec![Ok(score.clone()), Ok(score), Ok(review_json())]),
        started: Arc::new(tokio::sync::Semaphore::new(0)),
        release: Arc::new(tokio::sync::Semaphore::new(0)),
    };
    let prepared = long_essay();
    let evaluation = evaluate_language_model(&model, &prepared, &|| false);
    let controls = async {
        model.started.acquire_many(2).await.unwrap().forget();
        assert_eq!(model.inner.lexical_requests.lock().unwrap().len(), 1);
        assert_eq!(model.inner.requests.lock().unwrap().len(), 2);
        model.release.add_permits(4);
    };
    let (output, ()) = tokio::join!(evaluation, controls);
    assert!(output.unwrap().review.feedback.is_some());
    assert_eq!(model.inner.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn task1_lexical_uses_fixed_task_ranges_chart_facts_and_chart_subject() {
    let mut prepared = long_essay();
    prepared.task_type = Some(WritingTaskType::Task1);
    prepared.chart_facts = Some("Line graph: Car use rose to 50%.".into());
    prepared.essay.push_str(" Sales rose steadily. Sales rose again. Cars account for most journeys.");
    let score = score_json(7.0, 7.0, 7.0, 7.0);
    let topics = lexical_json!({
        "synonyms": [lexical_synonym("rose", 2), lexical_synonym("account for", 1), lexical_synonym("journeys", 1)],
        "upgrades": [],
        "topics": [
            {"key":"off_topic", "label":"Invented Theme", "chunks":[]},
            {"key":"chart_subject", "label":"Transport Use", "chunks":[
                {"text":"commuter journeys","gloss":"通勤行程","example":"Commuter journeys increased.","example_zh":"通勤行程增加。"},
                {"text":"edged up","gloss":"小幅上升","example":"The figure edged up.","example_zh":"数值略有增加。"}
            ]}
        ]
    });
    let model = ScriptedModel::new(vec![Ok(score.clone()), Ok(score), Ok(review_json())])
        .with_lexical_reply(Ok(topics.to_string()));
    let output = evaluate_language_model(&model, &prepared, &|| false)
        .await
        .unwrap();
    let lexical = output.lexical.unwrap().unwrap();
    use ielts_domain::dto::{ChunkOrigin, LexicalSource};
    assert_eq!(lexical.topics.len(), 2);
    assert_eq!(lexical.topics[0].key, "data_description");
    assert_eq!(lexical.topics[0].chunks[0].text, "rose steadily");
    assert!(lexical.topics[0].chunks[0].used.is_some());
    assert_eq!(lexical.topics[1].key, "chart_subject");
    assert_eq!(lexical.topics[1].label_zh, "图表主题词");
    assert_eq!(lexical.topics[1].chunks.len(), 1);
    assert_eq!(lexical.topics[1].chunks[0].text, "commuter journeys");
    assert_eq!(lexical.synonyms.len(), 3);
    assert_eq!(lexical.synonyms[0].term, "rose");
    assert_eq!(lexical.synonyms[0].origin, Some(ChunkOrigin::Bank));
    assert_eq!(lexical.synonyms[1].term, "account for");
    assert_eq!(lexical.synonyms[1].origin, Some(ChunkOrigin::Bank));
    assert_eq!(lexical.synonyms[2].term, "journeys");
    assert_eq!(lexical.synonyms[2].origin, Some(ChunkOrigin::Ai));
    let offline = super::run_deterministic(&prepared, None).unwrap().lexical.unwrap().unwrap();
    assert_eq!(offline.source, LexicalSource::BankOnly);
    assert_eq!(offline.topics, lexical.topics[..1]);
    assert_eq!(offline.synonyms, lexical.synonyms[..2]);
    let requests = model.lexical_requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].messages[0]
        .content
        .contains("synonyms (4–8 items)"));
    assert!(requests[0].messages[0]
        .content
        .contains("upgrades (3–6 items)"));
    let user = &requests[0].messages[1].content;
    assert!(user.contains("Chart facts:\nLine graph: Car use rose to 50%."));
    assert_eq!(user.lines().last(), Some("Already covered by host: rose, account for"));
    assert!(!user.contains("Theme keys:"));
    let candidates = user
        .lines()
        .find(|line| line.starts_with("Candidates: "))
        .unwrap();
    assert!(candidates.split(',').count() <= 30);
}

#[tokio::test]
async fn successful_lexical_analysis_survives_a_total_scoring_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(
        dir.path().join("scores.db"),
    ))
    .unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let prepared = prepare_lexical_attempt(&conn, &long_essay().essay);
    let model = ScriptedModel::new(vec![Ok("bad score".into()), Ok("bad score".into())])
        .with_lexical_reply(Ok(transport_lexical_reply()));
    let result = evaluate_language_model(&model, &prepared, &|| false).await;
    let failure = match result {
        Err(failure) => failure,
        Ok(_) => panic!("both scores failed"),
    };
    assert!(failure.lexical.as_ref().unwrap().is_ok());
    let result = ielts_db::finish_evaluation(
        &conn,
        &prepared,
        Err(failure.score),
        None,
        None,
        None,
        failure.lexical,
    )
    .unwrap();
    assert_eq!(result.evaluation.status, EvaluationStatus::Failed);
    assert!(result.evaluation.score.is_none());
    assert!(result.evaluation.lexical.is_some());
    assert_eq!(model.requests.lock().unwrap().len(), 2);
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn failed_scoring_keeps_its_primary_error_and_lexical_degradation() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(
        dir.path().join("both-failed.db"),
    ))
    .unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let prepared = prepare_lexical_attempt(&conn, &long_essay().essay);
    let model = ScriptedModel::new(vec![
        Err(ModelError::new("score unavailable", true)),
        Err(ModelError::new("score unavailable", true)),
    ])
    .with_lexical_reply(Err(ModelError::new("lexical unavailable", true)));
    let provider = evaluate_language_model(&model, &prepared, &|| false).await;
    let failure = provider.unwrap_err();
    ielts_db::finish_evaluation(
        &conn,
        &prepared,
        Err(failure.score),
        None,
        None,
        None,
        failure.lexical,
    )
    .unwrap();

    let evaluation = ielts_db::load_evaluation_for_attempt(&conn, "lexical-attempt")
        .unwrap()
        .unwrap();
    assert_eq!(evaluation.status, EvaluationStatus::Failed);
    assert_eq!(evaluation.error.unwrap().message, "score unavailable");
    assert!(evaluation.lexical.is_none());
    let degradation = evaluation.degradation.unwrap();
    assert_eq!(degradation.missing, ["lexical"]);
    assert_eq!(degradation.reason, "lexical unavailable");
    let stored: String = conn
        .query_row(
            "SELECT degradation_json FROM writing_evaluations WHERE id = ?1",
            [&prepared.evaluation_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<ielts_domain::dto::EvaluationDegradation>(&stored).unwrap(),
        degradation
    );
    assert_eq!(model.requests.lock().unwrap().len(), 2);
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn upgrade_sentence_preserves_soft_wraps_abbreviations_and_repeated_source_offsets() {
    let dictionary = fake_dictionary();
    let mut prepared = long_essay();
    let previous = "😀 前段 without punctuation\r\n \t\r\n  ";
    let sentence = "Mr. J. Chen studies U.S. public\ntransport and good, good buses.";
    prepared.essay = format!("{previous}{sentence} A separate sentence follows.");
    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "synonyms": [],
        "upgrades": [lexical_upgrade("good", 2, "effective")],
        "topics": [],
    })
    .to_string()));
    let lexical = writing_lexical::analyze(
        &model,
        &prepared,
        Some(&dictionary),
        &|| false,
    )
    .await
    .unwrap()
    .unwrap();
    let card = &lexical.upgrades[0];
    assert_eq!(card.sentence, sentence);
    let origin = previous.encode_utf16().count() as u32;
    assert_eq!(card.sentence_start, Some(origin));
    let repeated = sentence.rfind("good").unwrap();
    assert_eq!(
        card.start,
        origin + sentence[..repeated].encode_utf16().count() as u32
    );
    assert_eq!(card.end, card.start + 4);
}

#[tokio::test]
async fn single_word_upgrades_survive_when_the_dictionary_is_unavailable() {
    let mut prepared = long_essay();
    prepared.essay = "A good policy fits our needs. A bad plan creates delays.".into();
    let reply = lexical_json!({
        "synonyms": [],
        "upgrades": [lexical_upgrade("good", 1, "effective"), lexical_upgrade("bad", 1, "invented_target_xyz")],
        "topics": []
    }).to_string();
    let dictionary = fake_dictionary();
    for (dictionary, expected) in [
        (None, &["effective", "invented_target_xyz"][..]),
        (Some(&dictionary), &["effective"][..]),
    ] {
        let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(reply.clone()));
        let lexical = writing_lexical::analyze(&model, &prepared, dictionary, &|| false)
            .await
            .unwrap()
            .unwrap();
        let targets: Vec<_> = lexical.upgrades.iter().map(|card| card.target.as_str()).collect();
        assert_eq!(targets, expected);
    }
}

#[tokio::test]
async fn lexical_enforces_per_task_caps_and_three_shared_noncandidate_sources() {
    let dictionary = fake_dictionary();
    for (task, synonyms, upgrades) in [
        (WritingTaskType::Task1, 8, 6),
        (WritingTaskType::Task2, 10, 8),
    ] {
        let mut prepared = long_essay();
        prepared.task_type = Some(task);
        prepared.essay = "good ".repeat(32);
        let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
            "synonyms": (1..=12).map(|occurrence| lexical_synonym("good", occurrence)).collect::<Vec<_>>(),
            "upgrades": (13..=24).map(|occurrence| lexical_upgrade("good", occurrence, "effective")).collect::<Vec<_>>(),
            "topics": [],
        }).to_string()));
        let lexical = writing_lexical::analyze(
            &model,
            &prepared,
            Some(&dictionary),
            &|| false,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(lexical.synonyms.len(), synonyms);
        assert_eq!(lexical.upgrades.len(), upgrades);
    }

    let mut prepared = long_essay();
    prepared.essay = "A frundle and quarn make splendorous davryn.".into();
    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "upgrades": [lexical_upgrade("frundle", 1, "effective"), lexical_upgrade("quarn", 1, "effective")],
        "synonyms": [lexical_synonym("splendorous", 1), lexical_synonym("davryn", 1)],
        "topics": [],
    }).to_string()));
    let lexical = writing_lexical::analyze(
        &model,
        &prepared,
        Some(&dictionary),
        &|| false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(lexical.upgrades.len(), 2);
    assert_eq!(lexical.synonyms.len(), 1);
    assert_eq!(lexical.synonyms[0].term, "splendorous");
}

#[tokio::test]
async fn a_phrase_overlapping_a_candidate_does_not_spend_a_model_addition() {
    let mut prepared = long_essay();
    prepared.essay = "Frundle quarn davryn splendorous. I prefer to stick to routines, stick to habits, and stick to plans.".into();
    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "synonyms": [
            lexical_synonym("Frundle", 1), lexical_synonym("quarn", 1),
            lexical_synonym("davryn", 1), lexical_synonym("prefer to stick to", 1),
            lexical_synonym("splendorous", 1)
        ],
        "upgrades": [],
        "topics": []
    }).to_string()));
    let lexical = writing_lexical::analyze(&model, &prepared, None, &|| false)
        .await
        .unwrap()
        .unwrap();
    let requests = model.lexical_requests.lock().unwrap();
    let candidate_line = requests[0].messages[1].content.lines()
        .find(|line| line.starts_with("Candidates: "))
        .unwrap();
    assert!(candidate_line.contains("stick@1"), "{candidate_line}");
    let terms: Vec<_> = lexical.synonyms.iter().map(|card| card.term.as_str()).collect();
    assert_eq!(terms, ["Frundle", "quarn", "davryn", "prefer to stick to"]);
}

#[tokio::test]
async fn task2_topic_bank_uses_linked_category_in_ai_and_deterministic_runs() {
    use ielts_domain::dto::{ChunkOrigin, LexicalSource, SaveDraftCommand, UpsertWritingTopicCommand};
    use ielts_domain::{Activity, AttemptMode};

    let dir = tempfile::tempdir().unwrap();
    let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(
        dir.path().join("topic-bank.db"),
    ))
    .unwrap();
    ielts_db::migrate(&mut conn).unwrap();
    let freeform = prepare_lexical_attempt(&conn, "An independent essay.");
    assert_eq!(freeform.topic_category, None);
    let task_prompt = "Should schools provide their students with more individual tuition?";
    let topic = ielts_db::upsert_writing_topic(
        &conn,
        &UpsertWritingTopicCommand {
            id: Some("bank-test-school".into()),
            task_type: WritingTaskType::Task2,
            category: "education".into(),
            difficulty: 2,
            title_json: task_prompt.into(),
            image_path: None,
            chart_facts: None,
            is_official: Some(false),
        },
    )
    .unwrap();
    let essay = "📚 Early feedback eases exam pressure when pupils first encounter difficult material.";
    ielts_db::save_writing_draft(
        &conn,
        &SaveDraftCommand {
            duration_ms: None,
            attempt_id: "linked-bank-attempt".into(),
            activity: Activity::Writing,
            mode: AttemptMode::Freeform,
            asset_id: Some(topic.id),
            content_text: Some(essay.into()),
            prompt_snapshot: Some(task_prompt.into()),
            chart_facts: None,
            task_type: Some(WritingTaskType::Task2),
            idempotency_key: "draft-linked-bank".into(),
        },
    )
    .unwrap();
    let prepared = ielts_db::prepare_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: "linked-bank-attempt".into(),
            idempotency_key: "evaluate-linked-bank".into(),
            task_type: Some("task2".into()),
            retry_of: None,
        },
        "test",
        "fake",
    )
    .unwrap();
    assert_eq!(prepared.topic_category.as_deref(), Some("education"));
    let dictionary = fake_dictionary();
    let output = super::run_deterministic(&prepared, Some(&dictionary)).unwrap();
    let bank = output.lexical.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(bank.source, LexicalSource::BankOnly);
    assert!(bank.synonyms.is_empty());
    assert!(bank.upgrades.is_empty());
    assert_eq!(bank.topics[0].key, "education_school");
    assert_eq!(bank.topics[1].key, "higher_education");
    assert_eq!(bank.topics[0].chunks[0].used, Some((18, 37)));
    let result = ielts_db::finish_evaluation(
        &conn,
        &prepared,
        Ok(output.score),
        output.diagnosis,
        output.review.feedback,
        None,
        output.lexical,
    )
    .unwrap();
    assert_eq!(result.evaluation.lexical.unwrap().source, LexicalSource::BankOnly);
    let prompt_version: String = conn
        .query_row(
            "SELECT prompt_version FROM writing_evaluations WHERE id = ?1",
            [&prepared.evaluation_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(prompt_version, prepared.prompt_version);

    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "synonyms": [],
        "upgrades": [],
        "topics": [{
            "key": "unrecognised",
            "chunks": [{
                "text": "organise lunchtime tutorials",
                "gloss": "组织午间辅导",
                "example": "The school can organise lunchtime tutorials for pupils who miss lessons.",
                "example_zh": "学校可以为缺课的学生组织午间辅导。"
            }]
        }]
    }).to_string()));
    let lexical = writing_lexical::analyze(
        &model,
        &prepared,
        Some(&dictionary),
        &|| false,
    )
    .await
    .unwrap()
    .unwrap();
    let requests = model.lexical_requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let message = &requests[0].messages[1].content;
    assert!(message.contains("education_school (School Education)"));
    assert!(message.contains("arts_funding (Arts Funding)"));
    assert!(!message.contains("narrow attainment gaps"));
    assert_eq!(lexical.source, LexicalSource::Ai);
    assert_eq!(lexical.topics[0].chunks[0].origin, ChunkOrigin::Bank);
    assert_eq!(lexical.topics[0].chunks[1].origin, ChunkOrigin::Ai);
    assert_eq!(lexical.topics[0].chunks[1].text, "organise lunchtime tutorials");
}

#[tokio::test]
async fn lexical_keeps_grounded_partial_cards_and_requires_three_distinct_ai_alternatives() {
    let mut prepared = long_essay();
    prepared.task_type = Some(WritingTaskType::Task2);
    prepared.essay = "A good service matters, and a useful safeguard helps residents.".into();
    let mut invalid = lexical_synonym("good", 1);
    invalid["alternatives"] = lexical_json!(["GOOD", "sound", "Sound", "effective"]);
    let mut valid = lexical_synonym("useful", 1);
    valid["alternatives"] = lexical_json!(["USEFUL", "beneficial", "Beneficial", "practical", "valuable", "helpful", "effective"]);
    let model = ScriptedModel::new(vec![]).with_lexical_reply(Ok(lexical_json!({
        "synonyms": [invalid, valid], "upgrades": [], "topics": []
    }).to_string()));
    let result = writing_lexical::analyze(&model, &prepared, None, &|| false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.synonyms.len(), 1);
    assert_eq!(result.synonyms[0].term, "useful");
    assert_eq!(result.synonyms[0].alternatives, ["beneficial", "practical", "valuable", "helpful"]);
    assert!(!result.topics.is_empty());
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
}

#[test]
fn empty_ai_vocabulary_is_retryable_and_empty_bank_only_remains_an_offline_result() {
    use ielts_domain::dto::{LexicalSource, TopicGroup};

    let mut lexical = WritingLexicalV1 {
        synonyms: vec![],
        upgrades: vec![],
        topics: vec![TopicGroup {
            key: "empty".into(),
            label_zh: "主题".into(),
            label_en: "Theme".into(),
            chunks: vec![],
        }],
        source: LexicalSource::Ai,
    };
    let error = writing_lexical::require_model_contribution(&lexical).unwrap_err();
    assert!(error.retryable);
    lexical.source = LexicalSource::BankOnly;
    assert!(writing_lexical::require_model_contribution(&lexical).is_ok());
}

#[tokio::test]
async fn configured_empty_reply_fails_for_both_tasks_even_with_host_bank_cards() {
    use ielts_domain::dto::LexicalSource;

    for (task_type, essay) in [
        (WritingTaskType::Task1, "The share accounted for a steady increase in current transport use."),
        (WritingTaskType::Task2, "Schools can ease exam pressure and improve student outcomes."),
    ] {
        let mut prepared = long_essay();
        prepared.task_type = Some(task_type);
        prepared.essay = essay.repeat(30);
        let offline = writing_lexical::run_bank_only(&prepared, None);
        assert_eq!(offline.source, LexicalSource::BankOnly);
        assert!(offline.topics.iter().any(|group| !group.chunks.is_empty()));
        if task_type == WritingTaskType::Task1 {
            assert!(!offline.synonyms.is_empty());
        }

        let model = ScriptedModel::new(vec![
            Ok(score_json(7.0, 7.0, 7.0, 7.0)),
            Ok(score_json(7.0, 7.0, 7.0, 7.0)),
            Ok(review_json()),
        ])
        .with_lexical_reply(Ok(empty_lexical_reply()));
        let output = evaluate_language_model(&model, &prepared, &|| false).await.unwrap();
        assert_eq!(output.score.overall, 7.0);
        assert!(output.review.feedback.is_some());
        assert!(output.lexical.unwrap().unwrap_err().retryable);
        assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn review_errors_remove_model_and_bank_synonyms_but_suggestions_keep_them() {
    let mut prepared = long_essay();
    prepared.task_type = Some(WritingTaskType::Task1);
    prepared.chart_facts = Some("Line graph: Sales rose as traffic fell.".into());
    prepared.essay.push_str(" Sales rose. The enviroment changed. Traffic fell.");
    assert!(writing_lexical::run_bank_only(&prepared, None)
        .synonyms
        .iter()
        .any(|card| card.term == "rose"));
    let reply = lexical_json!({
        "synonyms": [lexical_synonym("enviroment", 1), lexical_synonym("traffic", 1)],
        "upgrades": [],
        "topics": []
    }).to_string();

    for severity in ["better", "error"] {
        let model = scripted_review(vec![
            review_issue("Sales rose", "word_choice", "error"),
            review_issue("The enviroment", "spelling", "error"),
            review_issue("Traffic fell", "word_choice", severity),
        ]).with_lexical_reply(Ok(reply.clone()));
        let output = evaluate_language_model(&model, &prepared, &|| false).await.unwrap();
        assert_eq!(output.review.feedback.unwrap().annotations.len(), 3);
        assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
        let lexical = output.lexical.unwrap();
        if severity == "better" {
            let cards = lexical.unwrap().synonyms;
            assert!(cards.iter().any(|card| card.term == "Traffic"));
            assert!(cards.iter().all(|card| !matches!(card.term.as_str(), "rose" | "enviroment")));
        } else {
            assert!(lexical.unwrap_err().retryable);
        }
    }
}

#[tokio::test]
async fn loss_of_the_only_model_upgrade_after_review_leaves_lexical_retryable() {
    let mut prepared = long_essay();
    prepared.task_type = Some(WritingTaskType::Task2);
    prepared.essay = format!("A good idea deserves support. {}", prepared.essay);
    let reply = lexical_json!({
        "synonyms": [],
        "upgrades": [lexical_upgrade("good", 1, "worth considering")],
        "topics": []
    }).to_string();
    let probe = ScriptedModel::new(vec![]).with_lexical_reply(Ok(reply.clone()));
    let lexical = writing_lexical::analyze(&probe, &prepared, None, &|| false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lexical.upgrades.len(), 1);
    assert!(!lexical.topics.is_empty());

    let review = annotation_json(vec![lexical_json!({
        "paragraphIndex": 0, "quote": "good idea", "kind": "word_choice", "polarity": "issue",
        "severity": "error", "note": "措辞有误", "fix": "sound proposal"
    })]);
    let model = ScriptedModel::new(vec![
        Ok(score_json(7.0, 7.0, 7.0, 7.0)),
        Ok(score_json(7.0, 7.0, 7.0, 7.0)),
        Ok(review_json()),
    ])
    .with_annotation_replies(vec![Ok(review)])
    .with_lexical_reply(Ok(reply));
    let output = evaluate_language_model(&model, &prepared, &|| false).await.unwrap();
    assert_eq!(output.score.overall, 7.0);
    assert_eq!(output.review.feedback.unwrap().annotations.len(), 1);
    assert!(output.lexical.unwrap().unwrap_err().retryable);
    assert_eq!(model.lexical_requests.lock().unwrap().len(), 1);
}
