//! The real capability file, compiled into the real context, gates app
//! commands: the webview reaches only what `capabilities/main.json` allows.

use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::WebviewWindowBuilder;

use crate::app::state::test_support::test_db;
use crate::commands;

include!("../../developer/tests/rust/writing_lexical_ipc.rs");
include!("../../developer/tests/rust/companion_ipc_contract.rs");

/// The origin Tauri serves the bundled frontend from; anything else is remote.
const LOCAL_ORIGIN: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};

/// Invoke a command in a mock app whose main webview is at the local origin.
/// The temp directory outlives the app, which owns the migrated database.
fn invoke(cmd: &str, body: InvokeBody) -> Result<serde_json::Value, String> {
    invoke_at(cmd, body, "main", LOCAL_ORIGIN)
}

fn invoke_at(cmd: &str, body: InvokeBody, label: &str, origin: &str) -> Result<serde_json::Value, String> {
    let directory = tempfile::tempdir().expect("temp dir for the mock database");
    invoke_with_db(cmd, body, label, origin, test_db(directory.path()))
}

fn invoke_with_db(cmd: &str, body: InvokeBody, label: &str, origin: &str, db: crate::app::state::AppDb) -> Result<serde_json::Value, String> {
    let paths = crate::app::state::test_support::test_paths(db.path.parent().unwrap());
    let app = mock_builder()
        .manage(crate::app::state::AppVault::open(&paths).unwrap())
        .manage(paths)
        .manage(db)
        .manage(crate::agent::AgentCancelRegistry::default())
        .manage(commands::writing::WritingLexicalWork::default())
        .invoke_handler(tauri::generate_handler![
            commands::modes::timer_read,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_events_verify,
            commands::settings::upsert_setting,
            commands::settings::list_settings,
            commands::soul::soul_get,
            commands::soul::soul_update,
            commands::soul::soul_undo,
            commands::soul::soul_restore,
            commands::soul::soul_delete_revision,
            commands::vocabulary_books::vocab_list_metadata,
            commands::vocabulary_books::vocab_restore_progress,
            commands::vocabulary_books::vocab_merge_wordlist,
            commands::writing::writing_generate_lexical,
            commands::prompt_profiles::prompt_points_list,
            commands::prompt_profiles::prompt_profiles_state,
            commands::prompt_profiles::prompt_profile_item_get,
            commands::prompt_profiles::prompt_profile_item_save,
            commands::prompt_profiles::prompt_profile_create,
            commands::prompt_profiles::prompt_profile_activate,
            commands::prompt_profiles::prompt_profile_rename,
            commands::prompt_profiles::prompt_profile_delete,
            commands::companion::companion_profile_get,
            commands::companion::companion_profile_set_name,
            commands::companion::companion_threads_list,
            commands::companion::companion_thread_get,
            commands::companion::companion_thread_rename,
            commands::companion::companion_thread_pin,
            commands::companion::companion_thread_delete,
            commands::companion::companion_send,
            commands::companion::companion_cancel,
            commands::companion::companion_schedule_undo,
            commands::companion::companion_goal_undo,
        ])
        .build(tauri::generate_context!())
        .expect("mock app builds with the real context");
    let webview = WebviewWindowBuilder::new(&app, label, Default::default())
        .build()
        .expect("main webview");
    get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: origin.parse().unwrap(),
            body,
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize().unwrap())
    .map_err(|error| error.to_string())
}

#[test]
fn product_window_cannot_reach_local_commands() {
    let error = invoke_at("soul_get", InvokeBody::default(),
        "idictation-product", "https://www.idictation.cn/main/book").unwrap_err();
    assert!(error.contains("not allowed"), "{error}");
    let error = invoke_at("soul_get", InvokeBody::default(),
        "main", "https://www.idictation.cn/main/book").unwrap_err();
    assert!(error.contains("not allowed"), "{error}");
}

#[test]
fn vocabulary_list_metadata_is_local_only() {
    for label in ["main", "idictation-product"] {
        let error = invoke_at(
            "vocab_list_metadata",
            InvokeBody::default(),
            label,
            "https://www.idictation.cn/main/book",
        ).unwrap_err();
        assert!(error.contains("not allowed"), "{error}");
    }
}

#[test]
fn allowed_command_reaches_its_handler() {
    // Missing arguments are rejected by the handler, i.e. after the ACL let it through.
    let error = invoke("timer_read", InvokeBody::default()).unwrap_err();
    assert!(error.contains("missing required key"), "{error}");
}

