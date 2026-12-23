// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use ielts_db::secrets::{decode_base64url, encode_base64url};
use ielts_domain::dto::WireProtocol;
use reqwest::{Client, RequestBuilder, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Mutex as AsyncMutex};
use uuid::Uuid;

use super::store::{AccessState, AccountStore, TokenPair};
use super::{
    failure, AccountInfo, AccountRef, AccountStatus, LoginMethod, LoginState, LoginTicket,
    PluginManifest, Result, SubscriptionPlugin, UpstreamAuth, UpstreamError,
};
use super::{ModelInfo, PreparedRequest};

const AUTH: &str = "https://auth.openai.com";
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const CLIENT_VERSION: &str = "0.169.1";
const ORIGINATOR: &str = "codex_cli_rs";
const REDIRECT: &str = "http://localhost:1455/auth/callback";
const BROWSER_TIMEOUT: Duration = Duration::from_secs(600);

static MANIFEST: PluginManifest = PluginManifest {
    id: "codex",
    display_name: "ChatGPT（Codex 订阅）",
    protocol: WireProtocol::OpenAiResponses,
    base_url: BACKEND,
    default_model: "gpt-5.4",
    login_methods: &[LoginMethod::Browser, LoginMethod::DeviceCode],
    experimental: true,
};

#[derive(Clone)]
struct CodexPlugin {
    store: AccountStore,
    sessions: Arc<Mutex<HashMap<String, Arc<LoginSession>>>>,
    account_install: Arc<AsyncMutex<()>>,
    auth_origin: String,
    backend: String,
}

pub(super) fn create(store: AccountStore) -> Arc<dyn SubscriptionPlugin> {
    Arc::new(CodexPlugin::new(store, AUTH))
}

struct LoginSession {
    ticket: LoginTicket,
    account_id: Option<String>,
    deadline: tokio::time::Instant,
    control: AsyncMutex<LoginControl>,
    canceled: watch::Sender<bool>,
    listener_closed: watch::Sender<bool>,
    browser: Option<BrowserFlow>,
}

struct LoginControl {
    state: LoginState,
    claimed: bool,
}

struct BrowserFlow {
    state: String,
    verifier: String,
}

fn has_images(body: &Value) -> bool {
    body["input"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .any(|part| part["type"] == "input_image")
}

#[async_trait]
impl SubscriptionPlugin for CodexPlugin {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    async fn auth(
        &self,
        account: &AccountRef,
        rejected_generation: Option<u64>,
    ) -> Result<UpstreamAuth> {
        self.authenticate_account(account, rejected_generation)
            .await
    }

    fn prepare(&self, mut request: PreparedRequest) -> PreparedRequest {
        let own_system = request
            .body
            .get("instructions")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut developer = own_system.to_owned();
        if request.use_json_instruction {
            if !developer.is_empty() {
                developer.push_str("\n\n");
            }
            developer
                .push_str("Return only one valid JSON object, with no markdown or commentary.");
        }
        let model = request.body["model"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let inputs = request.body["input"].as_array_mut();
        if let Some(inputs) = inputs.filter(|_| !developer.is_empty()) {
            inputs.insert(
                0,
                serde_json::json!({
                    "type": "message", "role": "developer",
                    "content": [{"type": "input_text", "text": developer}]
                }),
            );
        }
        request.body["instructions"] = Value::String(self.instructions(&request.account, &model));

        let Some(body) = request.body.as_object_mut() else {
            return request;
        };
        for key in [
            "temperature",
            "top_p",
            "max_output_tokens",
            "max_completion_tokens",
            "previous_response_id",
            "user",
            "safety_identifier",
            "prompt_cache_options",
        ] {
            body.remove(key);
        }
        body.insert("store".into(), Value::Bool(false));
        body.insert("stream".into(), Value::Bool(true));
        body.insert("tool_choice".into(), Value::String("auto".into()));
        body.entry("parallel_tool_calls")
            .or_insert(Value::Bool(true));
        let text = body.entry("text").or_insert_with(|| serde_json::json!({}));
        if let Some(fields) = text.as_object_mut() {
            fields
                .entry("verbosity")
                .or_insert(Value::String("medium".into()));
            if request.use_json_instruction {
                fields.remove("format");
            }
        }
        let configured: Option<String> = self
            .store
            .read_setting(&format!("reasoning:{}", request.account.id))
            .ok()
            .flatten();
        let effort = configured
            .as_deref()
            .filter(|value| {
                matches!(
                    *value,
                    "none" | "minimal" | "low" | "medium" | "high" | "xhigh"
                )
            })
            .or_else(|| {
                body.get("reasoning")
                    .and_then(|field| field["effort"].as_str())
            })
            .unwrap_or("medium")
            .to_owned();
        if effort == "none" {
            body.remove("include");
        } else {
            body.insert(
                "include".into(),
                serde_json::json!(["reasoning.encrypted_content"]),
            );
        }
        body.insert(
            "reasoning".into(),
            serde_json::json!({"effort":effort,"summary":"auto"}),
        );
        if let Some(key) = body.get("prompt_cache_key").and_then(Value::as_str) {
            request.headers.extend([
                ("session-id".into(), key.into()),
                ("thread-id".into(), key.into()),
            ]);
        }
        request
            .headers
            .push(("x-codex-routing-hint".into(), format!("model={model}")));
        request
    }

    async fn invalidate(&self, account: &AccountRef, generation: u64) -> Result<()> {
        self.reject_credential(account, generation).await
    }

    fn classify_error(&self, status: u16, body: &[u8], request: &PreparedRequest) -> UpstreamError {
        match status {
            401 => UpstreamError::Authenticate(relogin()),
            // Checked first: resending without JSON mode cannot help here.
            400 if has_images(&request.body)
                && String::from_utf8_lossy(body).to_ascii_lowercase().contains("image") =>
            {
                UpstreamError::Rejected(failure(
                    "ai.subscription.backend_rejected",
                    "订阅后端不接受图片输入，请改用支持图片的 API Key 模型",
                ))
            }
            400 if request.body.pointer("/text/format/type")
                == Some(&Value::String("json_object".into())) =>
            {
                UpstreamError::UseJsonInstruction
            }
            429 => {
                let classification = quota_error(body).unwrap_or(UpstreamError::Retry);
                if let UpstreamError::QuotaExhausted { resets_at, .. } = &classification {
                    self.store.mark_quota(&request.account.id, *resets_at);
                }
                classification
            }
            500..=599 => UpstreamError::Retry,
            404 => UpstreamError::Rejected(failure(
                "ai.subscription.backend_rejected",
                "模型不可用，请刷新模型列表",
            )),
            _ => UpstreamError::Rejected(failure(
                "ai.subscription.backend_rejected",
                "订阅后端拒绝了请求",
            )),
        }
    }

    async fn list_models(&self, account: &AccountRef, refresh: bool) -> Result<Vec<ModelInfo>> {
        self.retrieve_models(account, refresh).await
    }

    fn model_context(&self, account: &AccountRef, model: &str) -> Option<u32> {
        self.cached_model(account, model)?.info.context_window
    }

    async fn begin_login(
        &self,
        method: LoginMethod,
        account_id: Option<String>,
    ) -> Result<LoginTicket> {
        match method {
            LoginMethod::Browser => self.begin_browser(account_id).await,
            LoginMethod::DeviceCode => self.begin_device(account_id).await,
        }
    }

    async fn poll_login(&self, ticket: &str) -> Result<LoginState> {
        let session = self.session(ticket)?;
        let mut control = session.control.lock().await;
        if session.expired() && matches!(control.state, LoginState::Waiting) {
            control.state = LoginState::Failed {
                error: login_timeout(),
            };
        }
        Ok(control.state.clone())
    }

    async fn submit_callback(&self, ticket: &str, url: &str) -> Result<()> {
        let session = self.session(ticket)?;
        if session.ticket.callback_blocked.is_none() {
            return Err(login_failed("该登录不接受手动回调"));
        }
        self.complete_callback(&session, url).await
    }

    async fn cancel_login(&self, ticket: &str) {
        if let Ok(session) = self.session(ticket) {
            {
                let mut control = session.control.lock().await;
                if matches!(control.state, LoginState::Waiting) {
                    control.state = LoginState::Canceled;
                }
                if !matches!(control.state, LoginState::Done { .. }) {
                    session.canceled.send_replace(true);
                }
            }
            let _ = session
                .listener_closed
                .subscribe()
                .wait_for(|closed| *closed)
                .await;
        }
    }
}

impl CodexPlugin {
    fn new(store: AccountStore, auth_origin: &str) -> Self {
        Self {
            store,
            sessions: Arc::default(),
            account_install: Arc::default(),
            auth_origin: auth_origin.into(),
            backend: BACKEND.into(),
        }
    }

    fn session(&self, ticket: &str) -> Result<Arc<LoginSession>> {
        self.sessions
            .lock()
            .map_err(|_| login_failed("无法读取登录状态"))?
            .get(ticket)
            .cloned()
            .ok_or_else(|| login_failed("登录已失效，请重试"))
    }

    fn remember(&self, session: Arc<LoginSession>) -> Result<()> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| login_failed("无法创建登录"))?;
        sessions.retain(|_, session| !session.expired());
        sessions.insert(session.ticket.id.clone(), session);
        Ok(())
    }

    async fn begin_browser(&self, account_id: Option<String>) -> Result<LoginTicket> {
        self.browser_ticket(TcpListener::bind(("127.0.0.1", 1455)).await, account_id)
    }

    fn browser_ticket(
        &self,
        listener: std::io::Result<TcpListener>,
        account_id: Option<String>,
    ) -> Result<LoginTicket> {
        let flow = BrowserFlow {
            verifier: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            state: Uuid::new_v4().simple().to_string(),
        };
        let url = authorize_url(&self.auth_origin, &flow)?;
        let ticket = LoginTicket {
            id: Uuid::new_v4().to_string(),
            url: url.to_string(),
            user_code: None,
            callback_blocked: listener.as_ref().err().map(callback_port_error),
            expires_at: chrono::Utc::now().timestamp() + BROWSER_TIMEOUT.as_secs() as i64,
        };
        let session = Arc::new(LoginSession::new(ticket.clone(), Some(flow), account_id));
        self.remember(Arc::clone(&session))?;
        if let Ok(listener) = listener {
            let plugin = self.clone();
            tokio::spawn(async move { plugin.listen(listener, session).await });
        }
        Ok(ticket)
    }

    async fn listen(&self, listener: TcpListener, session: Arc<LoginSession>) {
        tokio::select! {
            _ = session.wait_canceled() => {},
            _ = tokio::time::timeout_at(session.deadline, self.serve_callbacks(listener, &session)) => {},
        }
        session.listener_closed.send_replace(true);
    }

    async fn serve_callbacks(&self, listener: TcpListener, session: &LoginSession) {
        while let Ok((mut stream, _)) = listener.accept().await {
            if self.handle_socket(&mut stream, session).await {
                break;
            }
        }
    }

    async fn handle_socket(&self, stream: &mut TcpStream, session: &LoginSession) -> bool {
        let target =
            tokio::time::timeout(Duration::from_secs(3), read_callback_target(stream)).await;
        let Ok(Some(target)) = target else {
            return false;
        };
        let url = format!("http://localhost:1455{target}");
        let result = self.complete_callback(session, &url).await;
        let (status, message) = if result.is_ok() {
            ("200 OK", "登录成功，可以关闭此页")
        } else {
            ("400 Bad Request", "登录未完成。请返回应用查看状态。")
        };
        let html = format!("<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>IELTS EVO</title><p>{message}</p></html>");
        let reply = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{html}", html.len());
        let _ = stream.write_all(reply.as_bytes()).await;
        session.control.lock().await.claimed
    }

    async fn complete_callback(&self, session: &LoginSession, url: &str) -> Result<()> {
        let flow = session
            .browser
            .as_ref()
            .ok_or_else(|| login_failed("该登录不接受浏览器回调"))?;
        let reply = validate_callback(url, &flow.state)?;
        session.claim().await?;
        self.complete_login(session, async {
            match reply {
                Callback::Code(code) => self.exchange(code, &flow.verifier, REDIRECT).await,
                Callback::Rejected => Err(login_failed("浏览器授权未完成")),
            }
        })
        .await
    }

    async fn complete_login(
        &self,
        session: &LoginSession,
        exchange: impl Future<Output = Result<Exchanged>>,
    ) -> Result<()> {
        let operation = async {
            let exchanged = exchange.await?;
            self.install(session, exchanged).await
        };
        let error = tokio::select! {
            biased;
            _ = session.wait_canceled() => login_failed("登录已结束，请重试"),
            _ = tokio::time::sleep_until(session.deadline) => login_timeout(),
            result = operation => match result {
                Ok(_) => return Ok(()),
                Err(error) => error,
            },
        };
        let mut control = session.control.lock().await;
        match &control.state {
            LoginState::Waiting => {
                let error = if session.expired() {
                    login_timeout()
                } else {
                    error
                };
                control.state = LoginState::Failed {
                    error: error.clone(),
                };
                Err(error)
            }
            LoginState::Failed { error } => Err(error.clone()),
            _ => Err(login_failed("登录已结束，请重试")),
        }
    }

    async fn install(&self, session: &LoginSession, exchanged: Exchanged) -> Result<AccountInfo> {
        let _install = self.account_install.lock().await;
        let matches_identity = |account: &AccountInfo| {
            account.plugin_id == MANIFEST.id
                && account.chatgpt_account_id == exchanged.account_id
                && account.email.eq_ignore_ascii_case(&exchanged.email)
        };
        let existing_id = match &session.account_id {
            Some(id) => Some(id.clone()),
            None => self
                .store
                .accounts()?
                .into_iter()
                .find(&matches_identity)
                .map(|account| account.id),
        };
        let new_account = existing_id.is_none();
        let id = existing_id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let shared_state = self.store.access_state(&id)?;
        let mut state = shared_state.lock().await;
        let mut control = session.control.lock().await;
        if !matches!(control.state, LoginState::Waiting) || session.expired() {
            return Err(login_failed("登录已结束，请重试"));
        }
        let created_at = if new_account {
            chrono::Utc::now().to_rfc3339()
        } else {
            let existing = self
                .store
                .account(&id)?
                .ok_or_else(|| login_failed("账号已退出，请重新发起登录"))?;
            if !matches_identity(&existing) {
                return Err(login_failed("请使用所选 ChatGPT 账号重新登录"));
            }
            existing.created_at
        };
        let account = AccountInfo {
            id,
            plugin_id: MANIFEST.id.into(),
            email: exchanged.email,
            plan: exchanged.plan,
            chatgpt_account_id: exchanged.account_id,
            created_at,
            last_refresh: chrono::Utc::now().to_rfc3339(),
            status: AccountStatus::Active,
        };
        let result = self
            .store
            .save_tokens(&account.id, &mut state, &exchanged.tokens)
            .and_then(|_| self.store.save_login_account(&account, &MANIFEST));
        if result.is_err() && new_account {
            let _ = self.store.delete_tokens(&account.id, &mut state);
        }
        result?;
        control.state = LoginState::Done {
            account: account.clone(),
        };
        Ok(account)
    }

    async fn exchange(&self, code: String, verifier: &str, redirect: &str) -> Result<Exchanged> {
        let form = form_body(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", redirect),
            ("client_id", CLIENT_ID),
            ("code_verifier", verifier),
        ]);
        let client = auth_client()?;
        let response = client_headers(client.post(format!("{}/oauth/token", self.auth_origin)))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(form)
            .send()
            .await
            .map_err(|_| login_failed("无法连接授权服务器"))?;
        if !response.status().is_success() {
            return Err(login_failed("授权服务器拒绝了登录请求"));
        }
        let response: TokenResponse = auth_json(response)
            .await
            .map_err(|_| login_failed("登录凭据格式无效"))?;
        response.into_exchange()
    }
}

