mod tests {
    use super::*;

    #[test]
    fn references_are_turn_scoped_and_survive_retry() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let mut items = vec![store::CompanionReference {
            label: "essay.md".into(),
            kind: "file".into(),
            id: None,
            text: Some(format!("{}Reference only", "文".repeat(1500))),
        }];
        assert!(validate_references(&items).is_ok());
        db.with_conn(|conn| {
            let turn = store::start_request(conn, None, "修改", None, Some(store::TurnRequest {
                client_request_id: "ref-request",
                references: &items,
                run_id: "ref-run",
                soul_version: SOUL_VERSION,
            }))?;
            let prompt = referenced_prompt(&turn.user);
            assert!(!prompt.contains("Reference only") && !prompt.contains('文'));
            assert!(prompt.contains("essay.md"));
            let emit = |_: Event<'_>| {};
            let tools = tools::CompanionTools::new(&db, &turn.thread.id, "修改", "test", &emit)
                .with_references(turn_references(&turn.user));
            use ielts_application::AgentToolExecutor;
            assert!(tools.definitions().iter().any(|tool| tool.name == "read_reference"));
            let saved = store::finish_turn(conn, turn, "", "failed", json!({}))?;
            assert_eq!(saved.user_message.content, "修改");
            assert_eq!(saved.user_message.reference_labels.unwrap(), ["essay.md"]);
            let retry = store::start_turn(conn, Some(&saved.thread.id), "修改", Some(&saved.user_message.id))?;
            assert_eq!(referenced_prompt(&retry.user), prompt);
            Ok(())
        }).unwrap();
        items[0].text = Some("a".repeat(256 * 1024 + 1));
        assert!(validate_references(&items).is_err());
    }
    use std::{sync::Mutex, time::Duration};

    #[tokio::test]
    async fn cancellation_before_thread_event_persists_the_target_turn_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let paths = crate::app::state::test_support::test_paths(dir.path());
        let vault = AppVault::open(&paths).unwrap();
        let requests = AgentCancelRegistry::default();
        let unrelated = CancellableRun::new(&requests, request_key("other-request")).unwrap();
        assert!(requests.cancel_early(&request_key("first-request")));
        let events = Mutex::new(Vec::new());
        let result = send(
            &db,
            &vault,
            &requests,
            SendRequest {
                thread_id: None,
                content: "你好".into(),
                references: None,
                retry_user_message_id: None,
                client_request_id: "first-request".into(),
            },
            &|event| events.lock().unwrap().push(json!(event)),
        )
        .await;
        let result = result.unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(result.assistant_message.status, "cancelled");
        let events = events.into_inner().unwrap();
        assert_eq!(events[0]["event"], "thread");
        assert_eq!(
            events[1],
            json!({"event":"title","data":{"threadId":result.thread.id,"title":"你好"}})
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(5), unrelated.token().cancelled())
                .await
                .is_err()
        );
        let saved = db
            .with_conn(|conn| store::get_detail(conn, &result.thread.id, None, None))
            .unwrap();
        assert_eq!(saved.messages.len(), 2);
        assert_eq!(saved.messages[0].role, "user");
        assert_eq!(saved.messages[1].status, "cancelled");
    }

    #[test]
    fn a_completed_turn_saves_the_streamed_text_or_the_answer_when_nothing_streamed() {
        let cancel = AgentCancelToken::new();
        let streamed = "我先查一下。\n\n这是建议。".to_owned();
        let (text, status, _) = turn_reply(Ok("这是建议。".into()), streamed.clone(), &cancel);
        assert_eq!((text.as_str(), status), (streamed.as_str(), "completed"));
        let (text, _, _) = turn_reply(Ok("完整答案".into()), String::new(), &cancel);
        assert_eq!(text, "完整答案");
        let (text, _, _) = turn_reply(Ok("完整答案".into()), "半截".into(), &cancel);
        assert_eq!(text, "完整答案");
    }

    #[tokio::test]
    async fn missing_provider_persists_an_assistant_error_before_rejecting() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let vault =
            AppVault::open(&crate::app::state::test_support::test_paths(dir.path())).unwrap();
        let events = Mutex::new(Vec::new());
        let result = send(
            &db,
            &vault,
            &AgentCancelRegistry::default(),
            SendRequest {
                thread_id: None,
                content: "下一步该怎么复习？".into(),
                references: None,
                retry_user_message_id: None,
                client_request_id: "unconfigured".into(),
            },
            &|event| events.lock().unwrap().push(json!(event)),
        )
        .await;
        let error = result.err().unwrap();
        assert_eq!(error.code, "companion.ai_not_configured");
        assert!(error.retryable, "the learner fixes settings, then retries");
        let events = events.into_inner().unwrap();
        let id = events[0]["data"]["thread"]["id"].as_str().unwrap();
        let detail = db
            .with_conn(|conn| store::get_detail(conn, id, None, None))
            .unwrap();
        assert_eq!(detail.messages[1].status, "failed");
        assert_eq!(detail.messages[1].error.as_ref().unwrap().code, error.code);
        assert_eq!(events.last().unwrap()["data"]["thread"]["messageCount"], 2);
    }

    #[test]
    fn send_errors_and_profile_are_deterministic() {
        assert_eq!(
            validate_send("", "req").unwrap_err().code,
            "companion.empty_content"
        );
        assert_eq!(
            validate_send(&"字".repeat(4001), "req").unwrap_err().code,
            "companion.content_too_long"
        );
        assert!(validate_send(&"字".repeat(4000), "req").is_ok());
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let profile = ProfileFacts {
            nickname: Some("小林".into()),
            exam_date: today.succ_opt(),
            hints: (true, true),
            fresh: false,
        };
        let facts: Vec<_> = profile.suggestions(today).into_iter().map(|s| (s.id, s.days)).collect();
        assert_eq!(
            facts,
            [("mistakes".to_owned(), None), ("countdown".to_owned(), Some(1)), ("writing".to_owned(), None)]
        );
        let time = today.and_hms_opt(9, 0, 0).unwrap();
        let greeting = profile.greeting(time);
        assert_eq!((greeting.period.as_str(), greeting.nickname.as_deref()), ("morning", Some("小林")));
        assert!(GREETING_TOPICS.contains(&greeting.topic.as_str()));
        assert_eq!(json!(greeting), json!(profile.greeting(time)));
        let fresh = ProfileFacts { nickname: Some("  ".into()), fresh: true, ..profile };
        let opening = fresh.greeting(today.and_hms_opt(22, 0, 0).unwrap());
        assert_eq!((opening.period.as_str(), opening.topic.as_str(), opening.nickname), ("evening", "fresh", None));
    }

    #[test]
    fn setting_name_updates_profile_and_soul_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let vault =
            AppVault::open(&crate::app::state::test_support::test_paths(dir.path())).unwrap();
        assert!(profile(&db, &vault, Some("名字\n换行")).is_err());
        let renamed = profile(&db, &vault, Some(" 小林 "))
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(renamed.name, "小林");
        let saved = profile(&db, &vault, None).unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(saved.name, renamed.name);
        assert!(!saved.greeting.period.is_empty() && !saved.greeting.topic.is_empty());
        let prompt = db
            .with_conn(|conn| {
                let name = store::name(conn)?;
                Ok(context(&name, None, &json!({}), vec![], 0, TurnNotes::default(), "你好", 0).system)
            })
            .unwrap();
        assert_eq!(prompt.lines().next(), Some("# 小林"));
        assert!(prompt.contains("你是 小林，IELTS EVO"));
    }

    #[test]
    fn a_new_learner_gets_the_beginner_questions_until_they_practise_or_set_a_goal() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let vault = AppVault::open(&crate::app::state::test_support::test_paths(dir.path())).unwrap();
        let suggestions = |db: &AppDb| {
            profile(db, &vault, None)
                .unwrap_or_else(|error| panic!("{}", error.message))
                .suggestions
                .into_iter()
                .map(|suggestion| suggestion.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(suggestions(&db), BEGINNER_SUGGESTIONS);
        db.with_conn(|conn| ielts_db::soul::soul_update(conn, "local", &json!({"soul.targetBand": 7.0})).map(|_| ()))
            .unwrap();
        assert_ne!(suggestions(&db), BEGINNER_SUGGESTIONS);

        let other = tempfile::tempdir().unwrap();
        let practised = crate::app::state::test_support::test_db(other.path());
        practised
            .with_conn(|conn| {
                conn.execute_batch(
                    "INSERT INTO attempts(id,activity,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
                     VALUES('a1','reading','single','completed','2026-12-10','2026-12-10',1,'now','now');",
                )?;
                Ok(())
            })
            .unwrap();
        assert_ne!(suggestions(&practised), BEGINNER_SUGGESTIONS);

        // Word memorising is not practice, and the overview does not count it either.
        let third = tempfile::tempdir().unwrap();
        let memorised = crate::app::state::test_support::test_db(third.path());
        memorised
            .with_conn(|conn| {
                conn.execute_batch(
                    "INSERT INTO attempts(id,activity,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
                     VALUES('a1','reading','memorize','completed','2026-12-10','2026-12-10',1,'now','now');",
                )?;
                Ok(())
            })
            .unwrap();
        assert_eq!(suggestions(&memorised), BEGINNER_SUGGESTIONS);
    }

    #[test]
    fn the_overview_of_a_new_learner_is_zeros_and_nulls_and_counts_real_practice() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let today = chrono::NaiveDate::from_ymd_opt(2099, 3, 10).unwrap();
        let overview = |db: &AppDb| {
            db.with_conn(|conn| ielts_db::coach::overview::learner_overview(conn, today)).unwrap()
        };
        let empty = overview(&db);
        assert!(empty["daysLeft"].is_null());
        for key in ["reading", "listening", "writing"] {
            assert_eq!(empty["practice"][key]["completed"], 0);
            assert_eq!(empty["practice"][key]["last14Days"], 0);
            assert!(empty["practice"][key]["lastDate"].is_null());
        }
        assert_eq!(empty["practice"]["reading"]["recentAccuracy"]["total"], 0);
        assert_eq!(empty["practice"]["writing"]["recentScores"], json!([]));
        for tier in ["high", "medium", "low", "unknown"] {
            assert_eq!(empty["library"]["reading"][tier]["done"], 0);
            assert_eq!(empty["library"]["listening"][tier]["done"], 0);
        }
        db.with_conn(|conn| {
            conn.execute_batch(
                "INSERT INTO attempts(id,activity,mode,status,started_at,completed_at,correct_count,question_count,schema_version,created_at,updated_at)
                 VALUES('a1','reading','single','completed','2099-03-08','2099-03-08',3,4,1,'now','now'),
                       ('a2','reading','memorize','completed','2099-03-08','2099-03-08',1,4,1,'now','now');
                 INSERT INTO attempts(id,activity,mode,status,started_at,submitted_at,completed_at,score_value,schema_version,created_at,updated_at)
                 VALUES('w1','writing','freeform','completed','2099-01-10','2099-01-10T12:00:00Z','2099-03-08',7,1,'now','now');",
            )?;
            ielts_db::soul::soul_update(conn, "local", &json!({"soul.examDate": "2099-03-20"}))?;
            Ok(())
        })
        .unwrap();
        let busy = overview(&db);
        assert_eq!(busy["today"], "2099-03-10");
        assert_eq!(busy["daysLeft"], 10);
        assert_eq!(busy["practice"]["reading"]["completed"], 1);
        assert_eq!(busy["practice"]["reading"]["last14Days"], 1);
        assert_eq!(busy["practice"]["reading"]["recentAccuracy"]["total"], 4);
        assert_eq!(busy["practice"]["listening"]["completed"], 0);
        let writing = &busy["practice"]["writing"];
        assert_eq!(writing["completed"], 1);
        assert_eq!(writing["last14Days"], 0, "regrading is not a new practice");
        assert_eq!(writing["recentScores"][0]["date"], writing["lastDate"]);
        assert!(writing["lastDate"].as_str().unwrap().starts_with("2099-01"));
        let rows = db.with_conn(|conn| store::list_recent_practice(conn, None, 12)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reference.kind, "writing");
        assert_eq!(rows[0].reference.id, "w1");
    }
}
mod model_tests {
    use super::*;
    use ielts_application::{
        AgentMessage, AgentModel, AgentModelFailure, AgentModelRequest, AgentModelResponse,
        AgentToolCall,
    };
    use rusqlite::params;
    use std::sync::Mutex;