#[test]
fn vocabulary_progress_is_restored_through_the_local_ipc() {
    use serde_json::json;
    let progress = json!({
        "type": "progress", "version": "0.6.2-fix", "listId": "custom", "name": "Fixture custom book",
        "config": { "dailyNew": 7, "reviewLimit": 19 },
        "words": [{
            "word": "embassy", "meaning": "Custom fixture definition", "note": "Custom fixture note",
            "box": 4, "correctCount": 5, "easeFactor": 2.7, "interval": 15, "repetitions": 4,
            "lastReviewed": "2026-09-08T01:00:00.000Z", "nextReview": "2026-09-23T01:00:00.000Z"
        }]
    });
    let directory = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let db = test_db(directory.path());
        let path = db.path.clone();
        let restored = invoke_with_db("vocab_restore_progress", InvokeBody::Json(json!({ "progress": progress })),
            "main", LOCAL_ORIGIN, db).expect("local backup restore passes the ACL and commits");
        assert_eq!(restored, json!("custom"));
        let conn = rusqlite::Connection::open(path).unwrap();
        let items = ielts_db::list_vocab(&conn, 10, 0).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].term, "embassy");
        let id = &items[0].id;
        let notes = ielts_db::get_setting(&conn, "frontend-preferences", "vocabulary-notes").unwrap().unwrap().value;
        let state = items[0].review.as_ref().expect("the exported review is the word's memory");
        let content = ielts_db::get_setting(&conn, "vocabulary-list-content", "custom").unwrap().unwrap().value;
        assert_eq!(state.correct_count, 5);
        assert_eq!(state.interval_days, 15);
        assert_eq!(content[id]["definition"], "Custom fixture definition");
        assert_eq!(notes["custom"][id], "Custom fixture note");
    }
}

#[test]
fn vocabulary_wordlist_is_merged_through_the_local_ipc() {
    use serde_json::json;
    let directory = tempfile::tempdir().unwrap();
    let db = test_db(directory.path());
    let path = db.path.clone();
    let response = invoke_with_db(
        "vocab_merge_wordlist",
        InvokeBody::Json(json!({ "listId": "custom", "entries": [
            { "term": "orchard", "definition": "果园" }, { "term": "vineyard", "definition": "葡萄园" }
        ] })),
        "main", LOCAL_ORIGIN, db,
    ).expect("local wordlist import passes the ACL and commits");
    assert_eq!(response, json!({ "added": 2, "updated": 0, "unchanged": 0 }));
    let conn = rusqlite::Connection::open(path).unwrap();
    let order = ielts_db::get_setting(&conn, "vocabulary-list-order", "custom").unwrap().unwrap().value;
    let terms: Vec<_> = order.as_array().unwrap().iter().map(|id| {
        ielts_db::get_vocab(&conn, id.as_str().unwrap()).unwrap().term
    }).collect();
    assert_eq!(terms, ["orchard", "vineyard"]);
}

#[test]
fn list_content_is_saved_through_upsert_setting_and_read_back() {
    use serde_json::json;
    let directory = tempfile::tempdir().unwrap();
    let call = |cmd: &str, body: serde_json::Value| {
        invoke_with_db(cmd, InvokeBody::Json(body), "main", LOCAL_ORIGIN, test_db(directory.path()))
            .unwrap_or_else(|error| panic!("{cmd} passes the ACL: {error}"))
    };
    let save = |value: serde_json::Value| call("upsert_setting",
        json!({ "cmd": { "namespace": "vocabulary-list-content", "key": "custom", "value": value } }));

    let first = json!({ "w1": { "importance": 2, "phonetic": "/a/" }, "w2": { "definition": "old" } });
    assert_eq!(save(first)["ok"], json!(true));
    // saveListContent rewrites the whole object with one item patched.
    let next = json!({ "w1": { "importance": 2, "phonetic": "/a/" }, "w2": { "definition": "new", "example": null } });
    assert_eq!(save(next.clone())["ok"], json!(true));

    let listed = call("list_settings", json!({ "namespace": "vocabulary-list-content" }));
    let rows = listed["data"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["key"], json!("custom"));
    assert_eq!(rows[0]["value"], next);
    assert_eq!(rows[0]["value"]["w1"], json!({ "importance": 2, "phonetic": "/a/" }));

    for bad in [json!([]), json!({ "w1": "text" }), json!({ "w1": null })] {
        let refused = save(bad);
        assert_eq!(refused["ok"], json!(false));
        assert_eq!(refused["error"]["code"], json!("settings.invalid_list_content"));
    }
    let order = call("upsert_setting",
        json!({ "cmd": { "namespace": "vocabulary-list-order", "key": "custom", "value": ["w1"] } }));
    assert_eq!(order["error"]["code"], json!("settings.forbidden"));
    let kept = call("list_settings", json!({ "namespace": "vocabulary-list-content" }));
    assert_eq!(kept["data"][0]["value"], next);
}

