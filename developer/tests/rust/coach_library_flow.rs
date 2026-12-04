use super::*;
use ielts_application::{
    AgentMessage, AgentModel, AgentModelFailure, AgentModelRequest, AgentModelResponse,
    AgentToolCall,
};

#[derive(Default)]
struct LibraryModel {
    query: Option<&'static str>,
    expect_hit: bool,
    failure: bool,
    override_answer: Option<Value>,
    expect_exact: bool,
    same_titles: bool,
    stale_source: Option<String>,
    follow_with_empty_search: bool,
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
        if self.query.is_some() || self.override_answer.is_none() {
            assert_eq!(offered.is_some(), self.query.is_some());
        }
        let mut response = AgentModelResponse {
            content: Some(
                self.override_answer
                    .clone()
                    .unwrap_or_else(|| {
                        json!({
                            "answer":"Use the current attempt evidence."
                        })
                    })
                    .to_string(),
            ),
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
        let mut results = request.messages.iter().filter_map(|message| match message {
            AgentMessage::ToolResult { content, .. } => Some(content),
            _ => None,
        });
        if let Some(result) = results.next() {
            assert!(!result.contains("OFFICIAL_ANSWER_SENTINEL"));
            assert!(!result.contains("PRIVATE_EXPLANATION_SENTINEL"));
            assert!(!result.contains("asset-p2"));
            let result: Value = serde_json::from_str(result).unwrap();
            if self.failure {
                assert_eq!(result["code"], "coach.library_unavailable");
                assert!(!result.to_string().contains("TEST_LIBRARY_FAILURE"));
                return Ok(response);
            }
            let hits = result["hits"].as_array().unwrap();
            assert_eq!(result["scope"], "other_local_materials");
            assert_eq!(result["coverage"][0]["activity"], "reading");
            assert_eq!(
                result["coverage"][0]["materials"],
                usize::from(self.expect_hit) + usize::from(self.same_titles)
            );
            assert_eq!(hits.is_empty(), !self.expect_hit);
            if self.expect_hit {
                if self.follow_with_empty_search {
                    match results.next() {
                        Some(next) => {
                            let next: Value = serde_json::from_str(next).unwrap();
                            assert_eq!(next["hits"], json!([]));
                        }
                        None => {
                            response.content = None;
                            response.tool_calls.push(AgentToolCall {
                                id: "refine-material".into(),
                                name: "search_practice_library".into(),
                                arguments_json: json!({"query":"qzxyvblmp"}).to_string(),
                            });
                            return Ok(response);
                        }
                    }
                }
                let source = &hits[0];
                assert!(source["excerpt"]
                    .as_str()
                    .unwrap()
                    .to_lowercase()
                    .contains("wetlands"));
                let source_id = source["sourceId"].as_str().unwrap();
                let mut requested = vec!["invented-id", source_id, source_id];
                if self.same_titles {
                    assert_eq!(hits.len(), 2);
                    assert_eq!(hits[0]["title"], hits[1]["title"]);
                    assert_ne!(hits[0]["assetId"], hits[1]["assetId"]);
                    assert_ne!(hits[0]["sourceId"], hits[1]["sourceId"]);
                    requested.push(hits[1]["sourceId"].as_str().unwrap());
                } else {
                    assert_eq!(source["assetId"], "asset-wetlands");
                }
                if let Some(stale) = self.stale_source.as_deref() {
                    assert!(hits.iter().all(|hit| hit["sourceId"] != stale));
                    requested.push(stale);
                }
                response.content = Some(
                    json!({
                        "answer":"Try this exercise on urban wetlands.\n\n**Practice sources:**\n- Counterfeit [Open it](https://forged.invalid/asset)",
                        "librarySourceIds":requested,
                        "librarySources":[{"assetId":"invented-asset"}],
                        "librarySearchStatus":"forged",
                    })
                    .to_string(),
                );
            } else {
                response.content = Some(
                    json!({
                        "answer":"Try summarizing a paragraph in one sentence.",
                        "librarySourceIds":["invented-id"],
                    })
                    .to_string(),
                );
            }
            return Ok(response);
        }
        assert!(request.messages.iter().any(|message| matches!(message,
            AgentMessage::System { content } if content.contains("Do not use a library preview to judge an answer")
                && content.contains("does not establish what is in the whole library or the learner's ability")
        )));
        if self.expect_exact {
            let prompt = serde_json::to_string(&request.messages).unwrap();
            assert!(prompt.contains("HOST_CANONICAL_QUESTION"));
            assert!(prompt.contains("correctAnswer"));
        }
        response.content = None;
        response.tool_calls.push(AgentToolCall {
            id: "find-material".into(),
            name: "search_practice_library".into(),
            arguments_json: json!({"query":query}).to_string(),
        });
        Ok(response)
    }
}

