//! Layered settings store + secret reference bookkeeping (Phase 4).
//!
//! Plain preferences live in SQLite `settings`.
//! API keys never live in SQLite value columns — only opaque `secret_refs`.

use rusqlite::{params, Connection};
use serde_json::Value;

use ielts_domain::dto::{AiConfigDto, CredentialSource, SecretRef, SettingEntry};

use crate::sqlite::{DbError, DbResult};

pub const NS_UI: &str = "ui";
pub const NS_PRACTICE: &str = "practice";
pub const NS_AI: &str = "ai";
pub const NS_AI_SUB: &str = "ai_sub";
pub const NS_SYSTEM: &str = "system";
pub const NS_SECRET_REFS: &str = "secret_refs";
const AI_CONFIG_PREFIX: &str = "config:";
const AI_DEFAULT_ID: &str = "defaultConfigId";

pub fn get_setting(
    conn: &Connection,
    namespace: &str,
    key: &str,
) -> DbResult<Option<SettingEntry>> {
    let mut stmt = conn.prepare(
        "SELECT namespace, key, value_json, updated_at FROM settings WHERE namespace = ?1 AND key = ?2",
    )?;
    let mut rows = stmt.query(params![namespace, key])?;
    if let Some(row) = rows.next()? {
        let value_json: String = row.get(2)?;
        let value: Value = serde_json::from_str(&value_json)
            .map_err(|e| DbError::Validation(format!("settings json: {e}")))?;
        Ok(Some(SettingEntry {
            namespace: row.get(0)?,
            key: row.get(1)?,
            value,
            updated_at: row.get(3)?,
        }))
    } else {
        Ok(None)
    }
}

/// Each key uses the settings primary key. One SQLite snapshot covers the
/// entire selection, without parsing unrelated notes or dictation rounds.
pub fn get_frontend_preferences(
    conn: &Connection,
    keys: &[String],
) -> DbResult<Vec<SettingEntry>> {
    let _snapshot = (keys.len() > 1 && conn.is_autocommit())
        .then(|| conn.unchecked_transaction())
        .transpose()?;
    keys.iter()
        .filter_map(|key| get_setting(conn, "frontend-preferences", key).transpose())
        .collect()
}