impl LoginSession {
    fn new(ticket: LoginTicket, browser: Option<BrowserFlow>, account_id: Option<String>) -> Self {
        let has_listener = browser.is_some() && ticket.callback_blocked.is_none();
        let remaining = chrono::DateTime::from_timestamp(ticket.expires_at, 0)
            .and_then(|expires_at| (expires_at - chrono::Utc::now()).to_std().ok())
            .unwrap_or_default();
        Self {
            ticket,
            account_id,
            deadline: tokio::time::Instant::now() + remaining,
            control: AsyncMutex::new(LoginControl {
                state: LoginState::Waiting,
                claimed: false,
            }),
            canceled: watch::Sender::new(false),
            listener_closed: watch::Sender::new(!has_listener),
            browser,
        }
    }

    fn expired(&self) -> bool {
        tokio::time::Instant::now() >= self.deadline
    }

    async fn wait_canceled(&self) {
        let _ = self.canceled.subscribe().wait_for(|canceled| *canceled).await;
    }

    async fn claim(&self) -> Result<()> {
        let mut control = self.control.lock().await;
        if self.expired() || control.claimed || !matches!(control.state, LoginState::Waiting) {
            return Err(login_failed("登录已结束，请重试"));
        }
        control.claimed = true;
        Ok(())
    }
}

fn authorize_url(origin: &str, flow: &BrowserFlow) -> Result<Url> {
    let mut url = Url::parse(&format!("{origin}/oauth/authorize"))
        .map_err(|_| login_failed("无法生成授权地址"))?;
    let challenge = encode_base64url(&Sha256::digest(flow.verifier.as_bytes()));
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", CLIENT_ID),
        ("redirect_uri", REDIRECT),
        ("scope", "openid profile email offline_access"),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("id_token_add_organizations", "true"),
        ("codex_cli_simplified_flow", "true"),
        ("state", &flow.state),
        ("originator", ORIGINATOR),
    ]);
    Ok(url)
}

enum Callback {
    Code(String),
    Rejected,
}

fn validate_callback(url: &str, expected_state: &str) -> Result<Callback> {
    if url.len() > 16_384 {
        return Err(login_failed("回调地址无效"));
    }
    let url = Url::parse(url.trim()).map_err(|_| login_failed("回调地址无效"))?;
    if url.scheme() != "http"
        || url.host_str() != Some("localhost")
        || url.port() != Some(1455)
        || url.path() != "/auth/callback"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(login_failed("回调地址无效"));
    }
    let state = callback_parameter(&url, "state");
    if !state.is_some_and(|state| equal_state(state.as_bytes(), expected_state.as_bytes())) {
        return Err(login_failed("回调状态不匹配"));
    }
    match (
        callback_parameter(&url, "code"),
        callback_parameter(&url, "error"),
    ) {
        (Some(code), None) => Ok(Callback::Code(code)),
        (None, Some(_)) => Ok(Callback::Rejected),
        _ => Err(login_failed("回调缺少授权结果")),
    }
}

fn callback_parameter(url: &Url, name: &str) -> Option<String> {
    let mut matches = url
        .query_pairs()
        .filter_map(|(key, value)| (key == name).then_some(value));
    let value = matches.next()?.into_owned();
    (matches.next().is_none() && !value.is_empty()).then_some(value)
}

fn equal_state(value: &[u8], expected: &[u8]) -> bool {
    value.len() == expected.len()
        && value.iter().zip(expected).fold(0u8, |difference, (a, b)| {
            difference | std::hint::black_box(a ^ b)
        }) == 0
}

fn callback_port_error(error: &std::io::Error) -> &'static str {
    match (error.kind(), error.raw_os_error()) {
        (std::io::ErrorKind::PermissionDenied, _) | (_, Some(10013)) => "reserved",
        _ => "busy",
    }
}

async fn read_callback_target(stream: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut chunk = [0; 1024];
    while request.len() < 16_384 {
        let size = stream.read(&mut chunk).await.ok()?;
        if size == 0 {
            return None;
        }
        request.extend_from_slice(&chunk[..size]);
        if let Some(index) = request.windows(2).position(|bytes| bytes == b"\r\n") {
            let line = std::str::from_utf8(&request[..index]).ok()?;
            let target = line.strip_prefix("GET ")?.split_once(' ')?.0;
            return target
                .starts_with("/auth/callback?")
                .then(|| target.to_owned());
        }
    }
    None
}

fn form_body(fields: &[(&str, &str)]) -> String {
    let mut url = Url::parse("http://localhost/").expect("static form URL");
    url.query_pairs_mut().extend_pairs(fields);
    url.query().unwrap_or_default().to_owned()
}

