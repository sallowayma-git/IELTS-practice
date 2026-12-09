use std::collections::HashSet;
use std::time::Duration;

use ielts_db::{get_setting, list_secret_refs, DbError, DbResult, NS_AI};
use ielts_domain::dto::{AiConfigDto, CredentialSource, SecretRef, WireProtocol};

use crate::app::state::{AppDb, AppVault};

use super::runtime::usage_ledger;
use super::{AiProviderConfig, AiRuntime};

const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
const DEFAULT_TIMEOUT_SECONDS: u64 = 45;
const API_KEY_REQUIRED_ON_THIS_DEVICE: &str =
    "当前设备未找到可用 API Key；请在设置中重新填写该配置的 API Key 后再使用";

fn provider_defaults(provider: &str) -> (&'static str, &'static str) {
    match provider.trim().to_ascii_lowercase().as_str() {
        "openrouter" => ("https://openrouter.ai/api/v1", "openai-compatible"),
        "deepseek" => ("https://api.deepseek.com/v1", "openai-compatible"),
        "openai" => (DEFAULT_BASE_URL, "openai-compatible"),
        "anthropic" => ("https://api.anthropic.com", "anthropic"),
        "custom" => ("", "openai-compatible"),
        _ => (DEFAULT_BASE_URL, "openai-compatible"),
    }
}

/// Accept either a base URL or a pasted endpoint. Anthropic's adapter owns
/// the entire `/v1/messages` suffix, including the version.
fn normalize_base_url(raw: &str, default_url: &str, protocol: WireProtocol) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default_url.to_string();
    }

    // Add a scheme before any parsing, or the host reads as a path segment.
    let url = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };

    let suffix = match protocol {
        WireProtocol::OpenAiChat => "/chat/completions",
        WireProtocol::OpenAiResponses => "/responses",
        WireProtocol::AnthropicMessages => "/v1/messages",
    };
    let trimmed_url = url.trim_end_matches('/');
    let mut url = trimmed_url
        .strip_suffix(suffix)
        .unwrap_or(trimmed_url)
        .trim_end_matches('/')
        .to_owned();

    // A bare origin (scheme + host, no path) is missing the API prefix.
    let has_path = url
        .split_once("://")
        .map(|(_, rest)| rest.contains('/'))
        .unwrap_or(false);
    if !has_path && protocol != WireProtocol::AnthropicMessages {
        url.push_str("/v1");
    }

    url
}

pub(crate) fn normalize_provider(
    provider: &str,
    base_url: Option<&str>,
    protocol: WireProtocol,
) -> (String, String) {
    let (default_url, normalized) = provider_defaults(provider);
    let url = normalize_base_url(base_url.unwrap_or(default_url), default_url, protocol);
    (normalized.to_string(), url)
}

/// Whether this device holds a usable credential for `reference`.
///
/// A vault/keyring READ FAILURE must not be reported as `false`. This value
/// feeds `reconcile_default_ai_config_with_secret_availability`, which responds
/// to "no config has a secret" by calling `set_default_ai_config(None)` — and
/// that deletes `defaultConfigId`, overwrites `provider` with `"unconfigured"`,
/// and deletes `baseUrl`, `model` and `secretName`
/// (crates/ielts-db/src/settings/mod.rs:274-281).
///
/// So swallowing the error let one transient Windows Credential Manager hiccup
/// silently un-configure the user's provider — during `ai_list_configs`, which
/// the settings page calls on every load. The next invocation then reported
/// "未配置可用 AI" and the stored base URL and model were already gone. It also
/// inverted the architecture contract: a failed read drove a canonical write.
///
/// `Ok(None)` remains `false`: a reference with no local secret is genuinely
/// absent, which is the normal state after restoring a backup on a new device.
fn vault_has_secret(
    vault: &AppVault,
    reference: &ielts_domain::dto::SecretRef,
) -> DbResult<bool> {
    match vault.0.get_secret_by_ref(&reference.ref_id) {
        Ok(Some(secret)) => Ok(!secret.trim().is_empty()),
        Ok(None) => Ok(false),
        Err(error) => {
            tracing::warn!(
                error = %error,
                "reading the local OS vault failed; refusing to treat this as an                  absent credential"
            );
            Err(error)
        }
    }
}

fn available_secret_ref_ids(db: &AppDb, vault: &AppVault) -> DbResult<HashSet<String>> {
    let refs = db.with_conn(list_secret_refs)?;
    let mut available = HashSet::new();
    for reference in refs {
        // Fail the read rather than feeding a reconcile that would erase state.
        if vault_has_secret(vault, &reference)? {
            available.insert(reference.ref_id);
        }
    }
    Ok(available)
}

fn reconcile_default_ai_config_with_refs(
    conn: &rusqlite::Connection,
    available_refs: &HashSet<String>,
) -> DbResult<Option<AiConfigDto>> {
    ielts_db::reconcile_default_ai_config_with_secret_availability(conn, |reference| {
        available_refs.contains(&reference.ref_id)
    })
}