pub fn list_settings(conn: &Connection, namespace: Option<&str>) -> DbResult<Vec<SettingEntry>> {
    let mut out = Vec::new();
    if let Some(ns) = namespace {
        let mut stmt = conn.prepare(
            "SELECT namespace, key, value_json, updated_at FROM settings WHERE namespace = ?1 ORDER BY key",
        )?;
        let rows = stmt.query_map(params![ns], map_setting_row)?;
        for row in rows {
            out.push(row?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT namespace, key, value_json, updated_at FROM settings WHERE namespace != ?1 ORDER BY namespace, key",
        )?;
        // Exclude secret_refs namespace from general listing of "settings" when dumping UI prefs.
        let rows = stmt.query_map(params![NS_SECRET_REFS], map_setting_row)?;
        for row in rows {
            out.push(row?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod corrupt_json_tests {
    use super::*;

    #[test]
    fn selected_preferences_skip_unrequested_large_or_corrupt_values() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let ns = "frontend-preferences";
        let appearance = serde_json::json!({"theme": "dark", "locale": "en-US"});
        upsert_setting(&conn, ns, "ui-appearance", &appearance).unwrap();
        upsert_setting(&conn, ns, "vocabulary-notes", &serde_json::json!({"all": {"n": "x".repeat(500_000)}})).unwrap();
        conn.pragma_update(None, "ignore_check_constraints", true).unwrap();
        conn.execute(
            "INSERT INTO settings (namespace, key, value_json, updated_at)
             VALUES (?1, 'vocabulary-dictation-session', '{oops', 'now')",
            [ns],
        ).unwrap();
        let rows = get_frontend_preferences(&conn, &["ui-appearance".into(), "absent".into()]).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].value, appearance);
        assert!(serde_json::to_vec(&rows).unwrap().len() < 256);
        assert!(get_frontend_preferences(&conn, &[]).unwrap().is_empty());
        assert!(get_frontend_preferences(&conn, &["vocabulary-dictation-session".into()]).is_err());
        assert!(list_settings(&conn, Some(ns)).is_err());
    }

    #[test]
    fn a_corrupt_stored_value_fails_the_list_instead_of_reading_as_null() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let insert = "INSERT INTO settings (namespace, key, value_json, updated_at) VALUES ('ui','bad','{oops','now')";
        assert!(conn.execute(insert, []).is_err(), "the schema must refuse non-JSON values");
        conn.pragma_update(None, "ignore_check_constraints", true).unwrap();
        conn.execute(insert, []).unwrap();
        assert!(list_settings(&conn, Some("ui")).is_err());
        assert!(get_setting(&conn, "ui", "bad").is_err());
    }
}

pub fn upsert_setting(
    conn: &Connection,
    namespace: &str,
    key: &str,
    value: &Value,
) -> DbResult<SettingEntry> {
    if namespace == NS_SECRET_REFS {
        return Err(DbError::Validation(
            "use secret_refs API for secret references".into(),
        ));
    }
    if looks_like_secret_payload(namespace, key, value) {
        return Err(DbError::Validation(
            "refusing to store API key / secret material in settings table".into(),
        ));
    }
    let now = chrono::Utc::now().to_rfc3339();
    let value_json = serde_json::to_string(value).map_err(|e| DbError::Message(e.to_string()))?;
    conn.execute(
        "INSERT INTO settings (namespace, key, value_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(namespace, key) DO UPDATE SET
           value_json = excluded.value_json,
           updated_at = excluded.updated_at",
        params![namespace, key, value_json, now],
    )?;
    Ok(SettingEntry {
        namespace: namespace.to_string(),
        key: key.to_string(),
        value: value.clone(),
        updated_at: now,
    })
}

/// The dialog submits all three existing keys. A partial legacy update leaves
/// the other rows untouched, and resetting settings writes null as before.
pub fn save_model_temperatures(
    conn: &Connection,
    updates: &serde_json::Map<String, Value>,
) -> DbResult<()> {
    const KEYS: [&str; 3] = ["temperature_mode", "temperature_task1", "temperature_task2"];
    let resetting = updates.values().all(Value::is_null);
    let valid = |(key, value): (&String, &Value)| match key.as_str() {
        "temperature_mode" => resetting
            || matches!(value.as_str(), Some("precise" | "balanced" | "creative" | "custom")),
        "temperature_task1" | "temperature_task2" => resetting
            || value.as_f64().is_some_and(|n| (0.0..=2.0).contains(&n)),
        _ => false,
    };
    if updates.is_empty() || !updates.iter().all(valid) {
        return Err(DbError::Validation("invalid model temperature settings".into()));
    }

    let tx = conn.unchecked_transaction()?;
    for key in KEYS {
        if let Some(value) = updates.get(key) {
            upsert_setting(&tx, "app", key, value)?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn delete_setting(conn: &Connection, namespace: &str, key: &str) -> DbResult<bool> {
    let n = conn.execute(
        "DELETE FROM settings WHERE namespace = ?1 AND key = ?2",
        params![namespace, key],
    )?;
    Ok(n > 0)
}

/// List configurations whose `has_secret` bit means that an opaque secret
/// reference exists in SQLite. This is deliberately metadata-only: callers
/// that expose a configuration to the user or use it for a request must use
/// `list_ai_configs_with_secret_availability` with a local vault check.
pub fn list_ai_configs(conn: &Connection) -> DbResult<Vec<AiConfigDto>> {
    list_ai_configs_by_secret_availability(conn, |_| true)
}

/// List configurations whose `has_secret` bit means that the corresponding
/// local credential is actually available. The callback is intentionally
/// supplied by the host because the OS credential store is not SQLite state
/// and must never be copied into a backup.
pub fn list_ai_configs_with_secret_availability<F>(
    conn: &Connection,
    secret_is_available: F,
) -> DbResult<Vec<AiConfigDto>>
where
    F: FnMut(&SecretRef) -> bool,
{
    list_ai_configs_by_secret_availability(conn, secret_is_available)
}

fn list_ai_configs_by_secret_availability<F>(
    conn: &Connection,
    mut secret_is_available: F,
) -> DbResult<Vec<AiConfigDto>>
where
    F: FnMut(&SecretRef) -> bool,
{
    let default_id = get_setting(conn, NS_AI, AI_DEFAULT_ID)?
        .and_then(|entry| entry.value.as_str().map(str::to_owned));
    let refs = list_secret_refs(conn)?;
    let mut configs = Vec::new();
    for entry in list_settings(conn, Some(NS_AI))? {
        if !entry.key.starts_with(AI_CONFIG_PREFIX) {
            continue;
        }
        let mut config: AiConfigDto = serde_json::from_value(entry.value)
            .map_err(|e| DbError::Validation(format!("AI config json: {e}")))?;
        config.is_default = default_id.as_deref() == Some(config.id.as_str());
        config.has_secret = match &config.credential {
            CredentialSource::ApiKey => {
                ai_secret_ref_from_refs(&refs, &config.id).is_some_and(&mut secret_is_available)
            }
            CredentialSource::Subscription { plugin_id, account_id } => {
                subscription_account_exists(conn, plugin_id, account_id)?
            }
        };
        configs.push(config);
    }
    configs.sort_by(|a, b| a.config_name.cmp(&b.config_name).then(a.id.cmp(&b.id)));
    Ok(configs)
}

pub fn get_ai_config(conn: &Connection, id: &str) -> DbResult<Option<AiConfigDto>> {
    get_setting(conn, NS_AI, &format!("{AI_CONFIG_PREFIX}{id}"))?
        .map(|entry| serde_json::from_value(entry.value)
            .map_err(|_| DbError::Validation("invalid AI configuration".into())))
        .transpose()
}

/// Local identity of one usable configuration. Reconciliation rewrites the
/// default mirror on every lookup, so only the named row and its dependencies
/// can identify a revision. Never persist the endpoint or a credential handle
/// in a background receipt. A routine subscription token refresh is allowed.
pub fn ai_config_revision(conn: &Connection, id: &str) -> DbResult<Option<String>> {
    use sha2::{Digest, Sha256};

    let Some(entry) = get_setting(conn, NS_AI, &format!("{AI_CONFIG_PREFIX}{id}"))? else {
        return Ok(None);
    };
    let config: AiConfigDto = serde_json::from_value(entry.value)
        .map_err(|_| DbError::Validation("invalid AI configuration".into()))?;
    if config.id != id || !config.is_enabled {
        return Ok(None);
    }
    let credential_revision = match &config.credential {
        CredentialSource::ApiKey => {
            let Some(reference) = ai_secret_ref_for_config(conn, id)? else { return Ok(None) };
            serde_json::json!([reference.ref_id, reference.updated_at])
        }
        CredentialSource::Subscription { plugin_id, account_id } => {
            let Some(account) = get_setting(conn, NS_AI_SUB, &format!("account:{account_id}"))?
                else { return Ok(None) };
            if account.value["id"].as_str() != Some(account_id.as_str())
                || account.value["plugin_id"].as_str() != Some(plugin_id.as_str())
                || account.value["status"] == "needs_relogin"
            {
                return Ok(None);
            }
            serde_json::json!([account.value["created_at"], account.value["chatgpt_account_id"]])
        }
    };
    let timeout = get_setting(conn, NS_AI, "timeoutSeconds")?.map(|entry| entry.value);
    let bytes = serde_json::to_vec(&(config, entry.updated_at, credential_revision, timeout))
        .map_err(|_| DbError::Validation("invalid AI configuration".into()))?;
    Ok(Some(hex::encode(Sha256::digest(bytes))))
}

fn subscription_account_exists(conn: &Connection, plugin_id: &str, account_id: &str) -> DbResult<bool> {
    let entry = get_setting(conn, NS_AI_SUB, &format!("account:{account_id}"))?;
    Ok(entry.is_some_and(|entry| {
        entry.value["id"].as_str() == Some(account_id)
            && entry.value["plugin_id"].as_str() == Some(plugin_id)
    }))
}

/// Resolve the persisted secret reference for an AI configuration.
pub fn ai_secret_ref_for_config(conn: &Connection, id: &str) -> DbResult<Option<SecretRef>> {
    let refs = list_secret_refs(conn)?;
    Ok(ai_secret_ref_from_refs(&refs, id).cloned())
}

fn ai_secret_ref_from_refs<'a>(refs: &'a [SecretRef], id: &str) -> Option<&'a SecretRef> {
    let canonical = ai_secret_name(id);
    refs.iter().find(|item| item.name == canonical)
}

pub fn upsert_ai_config(conn: &Connection, config: &AiConfigDto) -> DbResult<()> {
    let mut stored = config.clone();
    stored.is_default = false;
    stored.has_secret = false;
    let value = serde_json::to_value(stored).map_err(|e| DbError::Message(e.to_string()))?;
    upsert_setting(
        conn,
        NS_AI,
        &format!("{AI_CONFIG_PREFIX}{}", config.id),
        &value,
    )?;
    Ok(())
}

pub fn delete_ai_config(conn: &Connection, id: &str) -> DbResult<bool> {
    delete_setting(conn, NS_AI, &format!("{AI_CONFIG_PREFIX}{id}"))
}

/// Make the persisted default and the runtime mirror agree on one invariant:
/// a default must be both enabled and backed by an opaque secret reference.
/// If no such config exists, the scorer is explicitly unconfigured.
pub fn reconcile_default_ai_config(conn: &Connection) -> DbResult<Option<AiConfigDto>> {
    reconcile_default_ai_config_with_secret_availability(conn, |_| true)
}

/// Reconcile the persisted default against both SQLite metadata and a caller
/// supplied local-credential check. A backup can restore a secret reference on
/// a different machine, but that reference alone must never make a config
/// usable or default.
pub fn reconcile_default_ai_config_with_secret_availability<F>(
    conn: &Connection,
    secret_is_available: F,
) -> DbResult<Option<AiConfigDto>>
where
    F: FnMut(&SecretRef) -> bool,
{
    let configured_default = get_setting(conn, NS_AI, AI_DEFAULT_ID)?
        .and_then(|entry| entry.value.as_str().map(str::to_owned));
    let configs = list_ai_configs_with_secret_availability(conn, secret_is_available)?;
    let mut selected = configured_default
        .as_deref()
        .and_then(|id| configs.iter().find(|config| config.id == id))
        .filter(|config| config.is_enabled && config.has_secret)
        .cloned()
        .or_else(|| {
            configs
                .iter()
                .find(|config| config.is_enabled && config.has_secret)
                .cloned()
        });

    match selected.as_mut() {
        Some(config) => {
            set_default_ai_config(conn, Some(config))?;
            config.is_default = true;
        }
        None => set_default_ai_config(conn, None)?,
    }
    Ok(selected)
}

pub fn set_default_ai_config(conn: &Connection, config: Option<&AiConfigDto>) -> DbResult<()> {
    match config {
        Some(config) => {
            if !config.is_enabled {
                return Err(DbError::Validation(
                    "disabled AI config cannot be the default".into(),
                ));
            }
            if !config.has_secret {
                return Err(DbError::Validation(
                    "AI config without an API key cannot be the default".into(),
                ));
            }
            let secret_name = match &config.credential {
                CredentialSource::ApiKey => Some(ai_secret_ref_for_config(conn, &config.id)?
                    .map(|reference| reference.name)
                    .ok_or_else(|| DbError::Validation("AI config has no API key reference".into()))?),
                CredentialSource::Subscription { plugin_id, account_id } => {
                    if !subscription_account_exists(conn, plugin_id, account_id)? {
                        return Err(DbError::Validation("AI config has no subscription account".into()));
                    }
                    None
                }
            };
            // This id goes through `write_ai_runtime_value`, NOT the public
            // `upsert_setting`, and that distinction is load-bearing.
            //
            // `upsert_setting` applies `looks_like_secret_payload`, whose
            // ai-namespace rule rejects any string of >= 20 chars containing no
            // space (:424-427). A config id is a UUID — 36 chars, no spaces — so
            // routing this write through the guarded path made *every* attempt to
            // set or reconcile a default AI config fail with "refusing to store
            // API key / secret material in settings table", once a config had a
            // locally-available key. `defaultConfigId` was the lone outlier here:
            // its four sibling runtime keys below already use this helper.
            //
            // The guard is not being weakened, because it protects a genuinely
            // untrusted path: `upsert_setting` is a registered Tauri command
            // (src-tauri/src/lib.rs:224) that accepts an arbitrary
            // namespace/key/value from the webview, so the ai-namespace rule is
            // what stops a webview from parking an API key in `settings`.
            //
            // This write is trusted instead by construction, not by pattern: the
            // three checks above have already established that `config.id` names
            // a persisted, enabled config whose secret reference resolves — a
            // semantic proof that it is an id and not credential material.
            write_ai_runtime_value(conn, AI_DEFAULT_ID, &Value::String(config.id.clone()))?;
            let provider = if secret_name.is_some() { "openai-compatible" } else { "subscription" };
            write_ai_runtime_value(conn, "provider", &Value::String(provider.into()))?;
            write_ai_runtime_value(conn, "baseUrl", &Value::String(config.base_url.clone()))?;
            write_ai_runtime_value(conn, "model", &Value::String(config.default_model.clone()))?;
            if get_setting(conn, NS_AI, "timeoutSeconds")?.is_none() {
                write_ai_runtime_value(conn, "timeoutSeconds", &Value::from(45))?;
            }
            if let Some(secret_name) = secret_name {
                write_ai_runtime_value(conn, "secretName", &Value::String(secret_name))?;
            } else {
                delete_setting(conn, NS_AI, "secretName")?;
            }
        }
        None => {
            delete_setting(conn, NS_AI, AI_DEFAULT_ID)?;
            // Unconfigured is not a silent offline scorer — writing must fail closed.
            write_ai_runtime_value(conn, "provider", &Value::String("unconfigured".into()))?;
            for key in ["baseUrl", "model", "secretName"] {
                delete_setting(conn, NS_AI, key)?;
            }
        }
    }
    Ok(())
}

pub fn ai_secret_name(id: &str) -> String {
    format!("ai.config.{id}.api_key")
}

fn write_ai_runtime_value(conn: &Connection, key: &str, value: &Value) -> DbResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    let value_json = serde_json::to_string(value).map_err(|e| DbError::Message(e.to_string()))?;
    conn.execute(
        "INSERT INTO settings (namespace, key, value_json, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(namespace, key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
        params![NS_AI, key, value_json, now],
    )?;
    Ok(())
}

/// Persist only a secret *reference* (never the secret value).
pub fn put_secret_ref(conn: &Connection, name: &str, ref_id: &str) -> DbResult<SecretRef> {
    if name.trim().is_empty() || ref_id.trim().is_empty() {
        return Err(DbError::Validation("secret name/ref_id required".into()));
    }
    let now = chrono::Utc::now().to_rfc3339();
    let payload = serde_json::json!({ "refId": ref_id, "name": name });
    let value_json =
        serde_json::to_string(&payload).map_err(|e| DbError::Message(e.to_string()))?;
    conn.execute(
        "INSERT INTO settings (namespace, key, value_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(namespace, key) DO UPDATE SET
           value_json = excluded.value_json,
           updated_at = excluded.updated_at",
        params![NS_SECRET_REFS, name, value_json, now],
    )?;
    Ok(SecretRef {
        name: name.to_string(),
        ref_id: ref_id.to_string(),
        updated_at: now,
    })
}

pub fn list_secret_refs(conn: &Connection) -> DbResult<Vec<SecretRef>> {
    let mut stmt = conn.prepare(
        "SELECT key, value_json, updated_at FROM settings WHERE namespace = ?1 ORDER BY key",
    )?;
    let rows = stmt.query_map(params![NS_SECRET_REFS], |row| {
        let key: String = row.get(0)?;
        let value_json: String = row.get(1)?;
        let updated_at: String = row.get(2)?;
        Ok((key, value_json, updated_at))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (key, value_json, updated_at) = row?;
        let value: Value = serde_json::from_str(&value_json).unwrap_or(Value::Null);
        let ref_id = value
            .get("refId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(SecretRef {
            name: key,
            ref_id,
            updated_at,
        });
    }
    Ok(out)
}

pub fn delete_secret_ref(conn: &Connection, name: &str) -> DbResult<bool> {
    let n = conn.execute(
        "DELETE FROM settings WHERE namespace = ?1 AND key = ?2",
        params![NS_SECRET_REFS, name],
    )?;
    Ok(n > 0)
}

fn map_setting_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SettingEntry> {
    let value_json: String = row.get(2)?;
    // Corrupt JSON must fail the read: a caller that sees `null` would write a
    // merged blob back over the other keys it could not see.
    let value = serde_json::from_str(&value_json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(SettingEntry {
        namespace: row.get(0)?,
        key: row.get(1)?,
        value,
        updated_at: row.get(3)?,
    })
}

fn key_looks_like_secret(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("api_key")
        || k.contains("apikey")
        || k.contains("secret")
        || k.contains("token")
        || k.contains("password")
}

pub(crate) fn looks_like_secret_payload(namespace: &str, key: &str, value: &Value) -> bool {
    if namespace == NS_AI_SUB {
        return key_looks_like_secret(key) || subscription_secret(value);
    }
    if key_looks_like_secret(key) {
        return contains_secret_material(value);
    }
    if key_looks_like_secret(namespace) && contains_secret_material(value) {
        return true;
    }
    if let Some(s) = value.as_str() {
        // Heuristic: long opaque strings under ai namespace
        if namespace == NS_AI && s.len() >= 20 && !s.contains(' ') {
            return true;
        }
    }
    if let Some(obj) = value.as_object() {
        return obj.iter().any(|(field, field_value)| {
            if key_looks_like_secret(field) {
                contains_secret_material(field_value)
            } else {
                looks_like_nested_secret_payload(field_value)
            }
        });
    }
    false
}

fn subscription_secret(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.iter().any(|(key, value)| {
            key_looks_like_secret(key) || key.eq_ignore_ascii_case("authorization") || subscription_secret(value)
        }),
        Value::Array(items) => items.iter().any(subscription_secret),
        Value::String(text) => {
            let text = text.trim();
            (text.starts_with("eyJ") && text.split('.').count() == 3 && !text.contains(char::is_whitespace))
                || text.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("bearer "))
        }
        _ => false,
    }
}