    struct Model {
        batches: Vec<Vec<AgentToolCall>>,
        requests: Mutex<Vec<AgentModelRequest>>,
    }

    #[async_trait::async_trait]
    impl AgentModel for Model {
        async fn respond(
            &self,
            request: AgentModelRequest,
        ) -> std::result::Result<AgentModelResponse, AgentModelFailure> {
            let mut requests = self.requests.lock().unwrap();
            let round = requests.len();
            requests.push(request);
            let tool_calls = self.batches.get(round).cloned().unwrap_or_default();
            Ok(AgentModelResponse {
                content: Some(
                    if tool_calls.is_empty() {
                        "这是证据支持的建议。"
                    } else {
                        "我先查一下。"
                    }
                    .into(),
                ),
                tool_calls,
                model: "fixture".into(),
                latency_ms: 0,
                usage: None,
                provider_request_id: None,
                retry_count: 0,
                reasoning: None,
            })
        }
    }

    fn call(id: &str, name: &str, args: Value) -> AgentToolCall {
        AgentToolCall {
            id: id.into(),
            name: name.into(),
            arguments_json: args.to_string(),
        }
    }

    fn command(id: &str, prompt: &str) -> RunAgentCommand {
        RunAgentCommand {
            run_id: id.into(),
            provider_id: "fixture".into(),
            model: "fixture".into(),
            run_kind: AgentRunKind::Coach,
            system_prompt: "test system".into(),
            user_prompt: prompt.into(),
            temperature: 0.0,
            limits: AgentLimits {
                max_rounds: 6,
                max_tool_calls: 12,
                tool_output_bytes: Some(8192),
            },
        }
    }