pub(crate) fn list_ai_configs_with_vault(
    db: &AppDb,
    vault: &AppVault,
) -> DbResult<Vec<AiConfigDto>> {
    let available_refs = available_secret_ref_ids(db, vault)?;
    db.with_conn(|conn| list_ai_configs_with_refs(conn, &available_refs))
}

fn list_ai_configs_with_refs(
    conn: &rusqlite::Connection,
    available_refs: &HashSet<String>,
) -> DbResult<Vec<AiConfigDto>> {
    reconcile_default_ai_config_with_refs(conn, available_refs)?;
    let mut configs = ielts_db::list_ai_configs_with_secret_availability(conn, |reference| {
        available_refs.contains(&reference.ref_id)
    })?;
    if configs
        .iter()
        .any(|config| config.is_default && (!config.is_enabled || !config.has_secret))
    {
        ielts_db::set_default_ai_config(conn, None)?;
        for config in &mut configs {
            config.is_default = false;
        }
    }
    Ok(configs)
}

fn provider_config_for_config(
    conn: &rusqlite::Connection,
    config: &AiConfigDto,
) -> DbResult<AiProviderConfig> {
    if !config.has_secret {
        return Err(DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into()));
    }
    let (provider, base_url, secret_name) = match &config.credential {
        CredentialSource::ApiKey => {
            let (provider, url) = normalize_provider(&config.provider, Some(&config.base_url), config.protocol);
            let secret = ielts_db::ai_secret_ref_for_config(conn, &config.id)?
                .map(|reference| reference.name)
                .ok_or_else(|| DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into()))?;
            (provider, url, secret)
        }
        CredentialSource::Subscription { .. } => (
            config.provider.clone(), config.base_url.clone(), String::new(),
        ),
    };
    let timeout_seconds = get_setting(conn, NS_AI, "timeoutSeconds")?
        .and_then(|entry| entry.value.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SECONDS)
        .clamp(5, 300);
    Ok(AiProviderConfig {
        provider,
        protocol: config.protocol,
        credential: config.credential.clone(),
        base_url,
        model: config.default_model.clone(),
        secret_name,
        timeout: Duration::from_secs(timeout_seconds),
    })
}

/// True only when no usable provider is configured on this device. A failure to
/// read SQLite or the OS vault is a different error and must not be mistaken for it.
pub(crate) fn is_provider_missing(error: &DbError) -> bool {
    matches!(error, DbError::Validation(message) if message == API_KEY_REQUIRED_ON_THIS_DEVICE)
}

pub(crate) fn load_provider_config(db: &AppDb, vault: &AppVault) -> DbResult<AiProviderConfig> {
    let available_refs = available_secret_ref_ids(db, vault)?;
    db.with_conn(|conn| {
        let config = reconcile_default_ai_config_with_refs(conn, &available_refs)?
            .ok_or_else(|| DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into()))?;
        provider_config_for_config(conn, &config)
    })
}

fn load_provider_config_for_id(
    db: &AppDb,
    vault: &AppVault,
    config_id: &str,
) -> DbResult<AiProviderConfig> {
    let available_refs = available_secret_ref_ids(db, vault)?;
    db.with_conn(|conn| {
        let configs = ielts_db::list_ai_configs_with_secret_availability(conn, |reference| {
            available_refs.contains(&reference.ref_id)
        })?;
        let config = select_config_for_test(configs, config_id)?;
        provider_config_for_config(conn, &config)
    })
}

fn select_config_for_test(configs: Vec<AiConfigDto>, config_id: &str) -> DbResult<AiConfigDto> {
    configs
        .into_iter()
        .find(|config| config.id == config_id)
        .ok_or_else(|| DbError::Validation("AI config not found".into()))
}

fn resolve_secret_ref(conn: &rusqlite::Connection, name: &str) -> DbResult<SecretRef> {
    list_secret_refs(conn)?
        .into_iter()
        .find(|secret_ref| secret_ref.name == name)
        .ok_or_else(|| DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into()))
}

fn resolve_api_key(vault: &AppVault, secret_ref: &SecretRef) -> DbResult<String> {
    vault
        .0
        .get_secret_by_ref(&secret_ref.ref_id)?
        .filter(|secret| !secret.trim().is_empty())
        .ok_or_else(|| DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into()))
}

pub(crate) fn load_runtime(db: &AppDb, vault: &AppVault) -> DbResult<AiRuntime> {
    let config = load_provider_config(db, vault)?;
    load_runtime_from_provider_config(db, vault, config)
}

pub(crate) fn load_runtime_for_config(
    db: &AppDb,
    vault: &AppVault,
    config_id: &str,
) -> DbResult<AiRuntime> {
    let config = load_provider_config_for_id(db, vault, config_id)?;
    load_runtime_from_provider_config(db, vault, config)
}

