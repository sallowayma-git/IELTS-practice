// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ielts_db::{delete_setting, get_setting, list_settings, upsert_setting, NS_AI_SUB};
use ielts_domain::ErrorEnvelope;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

use super::{failure, AccountInfo, Result};

const SERVICE: &str = "com.ieltsatlas.practice";
const MAX_PERSISTENT_ACCESS_BYTES: usize = 2500;
const ACCOUNT_PREFIX: &str = "account:";

#[derive(Clone)]
pub(crate) struct AccountStore {
    database: Arc<Mutex<rusqlite::Connection>>,
    vault: Arc<dyn TokenVault>,
    tokens: Arc<Mutex<HashMap<String, Arc<AsyncMutex<AccessState>>>>>,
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
}

struct PlatformVault;

impl TokenVault for PlatformVault {
    fn read(&self, name: &str) -> Result<Option<String>> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|_| vault_error())?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(vault_error()),
        }
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        let entry = keyring::Entry::new(SERVICE, name).map_err(|_| vault_error())?;
        entry.set_password(value).map_err(|_| vault_error())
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

    pub(super) fn delete_setting(&self, key: &str) -> Result<()> {
        let database = self.database.lock().map_err(|_| store_error())?;
        delete_setting(&database, NS_AI_SUB, key).map_err(|_| store_error())?;
        Ok(())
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
        tokens: TokenPair,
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
        state.access = Some(tokens.access);
        state.generation = state.generation.wrapping_add(1);
        state.refresh_failure = None;
        Ok(())
    }

    pub(super) fn delete_tokens(&self, id: &str, state: &mut AccessState) -> Result<()> {
        state.access = None;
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

    #[derive(Default)]
    pub(in crate::ai::subscription) struct MemoryVault {
        entries: Mutex<HashMap<String, String>>,
        writes: Mutex<Vec<String>>,
    }

    impl TokenVault for MemoryVault {
        fn read(&self, name: &str) -> Result<Option<String>> {
            Ok(self.entries.lock().unwrap().get(name).cloned())
        }

        fn write(&self, name: &str, value: &str) -> Result<()> {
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
                TokenPair {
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
                TokenPair {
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
}
