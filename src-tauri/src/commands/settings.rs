//! Settings + secret-ref commands (Phase 4).
//! Secrets go to vault; SQLite stores refs only.

use ielts_domain::dto::{
    CommandResponse, SecretRef, SetSecretCommand, SettingEntry, UpsertSettingCommand,
};
use ielts_domain::ErrorEnvelope;
use tauri::State;

use crate::app::state::{AppDb, AppVault};

fn map_db_err(err: ielts_db::DbError) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "db.error".into(),
        message: err.to_string(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

fn valid_frontend_keys(namespace: Option<&str>, keys: &[String]) -> bool {
    namespace == Some("frontend-preferences")
        && keys.len() <= 64
        && keys.iter().all(|key| check_webview_setting("frontend-preferences", key).is_ok())
}

#[tauri::command]
pub fn list_settings(
    db: State<'_, AppDb>,
    namespace: Option<String>,
    keys: Option<Vec<String>>,
) -> CommandResponse<Vec<SettingEntry>> {
    if let Some(mut keys) = keys {
        if !valid_frontend_keys(namespace.as_deref(), &keys) {
            return CommandResponse::failure(ErrorEnvelope::new(
                "settings.invalid_keys",
                "select up to 64 frontend preference keys",
                false,
            ));
        }
        keys.sort_unstable();
        keys.dedup();
        return match db.with_conn(|conn| ielts_db::get_frontend_preferences(conn, &keys)) {
            Ok(entries) => CommandResponse::success(entries),
            Err(error) => CommandResponse::failure(map_db_err(error)),
        };
    }
    match db.with_conn(|conn| ielts_db::list_settings(conn, namespace.as_deref())) {
        Ok(mut v) => {
            v.retain(|entry| entry.namespace != "idictation.reading.pending");
            CommandResponse::success(v)
        }
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

/// Namespaces the webview writes (see `apps/writing-vue/src`, `upsertSetting`).
/// Everything else is host state: `secret_refs` (keychain references),
/// `weekly_digest` (model output), `reading_draft`, `features`, and so on.
/// `vocabulary-list-order` stays host-owned: membership goes through vocab commands.
const WEBVIEW_WRITABLE_NAMESPACES: &[&str] =
    &["app", "frontend-preferences", "vocabulary-list-content", "expression-study"];
const MAX_SETTING_KEY_CHARS: usize = 200;

/// The host's allow-list for interface writes. Pure, so it is unit-tested.
pub(crate) fn check_webview_setting(namespace: &str, key: &str) -> Result<(), String> {
    if !WEBVIEW_WRITABLE_NAMESPACES.contains(&namespace) {
        return Err(format!(
            "setting namespace {namespace:?} is not writable from the interface"
        ));
    }
    if key.trim().is_empty() || key.chars().count() > MAX_SETTING_KEY_CHARS {
        return Err("setting key must be 1-200 characters".into());
    }
    Ok(())
}

const HISTORY_WIDGETS: &[&str] = &[
    "reading-trend",
    "writing-trend",
    "writing-radar",
    "writing-criteria",
    "question-mix",
    "score-trends",
    "practice-rhythm",
    "practice-heatmap",
    "passages",
    "accuracy",
    "duration",
    "hesitation",
    "revisions",
    "slow-revisions",
    "edit-time",
    "speed",
    "stability",
    "hours",
    "recent-performance",
    "review-priority",
];

/// Widget settings are written as one row so order and widths commit together.
fn validate_history_widgets(value: &serde_json::Value) -> Result<(), &'static str> {
    if !matches!(
        value.get("limit").and_then(|limit| limit.as_u64()),
        Some(5 | 15 | 30)
    ) {
        return Err("trend range must be 5, 15 or 30");
    }
    let widgets = value
        .get("widgets")
        .and_then(|widgets| widgets.as_array())
        .ok_or("widgets must be a list")?;
    let mut seen = std::collections::HashSet::new();
    for widget in widgets {
        let id = widget
            .get("id")
            .and_then(|id| id.as_str())
            .filter(|id| HISTORY_WIDGETS.contains(id))
            .ok_or("unknown history widget")?;
        if id == "score-trends" {
            let activities = widget
                .get("activities")
                .and_then(|value| value.as_array())
                .filter(|values| (1..=3).contains(&values.len()))
                .ok_or("select at least one trend subject")?;
            let mut subjects = std::collections::HashSet::new();
            for activity in activities {
                if !matches!(activity.as_str(), Some("reading" | "listening" | "writing"))
                    || !subjects.insert(activity.as_str())
                {
                    return Err("trend subjects must be unique IELTS subjects");
                }
            }
        }
        if !seen.insert(id) {
            return Err("each history widget may appear only once");
        }
        if !matches!(
            widget.get("width").and_then(|width| width.as_str()),
            Some("standard" | "wide")
        ) {
            return Err("widget width must be standard or wide");
        }
    }
    Ok(())
}

/// List content is one object per list: item id -> that item's fields.
fn validate_list_content(value: &serde_json::Value) -> Result<(), &'static str> {
    let items = value.as_object().ok_or("list content must be an object")?;
    if items.values().all(serde_json::Value::is_object) {
        Ok(())
    } else {
        Err("each list content entry must be an object")
    }
}

#[tauri::command]
pub fn upsert_setting(
    db: State<'_, AppDb>,
    cmd: UpsertSettingCommand,
) -> CommandResponse<SettingEntry> {
    if let Err(message) = check_webview_setting(&cmd.namespace, &cmd.key) {
        return CommandResponse::failure(ErrorEnvelope {
            code: "settings.forbidden".into(),
            message,
            retryable: false,
            context: None,
            cause_id: None,
        });
    }
    if cmd.namespace == "frontend-preferences" && matches!(cmd.key.as_str(), "history-widgets" | "history-dashboard") {
        if let Err(message) = validate_history_widgets(&cmd.value) {
            return CommandResponse::failure(ErrorEnvelope {
                code: "settings.invalid_history_widgets".into(),
                message: message.into(),
                retryable: false,
                context: None,
                cause_id: None,
            });
        }
    }
    if cmd.namespace == "vocabulary-list-content" {
        if let Err(message) = validate_list_content(&cmd.value) {
            return CommandResponse::failure(ErrorEnvelope {
                code: "settings.invalid_list_content".into(),
                message: message.into(),
                retryable: false,
                context: None,
                cause_id: None,
            });
        }
    }
    match db.with_conn(|conn| ielts_db::upsert_setting(conn, &cmd.namespace, &cmd.key, &cmd.value)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub fn save_model_temperatures(
    db: State<'_, AppDb>,
    cmd: serde_json::Map<String, serde_json::Value>,
) -> CommandResponse<bool> {
    match db.with_conn(|conn| ielts_db::save_model_temperatures(conn, &cmd)) {
        Ok(()) => CommandResponse::success(true),
        Err(ielts_db::DbError::Validation(message)) => CommandResponse::failure(
            ErrorEnvelope::new("settings.invalid_temperature", message, false),
        ),
        Err(error) => CommandResponse::failure(map_db_err(error)),
    }
}

fn check_webview_secret_name(name: &str) -> Result<(), ErrorEnvelope> {
    const SUBSCRIPTION_PREFIX: &[u8] = b"ai.sub.";
    if name
        .as_bytes()
        .get(..SUBSCRIPTION_PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(SUBSCRIPTION_PREFIX))
    {
        return Err(ErrorEnvelope::new(
            "settings.forbidden",
            "订阅登录凭据由供应商登录管理",
            false,
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn set_secret(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    cmd: SetSecretCommand,
) -> CommandResponse<SecretRef> {
    if let Err(error) = check_webview_secret_name(&cmd.name) {
        return CommandResponse::failure(error);
    }
    let ref_id = match vault.0.set_secret(&cmd.name, &cmd.secret) {
        Ok(r) => r,
        Err(e) => return CommandResponse::failure(map_db_err(e)),
    };
    match db.with_conn(|conn| ielts_db::put_secret_ref(conn, &cmd.name, &ref_id)) {
        Ok(r) => CommandResponse::success(r),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub fn list_secret_refs(db: State<'_, AppDb>) -> CommandResponse<Vec<SecretRef>> {
    match db.with_conn(|conn| ielts_db::list_secret_refs(conn)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::check_webview_setting;

    #[test]
    fn selected_keys_are_restricted_to_frontend_preferences() {
        let key = ["ui-appearance".to_string()];
        let prefs = Some("frontend-preferences");
        assert!(super::valid_frontend_keys(prefs, &key));
        assert!(super::valid_frontend_keys(prefs, &[]));
        assert!(!super::valid_frontend_keys(prefs, &["  ".into()]));
        assert!(!super::valid_frontend_keys(prefs, &vec!["a".into(); 65]));
        for namespace in [None, Some("idictation.reading.pending"), Some("secret_refs"), Some("ai")] {
            assert!(!super::valid_frontend_keys(namespace, &key));
        }
    }

    #[test]
    fn subscription_credentials_are_reserved_from_generic_secret_commands() {
        for name in [
            "ai.sub.",
            "AI.Sub.fixture.access_token",
            "ai.sUB.fixture.refresh_token",
        ] {
            assert!(super::check_webview_secret_name(name).is_err());
        }
        for name in ["ai.api_key.fixture", "ai.submarine", "ai.密钥"] {
            assert!(super::check_webview_secret_name(name).is_ok());
        }
    }

    #[test]
    fn history_widget_layout_validates_shape_and_unique_ids() {
        use serde_json::json;
        let radar = json!({"id": "writing-radar", "width": "wide"});
        let trend = json!({"id": "reading-trend", "width": "standard"});
        assert!(
            super::validate_history_widgets(&json!({"limit": 30, "widgets": [radar, trend]}))
                .is_ok()
        );
        assert!(super::validate_history_widgets(&json!({"limit": 5, "widgets": []})).is_ok());
        for layout in [
            json!({"limit": 7, "widgets": []}),
            json!({"limit": 15, "widgets": {}}),
            json!({"limit": 15, "widgets": [radar, radar]}),
            json!({"limit": 15, "widgets": [{"id": "unknown", "width": "wide"}]}),
            json!({"limit": 15, "widgets": [{"id": "writing-radar", "width": "half"}]}),
        ] {
            assert!(
                super::validate_history_widgets(&layout).is_err(),
                "{layout}"
            );
        }
    }

    #[test]
    fn a_combined_trend_requires_unique_supported_subjects() {
        use serde_json::json;
        for (activities, valid) in [
            (json!(["reading", "listening", "writing"]), true),
            (json!(["writing"]), true),
            (json!([]), false),
            (json!(["reading", "reading"]), false),
            (json!(["speaking"]), false),
        ] {
            let layout = json!({"limit": 15, "widgets": [
                {"id": "score-trends", "width": "wide", "activities": activities},
                {"id": "review-priority", "width": "standard"}
            ]});
            assert_eq!(super::validate_history_widgets(&layout).is_ok(), valid);
        }
    }

    #[test]
    fn the_interface_may_write_only_its_own_namespaces() {
        assert!(check_webview_setting("app", "temperature_mode").is_ok());
        assert!(check_webview_setting("frontend-preferences", "theme").is_ok());
        assert!(check_webview_setting("vocabulary-list-content", "list:1").is_ok());
        for namespace in [
            "vocabulary-list-order",
            "secret_refs",
            "weekly_digest",
            "reading_draft",
            "features",
            "prompts",
            "ui",
            "",
        ] {
            assert!(
                check_webview_setting(namespace, "anything").is_err(),
                "{namespace:?} must be host-owned"
            );
        }
    }

    #[test]
    fn list_content_is_an_object_of_objects() {
        use serde_json::json;
        assert!(super::validate_list_content(&json!({})).is_ok());
        assert!(super::validate_list_content(&json!({"a": {"definition": null}})).is_ok());
        for bad in [json!([]), json!(null), json!("x"), json!({"a": 1}), json!({"a": {}, "b": null}), json!({"a": []})] {
            assert!(super::validate_list_content(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn blank_and_oversized_keys_are_refused() {
        assert!(check_webview_setting("app", "   ").is_err());
        assert!(check_webview_setting("app", &"k".repeat(201)).is_err());
        assert!(check_webview_setting("app", &"k".repeat(200)).is_ok());
    }
}
