// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

mod codex;
pub(crate) mod commands;
pub(super) mod store;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ielts_domain::{dto::WireProtocol, ErrorEnvelope};
use serde::{Deserialize, Serialize};

use store::AccountStore;

pub(super) type Result<T> = std::result::Result<T, ErrorEnvelope>;

#[derive(Clone, Serialize)]
pub(super) struct PluginManifest {
    pub id: &'static str,
    pub display_name: &'static str,
    pub protocol: WireProtocol,
    pub base_url: &'static str,
    pub default_model: &'static str,
    pub login_methods: &'static [LoginMethod],
    pub experimental: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LoginMethod {
    Browser,
    DeviceCode,
}

#[derive(Clone, Serialize)]
pub(crate) struct LoginTicket {
    pub id: String,
    pub url: String,
    pub user_code: Option<String>,
    pub callback_blocked: Option<&'static str>,
    pub expires_at: i64,
}

#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum LoginState {
    Waiting,
    Done { account: AccountInfo },
    Failed { error: ErrorEnvelope },
    Canceled,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct AccountInfo {
    pub id: String,
    pub plugin_id: String,
    pub email: String,
    pub plan: String,
    pub chatgpt_account_id: String,
    pub created_at: String,
    pub last_refresh: String,
    pub status: AccountStatus,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AccountStatus {
    Active,
    NeedsRelogin,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct AccountRef {
    pub id: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct ModelInfo {
    pub id: String,
    pub display_name: String,
    pub context_window: Option<u32>,
}

pub(super) struct UpstreamAuth {
    pub base_url: String,
    pub headers: reqwest::header::HeaderMap,
    pub generation: u64,
}

/// A wire request can cross a future plugin process boundary as JSON.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PreparedRequest {
    pub account: AccountRef,
    pub body: serde_json::Value,
    pub use_json_instruction: bool,
    pub headers: Vec<(String, String)>,
}

pub(super) enum UpstreamError {
    Authenticate(ErrorEnvelope),
    Retry,
    UseJsonInstruction,
    QuotaExhausted {
        resets_at: Option<i64>,
        error: ErrorEnvelope,
    },
    Rejected(ErrorEnvelope),
}

#[async_trait]
pub(super) trait SubscriptionPlugin: Send + Sync {
    fn manifest(&self) -> &PluginManifest;
    async fn begin_login(
        &self,
        _method: LoginMethod,
        _account_id: Option<String>,
    ) -> Result<LoginTicket> {
        Err(unavailable())
    }
    async fn poll_login(&self, _ticket: &str) -> Result<LoginState> {
        Err(unavailable())
    }
    async fn submit_callback(&self, _ticket: &str, _url: &str) -> Result<()> {
        Err(unavailable())
    }
    async fn cancel_login(&self, _ticket: &str) {}
    async fn auth(
        &self,
        _account: &AccountRef,
        _rejected_generation: Option<u64>,
    ) -> Result<UpstreamAuth> {
        Err(unavailable())
    }
    fn prepare(&self, req: PreparedRequest) -> PreparedRequest {
        req
    }
    fn model_context(&self, _account: &AccountRef, _model: &str) -> Option<u32> {
        None
    }
    async fn list_models(&self, _account: &AccountRef, _refresh: bool) -> Result<Vec<ModelInfo>> {
        Err(unavailable())
    }
    async fn invalidate(&self, _account: &AccountRef, _generation: u64) -> Result<()> {
        Ok(())
    }
    fn classify_error(
        &self,
        _status: u16,
        _body: &[u8],
        _request: &PreparedRequest,
    ) -> UpstreamError {
        UpstreamError::Rejected(unavailable())
    }
}

fn unavailable() -> ErrorEnvelope {
    failure("ai.subscription.unavailable", "订阅暂不可用")
}

pub(super) fn failure(code: &str, message: &str) -> ErrorEnvelope {
    ErrorEnvelope::new(
        code,
        format!("{message}。可以在 设置 → API 配置 中改用 API Key"),
        false,
    )
    .with_context(serde_json::json!({"suggest_api_key": true}))
}

type PluginFactory = fn(AccountStore) -> Arc<dyn SubscriptionPlugin>;

static PLUGINS: &[PluginFactory] = &[codex::create];

pub(crate) struct SubscriptionRegistry {
    pub(super) store: AccountStore,
    plugins: Vec<Arc<dyn SubscriptionPlugin>>,
    tickets: Mutex<HashMap<String, RegisteredTicket>>,
}

#[derive(Clone)]
struct RegisteredTicket {
    ticket: LoginTicket,
    plugin: Arc<dyn SubscriptionPlugin>,
}

impl SubscriptionRegistry {
    pub(crate) async fn remove_account(&self, id: &str) -> Result<bool> {
        self.store.remove_account(id).await
    }

    pub(crate) fn new(connection: Arc<Mutex<rusqlite::Connection>>) -> Self {
        let store = AccountStore::new(connection);
        let plugins = PLUGINS
            .iter()
            .map(|factory| factory(store.clone()))
            .collect();
        Self {
            store,
            plugins,
            tickets: Mutex::default(),
        }
    }

    fn register_ticket(
        &self,
        ticket: LoginTicket,
        plugin: Arc<dyn SubscriptionPlugin>,
    ) -> Result<()> {
        let mut active = self.tickets.lock().map_err(|_| unavailable())?;
        let now = chrono::Utc::now().timestamp();
        active.retain(|_, login| login.ticket.expires_at > now);
        active.insert(ticket.id.clone(), RegisteredTicket { ticket, plugin });
        Ok(())
    }

    fn ticket(&self, id: &str) -> Result<RegisteredTicket> {
        self.tickets
            .lock()
            .map_err(|_| unavailable())?
            .get(id)
            .cloned()
            .ok_or_else(|| failure("ai.subscription.login_failed", "登录已失效，请重试"))
    }

    pub(super) fn plugin(&self, id: &str) -> Result<Arc<dyn SubscriptionPlugin>> {
        self.plugins
            .iter()
            .find(|plugin| plugin.manifest().id == id)
            .cloned()
            .ok_or_else(unavailable)
    }

    pub(super) fn manifests(&self) -> Vec<PluginManifest> {
        self.plugins
            .iter()
            .map(|plugin| plugin.manifest().clone())
            .collect()
    }
}
