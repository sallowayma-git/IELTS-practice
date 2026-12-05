// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ielts_db::secrets::{decode_base64url, encode_base64url};
use ielts_domain::dto::WireProtocol;
use reqwest::{Client, RequestBuilder, Url};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex as AsyncMutex, Notify};
use uuid::Uuid;

use super::store::{AccountStore, TokenPair};
use super::{
    failure, AccountInfo, AccountStatus, LoginMethod, LoginState, LoginTicket, PluginManifest,
    Result, SubscriptionPlugin,
};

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
    login_methods: &[LoginMethod::Browser, LoginMethod::DeviceCode],
    experimental: true,
};

#[derive(Clone)]
struct CodexPlugin {
    store: AccountStore,
    sessions: Arc<Mutex<HashMap<String, Arc<LoginSession>>>>,
    account_install: Arc<AsyncMutex<()>>,
    auth_origin: String,
}

pub(super) fn create(store: AccountStore) -> Arc<dyn SubscriptionPlugin> {
    Arc::new(CodexPlugin::new(store, AUTH))
}

struct LoginSession {
    ticket: LoginTicket,
    control: AsyncMutex<LoginControl>,
    canceled: Notify,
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

#[async_trait]
impl SubscriptionPlugin for CodexPlugin {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }

    async fn begin_login(&self, method: LoginMethod) -> Result<LoginTicket> {
        match method {
            LoginMethod::Browser => self.begin_browser().await,
            LoginMethod::DeviceCode => self.begin_device().await,
        }
    }

    async fn poll_login(&self, ticket: &str) -> Result<LoginState> {
        let session = self.session(ticket)?;
        let mut control = session.control.lock().await;
        if session.expired() && matches!(control.state, LoginState::Waiting) {
            control.state = LoginState::Failed {
                error: login_failed("登录已超时，请重试"),
            };
        }
        Ok(control.state.clone())
    }

    async fn submit_callback(&self, ticket: &str, url: &str) -> Result<()> {
        let session = self.session(ticket)?;
        self.complete_callback(&session, url).await
    }