pub(crate) fn load_runtime_from_provider_config(
    db: &AppDb,
    vault: &AppVault,
    config: AiProviderConfig,
) -> DbResult<AiRuntime> {
    let runtime = match config.credential.clone() {
        CredentialSource::ApiKey => {
            let secret_ref = db.with_conn(|conn| resolve_secret_ref(conn, &config.secret_name))?;
            AiRuntime::new(config, resolve_api_key(vault, &secret_ref)?)?
        }
        CredentialSource::Subscription { plugin_id, account_id } => {
            let plugin = db.subscriptions.plugin(&plugin_id)
                .map_err(|error| DbError::Validation(error.message))?;
            let account = super::subscription::AccountRef { id: account_id };
            AiRuntime::new_subscription(config, plugin, account)?
        }
    };
    Ok(runtime.with_ledger(usage_ledger(db.shared_connection())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_key_counts_as_no_provider() {
        assert!(is_provider_missing(&DbError::Validation(API_KEY_REQUIRED_ON_THIS_DEVICE.into())));
        assert!(!is_provider_missing(&DbError::Validation("AI config not found".into())));
        assert!(!is_provider_missing(&DbError::Message("credential manager unavailable".into())));
    }

    #[test]
    fn named_providers_map_to_openai_compatible_endpoints() {
        for (provider, expected) in [
            ("openai", "https://api.openai.com/v1"),
            ("openrouter", "https://openrouter.ai/api/v1"),
            ("deepseek", "https://api.deepseek.com/v1"),
        ] {
            let (runtime_provider, base_url) = normalize_provider(provider, None, WireProtocol::OpenAiChat);
            assert_eq!(runtime_provider, "openai-compatible");
            assert_eq!(base_url, expected);
        }
    }

    #[test]
    fn user_entered_base_urls_are_repaired_into_one_canonical_form() {
        // Every input on the left used to reach the provider as
        // `<input>/chat/completions` verbatim and 404, surfacing only as
        // "连接失败". The existing test above passes `None`, so it exercised
        // just the hardcoded defaults — the inputs that already worked.
        for (entered, expected) in [
            // Missing /v1 — the provider's marketing URL.
            ("https://api.deepseek.com", "https://api.deepseek.com/v1"),
            ("https://api.openai.com/", "https://api.openai.com/v1"),
            // Full endpoint pasted from provider docs.
            (
                "https://api.openai.com/v1/chat/completions",
                "https://api.openai.com/v1",
            ),
            (
                "https://api.openai.com/v1/chat/completions/",
                "https://api.openai.com/v1",
            ),
            // Missing scheme — previously an opaque reqwest builder error.
            ("api.openai.com/v1", "https://api.openai.com/v1"),
            // Whitespace and trailing slashes.
            ("  https://api.openai.com/v1/  ", "https://api.openai.com/v1"),
            // Already correct: must be left exactly alone.
            ("https://api.openai.com/v1", "https://api.openai.com/v1"),
            // A non-default path is preserved, including a local server and a
            // custom gateway prefix.
            ("http://localhost:11434/v1", "http://localhost:11434/v1"),
            ("https://gw.example.com/openai/v1", "https://gw.example.com/openai/v1"),
        ] {
            let (_, base_url) = normalize_provider("openai", Some(entered), WireProtocol::OpenAiChat);
            assert_eq!(base_url, expected, "input {entered:?}");
        }
    }

    #[test]
    fn a_blank_base_url_falls_back_to_the_provider_default() {
        for entered in ["", "   "] {
            let (_, base_url) = normalize_provider("deepseek", Some(entered), WireProtocol::OpenAiChat);
            assert_eq!(base_url, "https://api.deepseek.com/v1");
        }
    }

    #[test]
    fn protocol_determines_base_url_suffix() {
        assert_eq!(
            normalize_provider("anthropic", None, WireProtocol::AnthropicMessages).1,
            "https://api.anthropic.com"
        );
        assert_eq!(
            normalize_provider("custom", Some("gw.example.com/proxy/v1/messages/"), WireProtocol::AnthropicMessages).1,
            "https://gw.example.com/proxy"
        );
        assert_eq!(
            normalize_provider("custom", Some("http://127.0.0.1:3000/v1/responses"), WireProtocol::OpenAiResponses).1,
            "http://127.0.0.1:3000/v1"
        );
    }

    #[test]
    fn provider_test_selects_requested_config_even_when_disabled() {
        let selected = AiConfigDto {
            id: "selected".into(),
            config_name: "Selected".into(),
            provider: "openrouter".into(),
            protocol: Default::default(),
            credential: Default::default(),
            base_url: "https://openrouter.ai/api/v1".into(),
            default_model: "gpt-selected".into(),
            is_default: false,
            is_enabled: false,
            has_secret: true,
        };
        let target = select_config_for_test(vec![selected], "selected").unwrap();
        assert_eq!(target.default_model, "gpt-selected");
        assert!(!target.is_enabled);
    }
}
