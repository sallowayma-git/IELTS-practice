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
        };
        assert_eq!(
            profile.suggestions(today),
            [
                "帮我复盘最近的阅读错题",
                "离考试还有 1 天，接下来怎么练？",
                "我的写作最该先改哪一项？"
            ]
        );
        let time = today.and_hms_opt(9, 0, 0).unwrap();
        assert!(profile
            .greeting("新名字", time)
            .starts_with("早上好，小林，我是 新名字。"));
        assert_eq!(
            profile.greeting("新名字", time),
            profile.greeting("新名字", time)
        );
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
        assert!(saved.greeting.contains("小林"));
        let prompt = db
            .with_conn(|conn| {
                let name = store::name(conn)?;
                Ok(context(&name, None, &json!({}), vec![], 0, "你好", 0).system)
            })
            .unwrap();
        assert_eq!(prompt.lines().next(), Some("# 小林"));
        assert!(prompt.contains("你是 小林，IELTS EVO"));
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
        let result = tools.execute(&call("feedback", "get_writing_feedback", json!({"attemptId":"essay"}))).await;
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
        let search = call("search", "search_recall", json!({"query":"private","sources":["message"]}));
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
                let general = tools.execute(&call("search", "search_recall", json!({"query":"另一个会话"}))).await;
                assert!(!general.model_content.contains("另一个会话"));
                let index = tools.execute(&call("list", "list_recent_conversations", json!({}))).await;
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
                call("c1", "list_recent_practice", json!({"activity":"reading"})),
                call(
                    "c2",
                    "remember_preference",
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
        let (text, status, error) = turn_reply(reply, draft, &cancel);
        assert_eq!(text, "这是证据支持的建议。");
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
                Some("agent.max_rounds_exceeded"),
            ),
            (
                "tool-budget",
                vec![(0..13)
                    .map(|n| call(&n.to_string(), "get_learner_profile", json!({})))
                    .collect()],
                Some("agent.max_tool_calls_exceeded"),
            ),
            (
                "byte-budget",
                vec![vec![call(
                    "many",
                    "get_conversation",
                    json!({"threadId":thread,"limit":12}),
                )]],
                None,
            ),
        ];
        for (run, batches, code) in cases {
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
            assert_eq!(outcome.as_ref().err().map(|e| e.code.as_str()), code);
            for message in model
                .requests
                .into_inner()
                .unwrap()
                .last()
                .unwrap()
                .messages
                .iter()
            {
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