fn looks_like_nested_secret_payload(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.iter().any(|(field, field_value)| {
            if key_looks_like_secret(field) {
                contains_secret_material(field_value)
            } else {
                looks_like_nested_secret_payload(field_value)
            }
        }),
        Value::Array(items) => items.iter().any(looks_like_nested_secret_payload),
        _ => false,
    }
}

/// Metadata such as `hasSecret: false` is safe. Only values capable of carrying
/// credential material are rejected when paired with a credential-like key.
fn contains_secret_material(value: &Value) -> bool {
    match value {
        Value::String(value) => !value.trim().is_empty(),
        Value::Array(items) => items.iter().any(contains_secret_material),
        Value::Object(object) => object.values().any(contains_secret_material),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

#[cfg(test)]
mod ai_config_tests {
    use super::*;
    use ielts_domain::dto::AiConfigDto;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (
                namespace TEXT NOT NULL, key TEXT NOT NULL, value_json TEXT NOT NULL,
                updated_at TEXT NOT NULL, PRIMARY KEY(namespace, key)
            );",
        )
        .unwrap();
        conn
    }

    fn config(id: &str) -> AiConfigDto {
        AiConfigDto {
            id: id.into(),
            config_name: "OpenRouter".into(),
            provider: "openrouter".into(),
            protocol: Default::default(),
            credential: Default::default(),
            base_url: "https://openrouter.ai/api/v1".into(),
            default_model: "openai/gpt-4.1-mini".into(),
            is_default: false,
            is_enabled: true,
            has_secret: true,
        }
    }

    #[test]
    fn metadata_never_persists_secret_material() {
        let conn = connection();
        upsert_ai_config(&conn, &config("primary")).unwrap();
        let raw: String = conn
            .query_row(
                "SELECT value_json FROM settings WHERE namespace='ai' AND key='config:primary'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!raw.contains("apiKey"));
        assert!(!raw.contains("secretName"));
        assert!(raw.contains("\"hasSecret\":false"));
    }

    #[test]
    fn boolean_secret_metadata_is_allowed_but_plaintext_is_rejected() {
        let conn = connection();
        upsert_setting(
            &conn,
            "provider_configs",
            "safe",
            &serde_json::json!({ "hasSecret": true, "tokenBudget": 2048 }),
        )
        .unwrap();

        let error = upsert_setting(
            &conn,
            "provider_configs",
            "unsafe",
            &serde_json::json!({ "hasSecret": true, "apiKey": "sk-plaintext" }),
        )
        .unwrap_err();
        assert!(error.to_string().contains("secret"));
    }

    #[test]
    fn default_config_drives_the_single_runtime_settings() {
        let conn = connection();
        let value = config("primary");
        upsert_ai_config(&conn, &value).unwrap();
        put_secret_ref(&conn, "ai.config.primary.api_key", "keyring:primary").unwrap();
        set_default_ai_config(&conn, Some(&value)).unwrap();
        assert_eq!(
            get_setting(&conn, NS_AI, "provider")
                .unwrap()
                .unwrap()
                .value,
            Value::String("openai-compatible".into())
        );
        assert_eq!(
            get_setting(&conn, NS_AI, "baseUrl").unwrap().unwrap().value,
            Value::String(value.base_url)
        );
        assert_eq!(
            get_setting(&conn, NS_AI, "model").unwrap().unwrap().value,
            Value::String(value.default_model)
        );
        assert_eq!(
            get_setting(&conn, NS_AI, "secretName")
                .unwrap()
                .unwrap()
                .value,
            Value::String("ai.config.primary.api_key".into())
        );
    }
}
