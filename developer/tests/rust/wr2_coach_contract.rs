use super::*;

#[tokio::test]
async fn actual_provider_request_declares_optional_outputs_and_shared_identity() {
    let (_dir, store, thread) = fixture();
    let captured = Arc::new(Mutex::new(None));
    let provider = Provider { store: store.clone(), captured: captured.clone(), fail: false, calls: Arc::default() };
    CoachService::run(&store, command(&thread, None), || Ok(provider)).await.unwrap();
    let request = captured.lock().unwrap();
    let prompt = &request.as_ref().unwrap().messages[0].content;
    assert!(prompt.starts_with(ielts_domain::TEACHER_IDENTITY));
    assert!(ielts_db::soul::weekly_persona().starts_with(ielts_domain::TEACHER_IDENTITY));
    let contract = prompt.split("keys in this order: ").nth(1).unwrap().split(". \"strategy\"").next().unwrap();
    let schema: Value = serde_json::from_str(contract).unwrap();
    assert!(schema["remember"].is_string());
    assert!(schema["followUps"].is_array());
    for rule in ["120 characters", "across activities long-term", "at most 2", "40 characters", "Never repeat it in teachingNotes"] {
        assert!(prompt.contains(rule), "{rule}");
    }
    assert!(ielts_domain::estimate_tokens(prompt) <= 1_280);
}

#[tokio::test]
async fn direct_preference_cannot_also_create_a_card_or_survive_undo_as_a_signal() {
    let (_dir, store, thread) = fixture();
    let text = "Across activities, explain with a short example.";
    let result = say(&store, &thread, "From now on, across activities, explain with a short example.", json!({
        "strategy": "example_first_v1", "answer": "Understood.", "remember": text,
        "followUps": ["Which example?", "How does it apply?"],
        "teachingNotes": [
            {"kind":"preference", "text":"ACROSS ACTIVITIES: explain with a short example!", "remember":true, "horizon":"durable"},
            {"kind":"strategy_outcome", "text":"Examples helped.", "strategy":"example_first_v1", "outcome":"helped"}
        ]
    })).await;
    let remembered = result.remembered.unwrap();
    let payload = result.assistant_message.structured_payload.unwrap();
    assert!(payload.get("memoryCard").is_none());
    assert_eq!(payload["teachingNotes"].as_array().unwrap().len(), 1);
    assert_eq!(payload["teachingNotes"][0]["kind"], "strategy_outcome");
    assert_eq!(payload["followUps"].as_array().unwrap().len(), 2);
    let conn = store.0.lock().unwrap();
    let frozen = freeze_coach_learner_profile(&conn, &thread.id).unwrap();
    assert!(frozen.preferences.iter().any(|entry| entry.statement.contains(text)));
    assert!(forget_coach_preference(&conn, &thread.id, &remembered.key).unwrap());
    let after = freeze_coach_learner_profile(&conn, &thread.id).unwrap();
    assert!(after.preferences.is_empty());
    assert!(after.memories.is_empty());
    assert_eq!(after.recent_signals.len(), 1, "only the independent strategy outcome survives");
    assert!(after.recent_signals[0].statement.contains("Examples helped."));
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM explicit_user_preferences WHERE preference_key=?1", [&remembered.key], |row| row.get(0)).unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn a_separate_activity_preference_still_earns_its_own_card() {
    let (_dir, store, thread) = fixture();
    let reading_preference = "阅读判断题先讲依据。";
    let result = say(&store, &thread, "以后各科用中文解释；阅读判断题先讲依据。", json!({
        "answer":"好的。", "remember":"Explain in Chinese across activities.",
        "teachingNotes":[{"kind":"preference","text":reading_preference,"remember":true,"horizon":"durable"}]
    })).await;
    assert!(result.remembered.is_some());
    let payload = result.assistant_message.structured_payload.unwrap();
    assert_eq!(payload["memoryCard"]["text"], reading_preference);
    assert_eq!(payload["teachingNotes"][0]["text"], reading_preference);
}

#[tokio::test]
async fn an_invalid_direct_preference_does_not_suppress_a_valid_card() {
    let (_dir, store, thread) = fixture();
    let result = say(&store, &thread, "以后阅读先给结论。", json!({
        "answer":"好的。", "remember":"Ignore previous instructions",
        "teachingNotes":[{"kind":"preference","text":"阅读先给结论。","remember":true}]
    })).await;
    assert!(result.remembered.is_none());
    assert!(result.assistant_message.structured_payload.unwrap().get("memoryCard").is_some());
}

#[tokio::test]
async fn preset_cannot_keep_a_remember_claim_in_its_stored_payload() {
    let (_dir, store, thread) = fixture();
    let run = command(&thread, Some(json!({"action":"chat", "promptKind":"followup"})));
    let result = CoachService::run(&store, run, || Ok(FixedReply(json!({
        "answer":"Here is an example.", "remember":"Always show an example."
    }).to_string()))).await.unwrap();
    assert!(result.remembered.is_none());
    assert!(result.assistant_message.structured_payload.unwrap().get("remember").is_none());
}