#[test]
fn prompt_profile_commands_round_trip_through_the_local_ipc() {
    use serde_json::json;
    let directory = tempfile::tempdir().unwrap();
    let call = |cmd: &str, body: serde_json::Value| {
        invoke_with_db(cmd, InvokeBody::Json(body), "main", LOCAL_ORIGIN, test_db(directory.path()))
            .unwrap_or_else(|error| panic!("{cmd} passes the ACL: {error}"))
    };

    let points = call("prompt_points_list", json!({}));
    let catalog = points["data"].as_array().unwrap();
    assert_eq!(catalog.len(), ielts_domain::PROMPT_POINTS.len());
    assert!(catalog.iter().any(|point| point["pointId"] == "coach.companion"));
    assert_eq!(points["data"][0]["pointId"], "writing.task1_scoring");
    assert_eq!(points["data"][0]["group"], "writing");
    let text = points.to_string();
    assert!(!text.contains("examiner") && !text.contains("You are"), "catalog must not leak built-in prompts");

    let state = call("prompt_profiles_state", json!({}));
    assert_eq!(state["data"], json!({ "activeId": null, "profiles": [] }));

    let saved = call("prompt_profile_item_save", json!({ "pointId": "coach.reading", "body": "多用比喻" }));
    let profile = &saved["data"]["profiles"][0];
    assert_eq!(profile["name"], json!(null));
    assert_eq!(profile["isActive"], json!(true));
    assert_eq!(profile["customizedPoints"], json!(["coach.reading"]));
    assert_eq!(saved["data"]["activeId"], profile["id"]);
    let item = call("prompt_profile_item_get", json!({ "pointId": "coach.reading" }));
    assert_eq!(item["data"], json!({ "body": "多用比喻" }));

    let rejected = call("prompt_profile_item_save", json!({ "pointId": "coach.unknown", "body": "x" }));
    assert_eq!(rejected["ok"], json!(false));
}

#[test]
fn host_only_command_is_refused_by_the_acl() {
    let error = invoke("learning_events_verify", InvokeBody::default()).unwrap_err();
    assert!(error.contains("not allowed"), "{error}");
}

#[test]
fn allowed_soul_commands_reach_their_handlers() {
    let snapshot = invoke("soul_get", InvokeBody::default()).expect("soul_get passes the ACL");
    assert_eq!(snapshot["ok"], serde_json::json!(true));
    assert_eq!(snapshot["data"]["profile"], serde_json::json!({}));

    let response = invoke(
        "soul_update",
        InvokeBody::Json(serde_json::json!({ "fields": "not an object" })),
    )
    .expect("soul_update passes the ACL");
    assert_eq!(response["ok"], serde_json::json!(false));
    assert_eq!(
        response["error"]["code"],
        serde_json::json!("soul.update_failed")
    );

    let response = invoke(
        "soul_undo",
        InvokeBody::Json(serde_json::json!({ "revisionId": "soul-missing" })),
    )
    .expect("soul_undo passes the ACL");
    assert_eq!(response["ok"], serde_json::json!(false));
    assert_eq!(
        response["error"]["code"],
        serde_json::json!("soul.undo_failed")
    );

    let response = invoke(
        "soul_restore",
        InvokeBody::Json(serde_json::json!({ "revisionId": "soul-missing", "target": "before" })),
    )
    .expect("soul_restore passes the ACL");
    assert_eq!(response["ok"], serde_json::json!(false));
    assert_eq!(
        response["error"]["code"],
        serde_json::json!("soul.restore_failed")
    );

    let response = invoke(
        "soul_delete_revision",
        InvokeBody::Json(serde_json::json!({ "revisionId": "soul-missing" })),
    )
    .expect("soul_delete_revision passes the ACL");
    assert_eq!(response["ok"], serde_json::json!(false));
    assert_eq!(
        response["error"]["code"],
        serde_json::json!("soul.delete_failed")
    );
}

#[test]
fn allowed_soul_update_still_rejects_missing_arguments() {
    let error = invoke("soul_update", InvokeBody::default()).unwrap_err();
    assert!(error.contains("missing required key"), "{error}");
    assert!(!error.contains("not allowed"), "{error}");
}
