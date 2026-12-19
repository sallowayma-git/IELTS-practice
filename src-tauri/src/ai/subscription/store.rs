// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ielts_db::{delete_setting, get_setting, list_settings, upsert_setting, NS_AI, NS_AI_SUB};
use ielts_domain::dto::{AiConfigDto, CredentialSource};
use ielts_domain::ErrorEnvelope;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

use super::{failure, AccountInfo, PluginManifest, Result};

const SERVICE: &str = "com.sallowayma.ieltsevo";
const MAX_PERSISTENT_ACCESS_BYTES: usize = 2500;
const ACCOUNT_PREFIX: &str = "account:";

#[derive(Clone)]
pub(crate) struct AccountStore {
    database: Arc<Mutex<rusqlite::Connection>>,
    vault: Arc<dyn TokenVault>,
    tokens: Arc<Mutex<HashMap<String, Arc<AsyncMutex<AccessState>>>>>,
    quotas: Arc<Mutex<HashMap<String, QuotaStatus>>>,
}

struct QuotaStatus {
    until: i64,
    resets_at: Option<i64>,
}

pub(super) trait TokenVault: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<String>>;
    fn write(&self, name: &str, value: &str) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

pub(super) struct TokenPair {
    pub refresh: String,
    pub access: String,
}

#[derive(Default)]
pub(super) struct AccessState {
    pub access: Option<String>,
    pub generation: u64,
    pub refresh_failure: Option<(std::time::Instant, ErrorEnvelope)>,
    pub pending_rotation: Option<TokenPair>,
}

struct PlatformVault;

#[cfg(windows)]
const UTF8_TAG: &[u8] = &[0, 0xdc];

#[cfg(windows)]
fn decode_windows_secret(bytes: Vec<u8>) -> Result<String> {
    let utf8 = bytes.strip_prefix(UTF8_TAG).ok_or_else(vault_error)?;
    String::from_utf8(utf8.to_vec()).map_err(|_| vault_error())
}

impl TokenVault for PlatformVault {
    fn read(&self, name: &str) -> Result<Option<String>> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|_| vault_error())?;
        #[cfg(windows)]
        let (secret, decode) = (entry.get_secret(), decode_windows_secret);
        #[cfg(not(windows))]
        let (secret, decode) = (entry.get_password(), Ok);
        match secret {
            Ok(secret) => decode(secret).map(Some),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(vault_error()),
        }
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|_| vault_error())?;
        #[cfg(windows)]
        let result = entry.set_secret(&[UTF8_TAG, value.as_bytes()].concat());
        #[cfg(not(windows))]
        let result = entry.set_password(value);
        result.map_err(|_| vault_error())
    }

    fn delete(&self, name: &str) -> Result<()> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|_| vault_error())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(vault_error()),
        }
    }
}

impl AccountStore {
    pub(super) fn new(database: Arc<Mutex<rusqlite::Connection>>) -> Self {
        Self::with_vault(database, Arc::new(PlatformVault))
    }

    pub(super) fn with_vault(
        database: Arc<Mutex<rusqlite::Connection>>,
        vault: Arc<dyn TokenVault>,
    ) -> Self {
        Self {
            database,
            vault,
            tokens: Arc::default(),
            quotas: Arc::default(),
        }
    }

    pub(super) fn account(&self, id: &str) -> Result<Option<AccountInfo>> {
        self.read_setting(&format!("{ACCOUNT_PREFIX}{id}"))
    }

    pub(super) fn accounts(&self) -> Result<Vec<AccountInfo>> {
        let database = self.database.lock().map_err(|_| store_error())?;
        list_settings(&database, Some(NS_AI_SUB))
            .map_err(|_| store_error())?
            .into_iter()
            .filter(|row| row.key.starts_with(ACCOUNT_PREFIX))
            .map(|row| serde_json::from_value(row.value).map_err(|_| store_error()))
            .collect()
    }

    pub(super) fn save_account(&self, account: &AccountInfo) -> Result<()> {
        self.write_setting(&format!("{ACCOUNT_PREFIX}{}", account.id), account)
    }

