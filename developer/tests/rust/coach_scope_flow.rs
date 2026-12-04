use super::*;
use ielts_application::{
    AgentMessage, AgentModel, AgentModelFailure, AgentModelRequest, AgentModelResponse,
    AgentToolCall,
};
use ielts_domain::ReadingSimilarPractice;

struct ScopeModel {
    offered: Option<&'static str>,
    attempted: Vec<(&'static str, Value)>,
}

#[async_trait]
impl LanguageModel for ScopeModel {
    fn identity(&self) -> (&str, &str) {
        ("scope-test", "scope-test")
    }

    fn evidence_agent(&self) -> Option<&dyn AgentModel> {
        Some(self)
    }

    async fn complete(
        &self,
        _request: CompletionRequest,
    ) -> Result<CompletionResponse, ModelError> {
        panic!("expected the bounded Agent loop")
    }
}

#[async_trait]
impl AgentModel for ScopeModel {
    async fn respond(
        &self,
        request: AgentModelRequest,
    ) -> Result<AgentModelResponse, AgentModelFailure> {
        let offered: Vec<_> = request
            .tools
            .iter()
            .map(|tool| tool.name.as_str())
            .filter(|name| {
                matches!(
                    *name,
                    "search_practice_library" | "recommend_similar_practice"
                )
            })
            .collect();
        assert_eq!(offered, self.offered.into_iter().collect::<Vec<_>>());
        let prompt = serde_json::to_string(&request.messages).unwrap();
        assert!(prompt.contains("HOST_CANONICAL_QUESTION"));

        let mut source = Value::Null;
        let result = request
            .messages
            .iter()
            .filter_map(|message| match message {
                AgentMessage::ToolResult { content, .. } => {
                    Some(serde_json::from_str::<Value>(content).unwrap())
                }
                _ => None,
            })
            .last();
        if let Some(result) = &result {
            if self
                .attempted
                .iter()
                .any(|(name, _)| Some(*name) != self.offered && *name != "get_question_evidence")
            {
                assert!(request.messages.iter().any(
                    |message| matches!(message, AgentMessage::ToolResult {
                    is_error: true, content, ..
                } if content.contains("coach.library_out_of_scope"))
                ));
            }
            if result["scope"] == "similar_to_current_material" {
                assert_eq!(result["hits"][0]["assetId"], "recommendation-asset");
                assert_eq!(result["hits"][0]["similarity"]["sharedTerms"][0], "ecology");
                assert!(!result.to_string().contains("correctAnswer"));
                source = result["hits"][0]["sourceId"].clone();
            } else if self
                .attempted
                .last()
                .is_some_and(|(name, _)| *name == "get_question_evidence")
            {
                assert_eq!(result["answers"][0]["correctAnswer"], "TRUE");
                assert!(!result.to_string().contains("recommendation-asset"));
            } else if self.offered.is_none() {
                assert_eq!(result["code"], "coach.library_out_of_scope");
            }
        }
        Ok(AgentModelResponse {
            content: result.as_ref().map(|_| {
                json!({
                    "answer":"Use the wording of the current question.",
                    "librarySourceIds":[source],
                })
                .to_string()
            }),
            tool_calls: if result.is_some() {
                vec![]
            } else {
                self.attempted
                    .iter()
                    .enumerate()
                    .map(|(index, (tool, arguments))| AgentToolCall {
                        id: format!("scope-tool-{index}"),
                        name: (*tool).into(),
                        arguments_json: arguments.to_string(),
                    })
                    .collect()
            },
            model: "scope-test".into(),
            latency_ms: 1,
            usage: None,
            provider_request_id: None,
            retry_count: 0,
            reasoning: None,
        })
    }
}

fn ask(thread: &CoachThread, content: &str, kind: &str) -> RunCoachCommand {
    let mut cmd = command(
        thread,
        Some(json!({
            "action":"chat", "promptKind":kind, "focusQuestionIds":["q1"]
        })),
    );
    cmd.content = content.into();
    cmd
}

#[tokio::test]
async fn model_cannot_invoke_cross_material_lookup_on_current_scope_or_inherit_permission() {
    let (_dir, mut store, thread) = fixture();
    store.1 = true;
    // The earlier turn actually opens a library scope in this same thread.
    let first = CoachService::run(
        &store,
        ask(
            &thread,
            "Find a similar reading exercise about wetlands.",
            "freeform",
        ),
        || {
            Ok(ScopeModel {
                offered: Some("search_practice_library"),
                attempted: vec![("search_practice_library", json!({"query":"wetlands"}))],
            })
        },
    )
    .await
    .unwrap();
    assert_eq!(
        first.assistant_message.structured_payload.unwrap()["librarySearchStatus"],
        "empty"
    );
    let search_calls = store.3.searches.load(Ordering::SeqCst);
    assert_eq!(search_calls, 1);
    for (text, kind) in [
        (
            "Why is the correct heading for paragraph A 'A chance discovery'?",
            "freeform",
        ),
        ("那它为什么不对？", "freeform"),
        ("再给我一个可以吗？", "freeform"),
        ("不要找其他练习，给我讲当前题", "freeform"),
        ("再给我一道类似题，但仍然只在这篇文章里。", "freeform"),
        (
            "Can you find a similar exercise, 不要从 library 找。",
            "freeform",
        ),
        ("‘再给我一道类似题’是什么意思？", "freeform"),
        ("再给我一道类似题", "followup"),
    ] {
        let result = CoachService::run(&store, ask(&thread, text, kind), || {
            Ok(ScopeModel {
                offered: None,
                attempted: vec![
                    ("search_practice_library", json!({"query":"wetlands"})),
                    ("recommend_similar_practice", json!({})),
                    ("get_question_evidence", json!({"questionIds":["q1"]})),
                ],
            })
        })
        .await
        .unwrap();
        let payload = result.assistant_message.structured_payload.unwrap();
        assert!(payload.get("librarySearchStatus").is_none());
        assert!(payload.get("librarySources").is_none());
        let run = load_agent_run(&store.0.lock().unwrap(), payload["runId"].as_str().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(run.tool_calls[0].status, StoredAgentToolStatus::Rejected);
        assert_eq!(run.tool_calls[1].status, StoredAgentToolStatus::Rejected);
        assert_eq!(run.tool_calls[2].status, StoredAgentToolStatus::Succeeded);
    }
    assert_eq!(store.3.searches.load(Ordering::SeqCst), search_calls);
    assert!(store.3.similar_requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn explicit_similarity_reads_only_neighbors_for_the_submitted_revision() {
    let (_dir, mut store, thread) = fixture();
    store.1 = true;
    let version = resolve_reading_coach_context(&store.0.lock().unwrap(), &thread.id, None)
        .unwrap()
        .evidence["identity"]["assetFingerprint"]
        .as_str()
        .unwrap()
        .to_owned();
    *store.3.recommended.lock().unwrap() = Some(ReadingSimilarPracticeResult {
        asset_id: "asset-p2".into(),
        status: ReadingSimilarityStatus::Ready,
        recommendations: vec![ReadingSimilarPractice {
            asset_id: "recommendation-asset".into(),
            title: "Reading Practice".into(),
            revision: "neighbor-revision-2".into(),
            locator: "block-2".into(),
            excerpt: "Text about ecology.".into(),
            source_locator: "p-a".into(),
            source_excerpt: "Study the ecology.".into(),
            shared_terms: vec!["ecology".into()],
        }],
    });
    let result = CoachService::run(
        &store,
        ask(
            &thread,
            "先解释第14题，再给我一道类似的阅读题。",
            "freeform",
        ),
        || {
            Ok(ScopeModel {
                offered: Some("recommend_similar_practice"),
                attempted: vec![
                    ("search_practice_library", json!({"query":"wrong route"})),
                    ("recommend_similar_practice", json!({})),
                ],
            })
        },
    )
    .await
    .unwrap();
    let payload = result.assistant_message.structured_payload.unwrap();
    assert_eq!(payload["librarySearchStatus"], "found");
    assert_eq!(
        payload["librarySources"][0]["revision"],
        "neighbor-revision-2"
    );
    assert_eq!(store.3.searches.load(Ordering::SeqCst), 0);
    assert_eq!(
        &*store.3.similar_requests.lock().unwrap(),
        &[("asset-p2".into(), version.clone())]
    );

    store.3.recommended.lock().unwrap().as_mut().unwrap().status = ReadingSimilarityStatus::Stale;
    let result = CoachService::run(
        &store,
        ask(&thread, "再给我一道相似的练习题。", "freeform"),
        || {
            Ok(ScopeModel {
                offered: Some("recommend_similar_practice"),
                attempted: vec![("recommend_similar_practice", json!({}))],
            })
        },
    )
    .await
    .unwrap();
    let payload = result.assistant_message.structured_payload.unwrap();
    assert_eq!(payload["librarySearchStatus"], "unavailable");
    assert!(payload.get("librarySources").is_none());
    assert_eq!(store.3.searches.load(Ordering::SeqCst), 0);
    assert_eq!(
        store.3.similar_requests.lock().unwrap()[1],
        ("asset-p2".into(), version)
    );
}