    #[tokio::test]
    async fn indexed_reads_are_scoped_to_the_selected_source_and_part() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        db.with_conn(|conn| {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/resource-pack/reading");
            ielts_db::seed_builtin_reading_pack(conn, &dir)?;
            conn.execute_batch("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
                VALUES('a1','reading','p1-high-24','single','completed','2026-12-10','2026-12-10',1,'now','now'),
                      ('a2','reading','p1-low-11','single','completed','2026-12-11','2026-12-11',1,'now','now');
                INSERT INTO attempt_answers(attempt_id, question_id, answer_json, is_correct)
                VALUES ('a1','q1','123',0),('a2','q2','456',0);")?;
            Ok(())
        }).unwrap();
        let items = [json!({"kind":"reading","id":"p1-high-24"}),
                     json!({"kind":"file","text":format!("{}needle", "文".repeat(1500))})];
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "查错题", "ref", &emit).with_references(&items);
        let read = |args| call("ref", "read_reference", args);
        for part in ["mistakes", "attempts"] {
            let out = tools.execute(&read(json!({"ref":1,"part":part}))).await;
            assert_eq!(out.status, AgentToolStatus::Succeeded);
            assert!(out.model_content.contains("a1") && !out.model_content.contains("a2"));
            assert!(!out.model_content.contains("READING PASSAGE"));
        }
        for part in ["questions", "passage"] {
            let out = tools.execute(&read(json!({"ref":1,"part":part}))).await;
            let value: Value = serde_json::from_str(&out.model_content).unwrap();
            let text = value["items"][0]["data"]["text"].as_str().unwrap();
            assert!(!text.is_empty() && text.chars().count() <= 1200);
        }
        let key = tools.execute(&read(json!({"ref":1,"part":"answer","questionId":"q1"}))).await;
        assert!(key.model_content.contains("FALSE"));
        let first = tools.execute(&read(json!({"ref":2,"part":"file"}))).await;
        assert!(!first.model_content.contains("needle") && first.model_content.contains("1200"));
        let second = tools.execute(&read(json!({"ref":2,"part":"file","offset":1200}))).await;
        assert!(second.model_content.contains("needle"));
        let missing = tools.execute(&read(json!({"ref":3,"part":"file"}))).await;
        assert_ne!(missing.status, AgentToolStatus::Succeeded);
    }

    #[tokio::test]
    async fn schedule_edits_are_one_list_streamed_and_limited_to_eight_a_turn() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let turn = db.with_conn(|conn| store::start_turn(conn, None, "帮我安排明天", None)).unwrap();
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, "帮我安排明天", &turn.assistant_id, &emit);
        let edit = |args| call("t", "edit_schedule", args);
        let tomorrow = (chrono::Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
        let first = tools.execute(&edit(json!({"add":[{"title":"做一篇阅读","list":"阅读","date":tomorrow,"start":"10:00","minutes":60,"autoCheck":true}]}))).await;
        assert_eq!(first.status, AgentToolStatus::Succeeded, "{}", first.model_content);
        let id = {
            let reply: Value = serde_json::from_str(&first.model_content).unwrap();
            reply["done"][0]["id"].as_str().unwrap().to_owned()
        };
        let second = tools.execute(&edit(json!({"change":[{"id":id,"start":"11:00"}],"add":[{"title":"背单词","list":"词汇"}]}))).await;
        assert_eq!(second.status, AgentToolStatus::Succeeded, "{}", second.model_content);
        let wrong = tools.execute(&edit(json!({"add":[{"title":"x","list":"数学"}]}))).await;
        assert!(wrong.model_content.contains("阅读"), "{}", wrong.model_content);
        let many: Vec<_> = (0..7).map(|n| json!({"title":format!("{n}"),"list":"收集箱"})).collect();
        let over = tools.execute(&edit(json!({"add":many}))).await;
        assert_ne!(over.status, AgentToolStatus::Succeeded);
        assert!(over.model_content.contains("最多 8 项"), "{}", over.model_content);
        let plan = tools.execute(&call("p", "get_study_plan", json!({}))).await;
        let plan: Value = serde_json::from_str(&plan.model_content).unwrap();
        assert_eq!(plan["tasks"].as_array().unwrap().len(), 2);
        let bad = tools.execute(&call("p", "get_study_plan", json!({"from":"2026-01-01","to":"2026-03-01"}))).await;
        assert_ne!(bad.status, AgentToolStatus::Succeeded);
        let last = events.into_inner().unwrap().into_iter().rfind(|event| event["event"] == "scheduleEdits").unwrap();
        let kinds: Vec<_> = last["data"]["edits"].as_array().unwrap().iter().map(|edit| edit["kind"].clone()).collect();
        assert_eq!(kinds, ["added", "added", "changed"]);
        db.with_conn(|conn| {
            let origins: Vec<(String, String, bool)> = conn
                .prepare("SELECT title, origin, armed_at IS NOT NULL FROM checklist_tasks ORDER BY rowid")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<std::result::Result<_, _>>()?;
            assert_eq!(origins, [("做一篇阅读".into(), "nina".into(), true), ("背单词".into(), "nina".into(), false)]);
            // The saved message keeps the edits, also when the answer itself failed.
            let saved = store::finish_turn(conn, turn, "", "failed", json!({}))?;
            assert_eq!(json!(saved.assistant_message.schedule_edits), last["data"]["edits"]);
            Ok(())
        })
        .unwrap();
    }

    #[tokio::test]
    async fn writing_tool_keeps_notes_but_omits_synced_word_count_scores_and_feedback() {
        use ielts_domain::{Activity, AttemptMode, WritingTaskType, dto::SaveDraftCommand};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        db.with_conn(|conn| {
            ielts_db::save_writing_draft(conn, &SaveDraftCommand {
                attempt_id: "essay".into(), activity: Activity::Writing, mode: AttemptMode::Bank,
                asset_id: None, duration_ms: None, content_text: Some("word ".repeat(55)),
                prompt_snapshot: Some("Discuss both views.".into()), chart_facts: None,
                task_type: Some(WritingTaskType::Task2), idempotency_key: "draft".into(),
            })?;
            ielts_db::start_evaluation(conn, &ielts_db::StartEvaluationCommand {
                attempt_id: "essay".into(), idempotency_key: "evaluate".into(),
                task_type: Some("task2".into()), retry_of: None,
            }, &ielts_db::DeterministicProvider)?;
            conn.execute_batch(
                "UPDATE writing_evaluations SET provider_id=NULL, model=NULL;
                 UPDATE learning_events SET payload_json=json_remove(payload_json,'$.providerId','$.model')
                   WHERE event_type='writing_evaluation_completed';
                 INSERT INTO writing_feedback_entries(id,attempt_id,kind,body,created_at,updated_at)
                   VALUES('note','essay','note','保留笔记','2026-12-10','2026-12-10');"
            )?;
            Ok(())
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "写作", "reply", &emit);
        let result = tools.execute(&call("feedback", "get_attempt", json!({"attemptId":"essay"}))).await;
        let body: Value = serde_json::from_str(&result.model_content).unwrap();
        let evidence = &body["items"][0]["data"];
        assert_eq!(evidence["isEstimate"], true);
        for field in ["score", "feedback", "diagnosis"] {
            assert!(evidence.get(field).is_none());
        }
        assert_eq!(body["items"][1]["data"]["note"], "保留笔记");
    }

    #[tokio::test]
    async fn nina_has_no_evidence_ledger_tools_and_a_small_fixed_prompt() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let items = [json!({"kind":"file","label":"a","text":"x"})];
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit).with_references(&items);
        let defs = tools.definitions();
        for hidden in ["search_learning_events", "get_memory_evidence", "add_checklist_tasks"] {
            assert!(!defs.iter().any(|tool| tool.name == hidden), "{hidden}");
        }
        assert!(defs.iter().any(|tool| tool.name == "edit_schedule"));
        let out = tools.execute(&call("h", "get_memory_evidence", json!({"observationIds":["x"]}))).await;
        assert_ne!(out.status, AgentToolStatus::Succeeded);
        let tool_tokens = ielts_application::companion::tool_tokens(&defs);
        let builtin = ielts_domain::estimate_tokens(&ielts_application::companion::builtin_prompt("Nina"));
        println!("FIXED PROMPT: {} tools, tools {tool_tokens} + soul/policy/rules {builtin} = {}", defs.len(), tool_tokens + builtin);
        assert!(tool_tokens + builtin <= 4_500);
    }

    const NINA_TOOLS: [&str; 14] = [
        "get_learner_profile", "get_vocabulary_state", "memory_search", "memory_propose", "search",
        "list_records", "get_attempt", "get_questions", "get_history", "get_conversation",
        "get_study_plan", "edit_schedule", "set_exam_goal", "open_playbook",
    ];

    #[tokio::test]
    async fn nina_sees_the_layered_tools_and_attempt_review_keeps_its_nine() {
        use ielts_application::AgentToolExecutor;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let plain = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        let names = |tools: &dyn AgentToolExecutor| -> Vec<String> {
            tools.definitions().into_iter().map(|tool| tool.name).collect()
        };
        assert_eq!(names(&plain), NINA_TOOLS);
        let items = [json!({"kind":"file","label":"a","text":"x"})];
        let referenced = tools::CompanionTools::new(&db, "thread", "x", "a", &emit).with_references(&items);
        let with_reference = names(&referenced);
        assert_eq!(with_reference.len(), 15);
        assert!(with_reference.iter().any(|name| name == "read_reference"));
        assert!(NINA_TOOLS.iter().all(|name| with_reference.iter().any(|seen| seen == name)));
        let review = crate::agent::LearningReadTools::new(&db);
        let mut original = names(&review);
        original.sort();
        let mut expected = [
            "get_attempt_detail", "compare_attempts_for_asset", "get_question_history",
            "search_learning_events", "get_learner_skill_state", "search_active_memories",
            "get_memory_evidence", "search_practice_library", "get_vocabulary_state",
        ].map(String::from).to_vec();
        expected.sort();
        assert_eq!(original, expected);
    }

    #[tokio::test]
    async fn nina_descriptions_are_ascii_and_the_prompt_and_tool_list_are_deterministic() {
        use ielts_application::AgentToolExecutor;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let items = [json!({"kind":"file","label":"a","text":"x"})];
        let first = tools::CompanionTools::new(&db, "thread", "x", "a", &emit).with_references(&items);
        let second = tools::CompanionTools::new(&db, "other", "y", "b", &emit).with_references(&items);
        let defs = first.definitions();
        for tool in &defs {
            assert!(tool.description.is_ascii() && !tool.description.is_empty(), "{}", tool.name);
            assert_eq!(tool.parameters["additionalProperties"], false, "{}", tool.name);
        }
        assert_eq!(json!(defs), json!(second.definitions()));
        let prompt = ielts_application::companion::builtin_prompt("Nina");
        assert_eq!(prompt, ielts_application::companion::builtin_prompt("Nina"));
        assert!(prompt.contains("only when the learner asks about past conversations"), "chats are never searched by default");
    }

    async fn seeded_reading_attempt(db: &AppDb) {
        db.with_conn(|conn| {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/resource-pack/reading");
            ielts_db::seed_builtin_reading_pack(conn, &dir)?;
            let fingerprint = ielts_db::reading::load_verified_reading_payload(conn, "p1-high-24")?.asset.fingerprint;
            conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at,submitted_asset_fingerprint)
                VALUES('r1','reading','p1-high-24','single','completed','2026-12-10','2026-12-10',1,'now','now',?1)", [fingerprint])?;
            conn.execute_batch("INSERT INTO attempt_answers(attempt_id, question_id, answer_json, is_correct)
                VALUES ('r1','q1','123',0),('r1','q2','456',0);")?;
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn a_failed_step_keeps_its_plain_label_and_a_short_reason() {
        use ielts_application::AgentToolExecutor;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        tools.execute(&call("s", "search", json!({"query":"x","scope":"nowhere"}))).await;
        let step = tools.into_trace().trail.remove(0);
        assert!(!step.ok);
        assert!(!step.label.contains("失败"), "{}", step.label);
        let reason = step.summary.unwrap();
        assert!(reason.starts_with("scope must be") && reason.chars().count() <= 80, "{reason}");
        let end = events.into_inner().unwrap().pop().unwrap();
        assert_eq!(end["data"]["summary"], reason);
    }

    #[tokio::test]
    async fn get_questions_reads_several_questions_in_one_call_and_steers_bad_input() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        seeded_reading_attempt(&db).await;
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        let ask = |ids: Value| call("q", "get_questions", json!({"attemptId":"r1","questionIds":ids}));
        let out = tools.execute(&ask(json!(["q1", "q2", "q1"]))).await;
        assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
        let body: Value = serde_json::from_str(&out.model_content).unwrap();
        let asked: Vec<_> = body["items"].as_array().unwrap().iter()
            .filter_map(|item| item["data"]["questionId"].as_str()).collect();
        assert_eq!(asked, ["q1", "q2"], "one row per distinct question, asked order");
        let items = body["items"].as_array().unwrap();
        let first_passage = items.iter().position(|item| item["data"]["passage"].is_string());
        assert!(first_passage.is_none_or(|at| at >= 2), "passage blocks come after both question rows and are what gets trimmed");
        assert!(out.model_content.len() <= 8192);
        for bad in [json!([]), json!(["a", "b", "c", "d", "e", "f"])] {
            let out = tools.execute(&ask(bad)).await;
            assert_ne!(out.status, AgentToolStatus::Succeeded);
            assert!(out.model_content.contains("list_records"), "{}", out.model_content);
        }
        let missing = tools.execute(&call("q", "get_questions", json!({"questionIds":["q1"]}))).await;
        assert_ne!(missing.status, AgentToolStatus::Succeeded);
        assert!(missing.model_content.contains("list_records"));
        let unknown = tools.execute(&call("q", "get_questions", json!({"attemptId":"missing","questionIds":["q1"]}))).await;
        assert_eq!(unknown.status, AgentToolStatus::Rejected);
        assert!(unknown.model_content.contains("list_records"));
        let long = "x".repeat(241);
        let too_long = tools.execute(&call("q", "get_questions", json!({"attemptId":long,"questionIds":["q1"]}))).await;
        assert_ne!(too_long.status, AgentToolStatus::Succeeded);
        assert!(too_long.model_content.contains("too long") && !too_long.model_content.contains("list_records"), "{}", too_long.model_content);
    }

    #[tokio::test]
    async fn get_questions_preserves_all_five_answers_before_long_explanations() {
        use ielts_application::AgentToolStatus;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        seeded_reading_attempt(&db).await;
        db.with_conn(|conn| {
            let fingerprint = ielts_db::reading::load_verified_reading_payload(conn, "p2-high-16")?.asset.fingerprint;
            conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at,submitted_asset_fingerprint)
                VALUES('r2','reading','p2-high-16','single','completed','2026-12-10','2026-12-10',1,'now','now',?1)", [fingerprint])?;
            for id in ["q9", "q10", "q11", "q12", "q13"] {
                conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct)
                    VALUES('r2',?1,json_quote('guess'),0)", [id])?;
            }
            Ok(())
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        let ids = ["q9", "q10", "q11", "q12", "q13"];
        let out = tools.execute(&call("q", "get_questions", json!({"attemptId":"r2","questionIds":ids}))).await;
        assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
        assert!(out.model_content.len() <= 8192);
        let body: Value = serde_json::from_str(&out.model_content).unwrap();
        for (i, id) in ids.iter().enumerate() {
            let data = &body["items"][i]["data"];
            assert_eq!(data["questionId"], *id);
            assert_eq!(data["studentAnswer"], "guess");
            assert_eq!(data["isCorrect"], false);
            assert!(!data["answer"].is_null());
        }
    }

    #[tokio::test]
    async fn get_attempt_dispatches_by_activity_and_steers_for_the_rest() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        seeded_reading_attempt(&db).await;
        db.with_conn(|conn| {
            conn.execute_batch("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
                VALUES('l1','listening',NULL,'single','completed','2026-12-10','2026-12-10',1,'now','now');")?;
            Ok(())
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        let reading = tools.execute(&call("a", "get_attempt", json!({"attemptId":"r1"}))).await;
        assert_eq!(reading.status, AgentToolStatus::Succeeded, "{}", reading.model_content);
        assert!(reading.model_content.contains("get_questions"), "reading evidence carries its next hint");
        let listening = tools.execute(&call("a", "get_attempt", json!({"attemptId":"l1"}))).await;
        assert_ne!(listening.status, AgentToolStatus::Succeeded);
        assert!(listening.model_content.contains("list_records"), "{}", listening.model_content);
        let unknown = tools.execute(&call("a", "get_attempt", json!({"attemptId":"nope"}))).await;
        assert_ne!(unknown.status, AgentToolStatus::Succeeded);
        assert!(unknown.model_content.contains("list_records"));
        let retired = tools.execute(&call("a", "get_attempt_detail", json!({"attemptId":"r1"}))).await;
        assert_ne!(retired.status, AgentToolStatus::Succeeded, "wrapped tools are not exposed to Nina");
    }

    #[tokio::test]
    async fn search_scopes_keep_memory_apart_and_memory_search_needs_a_query_or_activity() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        db.with_conn(|conn| {
            conn.execute("INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                 content,source_class,created_by,content_hash,created_at,updated_at)
                 VALUES('mem-1','preference','global','pref','lantern','lantern',
                        'user_explicit','local','h','2026-12-10','2026-12-10')", [])?;
            let turn = store::start_turn(conn, None, "lantern question", None)?;
            store::finish_turn(conn, turn, "lantern answer", "completed", json!({}))?;
            ielts_db::recall::rebuild_recall_index(conn)
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "elsewhere", "x", "a", &emit);
        let items = |out: &ielts_application::AgentToolExecution| -> Vec<Value> {
            let body: Value = serde_json::from_str(&out.model_content).unwrap();
            body["items"].as_array().unwrap().iter().map(|item| item["data"].clone()).collect()
        };
        let notes = tools.execute(&call("s", "search", json!({"query":"lantern","scope":"notes"}))).await;
        assert!(items(&notes).iter().all(|hit| hit["source"] != "memory"), "{}", notes.model_content);
        let chats = tools.execute(&call("s", "search", json!({"query":"lantern","scope":"chats"}))).await;
        let hits = items(&chats);
        assert!(!hits.is_empty() && hits.iter().all(|hit| hit["threadId"].is_string() && hit["next"].is_string()));
        let memory = tools.execute(&call("m", "memory_search", json!({"query":"lantern"}))).await;
        let hits = items(&memory);
        assert!(!hits.is_empty() && hits.iter().all(|hit| hit["source"] == "memory"), "{}", memory.model_content);
        assert_eq!(hits[0]["memoryId"], "mem-1");
        let neither = tools.execute(&call("m", "memory_search", json!({}))).await;
        assert_eq!(neither.status, AgentToolStatus::Rejected);
        assert!(neither.model_content.contains("query") && neither.model_content.contains("activity"));
        let both = tools.execute(&call("m", "memory_search", json!({"query":"lantern","activity":"reading"}))).await;
        assert_eq!(both.status, AgentToolStatus::Rejected, "{}", both.model_content);
        assert!(both.model_content.contains("not both"), "{}", both.model_content);
        let long = "x".repeat(241);
        let too_long = tools.execute(&call("s", "search", json!({"query":long,"scope":"notes"}))).await;
        assert_eq!(too_long.status, AgentToolStatus::Rejected);
        assert!(too_long.model_content.contains("too long"), "{}", too_long.model_content);
        let history = tools.execute(&call("h", "get_history", json!({"assetId":"p1-high-24","questionId":""}))).await;
        assert_eq!(history.status, AgentToolStatus::Rejected, "{}", history.model_content);
        assert!(history.model_content.contains("questionId"), "{}", history.model_content);
    }

    #[tokio::test]
    async fn reading_the_old_goal_does_not_revoke_ninas_own_goal_edit() {
        use ielts_application::AgentToolStatus;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let said = "我想考 7 分，2099-03-20 考试";
        let turn = db.with_conn(|conn| {
            ielts_db::soul::soul_update(conn, "local", &json!({"soul.targetBand":6.5,"soul.examDate":"2099-04-01"}))?;
            store::start_turn(conn, None, said, None)
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, said, &turn.assistant_id, &emit);
        let result = tools.execute(&call("m", "memory_search", json!({"activity":"reading"}))).await;
        assert!(result.model_content.contains("soul.targetBand") && result.model_content.contains("soul.examDate"));
        let args = json!({"targetBand":7.0,"examDate":"2099-03-20","quote":said});
        let edit = tools.execute(&call("g", "set_exam_goal", args)).await;
        assert_eq!(edit.status, AgentToolStatus::Succeeded, "{}", edit.model_content);
        assert!(db.with_conn(|conn| tools.replay.current(conn)).unwrap());
    }

    #[tokio::test]
    async fn activity_search_revokes_deleted_or_reworded_preferences_in_their_own_scope() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let turn = db.with_conn(|conn| {
            for scope in ["global", "activity:reading"] {
                ielts_db::upsert_explicit_preference(conn, &ielts_domain::ExplicitPreferenceUpsert {
                    user_id: "local".into(), preference_key: "user_note.scope".into(),
                    scope: scope.into(), value: json!("original"), source: "user".into(),
                })?;
            }
            store::start_turn(conn, None, "阅读建议", None)
        }).unwrap();
        let emit = |_: Event<'_>| {};
        for edit in [false, true] {
            let tools = tools::CompanionTools::new(&db, &turn.thread.id, "阅读建议", &turn.assistant_id, &emit);
            let result = tools.execute(&call("m", "memory_search", json!({"activity":"reading"}))).await;
            assert!(result.model_content.contains("preference:activity:reading:user_note.scope"));
            db.with_conn(|conn| {
                assert!(tools.replay.current(conn)?);
                if edit {
                    conn.execute("UPDATE explicit_user_preferences SET value_json=json_quote('changed')
                        WHERE scope='activity:reading' AND preference_key='user_note.scope'", [])?;
                } else {
                    conn.execute("UPDATE explicit_user_preferences SET status='deleted'
                        WHERE scope='activity:reading' AND preference_key='user_note.scope'", [])?;
                }
                assert!(!tools.replay.current(conn)?);
                conn.execute("UPDATE explicit_user_preferences SET status='active'
                    WHERE scope='activity:reading' AND preference_key='user_note.scope'", [])?;
                Ok(())
            }).unwrap();
        }
    }

    #[tokio::test]
    async fn activity_memory_uses_only_live_ids_and_forgetting_excludes_the_turn() {
        use ielts_application::AgentToolStatus;
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let turn = db.with_conn(|conn| {
            ielts_db::soul::soul_update(conn, "local", &json!({"soul.nickname":"小林"}))?;
            conn.execute_batch("INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                    content,source_class,created_by,content_hash,created_at,updated_at,valid_to)
                VALUES('mem-live','strategy','activity:reading','tfng','tfng','live tip',
                       'user_explicit','local','h1','2026-12-10','2026-12-10',NULL),
                      ('mem-old','strategy','activity:reading','old','old','expired tip',
                       'consolidated','local','h2','2020-12-10','2020-12-10','2020-12-11');")?;
            store::start_turn(conn, None, "阅读建议", None)
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, "阅读建议", &turn.assistant_id, &emit);
        let result = tools.execute(&call("m", "memory_search", json!({"activity":"reading"}))).await;
        assert_eq!(result.status, AgentToolStatus::Succeeded, "{}", result.model_content);
        assert!(result.model_content.contains("live tip"));
        assert!(!result.model_content.contains("expired tip"));
        let ids = ielts_db::coach_request_memory_ids(&json!({"content":result.model_content}));
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["mem-live"]);
        let refs = tools.into_trace().citations;
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].id, "mem-live");
        db.with_conn(|conn| {
            let saved = store::finish_turn(conn, turn, "live tip", "completed", json!({"citations":refs}))?;
            ielts_db::forget_memory(conn, &ielts_domain::MemoryForgetCommand {
                memory_id: "mem-live".into(), expected_version: 1, actor_type: "user".into(),
                actor_id: Some("local".into()), reason: "forget".into(),
            })?;
            assert!(store::conversation_for_tool(conn, &saved.thread.id, None, 12)?.messages.is_empty());
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn list_records_covers_practice_mistakes_and_conversations() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        seeded_reading_attempt(&db).await;
        let other = db.with_conn(|conn| {
            let turn = store::start_turn(conn, None, "另一个会话", None)?;
            let id = turn.thread.id.clone();
            store::finish_turn(conn, turn, "好的", "completed", json!({}))?;
            Ok(id)
        }).unwrap();
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "elsewhere", "x", "a", &emit);
        for (kind, needle) in [("practice", "r1"), ("mistakes", "r1"), ("conversations", other.as_str())] {
            let out = tools.execute(&call("l", "list_records", json!({"kind":kind}))).await;
            assert_eq!(out.status, AgentToolStatus::Succeeded, "{kind}: {}", out.model_content);
            assert!(out.model_content.contains(needle), "{kind}: {}", out.model_content);
            assert!(out.model_content.contains("\"next\""), "{kind} names the tool that takes its ids");
        }
        let bad = tools.execute(&call("l", "list_records", json!({"kind":"everything"}))).await;
        assert_ne!(bad.status, AgentToolStatus::Succeeded);
        for activity in ["writing", "vocabulary"] {
            let out = tools.execute(&call("l", "list_records", json!({"kind":"mistakes","activity":activity}))).await;
            assert_eq!(out.status, AgentToolStatus::Rejected, "{activity}: {}", out.model_content);
            assert!(out.model_content.contains("reading and listening"), "{}", out.model_content);
        }
        db.with_conn(|conn| {
            let turn = store::start_turn(conn, None, "第三个会话", None)?;
            store::finish_turn(conn, turn, "好", "completed", json!({}))
        }).unwrap();
        let all = tools.execute(&call("l", "list_records", json!({"kind":"conversations"}))).await;
        let one = tools.execute(&call("l", "list_records", json!({"kind":"conversations","limit":1}))).await;
        let count = |out: &ielts_application::AgentToolExecution| {
            serde_json::from_str::<Value>(&out.model_content).unwrap()["items"].as_array().unwrap().len()
        };
        assert_eq!((count(&all), count(&one)), (2, 1), "conversations honor limit");
    }

    #[tokio::test]
    async fn playbooks_cost_little_per_request_open_by_name_and_reject_unknown_ones() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let tools = tools::CompanionTools::new(&db, "thread", "x", "a", &emit);
        let defs = tools.definitions();
        let open = defs.iter().find(|tool| tool.name == "open_playbook").expect("always exposed");
        let prompt = ielts_application::companion::builtin_prompt("Nina");
        let index = prompt.rsplit("\n\n").next().unwrap();
        assert!(index.starts_with("带练手册"));
        let cost = ielts_application::companion::tool_tokens(std::slice::from_ref(open)) + ielts_domain::estimate_tokens(index);
        println!("PLAYBOOK FIXED COST: index {} + definition {}", ielts_domain::estimate_tokens(index), cost - ielts_domain::estimate_tokens(index));
        assert!(cost <= 350, "{cost}");
        let names = open.parameters["properties"]["name"]["enum"].as_array().unwrap();
        assert_eq!(names.len(), ielts_application::companion::PLAYBOOKS.len());
        let ok = tools.execute(&call("o", "open_playbook", json!({"name":"onboarding_kickoff"}))).await;
        assert_eq!(ok.status, AgentToolStatus::Succeeded);
        assert!(ok.model_content.contains("摸底"));
        let missing = tools.execute(&call("o", "open_playbook", json!({"name":"no_such_book"}))).await;
        assert_ne!(missing.status, AgentToolStatus::Succeeded);
    }

    #[tokio::test]
    async fn set_exam_goal_needs_the_learners_words_validates_and_undoes_once() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let said = "我想考 7 分，2099-03-20 考试";
        let turn = db.with_conn(|conn| store::start_turn(conn, None, said, None)).unwrap();
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, said, &turn.assistant_id, &emit);
        let set = |args| call("g", "set_exam_goal", args);
        let profile = || db.with_conn(|conn| ielts_db::soul::soul_profile(conn, "local")).unwrap();
        let rejected = [
            json!({"targetBand":7.0,"quote":"我要考 8 分"}),
            json!({"targetBand":9.5,"quote":"7 分"}),
            json!({"targetBand":6.3,"quote":"7 分"}),
            json!({"examDate":"2020-01-01","quote":"2099-03-20"}),
            json!({"examDate":"","quote":"7 分"}),
            json!({"quote":"7 分"}),
            // The quote must state the value it justifies.
            json!({"targetBand":7.0,"quote":"2099-03-20"}),
            json!({"targetBand":7.0,"quote":"考试"}),
            json!({"examDate":"2099-03-20","quote":"考试"}),
            json!({"examDate":"2099-03-21","quote":said}),
            json!({"targetBand":7,"examDate":"2099-03-20","quote":"7 分"}),
            json!({"targetBand":7,"examDate":"","quote":"7 分"}),
        ];
        for args in rejected {
            let out = tools.execute(&set(args.clone())).await;
            assert_ne!(out.status, AgentToolStatus::Succeeded, "{args}");
        }
        assert!(profile().get("soul.targetBand").is_none());
        let out = tools.execute(&set(json!({"targetBand":7.0,"examDate":"2099-03-20","quote":said}))).await;
        assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
        assert_eq!(profile()["soul.targetBand"], 7.0);
        assert_eq!(profile()["soul.examDate"], "2099-03-20");
        let again = tools.execute(&set(json!({"targetBand":6.5,"quote":"7 分"}))).await;
        assert_ne!(again.status, AgentToolStatus::Succeeded);
        let assistant_id = turn.assistant_id.clone();
        let live = events.lock().unwrap().iter().rfind(|event| event["event"] == "goalEdit").cloned().unwrap();
        assert_eq!(live["data"]["edit"]["after"], json!({"targetBand":7.0,"examDate":"2099-03-20"}));
        assert_eq!(live["data"]["edit"]["before"], json!({"targetBand":null,"examDate":null}));
        let saved = db.with_conn(|conn| store::finish_turn(conn, turn, "已更新。", "completed", json!({}))).unwrap();
        assert_eq!(json!(saved.assistant_message.goal_edit), live["data"]["edit"]);

        let undo = || db.with_conn(|conn| store::undo_goal(conn, &assistant_id));
        assert_eq!(undo().unwrap().undo.as_deref(), Some("undone"));
        assert!(profile().get("soul.targetBand").is_none() && profile().get("soul.examDate").is_none());
        // Asking again changes nothing, even after the learner sets something new.
        db.with_conn(|conn| ielts_db::soul::soul_update(conn, "local", &json!({"soul.targetBand": 8.0})).map(|_| ())).unwrap();
        assert_eq!(undo().unwrap().undo.as_deref(), Some("undone"));
        assert_eq!(profile()["soul.targetBand"], 8.0);
    }

    #[tokio::test]
    async fn a_retried_or_split_goal_call_is_one_edit_by_nina_that_undoes_whole() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let said = "目标 6.5 分，2099-03-20 考试";
        let turn = db.with_conn(|conn| store::start_turn(conn, None, said, None)).unwrap();
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, said, &turn.assistant_id, &emit);
        let set = |args| call("g", "set_exam_goal", args);
        let band = json!({"targetBand":6.5,"quote":"6.5 分"});
        assert_eq!(tools.execute(&set(band.clone())).await.status, AgentToolStatus::Succeeded);
        let retry = tools.execute(&set(band)).await;
        assert_eq!(retry.status, AgentToolStatus::Succeeded, "{}", retry.model_content);
        assert!(retry.model_content.contains("\"changed\":false"), "{}", retry.model_content);
        let date = tools.execute(&set(json!({"examDate":"2099-03-20","quote":"2099-03-20 考试"}))).await;
        assert!(date.model_content.contains("\"changed\":true"), "{}", date.model_content);
        let live = events.lock().unwrap().iter().rfind(|event| event["event"] == "goalEdit").cloned().unwrap();
        assert_eq!(live["data"]["edit"]["before"], json!({"targetBand":null,"examDate":null}));
        assert_eq!(live["data"]["edit"]["after"], json!({"targetBand":6.5,"examDate":"2099-03-20"}));
        let id = turn.assistant_id.clone();
        db.with_conn(|conn| store::finish_turn(conn, turn, "好。", "completed", json!({}))).unwrap();
        db.with_conn(|conn| store::undo_goal(conn, &id)).unwrap();
        let profile = db.with_conn(|conn| ielts_db::soul::soul_profile(conn, "local")).unwrap();
        assert!(profile.get("soul.targetBand").is_none() && profile.get("soul.examDate").is_none());
        let actors: Vec<String> = db
            .with_conn(|conn| {
                let mut stmt = conn.prepare("SELECT actor FROM soul_revisions ORDER BY rowid")?;
                let rows = stmt.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })
            .unwrap();
        assert_eq!(actors, ["model", "model", "undo", "undo"]);
    }

    #[tokio::test]
    async fn goal_undo_survives_a_date_that_passed_and_explains_one_that_cannot_come_back() {
        async fn setup(said: &str, args: Value) -> (tempfile::TempDir, AppDb, String) {
            use ielts_application::{AgentToolExecutor, AgentToolStatus};
            let temp = tempfile::tempdir().unwrap();
            let db = crate::app::state::test_support::test_db(temp.path());
            let emit = |_: Event<'_>| {};
            let turn = db.with_conn(|conn| store::start_turn(conn, None, said, None)).unwrap();
            let tools = tools::CompanionTools::new(&db, &turn.thread.id, said, &turn.assistant_id, &emit);
            let out = tools.execute(&call("g", "set_exam_goal", args)).await;
            assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
            let id = turn.assistant_id.clone();
            db.with_conn(|conn| store::finish_turn(conn, turn, "好。", "completed", json!({}))).unwrap();
            (temp, db, id)
        }
        let past = |db: &AppDb, id: &str, path: &str| {
            db.with_conn(|conn| {
                conn.execute("UPDATE coach_messages SET structured_payload=json_set(structured_payload,?2,'2020-01-01') WHERE id=?1", [id, path])?;
                Ok(())
            })
            .unwrap();
        };
        // Nina's date has since passed: the stored value still matches, so it is put back.
        let (_keep, db, id) = setup("2099-03-20 考试", json!({"examDate":"2099-03-20","quote":"2099-03-20 考试"})).await;
        past(&db, &id, "$.goalEdit.after.examDate");
        db.with_conn(|conn| {
            conn.execute("UPDATE explicit_user_preferences SET value_json='\"2020-01-01\"' WHERE preference_key='soul.examDate'", [])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(db.with_conn(|conn| store::undo_goal(conn, &id)).unwrap().undo.as_deref(), Some("undone"));
        // The date to restore has passed: say so, change nothing.
        let (_keep, db, id) = setup("2099-03-20 考试", json!({"examDate":"2099-03-20","quote":"2099-03-20 考试"})).await;
        past(&db, &id, "$.goalEdit.before.examDate");
        let error = db.with_conn(|conn| store::undo_goal(conn, &id)).unwrap_err();
        assert!(error.to_string().contains("已过"), "{error}");
        let profile = db.with_conn(|conn| ielts_db::soul::soul_profile(conn, "local")).unwrap();
        assert_eq!(profile["soul.examDate"], "2099-03-20");
    }

    #[tokio::test]
    async fn the_learner_profile_tool_always_returns_the_profile_within_budget() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let long = "测".repeat(1000);
        db.with_conn(|conn| {
            ielts_db::soul::soul_update(
                conn,
                "local",
                &json!({"soul.nickname": "测".repeat(40), "soul.message": long, "soul.companionNotes": long, "soul.examDate": "2099-03-20", "soul.targetBand": 7.0}),
            )
            .map(|_| ())
        })
        .unwrap();
        let emit = |_: Event<'_>| {};
        let turn = db.with_conn(|conn| store::start_turn(conn, None, "我的档案", None)).unwrap();
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, "我的档案", &turn.assistant_id, &emit);
        let out = tools.execute(&call("p", "get_learner_profile", json!({}))).await;
        assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
        assert!(out.model_content.len() <= 8192, "{}", out.model_content.len());
        assert!(out.model_content.contains("soul.targetBand"), "{}", out.model_content);
        assert!(out.model_content.contains("\"truncated\":false"));
    }

    #[tokio::test]
    async fn goal_undo_refuses_to_overwrite_what_the_learner_changed_since() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let turn = db.with_conn(|conn| store::start_turn(conn, None, "目标 6.5 分", None)).unwrap();
        let tools = tools::CompanionTools::new(&db, &turn.thread.id, "目标 6.5 分", &turn.assistant_id, &emit);
        let out = tools.execute(&call("g", "set_exam_goal", json!({"targetBand":6.5,"quote":"6.5 分"}))).await;
        assert_eq!(out.status, AgentToolStatus::Succeeded, "{}", out.model_content);
        let id = turn.assistant_id.clone();
        db.with_conn(|conn| store::finish_turn(conn, turn, "好。", "completed", json!({}))).unwrap();
        db.with_conn(|conn| ielts_db::soul::soul_update(conn, "local", &json!({"soul.targetBand": 8.0})).map(|_| ())).unwrap();
        let error = db.with_conn(|conn| store::undo_goal(conn, &id)).unwrap_err();
        assert!(error.to_string().contains("没有覆盖"), "{error}");
        let profile = db.with_conn(|conn| ielts_db::soul::soul_profile(conn, "local")).unwrap();
        assert_eq!(profile["soul.targetBand"], 8.0);
    }

    #[tokio::test]
    async fn a_goal_changed_mid_thread_reaches_the_next_turn_and_undo_takes_it_back() {
        use ielts_application::{AgentToolExecutor, AgentToolStatus};
        const NOTE: &str = "考试目标在冻结档案之后改过";
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let said = "我想考 7 分，2099-03-20 考试";
        let first = db.with_conn(|conn| store::start_turn(conn, None, said, None)).unwrap();
        let thread = first.thread.id.clone();
        let assistant_id = first.assistant_id.clone();
        let tools = tools::CompanionTools::new(&db, &thread, said, &assistant_id, &emit);
        let before = turn_context(&db, &first, &tools, said).unwrap();
        assert!(!json!(before.history).to_string().contains(NOTE), "nothing changed, nothing added");
        let args = json!({"targetBand":7.0,"examDate":"2099-03-20","quote":said});
        let set = tools.execute(&call("g", "set_exam_goal", args)).await;
        assert_eq!(set.status, AgentToolStatus::Succeeded, "{}", set.model_content);
        drop(tools);
        db.with_conn(|conn| store::finish_turn(conn, first, "已更新。", "completed", json!({}))).unwrap();

        let next_turn = |question: &str| {
            let turn = db.with_conn(|conn| store::start_turn(conn, Some(&thread), question, None)).unwrap();
            let tools = tools::CompanionTools::new(&db, &thread, question, &turn.assistant_id, &emit);
            let ctx = turn_context(&db, &turn, &tools, question).unwrap();
            drop(tools);
            db.with_conn(|conn| store::finish_turn(conn, turn, "好。", "completed", json!({}))).unwrap();
            ctx
        };
        let second = next_turn("我的目标是多少？");
        let notes = json!(second.history).to_string();
        assert!(notes.contains(NOTE) && notes.contains("目标分 7；") && notes.contains("考试日期 2099-03-20"), "{notes}");
        // The frozen bytes the provider caches do not move.
        assert_eq!(json!(second.history[0]), json!(before.history[0]));

        let undone = db.with_conn(|conn| store::undo_goal(conn, &assistant_id)).unwrap();
        assert_eq!(undone.undo.as_deref(), Some("undone"));
        let third = json!(next_turn("再确认一次").history).to_string();
        assert!(!third.contains(NOTE), "back to the frozen goal: {third}");
    }

    #[tokio::test]
    async fn forget_invalidates_in_flight_history_and_tools_but_retry_keeps_unrelated_turns() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let emit = |_: Event<'_>| {};
        let (a, b, pending) = db.with_conn(|conn| {
            let first = store::start_turn(conn, None, "ordinary question", None)?;
            let a = first.thread.id.clone();
            store::finish_turn(conn, first, "unrelated", "completed", json!({}))?;
            // A tool citation need not occur in either thread's frozen profile.
            let other = store::start_turn(conn, None, "other question", None)?;
            let b = other.thread.id.clone();
            store::finish_turn(conn, other, "other answer", "completed", json!({}))?;
            conn.execute(
                "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
                 content,source_class,created_by,content_hash,created_at,updated_at)
                 VALUES('mem-tool','preference','global','pref','private','private',
                        'user_explicit','local','h','2026-12-10','2026-12-10')", [],
            )?;
            let cited = store::start_turn(conn, Some(&a), "cited question", None)?;
            store::finish_turn(conn, cited, "private answer", "completed",
                json!({"citations":[{"kind":"memory","id":"mem-tool"}]}))?;
            let pending = store::start_turn(conn, Some(&a), "continue", None)?;
            Ok((a, b, pending))
        }).unwrap();
        let tools_a = tools::CompanionTools::new(&db, &a, "continue", "a", &emit);
        let ctx = turn_context(&db, &pending, &tools_a, "continue").unwrap();
        assert!(json!(ctx.history).to_string().contains("private answer"));
        assert!(ielts_db::coach_request_memory_ids(&json!(ctx.history)).is_empty());
        let tools_b = tools::CompanionTools::new(&db, &b, "recall", "b", &emit);
        let search = call("search", "search", json!({"query":"private","scope":"chats"}));
        let read = call("read", "get_conversation", json!({"threadId":a}));
        assert!(tools_b.execute(&search).await.model_content.contains("private answer"));
        let retry = db.with_conn(|conn| {
            assert!(tools_a.replay.current(conn)? && tools_b.replay.current(conn)?);
            ielts_db::forget_memory(conn, &ielts_domain::MemoryForgetCommand {
                memory_id: "mem-tool".into(), expected_version: 1, actor_type: "user".into(),
                actor_id: Some("local".into()), reason: "forget".into(),
            })?;
            assert!(!tools_a.replay.current(conn)? && !tools_b.replay.current(conn)?);
            let failed = store::finish_turn(conn, pending, "", "failed", json!({}))?;
            store::start_turn(conn, Some(&a), "continue", Some(&failed.user_message.id))
        }).unwrap();
        let fresh = tools::CompanionTools::new(&db, &a, "continue", "retry", &emit);
        let ctx = turn_context(&db, &retry, &fresh, "continue").unwrap();
        let history = json!(ctx.history).to_string();
        assert!(history.contains("unrelated") && !history.contains("other answer"));
        assert!(!history.contains("private") && !history.contains("cited question"));
        let detail = fresh.execute(&read).await.model_content;
        assert!(detail.contains("unrelated") && !detail.contains("private") && !detail.contains("cited question"));
        let recall = fresh.execute(&search).await.model_content;
        assert!(serde_json::from_str::<Value>(&recall).unwrap()["items"].as_array().unwrap().is_empty());
        db.with_conn(|conn| {
            assert!(fresh.replay.current(conn)?);
            store::finish_turn(conn, retry, "complete", "completed", json!({}))?;
            let ui = store::get_detail(conn, &a, None, None)?;
            assert_eq!(ui.messages.len(), 6);
            assert_eq!(ui.messages[3].content, "private answer");
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn companion_routes_by_thread_across_interleaved_turns_and_retry() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let model = Model { batches: vec![], requests: Mutex::default() };
        let emit = |_: Event<'_>| {};
        let mut thread_a = None;
        let mut retry = None;
        for (run, question) in [
            ("first-a", "第一条问题"),
            ("first-b", "另一个会话"),
            ("next-a", "继续"),
            ("retry-a", "继续"),
            ("renamed-a", "再问"),
        ] {
            if run == "renamed-a" {
                db.with_conn(|conn| store::set_name(conn, "小林")).unwrap();
            }
            let id = if run == "first-b" { None } else { thread_a.as_deref() };
            let turn = db.with_conn(|conn| store::start_turn(conn, id, question, retry.as_deref())).unwrap();
            if run == "first-a" { thread_a = Some(turn.thread.id.clone()); }
            let tools = tools::CompanionTools::new(&db, &turn.thread.id, question, &turn.assistant_id, &emit);
            let ctx = turn_context(&db, &turn, &tools, question).unwrap();
            let mut cmd = command(run, question);
            cmd.system_prompt = ctx.system;
            let answer = run_model(&db, &model, &tools, cmd, &AgentCancelToken::new(),
                ctx.history, &mut String::new(), &emit).await.unwrap();
            if run == "next-a" {
                let general = tools.execute(&call("search", "search", json!({"query":"另一个会话","scope":"notes"}))).await;
                assert!(!general.model_content.contains("另一个会话"));
                let index = tools.execute(&call("list", "list_records", json!({"kind":"conversations"}))).await;
                assert!(index.model_content.contains("另一个会话"));
                assert!(!index.model_content.contains("第一条问题"));
                let own = tools.execute(&call("own", "get_conversation", json!({}))).await;
                assert!(own.model_content.contains("第一条问题"));
                assert!(!own.model_content.contains("另一个会话"));
            }
            drop(tools);
            // Simulate a failure before the answer was committed.
            retry = (run == "next-a").then(|| turn.user.id.clone());
            let (text, status) = if retry.is_some() { ("", "failed") } else { (answer.as_str(), "completed") };
            db.with_conn(|conn| store::finish_turn(conn, turn, text, status, json!({}))).unwrap();
        }
        let requests = model.requests.into_inner().unwrap();
        assert_eq!(requests.len(), 5);
        let key = requests[0].cache_key.as_deref().unwrap();
        assert!(key.starts_with("coach-") && !key.contains(thread_a.as_deref().unwrap()));
        assert_ne!(requests[1].cache_key.as_deref().unwrap(), key);
        assert_eq!(requests[0].messages[0], requests[1].messages[0]);
        assert!(requests[2].messages.starts_with(&requests[0].messages));
        assert_eq!(requests[2], requests[3]);
        assert_ne!(requests[4].messages[0], requests[0].messages[0]);
        for request in &requests[2..] {
            assert_eq!(request.cache_key.as_deref(), Some(key));
            assert!(!json!(request.messages).to_string().contains("另一个会话"));
        }
    }

    #[tokio::test]
    async fn model_calls_real_tool_without_keyword_and_returns_only_grounded_refs() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        db.with_conn(|conn| {
            conn.execute("INSERT INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at)
                VALUES('p1','reading','imported','样本练习',1,'fp','2026-12-10','2026-12-10')",[])?;
            conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,completed_at,schema_version,created_at,updated_at)
                VALUES('a1','reading','p1','practice','completed','2026-12-10','2026-12-10',1,'2026-12-10','2026-12-10')",[])?;
            Ok(())
        }).unwrap();
        let prompt = "我为什么总错，记住我喜欢先看例子";
        let model = Model {
            batches: vec![vec![
                call("c1", "list_records", json!({"kind":"practice","activity":"reading"})),
                call(
                    "c2",
                    "memory_propose",
                    json!({"text":"我喜欢先看例子"}),
                ),
            ]],
            requests: Mutex::default(),
        };
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let tools = tools::CompanionTools::new(&db, "thread-a", prompt, "assistant1", &emit);
        let mut draft = String::new();
        let cancel = AgentCancelToken::new();
        let reply = run_model(
            &db,
            &model,
            &tools,
            command("fixture-tool", prompt),
            &cancel,
            vec![],
            &mut draft,
            &emit,
        )
        .await;
        assert!(draft.starts_with("我先查一下。"));
        let seen = draft.clone();
        let (text, status, error) = turn_reply(reply, draft, &cancel);
        assert_eq!(text, seen);
        assert!(text.ends_with("这是证据支持的建议。"));
        assert_eq!(status, "completed");
        assert!(error.is_none());
        let trace = tools.into_trace();
        assert_eq!(trace.citations.len(), 1);
        let reference = &trace.citations[0];
        assert_eq!(
            (&*reference.id, reference.asset_id.as_deref()),
            ("a1", Some("p1"))
        );
        assert_eq!(trace.preference.as_deref(), Some("我喜欢先看例子"));
        assert_eq!(trace.trail[0].label, "翻看了最近的阅读练习");
        let events = events.into_inner().unwrap();
        assert_eq!(
            events
                .iter()
                .map(|event| event["event"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "delta",
                "toolStart",
                "toolEnd",
                "toolStart",
                "toolEnd",
                "memoryProposal",
                "delta"
            ]
        );
        assert_eq!(events[1]["data"]["callId"], "c1");
        assert_eq!(events[5]["data"]["card"]["state"], "pending");
        assert_eq!(
            db.with_conn(|conn| Ok(conn.query_row(
                "SELECT count(*) FROM memory_items",
                [],
                |r| r.get::<_, u32>(0)
            )?))
            .unwrap(),
            0
        );
        assert_eq!(
            db.with_conn(|conn| Ok(conn.query_row(
                "SELECT count(*) FROM agent_tool_calls WHERE run_id=?1",
                ["fixture-tool"],
                |r| r.get::<_, u32>(0)
            )?))
            .unwrap(),
            2
        );
        let requests = model.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].cache_key.as_deref().is_some_and(|key| key.starts_with("coach-")));
        assert_eq!(requests[0].cache_key, requests[1].cache_key);
        assert!(requests[1]
            .messages
            .iter()
            .any(|m| matches!(m,AgentMessage::ToolResult{content,..} if content.contains("p1"))));
    }

    #[tokio::test]
    async fn companion_loop_enforces_round_tool_and_output_budgets() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let thread = db
            .with_conn(|conn| {
                let start = store::start_turn(conn, None, "测试", None)?;
                let id = start.thread.id.clone();
                store::finish_turn(conn, start, &"长".repeat(800), "completed", json!({}))?;
                for i in 0..7 {
                    let turn = store::start_turn(conn, Some(&id), &"问".repeat(800), None)?;
                    store::finish_turn(conn, turn, &"答".repeat(800), "completed", json!({"i":i}))?;
                }
                Ok(id)
            })
            .unwrap();
        let cases = [
            (
                "round-budget",
                (0..6)
                    .map(|n| vec![call(&n.to_string(), "get_learner_profile", json!({}))])
                    .collect(),
                true,
            ),
            (
                "tool-budget",
                vec![(0..13)
                    .map(|n| call(&n.to_string(), "get_learner_profile", json!({})))
                    .collect()],
                true,
            ),
            (
                "byte-budget",
                vec![vec![call(
                    "many",
                    "get_conversation",
                    json!({"threadId":thread,"limit":12}),
                )]],
                false,
            ),
        ];
        for (run, batches, closes) in cases {
            let model = Model {
                batches,
                requests: Mutex::default(),
            };
            let emit = |_: Event<'_>| {};
            let tools = tools::CompanionTools::new(&db, &thread, "测试问题", "m", &emit);
            let outcome = run_model(
                &db,
                &model,
                &tools,
                command(run, "测试问题"),
                &AgentCancelToken::new(),
                vec![],
                &mut String::new(),
                &emit,
            )
            .await;
            // A spent budget is answered by a closing call, never an error.
            assert!(outcome.is_ok(), "{run}: {:?}", outcome.as_ref().err());
            let requests = model.requests.into_inner().unwrap();
            let last = requests.last().unwrap();
            assert_eq!(last.tool_choice_none, closes, "{run}");
            assert_eq!(
                matches!(last.messages.last(), Some(AgentMessage::User { content }) if content == ielts_application::LIMIT_NOTICE),
                closes,
                "{run}"
            );
            if run == "tool-budget" {
                let rejected = last.messages.iter().filter(|m| matches!(
                    m, AgentMessage::ToolResult { content, is_error: true, .. }
                        if content.contains("agent.tool_budget_exhausted"))).count();
                assert_eq!(rejected, 1);
            }
            for message in last.messages.iter() {
                if let AgentMessage::ToolResult { content, .. } = message {
                    assert!(content.len() <= 8192);
                    assert!(serde_json::from_str::<Value>(content).is_ok());
                }
            }
        }
    }

    #[tokio::test]
    async fn duplicate_send_replays_and_same_thread_has_one_turn_at_a_time() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let vault =
            AppVault::open(&crate::app::state::test_support::test_paths(temp.path())).unwrap();
        let cancels = AgentCancelRegistry::default();
        let events = Mutex::new(Vec::new());
        let emit = |event: Event<'_>| events.lock().unwrap().push(json!(event));
        let draft = |id: &str, thread_id: Option<String>| SendRequest {
            thread_id,
            content: "测试一轮".into(),
            references: None,
            retry_user_message_id: None,
            client_request_id: id.into(),
        };
        let (first, retry) = tokio::join!(
            send(&db, &vault, &cancels, draft("same", None), &emit),
            send(&db, &vault, &cancels, draft("same", None), &emit)
        );
        assert_eq!(first.err().unwrap().code, "companion.ai_not_configured");
        assert_eq!(retry.err().unwrap().code, "companion.ai_not_configured");
        let thread = db
            .with_conn(|conn| {
                let list = store::list_threads(conn, ThreadQuery::default())?;
                assert_eq!(list.items.len(), 1);
                assert_eq!(list.items[0].message_count, 2);
                Ok(list.items[0].id.clone())
            })
            .unwrap();
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .any(|event| event["event"] == "title"));
        events.lock().unwrap().clear();
        let mismatch = send(&db, &vault, &cancels, draft("same", Some("other".into())), &emit).await;
        assert_eq!(mismatch.err().unwrap().code, "companion.invalid_request");
        let mut collision = draft("same", None);
        collision.content = "另一条新问题".into();
        let mismatch = send(&db, &vault, &cancels, collision, &emit).await;
        assert_eq!(mismatch.err().unwrap().code, "companion.invalid_request");
        assert!(events.lock().unwrap().is_empty());
        let hold = lock_coach_thread(&thread).await;
        let send_again = send(
            &db,
            &vault,
            &cancels,
            draft("later", Some(thread.clone())),
            &emit,
        );
        tokio::pin!(send_again);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(5), &mut send_again)
                .await
                .is_err()
        );
        assert_eq!(
            db.with_conn(|conn| Ok(conn.query_row(
                "SELECT count(*) FROM coach_messages WHERE thread_id=?1",
                params![thread],
                |r| r.get::<_, u32>(0)
            )?))
            .unwrap(),
            2
        );
        drop(hold);
        assert_eq!(
            send_again.await.err().unwrap().code,
            "companion.ai_not_configured"
        );
        assert_eq!(
            db.with_conn(|conn| store::get_detail(conn, &thread, None, None))
                .unwrap()
                .messages
                .len(),
            4
        );
    }
}