    pub(super) fn save_login_account(
        &self,
        account: &AccountInfo,
        plugin: &PluginManifest,
    ) -> Result<()> {
        let value = serde_json::to_value(account).map_err(|_| store_error())?;
        let database = self.database.lock().map_err(|_| store_error())?;
        let tx = database
            .unchecked_transaction()
            .map_err(|_| store_error())?;
        upsert_setting(
            &tx,
            NS_AI_SUB,
            &format!("{ACCOUNT_PREFIX}{}", account.id),
            &value,
        )
        .map_err(|_| store_error())?;
        if let Some(config) = ielts_db::get_ai_config(&tx, &account.id).map_err(|_| store_error())? {
            // A deliberate login can fix an invalid credential. Advance only
            // its configuration revision, preserving the user's saved choices.
            // Routine token rotation uses save_account and leaves this alone.
            if matches!(&config.credential, CredentialSource::Subscription { plugin_id, account_id }
                if plugin_id == plugin.id && account_id == &account.id && config.id == account.id)
            {
                let key = format!("config:{}", account.id);
                let stored = get_setting(&tx, NS_AI, &key).map_err(|_| store_error())?.ok_or_else(store_error)?;
                upsert_setting(&tx, NS_AI, &key, &stored.value).map_err(|_| store_error())?;
            }
        } else {
            let config = AiConfigDto {
                id: account.id.clone(),
                config_name: plugin.display_name.into(),
                provider: plugin.id.into(),
                credential: CredentialSource::Subscription {
                    plugin_id: plugin.id.into(),
                    account_id: account.id.clone(),
                },
                protocol: plugin.protocol,
                base_url: plugin.base_url.into(),
                default_model: plugin.default_model.into(),
                is_default: false,
                is_enabled: true,
                has_secret: false,
            };
            ielts_db::upsert_ai_config(&tx, &config).map_err(|_| store_error())?;
        }
        tx.commit().map_err(|_| store_error())?;
        self.clear_quota(&account.id);
        Ok(())
    }

    pub(super) async fn remove_account(&self, id: &str) -> Result<bool> {
        let slot = self.access_state(id)?;
        let mut state = slot.lock().await;
        let removed = self.remove_account_metadata(id)?;
        if removed {
            let _ = self.delete_tokens(id, &mut state);
            self.clear_quota(id);
        }
        Ok(removed)
    }

    pub(super) fn mark_quota(&self, id: &str, resets_at: Option<i64>) {
        let now = chrono::Utc::now().timestamp();
        if let Ok(mut quotas) = self.quotas.lock() {
            quotas.insert(
                id.into(),
                QuotaStatus {
                    until: resets_at.unwrap_or(now + 300),
                    resets_at,
                },
            );
        }
    }

    pub(super) fn quota_status(&self, id: &str) -> Option<Option<i64>> {
        let quotas = self.quotas.lock().ok()?;
        let status = quotas.get(id)?;
        (status.until > chrono::Utc::now().timestamp()).then_some(status.resets_at)
    }

    fn clear_quota(&self, id: &str) {
        if let Ok(mut quotas) = self.quotas.lock() {
            quotas.remove(id);
        }
    }

    fn remove_account_metadata(&self, id: &str) -> Result<bool> {
        let database = self.database.lock().map_err(|_| store_error())?;
        let tx = database
            .unchecked_transaction()
            .map_err(|_| store_error())?;
        let account_removed = delete_setting(&tx, NS_AI_SUB, &format!("{ACCOUNT_PREFIX}{id}"))
            .map_err(|_| store_error())?;
        let subscription_config = ielts_db::get_ai_config(&tx, id).map_err(|_| store_error())?
            .is_some_and(|config| matches!(config.credential, CredentialSource::Subscription { account_id, .. } if account_id == id));
        let removed = account_removed || subscription_config;
        if removed {
            if subscription_config {
                ielts_db::delete_ai_config(&tx, id).map_err(|_| store_error())?;
                let default = get_setting(&tx, NS_AI, "defaultConfigId").map_err(|_| store_error())?;
                if default.as_ref().and_then(|entry| entry.value.as_str()) == Some(id) {
                    ielts_db::set_default_ai_config(&tx, None).map_err(|_| store_error())?;
                }
            }
            for prefix in ["models", "reasoning"] {
                delete_setting(&tx, NS_AI_SUB, &format!("{prefix}:{id}"))
                    .map_err(|_| store_error())?;
            }
        }
        tx.commit().map_err(|_| store_error())?;
        Ok(removed)
    }