    async fn cancel_login(&self, ticket: &str) {
        if let Ok(session) = self.session(ticket) {
            let mut control = session.control.lock().await;
            if matches!(control.state, LoginState::Waiting) {
                control.state = LoginState::Canceled;
                session.canceled.notify_one();
            }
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

    async fn begin_browser(&self) -> Result<LoginTicket> {
        self.browser_ticket(TcpListener::bind(("127.0.0.1", 1455)).await)
    }

    fn browser_ticket(&self, listener: std::io::Result<TcpListener>) -> Result<LoginTicket> {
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
        let session = Arc::new(LoginSession::new(ticket.clone(), Some(flow)));
        self.remember(Arc::clone(&session))?;
        if let Ok(listener) = listener {
            let plugin = self.clone();
            tokio::spawn(async move { plugin.listen(listener, session).await });
        }
        Ok(ticket)
    }

    async fn listen(&self, listener: TcpListener, session: Arc<LoginSession>) {
        tokio::select! {
            _ = session.canceled.notified() => {},
            _ = tokio::time::timeout(BROWSER_TIMEOUT, self.serve_callbacks(listener, &session)) => {},
        }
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
        let html = format!("<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>IELTS Atlas</title><p>{message}</p></html>");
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
        let result = match reply {
            Callback::Code(code) => self.exchange(code, &flow.verifier, REDIRECT).await,
            Callback::Rejected => Err(login_failed("浏览器授权未完成")),
        };
        self.complete_login(session, result).await
    }

    async fn complete_login(
        &self,
        session: &LoginSession,
        result: Result<Exchanged>,
    ) -> Result<()> {
        let mut control = session.control.lock().await;
        if !matches!(control.state, LoginState::Waiting) || session.expired() {
            return Err(login_failed("登录已结束，请重试"));
        }
        let result = match result {
            Ok(exchanged) => self.install(exchanged).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(account) => {
                control.state = LoginState::Done { account };
                Ok(())
            }
            Err(error) => {
                control.state = LoginState::Failed {
                    error: error.clone(),
                };
                Err(error)
            }
        }
    }

    async fn install(&self, exchanged: Exchanged) -> Result<AccountInfo> {
        let _install = self.account_install.lock().await;
        let mut account = self
            .store
            .accounts()?
            .into_iter()
            .find(|account| {
                account.plugin_id == MANIFEST.id
                    && account.chatgpt_account_id == exchanged.account_id
            })
            .unwrap_or_else(|| AccountInfo {
                id: Uuid::new_v4().to_string(),
                plugin_id: MANIFEST.id.into(),
                email: String::new(),
                plan: String::new(),
                chatgpt_account_id: exchanged.account_id,
                created_at: chrono::Utc::now().to_rfc3339(),
                last_refresh: String::new(),
                status: AccountStatus::Active,
            });
        let new_account = account.last_refresh.is_empty();
        account.email = exchanged.email;
        account.plan = exchanged.plan;
        account.status = AccountStatus::Active;
        account.last_refresh = chrono::Utc::now().to_rfc3339();
        let shared_state = self.store.access_state(&account.id)?;
        let mut state = shared_state.lock().await;
        let result = self
            .store
            .save_tokens(&account.id, &mut state, exchanged.tokens)
            .and_then(|_| self.store.save_account(&account));
        if result.is_err() && new_account {
            let _ = self.store.delete_tokens(&account.id, &mut state);
        }
        result.map(|_| account)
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
        let response: TokenResponse = response
            .json()
            .await
            .map_err(|_| login_failed("登录凭据格式无效"))?;
        response.into_exchange()
    }
}

impl LoginSession {
    fn new(ticket: LoginTicket, browser: Option<BrowserFlow>) -> Self {
        Self {
            ticket,
            control: AsyncMutex::new(LoginControl {
                state: LoginState::Waiting,
                claimed: false,
            }),
            canceled: Notify::new(),
            browser,
        }
    }

    fn expired(&self) -> bool {
        chrono::Utc::now().timestamp() >= self.ticket.expires_at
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
        .header(
            "user-agent",
            format!(
                "{ORIGINATOR}/{CLIENT_VERSION} ({}; {}) WindowsTerminal",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )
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
    async fn begin_device(&self) -> Result<LoginTicket> {
        let client = auth_client()?;
        let flow = self.request_device_code(&client).await?;
        let ticket = LoginTicket {
            id: Uuid::new_v4().to_string(),
            url: DEVICE_URL.into(),
            user_code: Some(flow.user_code.clone()),
            callback_blocked: None,
            expires_at: chrono::Utc::now().timestamp() + DEVICE_TIMEOUT.as_secs() as i64,
        };
        let session = Arc::new(LoginSession::new(ticket.clone(), None));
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
        let payload: Value = response
            .json()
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
        let result = tokio::select! {
            _ = session.canceled.notified() => return,
            result = tokio::time::timeout(DEVICE_TIMEOUT, operation) => {
                result.unwrap_or_else(|_| Err(login_failed("设备码登录已超时")))
            }
        };
        let _ = self.complete_login(&session, result).await;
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
            200 => response
                .json()
                .await
                .map(Some)
                .map_err(|_| DevicePollError::Rejected),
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
        let ticket = plugin.browser_ticket(collision).unwrap();
        assert_eq!(ticket.callback_blocked, Some("busy"));
        let state = callback_parameter(&Url::parse(&ticket.url).unwrap(), "state").unwrap();
        let url = format!("{REDIRECT}?code=fixture%2Bcode&state={state}");
        plugin.submit_callback(&ticket.id, &url).await.unwrap();
        assert!(plugin.submit_callback(&ticket.id, &url).await.is_err());
        assert!(matches!(plugin.poll_login(&ticket.id).await.unwrap(),
            LoginState::Done { account } if account.email == "fixture@example.test" && account.plan == "plus"));
        server.await.unwrap();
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
        let ticket = plugin.browser_ticket(Ok(callback)).unwrap();
        let state = callback_parameter(&Url::parse(&ticket.url).unwrap(), "state").unwrap();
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
        let ticket = plugin.begin_login(LoginMethod::DeviceCode).await.unwrap();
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
        let result = plugin.begin_login(LoginMethod::DeviceCode).await;
        assert!(result.err().unwrap().message.contains("浏览器登录"));
        server.await.unwrap();
    }
}
