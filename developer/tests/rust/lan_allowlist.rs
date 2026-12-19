use serde_json::{json, Value};

use crate::lan::allowlist::{listed, permits};

fn registered_commands() -> Vec<String> {
    let lib = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).unwrap();
    let start = lib.find("generate_handler![").unwrap();
    let end = start + lib[start..].find("])").unwrap();
    lib[start..end]
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.starts_with("//") && line.contains("::"))
        .map(|line| line.trim_end_matches(',').rsplit("::").next().unwrap().to_owned())
        .collect()
}

#[test]
fn list_is_sorted_registered_and_free_of_lan_commands() {
    let list = listed();
    assert!(list.windows(2).all(|pair| pair[0] < pair[1]), "ALLOWED must be sorted and unique");
    let registered = registered_commands();
    for name in list {
        assert!(registered.iter().any(|known| known == name), "{name} is not registered in lib.rs");
        assert!(!name.starts_with("lan_"), "{name} must stay desktop-only");
        assert!(!name.starts_with("plugin:"), "{name}");
    }
}

#[test]
fn tablet_can_read_book_members_with_the_same_scope_as_book_words() {
    let args = json!({ "bookId": "b", "unitId": "u" });
    assert!(permits("vocab_book_member_ids", &args));
    assert!(permits("vocab_book_words", &args));
}

#[test]
fn desktop_commands_are_denied() {
    for name in [
        "ai_upsert_config", "ai_list_configs", "set_secret", "clear_history", "delete_history_attempts",
        "export_history", "import_backup_path", "install_update", "ota_check", "idictation_open_login",
        "lan_stop", "lan_start", "lan_status", "lan_disconnect", "lan_resolve_pair", "plugin:window|close",
        "device_sync", "plugin:event|listen", "not_a_command", "",
        "vocab_expressions", "vocab_expression_progress", "vocab_expression_history", "vocab_expression_results",
    ] {
        assert!(!permits(name, &json!({})), "{name} must be denied");
    }
}

#[test]
fn plain_listed_commands_are_allowed() {
    let plain = listed().iter().find(|name| {
        !["list_settings", "upsert_setting", "coach_notebook_preference_queue", "vocab_remove_list_items"].contains(name)
    });
    assert!(permits(plain.unwrap(), &json!({})));
}

fn list(args: Value) -> bool {
    permits("list_settings", &args)
}

#[test]
fn list_settings_needs_a_known_namespace() {
    for namespace in ["frontend-preferences", "app", "vocabulary-list-content", "vocabulary-list-order", "vocabulary-spelling"] {
        assert!(list(json!({ "namespace": namespace })), "{namespace}");
    }
    for args in [json!({}), json!({ "namespace": null }), json!({ "namespace": "ai_sub" }), json!({ "namespace": 3 }),
        json!(null), json!({ "Namespace": "app" })] {
        assert!(!list(args.clone()), "{args}");
    }
}

fn upsert(namespace: &str, key: &str) -> bool {
    permits("upsert_setting", &json!({ "cmd": { "namespace": namespace, "key": key, "value": 1 } }))
}

#[test]
fn upsert_setting_is_limited_to_tablet_preferences() {
    assert!(upsert("frontend-preferences", "reading-font-size"));
    assert!(upsert("app", "practice.readingCoach.enabled"));
    assert!(upsert("vocabulary-list-content", "custom"));
    assert!(!upsert("vocabulary-list-order", "custom"));
    assert!(!upsert("frontend-preferences", "ui-appearance"));
    assert!(!upsert("frontend-preferences", "otaAutoCheck"));
    assert!(!upsert("app", "theme"));
    assert!(!upsert("app", "practice.readingCoach.enabled "));
    assert!(!upsert("secret_refs", "k"));
    for args in [json!({}), json!({ "cmd": null }), json!({ "cmd": { "namespace": "app" } }),
        json!({ "namespace": "app", "key": "practice.readingCoach.enabled" })] {
        assert!(!permits("upsert_setting", &args), "{args}");
    }
}

#[test]
fn preference_queue_cannot_toggle_auto_saving() {
    let action = |kind: &str| permits("coach_notebook_preference_queue", &json!({ "action": { "kind": kind, "enabled": false } }));
    assert!(action("list") && action("seen") && action("undo"));
    assert!(!action("enable") && !action("Enable") && !action("List"));
    for args in [json!({}), json!({ "action": "list" }), json!({ "action": {} })] {
        assert!(!permits("coach_notebook_preference_queue", &args), "{args}");
    }
}

#[test]
fn removing_list_items_needs_an_item_id() {
    let remove = |args: Value| permits("vocab_remove_list_items", &args);
    assert!(remove(json!({ "listId": "l", "itemId": "w1" })));
    assert!(!remove(json!({ "listId": "l", "itemId": null })));
    assert!(!remove(json!({ "listId": "l" })));
    assert!(!remove(json!({ "listId": "l", "itemId": "" })));
    assert!(!remove(json!({ "listId": "l", "itemId": 5 })));
    assert!(!remove(json!({ "listId": "l", "itemId": "w1", "item_id": null })));
    assert!(!remove(json!({ "list_id": "l", "item_id": "w1" })));
}
