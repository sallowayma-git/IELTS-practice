#[test]
fn companion_ipc_is_available_only_to_the_local_main_view() {
    use serde_json::json;
    for (command, body) in [
        ("companion_profile_get", json!({})),
        ("companion_profile_set_name", json!({"name":"新名字"})),
        ("companion_threads_list", json!({"request":{}})),
        ("companion_thread_get", json!({"threadId":"missing"})),
        (
            "companion_thread_rename",
            json!({"threadId":"missing","title":"新标题"}),
        ),
        (
            "companion_thread_pin",
            json!({"threadId":"missing","pinned":true}),
        ),
        ("companion_thread_delete", json!({"threadId":"missing"})),
        (
            "companion_send",
            json!({"request":{"content":"","clientRequestId":"test"}}),
        ),
        ("companion_cancel", json!({"clientRequestId":"test"})),
        ("companion_schedule_undo", json!({"messageId":"missing"})),
        ("companion_goal_undo", json!({"messageId":"missing"})),
    ] {
        let result = invoke(command, InvokeBody::Json(body.clone()));
        assert!(result.is_ok(), "{command}: {result:?}");
        let remote = invoke_at(
            command,
            InvokeBody::Json(body),
            "idictation-product",
            "https://www.idictation.cn/main/book",
        )
        .unwrap_err();
        assert!(remote.contains("not allowed"), "{command}: {remote}");
    }
}
