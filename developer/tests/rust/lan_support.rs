// A host without a window, and a running server on an ephemeral loopback port.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};
use tauri::http::{Response, StatusCode};

use crate::lan::host::{Asset, Host, Unlisten};
use crate::lan::server::{self, Config, Running};

pub const AUDIO: &[u8] = b"0123456789abcdefghij";

type Handler = Box<dyn Fn(Value) + Send>;

#[derive(Default)]
pub struct FakeHost {
    pub calls: Mutex<Vec<(String, Value)>>,
    pub states: AtomicUsize,
    changed: tokio::sync::Notify,
    pub audio_file: Mutex<Option<PathBuf>>,
    listeners: Arc<Mutex<HashMap<&'static str, Handler>>>,
}

impl FakeHost {
    pub fn emit(&self, event: &str, payload: Value) {
        if let Some(handler) = self.listeners.lock().unwrap().get(event) {
            handler(payload);
        }
    }

    pub fn listening(&self) -> usize {
        self.listeners.lock().unwrap().len()
    }

    pub fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

fn html(body: &str) -> Asset {
    Asset { bytes: body.as_bytes().to_vec(), mime: "text/html".into(), csp: Some("default-src 'self'".into()) }
}

#[async_trait]
impl Host for FakeHost {
    async fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        self.calls.lock().unwrap().push((cmd.to_owned(), args.clone()));
        match cmd {
            "echo" => Ok(args),
            "fail" => Err(json!({ "code": "x.failed", "message": "nope" })),
            "stream" => {
                // A command that keeps a channel and writes to it, like writing_start_evaluation.
                let id: u32 = args["onEvent"].as_str().unwrap()["__CHANNEL__:".len()..].parse().unwrap();
                let body = tauri::ipc::InvokeResponseBody::Json(r#"{"step":1}"#.into());
                assert!(crate::lan::channels::intercept(tauri::ipc::CallbackFn(id), 0, &body));
                Ok(json!(id))
            }
            "slow" => {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok(json!("done"))
            }
            _ => Err(json!("unknown")),
        }
    }

    async fn audio(&self, asset_id: String, range: Option<String>) -> Response<Vec<u8>> {
        let file = self.audio_file.lock().unwrap().clone();
        match file {
            Some(path) if asset_id == "a b" => crate::app::audio_protocol::serve(path, "audio/mpeg", range),
            _ => crate::app::audio_protocol::reply(StatusCode::NOT_FOUND),
        }
    }

    fn asset(&self, path: &str) -> Option<Asset> {
        match path {
            "/" | "/index.html" => Some(html("<!doctype html><html><HEAD><meta charset=utf-8></HEAD><body>app</body></html>")),
            "/app.js" => Some(Asset { bytes: b"console.log(1)".to_vec(), mime: "text/javascript".into(), csp: None }),
            // Tauri answers a miss, and recovery.html, with an html page.
            _ => Some(html("<html><head></head><body>fallback</body></html>")),
        }
    }

    fn listen(&self, event: &'static str, handler: Handler) -> Unlisten {
        self.listeners.lock().unwrap().insert(event, handler);
        let listeners = Arc::clone(&self.listeners);
        Box::new(move || {
            listeners.lock().unwrap().remove(event);
        })
    }

    fn emit_state(&self) {
        self.states.fetch_add(1, Ordering::SeqCst);
        self.changed.notify_one();
    }
}

pub fn allow_test_commands(cmd: &str, _args: &Value) -> bool {
    matches!(cmd, "echo" | "fail" | "stream" | "slow")
}

pub struct Rig {
    pub host: Arc<FakeHost>,
    pub running: Option<Running>,
    pub base: String,
    pub port: u16,
    pub client: reqwest::Client,
}

pub async fn boot() -> Rig {
    let host = Arc::new(FakeHost::default());
    let config = Config { port: 0, cooldown: Duration::from_millis(300), allowed: allow_test_commands };
    let running = server::start(host.clone(), config).await.expect("server starts");
    let port = running.shared.port;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    Rig { host, running: Some(running), base: format!("http://127.0.0.1:{port}"), port, client }
}

impl Rig {
    pub fn code(&self) -> String {
        crate::lan::auth::lock(&self.running.as_ref().unwrap().shared.auth).code().to_owned()
    }

    pub fn token(&self) -> String {
        crate::lan::auth::lock(&self.running.as_ref().unwrap().shared.auth).token().to_owned()
    }

    pub async fn post(&self, path: &str, body: Value, cookie: Option<&str>) -> reqwest::Response {
        let mut request = self.client.post(format!("{}{path}", self.base)).json(&body);
        if let Some(cookie) = cookie {
            request = request.header("cookie", format!("lan_session={cookie}"));
        }
        request.send().await.unwrap()
    }

    pub fn get(&self, path: &str, cookie: Option<&str>) -> reqwest::RequestBuilder {
        let request = self.client.get(format!("{}{path}", self.base));
        match cookie {
            Some(cookie) => request.header("cookie", format!("lan_session={cookie}")),
            None => request,
        }
    }

    pub async fn pending_pair(&self) -> String {
        let shared = &self.running.as_ref().unwrap().shared;
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(id) = crate::lan::auth::lock(&shared.auth).pending_id() {
                    return id.to_owned();
                }
                self.host.changed.notified().await;
            }
        }).await.expect("desktop received pairing request")
    }

    pub async fn approve(&self, secret: String) -> reqwest::Response {
        let desktop = async {
            let id = self.pending_pair().await;
            let shared = &self.running.as_ref().unwrap().shared;
            crate::lan::auth::lock(&shared.auth).resolve_pair(&id, true);
        };
        let (response, ()) = tokio::join!(self.post("/__lan/pair", json!({ "secret": secret }), None), desktop);
        response
    }

    /// Pair with the displayed code; returns the session cookie value.
    pub async fn pair(&self) -> String {
        let response = self.approve(self.code()).await;
        assert_eq!(response.status(), 200);
        let cookie = response.headers()["set-cookie"].to_str().unwrap().to_owned();
        cookie.strip_prefix("lan_session=").unwrap().split(';').next().unwrap().to_owned()
    }

    pub fn hub(&self) -> Arc<crate::lan::hub::Hub> {
        let auth = crate::lan::auth::lock(&self.running.as_ref().unwrap().shared.auth);
        Arc::clone(&auth.session().expect("paired").hub)
    }

    pub async fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop().await;
        }
    }
}

/// Read the body until `needle` shows up, within five seconds.
pub async fn read_until(response: &mut reqwest::Response, needle: &str) -> String {
    let mut seen = String::new();
    let wait = tokio::time::timeout(Duration::from_secs(5), async {
        while !seen.contains(needle) {
            match response.chunk().await.unwrap() {
                Some(chunk) => seen.push_str(&String::from_utf8_lossy(&chunk)),
                None => break,
            }
        }
    });
    wait.await.unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; saw {seen:?}"));
    seen
}

/// True once the stream ends (within five seconds).
pub async fn ends(response: &mut reqwest::Response) -> bool {
    let wait = tokio::time::timeout(Duration::from_secs(5), async {
        while response.chunk().await.unwrap_or(None).is_some() {}
    });
    wait.await.is_ok()
}