fn auth_client() -> Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| login_failed("无法建立授权连接"))
}

fn client_headers(request: RequestBuilder) -> RequestBuilder {
    request
        .header("originator", ORIGINATOR)
        .header("version", CLIENT_VERSION)
        .header("user-agent", codex_user_agent())
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    id_token: String,
}

struct Exchanged {
    tokens: TokenPair,
    account_id: String,
    email: String,
    plan: String,
}

impl TokenResponse {
    fn into_exchange(self) -> Result<Exchanged> {
        let claims = jwt_payload(&self.id_token).ok_or_else(|| login_failed("账号身份信息无效"))?;
        let auth = &claims["https://api.openai.com/auth"];
        let account_id = auth["chatgpt_account_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| login_failed("授权结果缺少账号标识"))?;
        if self.access_token.is_empty() || self.refresh_token.is_empty() {
            return Err(login_failed("登录凭据不完整"));
        }
        Ok(Exchanged {
            tokens: TokenPair {
                refresh: self.refresh_token,
                access: self.access_token,
            },
            account_id: account_id.into(),
            email: claims["email"].as_str().unwrap_or_default().into(),
            plan: auth["chatgpt_plan_type"]
                .as_str()
                .unwrap_or_default()
                .into(),
        })
    }
}

fn jwt_payload(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    serde_json::from_slice(&decode_base64url(payload)?).ok()
}

fn login_timeout() -> ielts_domain::ErrorEnvelope {
    login_failed("登录已超时，请重试")
}

fn login_failed(message: &str) -> ielts_domain::ErrorEnvelope {
    failure("ai.subscription.login_failed", message)
}

pub(super) fn open_login_url(app: &tauri::AppHandle, raw: &str) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let url = Url::parse(raw).map_err(|_| login_failed("登录地址无效"))?;
    let allowed = url.scheme() == "https"
        && url.host_str() == Some("auth.openai.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    if !allowed {
        return Err(login_failed("登录地址无效"));
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| login_failed("无法打开浏览器"))
}

const DEVICE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const DEVICE_URL: &str = "https://auth.openai.com/codex/device";
const DEVICE_REDIRECT: &str = "https://auth.openai.com/deviceauth/callback";

struct DeviceFlow {
    id: String,
    user_code: String,
    interval: Duration,
}

#[derive(Deserialize)]
struct DeviceAuthorization {
    authorization_code: String,
    code_verifier: String,
}

enum DevicePollError {
    Network,
    Rejected,
}

impl CodexPlugin {
    async fn begin_device(&self, account_id: Option<String>) -> Result<LoginTicket> {
        let client = auth_client()?;
        let flow = self.request_device_code(&client).await?;
        let ticket = LoginTicket {
            id: Uuid::new_v4().to_string(),
            url: DEVICE_URL.into(),
            user_code: Some(flow.user_code.clone()),
            callback_blocked: None,
            expires_at: chrono::Utc::now().timestamp() + DEVICE_TIMEOUT.as_secs() as i64,
        };
        let session = Arc::new(LoginSession::new(ticket.clone(), None, account_id));
        self.remember(Arc::clone(&session))?;
        let plugin = self.clone();
        tokio::spawn(async move { plugin.run_device(session, client, flow).await });
        Ok(ticket)
    }

    async fn request_device_code(&self, client: &Client) -> Result<DeviceFlow> {
        let endpoint = format!("{}/api/accounts/deviceauth/usercode", self.auth_origin);
        let response = client_headers(client.post(endpoint))
            .json(&serde_json::json!({"client_id": CLIENT_ID}))
            .send()
            .await
            .map_err(|_| login_failed("无法连接授权服务器"))?;
        if response.status().as_u16() == 404 {
            return Err(login_failed("当前不支持设备码，请改用浏览器登录"));
        }
        if !response.status().is_success() {
            return Err(login_failed("授权服务器拒绝生成设备码"));
        }
        let payload: Value = auth_json(response)
            .await
            .map_err(|_| login_failed("设备码响应无效"))?;
        let user_code = device_field(&payload, "user_code")
            .or_else(|| device_field(&payload, "usercode"))
            .ok_or_else(|| login_failed("授权服务器没有返回设备码"))?;
        let id = device_field(&payload, "device_auth_id")
            .ok_or_else(|| login_failed("设备码请求缺少标识"))?;
        let raw_interval = &payload["interval"];
        let interval = raw_interval
            .as_u64()
            .or_else(|| raw_interval.as_str()?.parse().ok())
            .unwrap_or(5)
            .clamp(1, DEVICE_TIMEOUT.as_secs());
        Ok(DeviceFlow {
            id,
            user_code,
            interval: Duration::from_secs(interval),
        })
    }

    async fn run_device(&self, session: Arc<LoginSession>, client: Client, flow: DeviceFlow) {
        let operation = async {
            let authorization = self.wait_for_device(&client, &flow).await?;
            session.claim().await?;
            self.exchange(
                authorization.authorization_code,
                &authorization.code_verifier,
                DEVICE_REDIRECT,
            )
            .await
        };
        let _ = self.complete_login(&session, operation).await;
    }

    async fn wait_for_device(
        &self,
        client: &Client,
        flow: &DeviceFlow,
    ) -> Result<DeviceAuthorization> {
        let mut consecutive_misses = 0;
        loop {
            tokio::time::sleep(flow.interval).await;
            match self.poll_device(client, flow).await {
                Ok(Some(reply)) => return Ok(reply),
                Ok(None) => consecutive_misses = 0,
                Err(DevicePollError::Rejected) => {
                    return Err(login_failed("授权服务器拒绝了设备码登录"))
                }
                Err(DevicePollError::Network) => consecutive_misses += 1,
            }
            if consecutive_misses >= 5 {
                return Err(login_failed("无法连接授权服务器"));
            }
        }
    }

    async fn poll_device(
        &self,
        client: &Client,
        flow: &DeviceFlow,
    ) -> std::result::Result<Option<DeviceAuthorization>, DevicePollError> {
        let endpoint = format!("{}/api/accounts/deviceauth/token", self.auth_origin);
        let response = client_headers(client.post(endpoint))
            .json(&serde_json::json!({"device_auth_id": flow.id, "user_code": flow.user_code}))
            .send()
            .await
            .map_err(|_| DevicePollError::Network)?;
        match response.status().as_u16() {
            403 | 404 => Ok(None),
            200 => auth_json(response)
                .await
                .map(Some)
                .map_err(|fault| match fault {
                    AuthBodyFault::Io => DevicePollError::Network,
                    AuthBodyFault::Oversize | AuthBodyFault::Invalid => DevicePollError::Rejected,
                }),
            502..=504 => Err(DevicePollError::Network),
            _ => Err(DevicePollError::Rejected),
        }
    }
}

fn device_field(payload: &Value, field: &str) -> Option<String> {
    payload[field]
        .as_str()
        .filter(|value| !value.is_empty() && value.len() <= 1024)
        .map(str::to_owned)
}

const BACKEND: &str = "https://chatgpt.com/backend-api/codex";

impl CodexPlugin {
    async fn authenticate_account(
        &self,
        account: &AccountRef,
        rejected: Option<u64>,
    ) -> Result<UpstreamAuth> {
        let requested = Instant::now();
        let slot = self.store.access_state(&account.id)?;
        let mut state = slot.lock_owned().await;
        let info = self.store.account(&account.id)?.ok_or_else(relogin)?;
        if info.status == AccountStatus::NeedsRelogin {
            return Err(relogin());
        }
        if let Some((finished, error)) = &state.refresh_failure {
            if requested <= *finished {
                return Err(error.clone());
            }
        }
        if state.pending_rotation.is_none() {
            if state.access.is_none() {
                state.access = self.store.load_access(&info.id)?;
            }
            let force = rejected == Some(state.generation);
            if let Some(access) = state
                .access
                .as_deref()
                .filter(|access| !force && access_is_fresh(access))
            {
                return upstream_auth(&self.backend, &info, access, state.generation);
            }
        }

        // A caller can time out after the server rotates its refresh token. The
        // owned task must still persist the response while it owns the account lock.
        let plugin = self.clone();
        tokio::spawn(async move {
            let result = plugin.refresh_account(info, &mut state).await;
            state.refresh_failure = result
                .as_ref()
                .err()
                .map(|error| (Instant::now(), error.clone()));
            result
        })
        .await
        .map_err(|_| refresh_unusable())?
    }

    async fn refresh_account(
        &self,
        mut info: AccountInfo,
        state: &mut AccessState,
    ) -> Result<UpstreamAuth> {
        let tokens = match state.pending_rotation.take() {
            Some(tokens) => tokens,
            None => {
                let Some(old_refresh) = self.store.load_refresh(&info.id)? else {
                    return self.mark_relogin(info, state);
                };
                let reply = match self.request_refresh(&old_refresh).await {
                    Ok(reply) => reply,
                    Err(RefreshError::Rejected) => return self.mark_relogin(info, state),
                    Err(RefreshError::Unavailable) => return Err(refresh_unreachable()),
                    Err(RefreshError::Http(status)) => return Err(refresh_http_failure(status)),
                    Err(RefreshError::Malformed) => return Err(refresh_unusable()),
                };
                TokenPair {
                    refresh: reply
                        .refresh_token
                        .filter(|value| !value.is_empty())
                        .unwrap_or(old_refresh),
                    access: reply.access_token,
                }
            }
        };
        if let Err(error) = self.store.save_tokens(&info.id, state, &tokens) {
            state.pending_rotation = Some(tokens);
            return Err(error);
        }
        info.last_refresh = chrono::Utc::now().to_rfc3339();
        self.store.save_account(&info)?;
        upstream_auth(
            &self.backend,
            &info,
            &tokens.access,
            state.generation,
        )
    }

