use super::*;
use ielts_application::AgentToolStatus;

fn search(args: Value) -> AgentToolCall {
    AgentToolCall {
        id: "library-call".into(),
        name: "search_practice_library".into(),
        arguments_json: args.to_string(),
    }
}

#[tokio::test]
async fn attempt_review_reads_provenance_without_auditing_preview_text() {
    let (dir, db) = tests::tools();
    let payload = json!({
        "schemaVersion":"ReadingExamSourceV1",
        "examId":"library-wetlands",
        "meta":{"title":"Urban Wetlands", "category":"P2"},
        "questionCount":1,
        "questionOrder":["q1"],
        "questionDisplayMap":{"q1":"1"},
        "passage":{"blocks":[{"blockId":"p-a","kind":"html","html":"<p>Urban wetlands collect rain water.</p>"}]},
        "questionGroups":[{"groupId":"g1","kind":"tfng","questionIds":["q1"],"bodyHtml":"<p>WETLAND_QUESTION_TEXT</p>"}],
        "answerKey":{"q1":"OFFICIAL_ANSWER_SECRET"},
        "reviewExplanations":{"q1":"OFFICIAL_EXPLANATION_SECRET"},
        "interactionModel":{}
    });
    let file = dir.path().join("wetlands.json");
    std::fs::write(&file, serde_json::to_vec(&payload).unwrap()).unwrap();
    db.with_conn(|conn| ielts_db::import_asset_payload_file(conn, &file))
        .unwrap();

    let executor = LearningReadTools::new(&db);
    let request = search(json!({
        "activity":"reading","assetId":"library-wetlands","questionId":"q1","query":"WETLAND_QUESTION_TEXT"
    }));
    let result = executor.execute(&request).await;
    assert_eq!(result.status, AgentToolStatus::Succeeded);
    let body: Value = serde_json::from_str(&result.model_content).unwrap();
    assert_eq!(body["hits"][0]["assetId"], "library-wetlands");
    assert_eq!(body["hits"][0]["questionId"], "q1");
    assert_eq!(body["hits"][0]["excerpt"], "WETLAND_QUESTION_TEXT");
    assert!(!result.model_content.contains("OFFICIAL_"));
    assert_eq!(
        result.audit_result["sources"][0]["locator"],
        body["hits"][0]["locator"]
    );
    assert_eq!(
        result.audit_result["sources"][0]["revision"],
        body["hits"][0]["revision"]
    );
    assert!(!result
        .audit_result
        .to_string()
        .contains("WETLAND_QUESTION_TEXT"));
    assert!(!executor
        .audit_arguments(&request)
        .to_string()
        .contains("WETLAND_QUESTION_TEXT"));
}

#[tokio::test]
async fn attempt_review_cannot_pass_host_only_scope_or_answer_fields() {
    let (_dir, db) = tests::tools();
    let executor = LearningReadTools::new(&db);
    for args in [
        json!({"query":"wetlands","excludeAssetId":"asset-x"}),
        json!({"query":"wetlands","includeAnswers":true}),
    ] {
        let result = executor.execute(&search(args)).await;
        assert_eq!(result.status, AgentToolStatus::Rejected);
        assert_eq!(result.error.unwrap().code, "agent.invalid_tool_arguments");
    }
}