    pub(super) fn read_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let database = self.database.lock().map_err(|_| store_error())?;
        get_setting(&database, NS_AI_SUB, key)
            .map_err(|_| store_error())?
            .map(|row| serde_json::from_value(row.value).map_err(|_| store_error()))
            .transpose()
    }

    pub(super) fn write_setting(&self, key: &str, info: &impl Serialize) -> Result<()> {
        let value = serde_json::to_value(info).map_err(|_| store_error())?;
        let database = self.database.lock().map_err(|_| store_error())?;
        upsert_setting(&database, NS_AI_SUB, key, &value).map_err(|_| store_error())?;
        Ok(())
    }

    pub(super) fn save_models(&self, id: &str, models: &impl Serialize) -> Result<bool> {
        let value = serde_json::to_value(models).map_err(|_| store_error())?;
        let database = self.database.lock().map_err(|_| store_error())?;
        let tx = database.unchecked_transaction().map_err(|_| store_error())?;
        if get_setting(&tx, NS_AI_SUB, &format!("{ACCOUNT_PREFIX}{id}"))
            .map_err(|_| store_error())?
            .is_none()
        {
            return Ok(false);
        }
        upsert_setting(&tx, NS_AI_SUB, &format!("models:{id}"), &value)
            .map_err(|_| store_error())?;
        tx.commit().map_err(|_| store_error())?;
        Ok(true)
    }

    pub(super) fn access_state(&self, id: &str) -> Result<Arc<AsyncMutex<AccessState>>> {
        let mut tokens = self.tokens.lock().map_err(|_| store_error())?;
        Ok(tokens.entry(id.to_owned()).or_default().clone())
    }

    pub(super) fn load_refresh(&self, id: &str) -> Result<Option<String>> {
        self.vault.read(&token_name(id, "refresh_token")?)
    }

    pub(super) fn load_access(&self, id: &str) -> Result<Option<String>> {
        self.vault.read(&token_name(id, "access_token")?)
    }

    pub(super) fn save_tokens(
        &self,
        id: &str,
        state: &mut AccessState,
        tokens: &TokenPair,
    ) -> Result<()> {
        let refresh = token_name(id, "refresh_token")?;
        let access = token_name(id, "access_token")?;
        // Publishing the freshly issued access token is safe only after the refresh token survives a restart.
        self.vault.write(&refresh, &tokens.refresh)?;
        if tokens.access.len() <= MAX_PERSISTENT_ACCESS_BYTES {
            self.vault.write(&access, &tokens.access)?;
        } else {
            self.vault.delete(&access)?;
        }
        state.access = Some(tokens.access.clone());
        state.generation = state.generation.wrapping_add(1);
        state.refresh_failure = None;
        state.pending_rotation = None;
        Ok(())
    }

    pub(super) fn delete_tokens(&self, id: &str, state: &mut AccessState) -> Result<()> {
        state.access = None;
        state.pending_rotation = None;
        state.refresh_failure = None;
        let refresh = self.vault.delete(&token_name(id, "refresh_token")?);
        let access = self.vault.delete(&token_name(id, "access_token")?);
        refresh.and(access)
    }
}

fn token_name(id: &str, kind: &str) -> Result<String> {
    let normalized = Uuid::parse_str(id).map_err(|_| store_error())?;
    Ok(format!("ai.sub.{normalized}.{kind}"))
}

fn vault_error() -> ErrorEnvelope {
    failure(
        "ai.subscription.vault_unavailable",
        "当前设备的系统凭据库不可用",
    )
}