    async fn request_refresh(
        &self,
        refresh: &str,
    ) -> std::result::Result<RefreshResponse, RefreshError> {
        let client = auth_client().map_err(|_| RefreshError::Unavailable)?;
        let request = client
            .post(format!("{}/oauth/token", self.auth_origin))
            .json(&serde_json::json!({
                "client_id": CLIENT_ID, "grant_type": "refresh_token", "refresh_token": refresh
            }));
        let response = client_headers(request)
            .send()
            .await
            .map_err(|_| RefreshError::Unavailable)?;
        match response.status().as_u16() {
            400 | 401 => Err(RefreshError::Rejected),
            200 => {
                let reply: RefreshResponse =
                    auth_json(response).await.map_err(|fault| match fault {
                        AuthBodyFault::Io => RefreshError::Unavailable,
                        AuthBodyFault::Oversize | AuthBodyFault::Invalid => RefreshError::Malformed,
                    })?;
                if reply.access_token.is_empty() {
                    return Err(RefreshError::Malformed);
                }
                Ok(reply)
            }
            status => Err(RefreshError::Http(status)),
        }
    }

    fn mark_relogin<T>(&self, mut info: AccountInfo, state: &mut AccessState) -> Result<T> {
        info.status = AccountStatus::NeedsRelogin;
        state.access = None;
        self.store.save_account(&info)?;
        Err(relogin())
    }
}

#[derive(Deserialize)]
struct RefreshResponse {
    access_token: String,
    refresh_token: Option<String>,
}

enum RefreshError {
    Rejected,
    /// The request or response body failed in transit.
    Unavailable,
    Http(u16),
    /// The server answered, but the reply is unusable (oversize, malformed, empty token).
    Malformed,
}

/// The auth endpoints answer with a few hundred bytes of JSON; 256 KiB leaves
/// room for large JWTs while stopping a misbehaving server from filling memory.
const AUTH_BODY_LIMIT: usize = 256 << 10;

enum AuthBodyFault {
    /// The connection failed or timed out while reading.
    Io,
    Oversize,
    Invalid,
}

/// Reads an auth-endpoint JSON body chunk by chunk, at most [`AUTH_BODY_LIMIT`].
async fn auth_json<T: serde::de::DeserializeOwned>(
    mut response: reqwest::Response,
) -> std::result::Result<T, AuthBodyFault> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| AuthBodyFault::Io)? {
        if body.len().saturating_add(chunk.len()) > AUTH_BODY_LIMIT {
            return Err(AuthBodyFault::Oversize);
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| AuthBodyFault::Invalid)
}

fn access_is_fresh(access: &str) -> bool {
    jwt_payload(access)
        .and_then(|payload| payload["exp"].as_i64())
        .is_some_and(|expires| expires > chrono::Utc::now().timestamp() + 300)
}

fn upstream_auth(
    backend: &str,
    info: &AccountInfo,
    access: &str,
    generation: u64,
) -> Result<UpstreamAuth> {
    use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};

    let mut authorization =
        HeaderValue::from_str(&format!("Bearer {access}")).map_err(|_| relogin())?;
    authorization.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, authorization);
    headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
    headers.insert(
        "openai-beta",
        HeaderValue::from_static("responses=experimental"),
    );
    headers.insert(
        "chatgpt-account-id",
        HeaderValue::from_str(&info.chatgpt_account_id).map_err(|_| relogin())?,
    );
    headers.insert("originator", HeaderValue::from_static(ORIGINATOR));
    headers.insert("version", HeaderValue::from_static(CLIENT_VERSION));
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(codex_user_agent()).map_err(|_| refresh_unusable())?,
    );
    Ok(UpstreamAuth {
        base_url: backend.into(),
        headers,
        generation,
    })
}

fn relogin() -> ielts_domain::ErrorEnvelope {
    failure("ai.subscription.needs_relogin", "订阅需要重新登录")
}

/// Keep the refresh endpoint status separate from any model HTTP status.
/// Only a credential rejection (400/401) should discard the login.
fn refresh_http_failure(status: u16) -> ielts_domain::ErrorEnvelope {
    refresh_unusable().with_context(serde_json::json!({
        "suggest_api_key": true,
        "refresh_status": status,
        "transient": matches!(status, 408 | 425 | 429 | 500..=599),
    }))
}

/// The refresh endpoint could not be reached (network, timeout): nothing
/// says the login is invalid. `transient` lets background callers retry later
/// instead of treating it like a rejected credential.
fn refresh_unreachable() -> ielts_domain::ErrorEnvelope {
    refresh_unusable()
        .with_context(serde_json::json!({"suggest_api_key": true, "transient": true}))
}

/// A refresh that failed deterministically (malformed or oversize reply, bad
/// header, crashed task): retrying later changes nothing, so it is not transient.
/// It has its own code: it is account-wide, unlike a bad model reply, which
/// shares `backend_rejected` with no status.
fn refresh_unusable() -> ielts_domain::ErrorEnvelope {
    failure("ai.subscription.refresh_failed", "暂时无法刷新订阅登录")
        .with_context(serde_json::json!({"suggest_api_key": true}))
}

fn codex_user_agent() -> &'static str {
    static USER_AGENT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let arch = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            other => other,
        };
        format!(
            "{ORIGINATOR}/{CLIENT_VERSION} ({}; {arch}) WindowsTerminal",
            os_version()
        )
    });
    USER_AGENT.as_str()
}

#[cfg(windows)]
fn os_version() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // RtlGetVersion receives a writable, correctly sized OSVERSIONINFOW.
    if unsafe { RtlGetVersion(&mut info) } != 0 {
        return "Windows".into();
    }
    format!(
        "Windows {}.{}.{}",
        info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
    )
}

#[cfg(not(windows))]
fn os_version() -> String {
    let output = std::process::Command::new("uname")
        .args(["-s", "-r"])
        .output()
        .ok();
    output
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| std::env::consts::OS.into())
}

const MODEL_CACHE_SECONDS: i64 = 6 * 60 * 60;
const BUNDLED_INSTRUCTIONS: &str = include_str!("codex_prompt.md");
const MAX_MODEL_PAYLOAD: usize = 4 << 20;

#[derive(Serialize, Deserialize)]
struct CachedModels {
    fetched_at: i64,
    models: Vec<CachedModel>,
}

#[derive(Serialize, Deserialize)]
struct CachedModel {
    info: ModelInfo,
    instructions: Option<String>,
}

impl CodexPlugin {
    fn read_models(&self, account: &AccountRef) -> Result<Option<CachedModels>> {
        let stored: Option<CachedModels> =
            self.store.read_setting(&format!("models:{}", account.id))?;
        let now = chrono::Utc::now().timestamp();
        Ok(stored.filter(|cache| {
            (0..MODEL_CACHE_SECONDS).contains(&now.saturating_sub(cache.fetched_at))
        }))
    }

    fn cached_model(&self, account: &AccountRef, name: &str) -> Option<CachedModel> {
        self.read_models(account)
            .ok()
            .flatten()?
            .models
            .into_iter()
            .find(|model| model.info.id == name)
    }

    fn instructions(&self, account: &AccountRef, model: &str) -> String {
        self.cached_model(account, model)
            .and_then(|entry| entry.instructions)
            .unwrap_or_else(|| BUNDLED_INSTRUCTIONS.replace("\r\n", "\n"))
    }

    async fn retrieve_models(&self, account: &AccountRef, refresh: bool) -> Result<Vec<ModelInfo>> {
        if !refresh {
            if let Some(cache) = self.read_models(account)? {
                return Ok(cache.models.into_iter().map(|row| row.info).collect());
            }
        }
        let models = self.query_models(account).await?;
        let info = models.iter().map(|model| model.info.clone()).collect();
        let saved = self.store.save_models(
            &account.id,
            &CachedModels {
                fetched_at: chrono::Utc::now().timestamp(),
                models,
            },
        )?;
        if saved {
            Ok(info)
        } else {
            Err(relogin())
        }
    }

    async fn query_models(&self, account: &AccountRef) -> Result<Vec<CachedModel>> {
        let auth = self.auth(account, None).await?;
        let mut result = self.models_response(auth).await?;
        if result.0.status().as_u16() == 401 {
            let auth = self.auth(account, Some(result.1)).await?;
            result = self.models_response(auth).await?;
            if result.0.status().as_u16() == 401 {
                self.reject_credential(account, result.1).await?;
                return Err(relogin());
            }
        }
        if !result.0.status().is_success() {
            return Err(model_list_failed());
        }
        parse_models(&bounded_body(result.0).await?)
    }

    async fn reject_credential(&self, account: &AccountRef, generation: u64) -> Result<()> {
        let shared = self.store.access_state(&account.id)?;
        let mut state = shared.lock().await;
        if state.generation == generation && state.pending_rotation.is_none() {
            if let Some(mut info) = self.store.account(&account.id)? {
                info.status = AccountStatus::NeedsRelogin;
                self.store.save_account(&info)?;
                state.access = None;
            }
        }
        Ok(())
    }

    async fn models_response(&self, auth: UpstreamAuth) -> Result<(reqwest::Response, u64)> {
        let endpoint = format!("{}/models?client_version={CLIENT_VERSION}", auth.base_url);
        let mut headers = auth.headers;
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("application/json"),
        );
        let client = auth_client()?;
        let response = client
            .get(endpoint)
            .headers(headers)
            .send()
            .await
            .map_err(|_| model_list_failed())?;
        Ok((response, auth.generation))
    }
}