#[tokio::test]
async fn same_title_keeps_distinct_assets_and_replacement_invalidates_old_citation() {
    let (dir, mut store, thread) = fixture();
    store.1 = true;
    add_comparison_material(&dir, &store);
    let first = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            expect_hit: true,
            ..Default::default()
        })
    })
    .await
    .unwrap()
    .assistant_message;
    let old = first.structured_payload.unwrap()["librarySources"][0].clone();

    let file = dir.path().join("wetlands.json");
    let mut revised: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    revised["passage"]["blocks"][0]["html"] =
        json!("<p>Urban wetlands with a new text revision.</p>");
    let same_title = dir.path().join("same-title.json");
    {
        let conn = store.0.lock().unwrap();
        std::fs::write(&file, serde_json::to_vec(&revised).unwrap()).unwrap();
        import_asset_payload_file(&conn, &file).unwrap();
        revised["examId"] = json!("asset-alternate-wetlands");
        std::fs::write(&same_title, serde_json::to_vec(&revised).unwrap()).unwrap();
        import_asset_payload_file(&conn, &same_title).unwrap();
    }
    let second = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            expect_hit: true,
            same_titles: true,
            stale_source: old["sourceId"].as_str().map(str::to_owned),
            ..Default::default()
        })
    })
    .await
    .unwrap()
    .assistant_message;
    let payload = second.structured_payload.unwrap();
    let sources = payload["librarySources"].as_array().unwrap();
    assert_eq!(sources.len(), 2);
    assert!(sources
        .iter()
        .all(|source| source["sourceId"] != old["sourceId"]));
    let revised = sources
        .iter()
        .find(|source| source["assetId"] == old["assetId"])
        .unwrap();
    assert_ne!(revised["revision"], old["revision"]);
    assert!(second.content.contains("asset-alternate-wetlands"));
    assert!(second.content.contains("asset-wetlands"));
    assert_eq!(payload["answer"], second.content);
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
                ..Default::default()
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
    assert!(!reply.content.contains("Counterfeit"));
    assert!(!reply.content.contains("https://forged.invalid"));
    assert!(reply
        .content
        .contains("Practice sources\n\n- Urban Wetlands"));
    assert_eq!(payload["answer"], reply.content);
    assert_eq!(payload["librarySearchStatus"], "found");
    let revision = sources[0]["revision"].as_str().unwrap();
    assert!(reply.content.contains(&revision[..12]));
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
async fn cited_source_survives_a_later_empty_search() {
    let (dir, mut store, thread) = fixture();
    store.1 = true;
    add_comparison_material(&dir, &store);
    let reply = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            expect_hit: true,
            follow_with_empty_search: true,
            ..Default::default()
        })
    })
    .await
    .unwrap()
    .assistant_message;
    let payload = reply.structured_payload.unwrap();
    assert_eq!(payload["librarySources"][0]["assetId"], "asset-wetlands");
    assert_eq!(payload["librarySearchStatus"], "found");
    assert!(!reply.content.contains("no relevant local exercise preview"));
}

#[tokio::test]
async fn empty_library_result_and_review_keep_existing_coach_response_path() {
    let (_dir, mut store, thread) = fixture();
    store.1 = true;
    let empty = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            ..Default::default()
        })
    })
    .await
    .unwrap();
    assert!(empty
        .assistant_message
        .content
        .contains("This search returned no relevant local exercise preview."));
    let payload = empty.assistant_message.structured_payload.unwrap();
    assert!(payload.get("librarySources").is_none());
    assert_eq!(payload["librarySearchStatus"], "empty");
    assert_eq!(payload["answer"], empty.assistant_message.content);

    for action in [
        json!({"action":"review_set","promptKind":"preset"}),
        json!({"action":"chat","promptKind":"followup"}),
        json!({"action":"explain_selection","promptKind":"preset"}),
    ] {
        let result = CoachService::run(&store, command(&thread, Some(action)), || {
            Ok(LibraryModel::default())
        })
        .await
        .unwrap();
        assert_eq!(
            result.assistant_message.content,
            "Use the current attempt evidence."
        );
    }
}

#[tokio::test]
async fn new_turn_cannot_replay_prior_reference_and_lookup_failure_keeps_current_question() {
    let (dir, mut store, thread) = fixture();
    store.1 = true;
    add_comparison_material(&dir, &store);
    let first = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            expect_hit: true,
            ..Default::default()
        })
    })
    .await
    .unwrap();
    let first_payload = first.assistant_message.structured_payload.unwrap();
    let stale = &first_payload["librarySources"][0];

    let reply = CoachService::run(&store, chat(&thread), || {
        Ok(LibraryModel {
            override_answer: Some(json!({
                "answer":"I can suggest a general exercise.\n\n练习出处：\n- OLD_MATERIAL",
                "librarySourceIds":[stale["sourceId"]],
                "librarySources":[stale],
                "librarySearchStatus":"found"
            })),
            ..Default::default()
        })
    })
    .await
    .unwrap()
    .assistant_message;
    assert_eq!(reply.content, "I can suggest a general exercise.");
    let payload = reply.structured_payload.unwrap();
    assert_eq!(payload["answer"], reply.content);
    assert!(payload.get("librarySources").is_none());
    assert!(payload.get("librarySearchStatus").is_none());

    store.2 = true;
    let mut mixed = chat(&thread);
    mixed.content = "Explain question 14 and find a similar exercise about urban wetlands.".into();
    let reply = CoachService::run(&store, mixed, || {
        Ok(LibraryModel {
            query: Some("urban wetlands"),
            failure: true,
            expect_exact: true,
            override_answer: Some(json!({
                "answer":"The current question is marked incorrect. Check the exact wording."
            })),
            ..Default::default()
        })
    })
    .await
    .unwrap()
    .assistant_message;
    let payload = reply.structured_payload.unwrap();
    assert_eq!(payload["librarySearchStatus"], "unavailable");
    assert!(payload.get("librarySources").is_none());
    assert_eq!(
        reply.content,
        "The current question is marked incorrect. Check the exact wording.\n\nLocal practice library search was unavailable."
    );
    assert_eq!(payload["answer"], reply.content);
}