fn store_error() -> ErrorEnvelope {
    failure(
        "ai.subscription.account_unavailable",
        "无法读取或保存订阅账号",
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ai::subscription::AccountStatus;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Default)]
    pub(in crate::ai::subscription) struct MemoryVault {
        entries: Mutex<HashMap<String, String>>,
        writes: Mutex<Vec<String>>,
        fail_refresh_write: AtomicBool,
    }

    impl MemoryVault {
        pub(in crate::ai::subscription) fn fail_next_refresh_write(&self) {
            self.fail_refresh_write.store(true, Ordering::Relaxed);
        }
    }

    impl TokenVault for MemoryVault {
        fn read(&self, name: &str) -> Result<Option<String>> {
            Ok(self.entries.lock().unwrap().get(name).cloned())
        }

        fn write(&self, name: &str, value: &str) -> Result<()> {
            if name.ends_with(".refresh_token")
                && self.fail_refresh_write.swap(false, Ordering::Relaxed)
            {
                return Err(vault_error());
            }
            self.writes.lock().unwrap().push(name.to_owned());
            self.entries
                .lock()
                .unwrap()
                .insert(name.to_owned(), value.to_owned());
            Ok(())
        }

        fn delete(&self, name: &str) -> Result<()> {
            self.entries.lock().unwrap().remove(name);
            Ok(())
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_vault_stores_large_utf8_credentials() {
        let name = token_name(&Uuid::new_v4().to_string(), "access_token").unwrap();
        let result = (|| -> Result<()> {
            for len in [1281, 2500] {
                let value = format!("{}英🔑", "a".repeat(len - "英🔑".len()));
                PlatformVault.write(&name, &value)?;
                assert_eq!(PlatformVault.read(&name)?.as_deref(), Some(value.as_str()));
            }
            Ok(())
        })();
        PlatformVault.delete(&name).unwrap();
        result.unwrap();
    }

    #[tokio::test]
    async fn account_metadata_and_both_access_lengths_use_separate_stores() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let vault = Arc::new(MemoryVault::default());
        let store = AccountStore::with_vault(db.shared_connection(), vault.clone());
        let id = Uuid::new_v4().to_string();
        let account = AccountInfo {
            id: id.clone(),
            plugin_id: "fixture".into(),
            email: "user@example.test".into(),
            plan: "plus".into(),
            chatgpt_account_id: "account-fixture".into(),
            created_at: chrono::Utc::now().to_rfc3339(),
            last_refresh: chrono::Utc::now().to_rfc3339(),
            status: AccountStatus::Active,
        };
        store.save_account(&account).unwrap();
        assert_eq!(store.account(&id).unwrap().unwrap().email, account.email);
        let state = store.access_state(&id).unwrap();
        let mut state = state.lock().await;
        store
            .save_tokens(
                &id,
                &mut state,
                &TokenPair {
                    refresh: "fixture-refresh".into(),
                    access: "a".repeat(2500),
                },
            )
            .unwrap();
        let names = vault.writes.lock().unwrap().clone();
        assert!(names[0].ends_with(".refresh_token") && names[1].ends_with(".access_token"));
        assert_eq!(store.load_access(&id).unwrap().unwrap().len(), 2500);
        store
            .save_tokens(
                &id,
                &mut state,
                &TokenPair {
                    refresh: "rotated-fixture-refresh".into(),
                    access: "a".repeat(2501),
                },
            )
            .unwrap();
        assert!(store.load_access(&id).unwrap().is_none());
        assert_eq!(state.access.as_ref().map(String::len), Some(2501));
        let data = db
            .with_conn(|conn| list_settings(conn, Some(NS_AI_SUB)))
            .unwrap();
        assert_eq!(data.len(), 1);
        assert!(!data[0].value.to_string().contains("fixture-refresh"));
    }

    #[test]
    fn only_an_explicit_login_advances_its_own_saved_profile_revision() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store = AccountStore::with_vault(db.shared_connection(), Arc::new(MemoryVault::default()));
        let plugin = PluginManifest {
            id: "fixture", display_name: "Test", protocol: Default::default(),
            base_url: "https://fixture.invalid", default_model: "initial",
            login_methods: &[], experimental: false,
        };
        let mut accounts = ["first", "other"].map(|id| AccountInfo {
            id: id.into(), plugin_id: plugin.id.into(), email: "test@example.invalid".into(),
            plan: "plus".into(), chatgpt_account_id: id.into(), created_at: "2026-01-01".into(),
            last_refresh: "2026-01-01".into(), status: AccountStatus::Active,
        });
        for account in &accounts {
            store.save_login_account(account, &plugin).unwrap();
        }
        let before = db.with_conn(|conn| {
            let mut config = ielts_db::get_ai_config(conn, "first")?.unwrap();
            config.config_name = "Personal profile".into();
            config.default_model = "mine".into();
            ielts_db::upsert_ai_config(conn, &config)?;
            let other = ielts_db::list_ai_configs(conn)?.into_iter().find(|c| c.id == "other").unwrap();
            ielts_db::set_default_ai_config(conn, Some(&other))?;
            conn.execute("UPDATE settings SET updated_at='2026-01-01' WHERE namespace='ai' AND key='config:first'", [])?;
            ielts_db::list_ai_configs(conn)
        }).unwrap();
        let revisions = || ["first", "other"].map(|id| {
            db.with_conn(|conn| ielts_db::ai_config_revision(conn, id)).unwrap().unwrap()
        });
        let previous = revisions();
        accounts[0].last_refresh = "2026-01-02".into();
        store.save_account(&accounts[0]).unwrap();
        assert_eq!(revisions(), previous);
        store.save_login_account(&accounts[0], &plugin).unwrap();
        let after = revisions();
        assert_ne!(after[0], previous[0]);
        assert_eq!(after[1], previous[1]);
        assert_eq!(db.with_conn(ielts_db::list_ai_configs).unwrap(), before);
    }
}