async fn bounded_body(mut response: reqwest::Response) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| model_list_failed())? {
        if body.len().saturating_add(chunk.len()) > MAX_MODEL_PAYLOAD {
            return Err(model_list_failed());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse_models(body: &[u8]) -> Result<Vec<CachedModel>> {
    let value: Value = serde_json::from_slice(body).map_err(|_| model_list_failed())?;
    let models = value["models"].as_array().ok_or_else(model_list_failed)?;
    let parsed: Vec<_> = models.iter().filter_map(parse_model).collect();
    if parsed.is_empty() {
        return Err(model_list_failed());
    }
    Ok(parsed)
}

fn parse_model(model: &Value) -> Option<CachedModel> {
    if model["visibility"] == "hide" {
        return None;
    }
    let id = model["slug"].as_str().filter(|id| !id.trim().is_empty())?;
    let instructions = model
        .pointer("/model_messages/instructions_template")
        .or_else(|| model.get("instructions_template"))
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            model["base_instructions"]
                .as_str()
                .filter(|value| !value.trim().is_empty())
        });
    let context_window = model["context_window"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    Some(CachedModel {
        info: ModelInfo {
            id: id.into(),
            display_name: model["display_name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .unwrap_or(id)
                .into(),
            context_window,
        },
        instructions: instructions.map(str::to_owned),
    })
}

fn model_list_failed() -> ielts_domain::ErrorEnvelope {
    failure(
        "ai.subscription.backend_rejected",
        "无法读取订阅模型列表，请刷新模型列表后重试",
    )
}

fn quota_error(body: &[u8]) -> Option<UpstreamError> {
    let payload: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let error = payload
        .get("error")
        .filter(|value| value.is_object())
        .unwrap_or(&payload);
    let marker = b"usage_limit_reached";
    let is_usage_limit = body.windows(marker.len()).any(|window| window == marker);
    let absolute = error.get("resets_at").or_else(|| payload.get("resets_at"));
    let relative = error
        .get("resets_in_seconds")
        .or_else(|| payload.get("resets_in_seconds"));
    if !is_usage_limit && absolute.is_none() && relative.is_none() {
        return None;
    }
    let now = chrono::Utc::now().timestamp();
    let resets_at = absolute.and_then(reset_timestamp).or_else(|| {
        relative
            .and_then(Value::as_i64)
            .map(|seconds| now.saturating_add(seconds))
    });
    let message = resets_at.map_or_else(
        || "ChatGPT 额度已用完，请稍后重试".into(),
        |reset| {
            format!(
                "ChatGPT 额度已用完，约 {} 分钟后重置",
                (reset.saturating_sub(now).max(0) as u64).div_ceil(60)
            )
        },
    );
    let mut error = failure("ai.subscription.quota_exhausted", &message);
    if let Some(reset) = resets_at {
        error.context.as_mut().unwrap()["resets_at"] = serde_json::json!(reset);
    }
    Some(UpstreamError::QuotaExhausted { resets_at, error })
}

fn reset_timestamp(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        let text = value.as_str()?;
        text.parse().ok().or_else(|| {
            chrono::DateTime::parse_from_rfc3339(text)
                .ok()
                .map(|date| date.timestamp())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::subscription::store::tests::MemoryVault;
    use serde_json::json;

    fn fixture(origin: &str, directory: &std::path::Path) -> CodexPlugin {
        let db = crate::app::state::test_support::test_db(directory);
        let store =
            AccountStore::with_vault(db.shared_connection(), Arc::new(MemoryVault::default()));
        CodexPlugin::new(store, origin)
    }

    async fn http_request(stream: &mut TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut chunk = [0; 1024];
        loop {
            let read = stream.read(&mut chunk).await.unwrap();
            assert!(read > 0);
            bytes.extend_from_slice(&chunk[..read]);
            let Some(end) = bytes.windows(4).position(|part| part == b"\r\n\r\n") else {
                continue;
            };
            let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
            let len = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .map(|length| length.parse::<usize>().unwrap())
                .unwrap_or(0);
            if bytes.len() >= end + 4 + len {
                return String::from_utf8(bytes).unwrap();
            }
        }
    }

    pub(super) async fn send_json(stream: &mut TcpStream, status: u16, value: Value) {
        let body = value.to_string();
        stream.write_all(format!("HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
    }

    fn fixture_tokens() -> Value {
        let claims = json!({
            "email": "fixture@example.test",
            "https://api.openai.com/auth": {"chatgpt_account_id": "fixture-account", "chatgpt_plan_type": "plus"}
        });
        json!({
            "id_token": format!("header.{}.signature", encode_base64url(claims.to_string().as_bytes())),
            "access_token": "fake-access", "refresh_token": "fake-refresh"
        })
    }

    #[test]
    fn pkce_and_callback_validation_match_the_registered_client() {
        let flow = BrowserFlow {
            verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into(),
            state: "fixture-state".into(),
        };
        let url = authorize_url("http://127.0.0.1:4321", &flow).unwrap();
        let params: HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(
            params["code_challenge"],
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(params["redirect_uri"], REDIRECT);
        assert_eq!(params["code_challenge_method"], "S256");
        assert!(
            matches!(validate_callback(&format!("{REDIRECT}?code=abc&state=fixture-state"), &flow.state).unwrap(), Callback::Code(code) if code == "abc")
        );
        for url in [
            format!("{REDIRECT}?code=abc&state=invalid-state"),
            format!("{REDIRECT}?code=abc&state=fixture-state&state=fixture-state"),
            "http://127.0.0.1:1455/auth/callback?code=abc&state=fixture-state".into(),
        ] {
            assert!(validate_callback(&url, &flow.state).is_err());
        }
    }

    #[tokio::test]
    async fn occupied_port_accepts_a_pasted_callback_and_exchanges_once() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            let request = http_request(&mut stream).await;
            assert!(request.starts_with("POST /oauth/token HTTP/1.1"));
            assert!(request.contains("grant_type=authorization_code"));
            assert!(request.contains("code=fixture%2Bcode"));
            assert!(request.contains("code_verifier="));
            assert!(request.contains("originator: codex_cli_rs"));
            send_json(&mut stream, 200, fixture_tokens()).await;
            assert!(
                tokio::time::timeout(Duration::from_millis(100), http.accept())
                    .await
                    .is_err()
            );
        });
        let occupied = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let collision = TcpListener::bind(occupied.local_addr().unwrap()).await;
        let ticket = plugin.browser_ticket(collision, None).unwrap();
        assert_eq!(ticket.callback_blocked, Some("busy"));
        let state = callback_parameter(&Url::parse(&ticket.url).unwrap(), "state").unwrap();
        let url = format!("{REDIRECT}?code=fixture%2Bcode&state={state}");
        plugin.submit_callback(&ticket.id, &url).await.unwrap();
        assert!(plugin.submit_callback(&ticket.id, &url).await.is_err());
        assert!(matches!(plugin.poll_login(&ticket.id).await.unwrap(),
            LoginState::Done { account } if account.email == "fixture@example.test" && account.plan == "plus"));
        server.await.unwrap();
    }

    async fn start_pasted_callback(
        plugin: &CodexPlugin,
        http: &TcpListener,
        lifetime: Duration,
    ) -> (Arc<LoginSession>, tokio::task::JoinHandle<Result<()>>, TcpStream) {
        let mut session = LoginSession::new(
            LoginTicket {
                id: Uuid::new_v4().to_string(),
                url: String::new(),
                user_code: None,
                callback_blocked: Some("busy"),
                expires_at: chrono::Utc::now().timestamp() + lifetime.as_secs() as i64,
            },
            Some(BrowserFlow {
                state: "fixture-state".into(),
                verifier: "fixture-verifier".into(),
            }),
            None,
        );
        session.deadline = tokio::time::Instant::now() + lifetime;
        let session = Arc::new(session);
        plugin.remember(Arc::clone(&session)).unwrap();
        let worker = plugin.clone();
        let ticket = session.ticket.id.clone();
        let submitted = tokio::spawn(async move {
            worker
                .submit_callback(&ticket, &format!("{REDIRECT}?code=fixture&state=fixture-state"))
                .await
        });
        let stream = tokio::time::timeout(Duration::from_secs(2), async {
            let (mut stream, _) = http.accept().await.unwrap();
            assert!(http_request(&mut stream)
                .await
                .starts_with("POST /oauth/token "));
            stream
        })
        .await
        .unwrap();
        (session, submitted, stream)
    }

    #[tokio::test]
    async fn cancel_interrupts_an_inflight_pasted_callback() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let (session, submitted, _delayed_response) =
            start_pasted_callback(&plugin, &http, Duration::from_secs(60)).await;

        plugin.cancel_login(&session.ticket.id).await;
        let result = tokio::time::timeout(Duration::from_secs(2), submitted)
            .await
            .unwrap()
            .unwrap();
        assert!(result.unwrap_err().message.contains("登录已结束"));
        assert!(matches!(
            session.control.lock().await.state,
            LoginState::Canceled
        ));
        assert!(plugin.store.accounts().unwrap().is_empty());
    }

    #[tokio::test]
    async fn expiry_interrupts_an_inflight_pasted_callback_and_publishes_failure() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let (session, submitted, _delayed_response) =
            start_pasted_callback(&plugin, &http, Duration::from_secs(2)).await;

        let result = tokio::time::timeout(Duration::from_secs(3), submitted)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err().message, login_timeout().message);
        assert!(matches!(
            &session.control.lock().await.state,
            LoginState::Failed { error } if error.message == login_timeout().message
        ));
        assert!(plugin.store.accounts().unwrap().is_empty());
    }

    #[tokio::test]
    async fn listener_returns_success_for_a_matching_local_callback() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            http_request(&mut stream).await;
            send_json(&mut stream, 200, fixture_tokens()).await;
        });
        let callback = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = callback.local_addr().unwrap();
        let ticket = plugin.browser_ticket(Ok(callback), None).unwrap();
        let state = callback_parameter(&Url::parse(&ticket.url).unwrap(), "state").unwrap();
        let url = format!("{REDIRECT}?code=fixture&state={state}");
        let error = plugin.submit_callback(&ticket.id, &url).await.unwrap_err();
        assert!(error.message.contains("不接受手动回调"));
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(format!("GET /auth/callback?code=fixture&state={state} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).await.unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).await.unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK"));
        assert!(matches!(
            plugin.poll_login(&ticket.id).await.unwrap(),
            LoginState::Done { .. }
        ));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn device_code_waits_for_authorization_and_exchanges_the_result() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let server = tokio::spawn(async move {
            for (path, status, reply) in [
                (
                    "/api/accounts/deviceauth/usercode",
                    200,
                    json!({"usercode":"FIXTURE","device_auth_id":"device","interval":"1"}),
                ),
                (
                    "/api/accounts/deviceauth/token",
                    403,
                    json!({"error":"pending"}),
                ),
                (
                    "/api/accounts/deviceauth/token",
                    200,
                    json!({"authorization_code":"device-code","code_verifier":"device-verifier"}),
                ),
                ("/oauth/token", 200, fixture_tokens()),
            ] {
                let (mut stream, _) = http.accept().await.unwrap();
                let request = http_request(&mut stream).await;
                assert!(request.starts_with(&format!("POST {path} HTTP/1.1")));
                if path == "/oauth/token" {
                    assert!(request.contains(
                        "redirect_uri=https%3A%2F%2Fauth.openai.com%2Fdeviceauth%2Fcallback"
                    ));
                    assert!(request.contains("code_verifier=device-verifier"));
                }
                send_json(&mut stream, status, reply).await;
            }
        });
        let ticket = plugin.begin_login(LoginMethod::DeviceCode, None).await.unwrap();
        assert_eq!(ticket.user_code.as_deref(), Some("FIXTURE"));
        assert!(matches!(
            plugin.poll_login(&ticket.id).await.unwrap(),
            LoginState::Waiting
        ));
        tokio::time::timeout(Duration::from_secs(8), server)
            .await
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if matches!(
                    plugin.poll_login(&ticket.id).await.unwrap(),
                    LoginState::Done { .. }
                ) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn unavailable_device_code_points_to_browser_login() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            http_request(&mut stream).await;
            send_json(&mut stream, 404, json!({})).await;
        });
        let result = plugin.begin_login(LoginMethod::DeviceCode, None).await;
        assert!(result.err().unwrap().message.contains("浏览器登录"));
        server.await.unwrap();
    }

    fn access_token(expires_in: i64, version: &str) -> String {
        let payload = json!({"exp":chrono::Utc::now().timestamp()+expires_in,"version":version});
        format!(
            "header.{}.signature",
            encode_base64url(payload.to_string().as_bytes())
        )
    }

    async fn seed_account(plugin: &CodexPlugin, expires_in: i64) -> AccountRef {
        let session = fixture_session();
        let info = plugin
            .install(&session, Exchanged {
                tokens: TokenPair {
                    refresh: "fixture-refresh".into(),
                    access: access_token(expires_in, "original"),
                },
                account_id: "fixture-account".into(),
                email: "fixture@example.test".into(),
                plan: "plus".into(),
            })
            .await
            .unwrap();
        AccountRef { id: info.id }
    }

    fn fixture_session() -> Arc<LoginSession> {
        Arc::new(LoginSession::new(LoginTicket {
            id: Uuid::new_v4().to_string(),
            url: String::new(),
            user_code: None,
            callback_blocked: None,
            expires_at: chrono::Utc::now().timestamp() + 60,
        }, None, None))
    }

    #[tokio::test]
    async fn cancel_releases_the_listener_and_prevents_a_blocked_install() {
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let account = seed_account(&plugin, 3600).await;
        let slot = plugin.store.access_state(&account.id).unwrap();
        let guard = slot.lock().await;
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let ticket = plugin.browser_ticket(Ok(listener), None).unwrap();
        let session = plugin.session(&ticket.id).unwrap();
        session.claim().await.unwrap();
        let worker = plugin.clone();
        let installing = tokio::spawn(async move {
            let mut exchanged = serde_json::from_value::<TokenResponse>(fixture_tokens())
                .unwrap().into_exchange().unwrap();
            exchanged.plan = "pro".into();
            worker.complete_login(&session, async { Ok(exchanged) }).await
        });
        tokio::time::timeout(Duration::from_secs(2), async {
            while plugin.account_install.try_lock().is_ok() {
                tokio::task::yield_now().await;
            }
            plugin.cancel_login(&ticket.id).await;
        }).await.unwrap();
        let reopened = TcpListener::bind(address).await.unwrap();
        drop(reopened);
        drop(guard);
        assert!(installing.await.unwrap().is_err());
        assert!(matches!(plugin.poll_login(&ticket.id).await.unwrap(), LoginState::Canceled));
        assert_eq!(plugin.store.account(&account.id).unwrap().unwrap().plan, "plus");
        assert!(plugin.store.load_refresh(&account.id).unwrap().as_deref() == Some("fixture-refresh"));
    }

    #[tokio::test]
    async fn logout_ahead_of_relogin_keeps_the_account_removed() {
        use std::future::poll_fn;
        use std::pin::pin;
        use std::task::Poll;

        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let account = seed_account(&plugin, 3600).await;
        let db = ielts_db::migrate::open_and_migrate(&directory.path().join("v2.db")).unwrap();
        let mut config = ielts_db::get_ai_config(&db, &account.id).unwrap().unwrap();
        config.has_secret = plugin.store.load_refresh(&account.id).unwrap().is_some();
        ielts_db::set_default_ai_config(&db, Some(&config)).unwrap();
        let slot = plugin.store.access_state(&account.id).unwrap();
        let guard = slot.lock().await;
        let session = fixture_session();
        let exchanged = serde_json::from_value::<TokenResponse>(fixture_tokens())
            .unwrap()
            .into_exchange()
            .unwrap();
        let mut logout = pin!(plugin.store.remove_account(&account.id));
        let mut relogin = pin!(plugin.complete_login(&session, async { Ok(exchanged) }));

        // Queue logout first, then let relogin read the metadata before it queues.
        poll_fn(|cx| {
            assert!(logout.as_mut().poll(cx).is_pending());
            assert!(relogin.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        drop(guard);
        assert!(logout.await.unwrap());
        let error = relogin.await.err().unwrap();
        assert!(error.message.starts_with("账号已退出，请重新发起登录"));
        assert!(plugin.store.accounts().unwrap().is_empty());
        assert!(ielts_db::list_ai_configs(&db).unwrap().is_empty());
        assert!(
            ielts_db::get_setting(&db, ielts_db::NS_AI, "defaultConfigId")
                .unwrap()
                .is_none()
        );
        assert!(plugin.store.load_access(&account.id).unwrap().is_none());
        assert!(plugin.store.load_refresh(&account.id).unwrap().is_none());
        assert!(slot.lock().await.access.is_none());
    }

    #[tokio::test]
    async fn logout_during_targeted_relogin_exchange_keeps_the_account_removed() {
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let account = seed_account(&plugin, 3600).await;
        let ticket = plugin
            .browser_ticket(
                Err(std::io::ErrorKind::AddrInUse.into()),
                Some(account.id.clone()),
            )
            .unwrap();
        let session = plugin.session(&ticket.id).unwrap();
        session.claim().await.unwrap();
        let (started, wait_started) = tokio::sync::oneshot::channel();
        let (resume, wait_resume) = tokio::sync::oneshot::channel();
        let exchange = async {
            started.send(()).unwrap();
            wait_resume.await.unwrap();
            serde_json::from_value::<TokenResponse>(fixture_tokens())
                .unwrap()
                .into_exchange()
        };
        let logout = async {
            wait_started.await.unwrap();
            assert!(plugin.store.remove_account(&account.id).await.unwrap());
            resume.send(()).unwrap();
        };
        let (_, result) = tokio::join!(logout, plugin.complete_login(&session, exchange));
        assert!(result.unwrap_err().message.starts_with("账号已退出，请重新发起登录"));
        assert!(matches!(
            plugin.poll_login(&ticket.id).await.unwrap(),
            LoginState::Failed { .. }
        ));
        assert!(plugin.store.accounts().unwrap().is_empty());
        let db = ielts_db::migrate::open_and_migrate(&directory.path().join("v2.db")).unwrap();
        assert!(ielts_db::list_ai_configs(&db).unwrap().is_empty());
        assert!(plugin.store.load_access(&account.id).unwrap().is_none());
        assert!(plugin.store.load_refresh(&account.id).unwrap().is_none());
    }

    #[tokio::test]
    async fn targeted_relogin_accepts_only_the_selected_identity() {
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let account = seed_account(&plugin, 3600).await;
        for (upstream_id, email, matches_target) in [
            ("other-account", "fixture@example.test", false),
            ("fixture-account", "different@example.test", false),
            ("fixture-account", "FIXTURE@example.test", true),
        ] {
            let ticket = plugin
                .browser_ticket(
                    Err(std::io::ErrorKind::AddrInUse.into()),
                    Some(account.id.clone()),
                )
                .unwrap();
            let session = plugin.session(&ticket.id).unwrap();
            session.claim().await.unwrap();
            let mut exchanged = serde_json::from_value::<TokenResponse>(fixture_tokens())
                .unwrap()
                .into_exchange()
                .unwrap();
            exchanged.account_id = upstream_id.into();
            exchanged.email = email.into();
            exchanged.plan = "pro".into();
            exchanged.tokens.refresh = "replacement-refresh".into();
            let result = plugin.complete_login(&session, async { Ok(exchanged) }).await;
            if matches_target {
                result.unwrap();
                let LoginState::Done { account: updated } =
                    plugin.poll_login(&ticket.id).await.unwrap()
                else {
                    panic!("targeted login did not complete");
                };
                assert_eq!(updated.id, account.id);
                assert_eq!(updated.plan, "pro");
                assert_eq!(
                    plugin.store.load_refresh(&account.id).unwrap().as_deref(),
                    Some("replacement-refresh")
                );
            } else {
                assert!(result.unwrap_err().message.starts_with("请使用所选 ChatGPT 账号重新登录"));
                assert_eq!(
                    plugin.store.load_refresh(&account.id).unwrap().as_deref(),
                    Some("fixture-refresh")
                );
                assert_eq!(plugin.store.account(&account.id).unwrap().unwrap().plan, "plus");
            }
            assert_eq!(plugin.store.accounts().unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn a_failed_vault_write_retries_the_same_rotation_without_another_request() {
        let directory = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let db = crate::app::state::test_support::test_db(directory.path());
        let vault = Arc::new(MemoryVault::default());
        let plugin = CodexPlugin::new(AccountStore::with_vault(db.shared_connection(), vault.clone()), &origin);
        let account = seed_account(&plugin, 3600).await;
        let generation = plugin.auth(&account, None).await.unwrap().generation;
        vault.fail_next_refresh_write();
        let worker = plugin.clone();
        let worker_account = account.clone();
        let first = tokio::spawn(async move { worker.auth(&worker_account, Some(generation)).await });
        let (mut stream, _) = listener.accept().await.unwrap();
        http_request(&mut stream).await;
        send_json(&mut stream, 200, json!({
            "access_token": access_token(3600, "rotated"),
            "refresh_token": "fixture-rotated",
        })).await;
        assert!(matches!(first.await.unwrap(), Err(error) if error.code == "ai.subscription.vault_unavailable"));
        assert!(plugin.store.load_refresh(&account.id).unwrap().as_deref() == Some("fixture-refresh"));

        let retry = tokio::time::timeout(Duration::from_secs(2), plugin.auth(&account, None))
            .await.unwrap().unwrap();
        assert_ne!(retry.generation, generation);
        assert!(plugin.store.load_refresh(&account.id).unwrap().as_deref() == Some("fixture-rotated"));
    }

    #[tokio::test]
    async fn models_finishing_after_logout_do_not_restore_the_cache() {
        let directory = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let mut plugin = fixture(&origin, directory.path());
        plugin.backend = origin;
        let account = seed_account(&plugin, 3600).await;
        let worker = plugin.clone();
        let worker_account = account.clone();
        let query = tokio::spawn(async move { worker.retrieve_models(&worker_account, true).await });
        let (mut stream, _) = listener.accept().await.unwrap();
        http_request(&mut stream).await;
        assert!(plugin.store.remove_account(&account.id).await.unwrap());
        send_json(&mut stream, 200, json!({"models": [{"slug": "fixture"}]})).await;
        assert!(matches!(query.await.unwrap(), Err(error) if error.code == "ai.subscription.needs_relogin"));
        assert!(plugin.store.read_setting::<CachedModels>(&format!("models:{}", account.id)).unwrap().is_none());
    }

    #[tokio::test]
    async fn concurrent_refreshes_share_one_rotation_and_reject_old_generations() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let account = seed_account(&plugin, 3600).await;
        let original = plugin.auth(&account, None).await.unwrap();
        let rotated = access_token(3600, "rotated");
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            let request = http_request(&mut stream).await;
            assert!(request.contains(r#""grant_type":"refresh_token""#));
            assert!(request.contains(r#""refresh_token":"fixture-refresh""#));
            assert!(request.contains("version: 0.169.1"));
            tokio::time::sleep(Duration::from_millis(50)).await;
            send_json(
                &mut stream,
                200,
                json!({"access_token":rotated,"refresh_token":"fixture-rotated"}),
            )
            .await;
            assert!(
                tokio::time::timeout(Duration::from_millis(150), http.accept())
                    .await
                    .is_err()
            );
        });
        let mut callers = tokio::task::JoinSet::new();
        for _ in 0..10 {
            let p = plugin.clone();
            let a = account.clone();
            let generation = original.generation;
            callers.spawn(async move { p.auth(&a, Some(generation)).await.unwrap() });
        }
        while let Some(ready) = callers.join_next().await {
            let auth = ready.unwrap();
            assert_ne!(auth.generation, original.generation);
            assert!(auth.headers["authorization"].is_sensitive());
            let saved = plugin.store.load_refresh(&account.id).unwrap();
            assert!(saved.as_deref() == Some("fixture-rotated"));
        }
        server.await.unwrap();
    }

    #[tokio::test]
    async fn an_inflight_rotation_is_saved_even_if_the_first_caller_cancels() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let account = seed_account(&plugin, 5).await;
        let p = plugin.clone();
        let a = account.clone();
        let canceled = tokio::spawn(async move { p.auth(&a, None).await });
        let (mut stream, _) = http.accept().await.unwrap();
        http_request(&mut stream).await;
        canceled.abort();
        let _ = canceled.await;
        send_json(
            &mut stream,
            200,
            json!({
                "access_token":access_token(3600,"next"),"refresh_token":"fixture-next"
            }),
        )
        .await;
        let auth = plugin.auth(&account, None).await.unwrap();
        assert!(auth.generation > 1);
        assert!(plugin.store.load_refresh(&account.id).unwrap().as_deref() == Some("fixture-next"));
    }

    #[tokio::test]
    async fn a_reused_refresh_token_marks_account_once_and_redacts_the_response() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        let account = seed_account(&plugin, 5).await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            http_request(&mut stream).await;
            send_json(
                &mut stream,
                400,
                json!({"error":{"code":"refresh_token_reused","message":"Bearer fixture-refused"}}),
            )
            .await;
            assert!(
                tokio::time::timeout(Duration::from_millis(150), http.accept())
                    .await
                    .is_err()
            );
        });
        for _ in 0..2 {
            let error = plugin.auth(&account, None).await.err().unwrap();
            assert_eq!(error.code, "ai.subscription.needs_relogin");
            assert!(!error.message.contains("fixture-refused"));
            assert_eq!(error.context.unwrap()["suggest_api_key"], true);
        }
        assert!(
            plugin.store.account(&account.id).unwrap().unwrap().status
                == AccountStatus::NeedsRelogin
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn model_list_is_account_scoped_and_uses_cached_instructions() {
        let directory = tempfile::tempdir().unwrap();
        let server = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        let mut plugin = fixture(&origin, directory.path());
        plugin.backend = origin;
        let account = seed_account(&plugin, 3600).await;
        let listener = tokio::spawn(async move {
            let (mut stream, _) = server.accept().await.unwrap();
            let request = http_request(&mut stream).await;
            assert!(request.starts_with("GET /models?client_version=0.169.1 HTTP/1.1"));
            assert!(request.contains("chatgpt-account-id: fixture-account"));
            assert!(request.contains("authorization: Bearer "));
            send_json(&mut stream, 200, json!({"models":[
                {"slug":"fixture","display_name":"Fixture","context_window":100_000,"base_instructions":"base",
                    "model_messages":{"instructions_template":"template"}},
                {"slug":"hidden","visibility":"hide"}
            ]})).await;
        });
        let models = plugin.list_models(&account, false).await.unwrap();
        listener.await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(
            plugin.list_models(&account, false).await.unwrap()[0].display_name,
            "Fixture"
        );
        assert_eq!(plugin.instructions(&account, "fixture"), "template");
        assert_eq!(plugin.model_context(&account, "fixture"), Some(100_000));
        let other = AccountRef {
            id: Uuid::new_v4().to_string(),
        };
        assert!(plugin.model_context(&other, "fixture").is_none());
        assert_eq!(
            plugin.instructions(&other, "fixture"),
            BUNDLED_INSTRUCTIONS.replace("\r\n", "\n")
        );

        let mut response = plugin.read_models(&account).unwrap().unwrap();
        response.fetched_at -= MODEL_CACHE_SECONDS;
        plugin
            .store
            .write_setting(&format!("models:{}", account.id), &response)
            .unwrap();
        assert!(plugin.model_context(&account, "fixture").is_none());
    }

    #[test]
    fn prepared_request_matches_snapshot_and_can_retry_with_json_instruction() {
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let account = AccountRef {
            id: Uuid::new_v4().to_string(),
        };
        plugin
            .store
            .write_setting(
                &format!("models:{}", account.id),
                &CachedModels {
                    fetched_at: chrono::Utc::now().timestamp(),
                    models: vec![CachedModel {
                        info: ModelInfo {
                            id: "model".into(),
                            display_name: "Model".into(),
                            context_window: None,
                        },
                        instructions: Some("service prompt".into()),
                    }],
                },
            )
            .unwrap();
        let request = PreparedRequest {
            account,
            body: json!({
                "model": "model", "instructions": "app prompt",
                "input": [{"role":"user","content":[{"type":"input_text","text":"essay"}]}],
                "temperature": 0.3, "top_p": 0.9, "max_output_tokens": 100,
                "max_completion_tokens": 20, "previous_response_id": "example", "user": "fixture",
                "safety_identifier": "fixture", "prompt_cache_options": {},
                "text": {"format": {"type": "json_object"}}, "prompt_cache_key": "session",
            }),
            use_json_instruction: false,
            headers: Vec::new(),
        };
        let first = plugin.prepare(request.clone());
        assert_eq!(
            first.body,
            json!({
                "model": "model", "instructions": "service prompt", "input": [
                    {"type":"message","role":"developer","content":[{"type":"input_text","text":"app prompt"}]},
                    {"role":"user","content":[{"type":"input_text","text":"essay"}]}
                ],
                "prompt_cache_key": "session", "store": false, "stream": true,
                "tool_choice": "auto", "parallel_tool_calls": true,
                "text": {"format":{"type":"json_object"},"verbosity":"medium"},
                "reasoning": {"effort":"medium","summary":"auto"}, "include":["reasoning.encrypted_content"]
            })
        );
        assert_eq!(
            first.headers,
            [
                ("session-id".into(), "session".into()),
                ("thread-id".into(), "session".into()),
                ("x-codex-routing-hint".into(), "model=model".into()),
            ]
        );
        plugin
            .store
            .write_setting(&format!("reasoning:{}", request.account.id), &"none")
            .unwrap();
        let retry = plugin.prepare(PreparedRequest {
            use_json_instruction: true,
            ..request
        });
        assert!(retry.body["text"].get("format").is_none());
        assert!(retry.body["input"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("app prompt\n\nReturn only one valid JSON object"));
        assert_eq!(retry.body["reasoning"]["effort"], "none");
        assert!(retry.body.get("include").is_none());
    }

    #[test]
    fn subscription_errors_classify_without_including_provider_detail() {
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let request = PreparedRequest {
            account: AccountRef {
                id: Uuid::new_v4().to_string(),
            },
            body: json!({"text":{"format":{"type":"json_object"}}}),
            use_json_instruction: false,
            headers: vec![],
        };
        assert!(
            matches!(plugin.classify_error(401, b"", &request), UpstreamError::Authenticate(error) if error.context.as_ref().unwrap()["suggest_api_key"] == true)
        );
        assert!(matches!(
            plugin.classify_error(400, b"", &request),
            UpstreamError::UseJsonInstruction
        ));
        assert!(matches!(
            plugin.classify_error(529, b"", &request),
            UpstreamError::Retry
        ));
        assert!(matches!(
            plugin.classify_error(429, b"ordinary rate limit", &request),
            UpstreamError::Retry
        ));
        let payload = br#"{"error":{"type":"usage_limit_reached","resets_in_seconds":120,"message":"Bearer fixture-refused"}}"#;
        assert!(matches!(plugin.classify_error(429, payload, &request),
            UpstreamError::QuotaExhausted { resets_at:Some(_), error } if
                error.context.as_ref().unwrap()["suggest_api_key"] == true
                && error.message.contains("2 分钟") && !error.message.contains("fixture-refused")));
        assert!(
            matches!(plugin.classify_error(404, b"Bearer fixture-refused", &request),
            UpstreamError::Rejected(error) if
                error.context.as_ref().unwrap()["suggest_api_key"] == true
                && error.message.contains("刷新模型列表") && !error.message.contains("fixture-refused"))
        );
    }

    #[tokio::test]
    async fn refresh_http_failures_distinguish_configuration_from_outages() {
        use crate::app::daily_worker::reflection_failure;
        use ielts_db::ReflectionFailure::{Configuration, Temporary};
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        for (status, expected) in [
            (403, Configuration), (404, Configuration), (410, Configuration),
            (408, Temporary), (425, Temporary), (429, Temporary), (503, Temporary),
        ] {
            // Isolate the previous refresh failure cached for simultaneous callers.
            let directory = tempfile::tempdir().unwrap();
            let plugin = fixture(&format!("http://{}", http.local_addr().unwrap()), directory.path());
            let account = seed_account(&plugin, 5).await;
            let serve = async {
                let (mut stream, _) = http.accept().await.unwrap();
                assert!(http_request(&mut stream).await.contains("/oauth/token"));
                send_json(&mut stream, status, json!({})).await;
            };
            let (auth, ()) = tokio::time::timeout(Duration::from_secs(5), async {
                tokio::join!(plugin.auth(&account, None), serve)
            }).await.unwrap();
            let failure = auth.err().expect("refresh rejected");
            assert_eq!(failure.context.as_ref().unwrap()["refresh_status"], status);
            let model = ielts_application::ModelError::recoverable_with_api_key(failure, None);
            assert_eq!(reflection_failure(&model), expected);
        }
    }

    /// Errors built by the same constructors the subscription path uses must
    /// pause background reflections only when every journal would fail alike.
    #[test]
    fn background_reflection_pauses_only_for_login_quota_or_configuration() {
        use crate::app::daily_worker::reflection_failure;
        use ielts_application::ModelError;
        use ielts_db::ReflectionFailure::{Configuration, InvalidReply, Temporary};
        let directory = tempfile::tempdir().unwrap();
        let plugin = fixture("http://127.0.0.1:1", directory.path());
        let request = PreparedRequest {
            account: AccountRef { id: Uuid::new_v4().to_string() },
            body: json!({}),
            use_json_instruction: false,
            headers: vec![],
        };
        // The runtime wraps the plugin's rejection with the response status.
        let rejected = |status: u16, body: &[u8]| match plugin.classify_error(status, body, &request) {
            UpstreamError::Rejected(error)
            | UpstreamError::Authenticate(error)
            | UpstreamError::QuotaExhausted { error, .. } => {
                reflection_failure(&ModelError::recoverable_with_api_key(error, Some(status)))
            }
            _ => panic!("status {status} is not a terminal rejection"),
        };
        assert_eq!(rejected(408, b""), Temporary);
        assert_eq!(rejected(413, b""), InvalidReply);
        assert_eq!(rejected(422, b""), InvalidReply);
        assert_eq!(rejected(404, b""), Configuration);
        assert_eq!(rejected(403, b""), Configuration);
        assert_eq!(rejected(401, b""), Configuration);
        assert_eq!(rejected(429, br#"{"error":{"type":"usage_limit_reached"}}"#), Configuration);
        // Failures before any response carry no status.
        let unstatused = |error| reflection_failure(&ModelError::recoverable_with_api_key(error, None));
        // Without a status, distinguish transport trouble from unusable token data.
        assert_eq!(unstatused(refresh_unreachable()), Temporary);
        assert_eq!(unstatused(refresh_unusable()), Configuration);
        assert!(refresh_unusable().context.as_ref().unwrap().get("transient").is_none());
        // A missing token (no refresh token stored, or no access token) is a re-login.
        assert_eq!(unstatused(relogin()), Configuration);
        // An offline refresh endpoint is Unavailable, which surfaces as Temporary.
        assert!(matches!(
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
                .block_on(plugin.request_refresh("fixture-refresh")),
            Err(RefreshError::Unavailable)
        ));
        assert_eq!(unstatused(failure("ai.subscription.backend_rejected", "订阅后端返回了无效响应")), InvalidReply);
    }

    fn runtime(plugin: CodexPlugin, account: AccountRef) -> crate::ai::AiRuntime {
        let config = crate::ai::AiProviderConfig {
            provider: MANIFEST.id.into(),
            protocol: WireProtocol::OpenAiResponses,
            credential: ielts_domain::dto::CredentialSource::Subscription {
                plugin_id: MANIFEST.id.into(),
                account_id: account.id.clone(),
            },
            base_url: plugin.backend.clone(),
            model: "fixture-model".into(),
            secret_name: String::new(),
            timeout: Duration::from_secs(5),
        };
        crate::ai::AiRuntime::new_subscription(config, Arc::new(plugin), account).unwrap()
    }

    async fn complete_fixture(
        runtime: &crate::ai::AiRuntime,
    ) -> std::result::Result<ielts_application::CompletionResponse, ielts_application::ModelError>
    {
        use ielts_application::{ChatMessage, CompletionRequest, LanguageModel};
        runtime
            .complete(CompletionRequest {
                messages: vec![
                    ChatMessage::new("system", "return JSON"),
                    ChatMessage::new("user", "fixture"),
                ],
                temperature: 0.7,
                cache_key: Some("fixture".into()),
            })
            .await
    }

    #[tokio::test]
    async fn runtime_refreshes_once_after_401_then_leaves_the_account_selected_for_relogin() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        plugin.backend = plugin.auth_origin.clone();
        let account = seed_account(&plugin, 3600).await;
        let db = ielts_db::migrate::open_and_migrate(&directory.path().join("v2.db")).unwrap();
        let configs = ielts_db::list_ai_configs(&db).unwrap();
        assert_eq!(configs.len(), 1);
        assert!(configs[0].has_secret);
        ielts_db::set_default_ai_config(&db, Some(&configs[0])).unwrap();
        let runtime = runtime(plugin.clone(), account.clone());
        let server = tokio::spawn(async move {
            for (path, status, body) in [
                ("/responses", 401, json!({"error":"Bearer fixture-echo"})),
                (
                    "/oauth/token",
                    200,
                    json!({"access_token":access_token(3600,"rotated"),"refresh_token":"fixture-rotated"}),
                ),
                ("/responses", 401, json!({"error":"Bearer fixture-echo"})),
            ] {
                let (mut stream, _) = http.accept().await.unwrap();
                let request = http_request(&mut stream).await;
                assert!(request.starts_with(&format!("POST {path} HTTP/1.1")));
                send_json(&mut stream, status, body).await;
            }
            assert!(
                tokio::time::timeout(Duration::from_millis(100), http.accept())
                    .await
                    .is_err()
            );
        });
        let error = complete_fixture(&runtime).await.err().unwrap();
        assert!(error
            .recovery
            .as_ref()
            .unwrap()
            .code
            .ends_with("needs_relogin"));
        assert!(!error.message.contains("fixture-echo"));
        assert!(
            plugin.store.account(&account.id).unwrap().unwrap().status
                == AccountStatus::NeedsRelogin
        );
        assert_eq!(
            ielts_db::reconcile_default_ai_config(&db)
                .unwrap()
                .unwrap()
                .id,
            account.id
        );
        server.await.unwrap();
        assert!(plugin.store.remove_account(&account.id).await.unwrap());
        assert!(ielts_db::get_setting(&db, ielts_db::NS_AI, "defaultConfigId")
            .unwrap()
            .is_none());
        assert!(ielts_db::get_setting(&db, ielts_db::NS_AI, "model")
            .unwrap()
            .is_none());
        assert!(ielts_db::list_ai_configs(&db).unwrap().is_empty());
        assert!(plugin.store.load_refresh(&account.id).unwrap().is_none());
    }

    #[tokio::test]
    async fn runtime_uses_json_instruction_retry_and_folds_the_forced_stream() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        plugin.backend = plugin.auth_origin.clone();
        let account = seed_account(&plugin, 3600).await;
        let server = tokio::spawn(async move {
            let (mut first, _) = http.accept().await.unwrap();
            let request = http_request(&mut first).await;
            let body: Value =
                serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body["text"]["format"]["type"], "json_object");
            assert_eq!(body["stream"], true);
            send_json(&mut first, 400, json!({"error":"format rejected"})).await;
            let (mut second, _) = http.accept().await.unwrap();
            let request = http_request(&mut second).await;
            let body: Value =
                serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert!(body["text"].get("format").is_none());
            assert!(body["input"][0]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("valid JSON object"));
            let sse = concat!(
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\\\"ok\\\":true}\"}\n\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"input_tokens\":7,\"output_tokens\":4}}}\n\n",
            );
            second.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}", sse.len()).as_bytes()).await.unwrap();
        });
        let reply = complete_fixture(&runtime(plugin, account)).await.unwrap();
        assert_eq!(reply.content, r#"{"ok":true}"#);
        assert_eq!(reply.usage.unwrap().input_tokens, 7);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn runtime_reads_a_stream_that_names_no_content_type() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        plugin.backend = plugin.auth_origin.clone();
        let account = seed_account(&plugin, 3600).await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            http_request(&mut stream).await;
            let sse = concat!(
                "event: response.output_text.delta\n",
                "data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\\\"ok\\\":true}\"}\n\n",
                "event: response.completed\n",
                "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"usage\":{\"input_tokens\":7,\"output_tokens\":4}}}\n\n",
            );
            stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}", sse.len()).as_bytes()).await.unwrap();
        });
        let reply = complete_fixture(&runtime(plugin, account)).await.unwrap();
        assert_eq!(reply.content, r#"{"ok":true}"#);
        assert_eq!(reply.usage.unwrap().output_tokens, 4);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn runtime_does_not_retry_subscription_quota_exhaustion() {
        let directory = tempfile::tempdir().unwrap();
        let http = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let mut plugin = fixture(
            &format!("http://{}", http.local_addr().unwrap()),
            directory.path(),
        );
        plugin.backend = plugin.auth_origin.clone();
        let account = seed_account(&plugin, 3600).await;
        let server = tokio::spawn(async move {
            let (mut stream, _) = http.accept().await.unwrap();
            http_request(&mut stream).await;
            send_json(
                &mut stream,
                429,
                json!({"error":{"type":"usage_limit_reached","resets_in_seconds":60}}),
            )
            .await;
            assert!(
                tokio::time::timeout(Duration::from_millis(150), http.accept())
                    .await
                    .is_err()
            );
        });
        let error = complete_fixture(&runtime(plugin, account))
            .await
            .err()
            .unwrap();
        assert!(!error.retryable);
        assert_eq!(error.status, Some(429));
        assert_eq!(
            error.recovery.unwrap().code,
            "ai.subscription.quota_exhausted"
        );
        server.await.unwrap();
    }
}