#[tokio::test]
async fn companion_duplicate_original_request_waits_for_the_active_retry() {
    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let vault = AppVault::open(&crate::app::state::test_support::test_paths(temp.path())).unwrap();
    let cancels = AgentCancelRegistry::default();
    let key = |id| store::TurnRequest {
        client_request_id: id,
        run_id: id,
        references: &[],
        soul_version: SOUL_VERSION,
    };
    let (thread, user, assistant) = db
        .with_conn(|conn| {
            let turn = store::start_request(conn, None, "问题", None, Some(key("first")))?;
            let (thread, user, assistant) = (
                turn.thread.id.clone(),
                turn.user.id.clone(),
                turn.assistant_id.clone(),
            );
            store::finish_turn(conn, turn, "", "failed", json!({}))?;
            Ok((thread, user, assistant))
        })
        .unwrap();
    let hold = lock_coach_thread(&thread).await;
    let retry = db
        .with_conn(|conn| {
            store::start_request(conn, Some(&thread), "问题", Some(&user), Some(key("retry")))
        })
        .unwrap();
    let emit = |_: Event<'_>| {};
    let duplicate = send(
        &db,
        &vault,
        &cancels,
        SendRequest {
            thread_id: None,
            content: "问题".into(),
            references: None,
            retry_user_message_id: None,
            client_request_id: "first".into(),
        },
        &emit,
    );
    tokio::pin!(duplicate);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(5), &mut duplicate)
            .await
            .is_err()
    );
    db.with_conn(|conn| store::finish_turn(conn, retry, "重试结果", "completed", json!({})))
        .unwrap();
    drop(hold);
    let saved = duplicate.await.unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(saved.thread.id, thread);
    assert_eq!(saved.assistant_message.id, assistant);
    assert_eq!(saved.assistant_message.content, "重试结果");
    assert_eq!(
        db.with_conn(|conn| store::list_threads(conn, ThreadQuery::default()))
            .unwrap()
            .items
            .len(),
        1
    );
}
