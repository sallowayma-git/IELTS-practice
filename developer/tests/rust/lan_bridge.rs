use std::sync::Arc;

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::mock_builder;
use tauri::WebviewWindowBuilder;

use super::support::{allow_test_commands, FakeHost};
use crate::lan::bridge;
use crate::lan::channels::{intercept, remap};
use crate::lan::host::{Host, TauriHost};
use crate::lan::hub::Hub;

fn json_body(text: &str) -> InvokeResponseBody {
    InvokeResponseBody::Json(text.into())
}

fn channel_of(value: &Value) -> u32 {
    value.as_str().unwrap()["__CHANNEL__:".len()..].parse().unwrap()
}

#[tokio::test]
async fn a_denied_command_never_reaches_the_host() {
    let host = FakeHost::default();
    let hub = Arc::new(Hub::new());
    for cmd in ["lan_stop", "plugin:window|close", "ai_upsert_config", ""] {
        let reply = bridge::run(&host, allow_test_commands, &hub, cmd, json!({})).await;
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["error"]["code"], "lan.forbidden", "{cmd}");
    }
    assert_eq!(host.call_count(), 0);
}

#[tokio::test]
async fn an_allowed_command_round_trips_value_and_rejection() {
    let host = FakeHost::default();
    let hub = Arc::new(Hub::new());
    let ok = bridge::run(&host, allow_test_commands, &hub, "echo", json!({ "a": 1 })).await;
    assert_eq!(ok, json!({ "ok": true, "value": { "a": 1 } }));
    let err = bridge::run(&host, allow_test_commands, &hub, "fail", Value::Null).await;
    assert_eq!(err, json!({ "ok": false, "error": { "code": "x.failed", "message": "nope" } }));
}

#[tokio::test]
async fn channels_are_remapped_and_survive_the_session() {
    let host = FakeHost::default();
    let hub = Arc::new(Hub::new());
    let args = json!({ "request": { "x": 1 }, "onEvent": "__CHANNEL__:4000000001", "list": ["__CHANNEL__:7", "text"] });
    let reply = bridge::run(&host, allow_test_commands, &hub, "echo", args).await;
    let sent = &reply["value"];
    let (first, second) = (channel_of(&sent["onEvent"]), channel_of(&sent["list"][0]));
    assert!(first != 4_000_000_001 && second != 7 && first != second);
    assert_eq!(sent["list"][1], "text");

    // Output for the server id reaches the tablet under the client's id.
    assert!(intercept(CallbackFn(first), 3, &json_body(r#"{"k":"v"}"#)));
    let (frames, _rx) = hub.attach(None).unwrap();
    let message: Value = serde_json::from_str(&frames[0].1).unwrap();
    assert_eq!(message, json!({ "type": "channel", "id": 4_000_000_001u32, "index": 3, "message": { "k": "v" } }));

    // After the session ends the id is still claimed, and nothing is delivered.
    hub.close();
    assert!(intercept(CallbackFn(first), 4, &json_body("1")));
    drop(hub);
    assert!(intercept(CallbackFn(second), 0, &json_body("1")));
}

#[test]
fn ids_the_server_never_issued_are_left_to_the_desktop() {
    assert!(!intercept(CallbackFn(123), 0, &json_body("1")));
}

#[test]
fn only_whole_channel_strings_are_remapped() {
    let hub = Arc::new(Hub::new());
    let mut args = json!({ "a": "see __CHANNEL__:5", "b": "__CHANNEL__:x", "c": "__CHANNEL__:" });
    let before = args.clone();
    remap(&mut args, &hub);
    assert_eq!(args, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn tauri_host_forwards_to_the_main_webview_with_the_real_acl() {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![crate::commands::modes::timer_read])
        .build(tauri::generate_context!())
        .expect("mock app");
    WebviewWindowBuilder::new(&app, "main", Default::default()).build().expect("main webview");
    let host = TauriHost(app.handle().clone());

    let rejected = host.invoke("timer_read", json!({})).await.unwrap_err();
    assert!(rejected.to_string().contains("missing required key"), "{rejected}");

    let timer = json!({
        "source": "single", "anchorMs": 1, "effectiveStartTimeMs": 1, "mode": "elapsed",
        "pausedOffsetMs": 0, "running": true
    });
    let value = host.invoke("timer_read", json!({ "timer": timer, "nowMs": 5001 })).await.unwrap();
    assert_eq!(value["data"]["elapsedSeconds"], 5);

    // A command outside the capability is stopped by Tauri itself as well.
    let denied = host.invoke("lan_status_not_registered", json!({})).await.unwrap_err();
    assert!(denied.to_string().to_lowercase().contains("not allowed") || denied.to_string().contains("not found"), "{denied}");
    let _ = InvokeBody::default();
}
