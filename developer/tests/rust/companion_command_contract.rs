mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_before_thread_event_persists_the_target_turn_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let paths = crate::app::state::test_support::test_paths(dir.path());
        let vault = AppVault::open(&paths).unwrap();
        let requests = Requests::default();
        let unrelated = requests.begin("other-request", None).unwrap();
        assert!(requests.cancel("first-request".into()));
        let events = Mutex::new(Vec::new());
        let result = send(
            &db,
            &vault,
            &requests,
            SendRequest {
                thread_id: None,
                content: "你好".into(),
                retry_user_message_id: None,
                client_request_id: "first-request".into(),
            },
            &|event| events.lock().unwrap().push(json!(event)),
        )
        .await;
        let result = result.unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(result.assistant_message.status, "cancelled");
        assert_eq!(events.lock().unwrap()[0]["event"], "thread");
        assert!(
            tokio::time::timeout(Duration::from_millis(5), unrelated.stop.notified())
                .await
                .is_err()
        );
        let saved = db
            .with_conn(|conn| store::get_detail(conn, &result.thread.id, None, None))
            .unwrap();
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
            &Requests::default(),
            SendRequest {
                thread_id: None,
                content: "下一步该怎么复习？".into(),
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
    fn tool_events_and_reopened_trail_use_the_same_completed_summary() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let mut events = Vec::new();
        let events = Mutex::new(&mut events);
        let mut trail = Vec::new();
        read_recent_attempts(
            &db,
            Activity::Reading,
            &|event| events.lock().unwrap().push(json!(event)),
            &mut trail,
        )
        .unwrap();
        let events = events.into_inner().unwrap();
        assert_eq!(events[0]["event"], "toolStart");
        assert_eq!(events[0]["data"]["label"], "翻看最近的阅读练习");
        assert_eq!(events[1]["event"], "toolEnd");
        assert_eq!(events[1]["data"]["callId"], events[0]["data"]["callId"]);
        let result = db
            .with_conn(|conn| {
                let turn = store::start_turn(conn, None, "帮我看看最近阅读", None)?;
                store::finish_turn(
                    conn,
                    turn,
                    "还没有阅读记录。",
                    "completed",
                    json!({"toolTrail": trail}),
                )
            })
            .unwrap();
        let reopened = db
            .with_conn(|conn| store::get_detail(conn, &result.thread.id, None, None))
            .unwrap();
        let persisted = &reopened.messages[1].tool_trail.as_ref().unwrap()[0];
        assert_eq!(persisted["label"], "翻看了最近的阅读练习");
        assert_eq!(persisted["summary"], "翻看了最近的阅读练习 · 找到 0 次练习");
        assert_eq!(persisted["summary"], events[1]["data"]["summary"]);
    }
}
