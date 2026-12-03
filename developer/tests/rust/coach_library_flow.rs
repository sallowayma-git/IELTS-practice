use super::*;
use ielts_application::{
    AgentMessage, AgentModel, AgentModelFailure, AgentModelRequest, AgentModelResponse,
    AgentToolCall,
};

struct LibraryModel {
    query: Option<&'static str>,
    expect_hit: bool,
}

#[async_trait]
impl LanguageModel for LibraryModel {
    fn identity(&self) -> (&str, &str) {
        ("fake-tools", "coach-library-test")
    }

    fn evidence_agent(&self) -> Option<&dyn AgentModel> {
        Some(self)
    }

    async fn complete(&self, _: CompletionRequest) -> Result<CompletionResponse, ModelError> {
        panic!("expected the real Coach agent loop")
    }
}

#[async_trait]
impl AgentModel for LibraryModel {
    async fn respond(
        &self,
        request: AgentModelRequest,
    ) -> Result<AgentModelResponse, AgentModelFailure> {
        let offered = request
            .tools
            .iter()
            .find(|tool| tool.name == "search_practice_library");
        assert_eq!(offered.is_some(), self.query.is_some());
        let mut response = AgentModelResponse {
            content: Some(json!({"answer":"Use the current attempt evidence."}).to_string()),
            tool_calls: vec![],
            model: "coach-library-test".into(),
            latency_ms: 1,
            usage: None,
            provider_request_id: None,
            retry_count: 0,
            reasoning: None,
        };
        let Some(query) = self.query else {
            return Ok(response);
        };
        let result = request.messages.iter().find_map(|message| match message {
            AgentMessage::ToolResult { content, .. } => Some(content),
            _ => None,
        });
        if let Some(result) = result {
            assert!(!result.contains("OFFICIAL_ANSWER_SENTINEL"));
            assert!(!result.contains("PRIVATE_EXPLANATION_SENTINEL"));
            assert!(!result.contains("asset-p2"));
            let result: Value = serde_json::from_str(result).unwrap();
            let hits = result["hits"].as_array().unwrap();
            assert_eq!(result["scope"], "other_local_materials");
            assert_eq!(result["coverage"][0]["activity"], "reading");
            assert_eq!(
                result["coverage"][0]["materials"],
                usize::from(self.expect_hit)
            );
            assert_eq!(hits.is_empty(), !self.expect_hit);
            if self.expect_hit {
                let source = &hits[0];
                assert_eq!(source["assetId"], "asset-wetlands");
                assert!(source["excerpt"]
                    .as_str()
                    .unwrap()
                    .to_lowercase()
                    .contains("wetlands"));
                let source_id = source["sourceId"].as_str().unwrap();
                response.content = Some(
                    json!({
                        "answer":"Try this exercise on urban wetlands.",
                        "librarySourceIds":["invented-id", source_id, source_id],
                        "librarySources":[{"assetId":"invented-asset"}],
                    })
                    .to_string(),
                );
            } else {
                response.content = Some(json!({
                    "answer":"I found no relevant local exercise. Try summarizing a paragraph in one sentence.",
                    "librarySourceIds":["invented-id"],
                }).to_string());
            }
            return Ok(response);
        }
        assert!(request.messages.iter().any(|message| matches!(message,
            AgentMessage::System { content } if content.contains("Do not use a library preview to judge an answer")
        )));
        response.content = None;
        response.tool_calls.push(AgentToolCall {
            id: "find-material".into(),
            name: "search_practice_library".into(),
            arguments_json: json!({"query":query}).to_string(),
        });
        Ok(response)
    }
}

fn add_comparison_material(dir: &tempfile::TempDir, store: &Store) {
    let existing = dir.path().join("asset.json");
    let mut current: Value = serde_json::from_slice(&std::fs::read(&existing).unwrap()).unwrap();
    current["examId"] = json!("asset-wetlands");
    current["meta"]["title"] = json!("Urban Wetlands");
    current["questionGroups"][0]["bodyHtml"] =
        json!("<p>Do urban wetlands reduce flood risks?</p>");
    current["passage"]["blocks"][0]["html"] =
        json!("<p>Urban wetlands can reduce flood risks.</p>");
    current["answerKey"]["q1"] = json!("OFFICIAL_ANSWER_SENTINEL");
    current["reviewExplanations"]["q1"] = json!("PRIVATE_EXPLANATION_SENTINEL");
    let library = dir.path().join("wetlands.json");
    std::fs::write(&library, serde_json::to_vec(&current).unwrap()).unwrap();
    let conn = store.0.lock().unwrap();
    import_asset_payload_file(&conn, &library).unwrap();
    // Both assets are registered; the Coach search must scope out the attempt.
    let coverage = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            query: Some("urban wetlands".into()),
            activity: Some(Activity::Reading),
            ..Default::default()
        },
    )
    .unwrap()
    .coverage;
    assert_eq!(coverage[0].materials, 2);
}

fn chat(thread: &CoachThread) -> RunCoachCommand {
    let mut request = command(
        thread,
        Some(json!({"action":"chat","locale":"en","promptKind":"freeform"})),
    );
    request.content = "Find a different reading exercise about urban wetlands, and cite it.".into();
    request
}

#[tokio::test]
async fn coach_library_uses_distinct_material_and_persists_verified_citations() {
    let (dir, mut store, thread) = fixture();
    store.1 = true;
    add_comparison_material(&dir, &store);
    let mut visible = String::new();
    let result = CoachService::run_streaming(
        &store,
        chat(&thread),
        || {
            Ok(LibraryModel {
                query: Some("urban wetlands"),
                expect_hit: true,
            })
        },
        &mut |text| visible.push_str(text),
    )
    .await
    .unwrap();
    let reply = result.assistant_message;
    let payload = reply.structured_payload.unwrap();
    let sources = payload["librarySources"].as_array().unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0]["assetId"], "asset-wetlands");
    assert!(sources[0]["locator"].is_string());
    assert!(sources[0]["revision"].is_string());
    assert!(!sources[0].as_object().unwrap().contains_key("excerpt"));
    assert!(payload.get("librarySourceIds").is_none());
    assert!(!reply.content.contains("invented-"));
    assert!(reply
        .content
        .contains("Practice sources\n\n- Urban Wetlands"));
    assert_eq!(visible, reply.content);
    let run = load_agent_run(&store.0.lock().unwrap(), payload["runId"].as_str().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(run.tool_calls.len(), 1);
    let audit = serde_json::to_string(&run.tool_calls[0]).unwrap();
    assert!(audit.contains("asset-wetlands"));
    assert!(!audit.contains("urban wetlands"));
    assert!(!audit.contains("excerpt"));
}

#[tokio::test]
async fn empty_library_result_and_review_keep_existing_coach_response_path() {
    let (_dir, mut store, thread) = fixture();
    store.1 = true;
    let empty = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            expect_hit: false,
        })
    })
    .await
    .unwrap();
    assert!(empty
        .assistant_message
        .content
        .contains("found no relevant local exercise"));
    assert!(empty
        .assistant_message
        .structured_payload
        .unwrap()
        .get("librarySources")
        .is_none());

    for action in [
        json!({"action":"review_set","promptKind":"preset"}),
        json!({"action":"chat","promptKind":"followup"}),
        json!({"action":"explain_selection","promptKind":"preset"}),
    ] {
        let result = CoachService::run(&store, command(&thread, Some(action)), || {
            Ok(LibraryModel {
                query: None,
                expect_hit: false,
            })
        })
        .await
        .unwrap();
        assert_eq!(
            result.assistant_message.content,
            "Use the current attempt evidence."
        );
    }
}
