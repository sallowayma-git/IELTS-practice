//! Request handlers.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::Response;
use futures_util::stream;
use serde::Deserialize;
use serde_json::{json, Value};

use super::auth::{lock, PairError, PairRequest};
use super::responses::{fail, json, redirect, session_lost, status_only, text};
use super::shared::{Shared, COOKIE};
use super::{assets, bridge, sse};
use crate::app::audio_protocol::asset_id_from_path;

const KEEP_ALIVE: Duration = Duration::from_secs(15);
const PAIR_TIMEOUT: Duration = Duration::from_secs(30);
const SESSION_MAX_AGE: u32 = 30 * 24 * 3600;
const PAIR_HTML: &str = include_str!("web/pair.html");
const PAIR_JS: &str = include_str!("web/pair.js");
const PAIR_CSS: &str = include_str!("web/pair.css");
const SHIM_JS: &str = include_str!("web/shim.js");
const JS: &str = "text/javascript; charset=utf-8";
const PAIR_CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:";

type Shared_ = State<Arc<Shared>>;

pub(crate) async fn pair_page(State(shared): Shared_, headers: HeaderMap) -> Response {
    if shared.authorize(&headers).is_some() {
        return redirect("/");
    }
    let mut response = text("text/html; charset=utf-8", PAIR_HTML);
    response
        .headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(PAIR_CSP));
    response
}

pub(crate) async fn pair_js() -> Response {
    text(JS, PAIR_JS)
}

pub(crate) async fn pair_css() -> Response {
    text("text/css; charset=utf-8", PAIR_CSS)
}

pub(crate) async fn shim(State(shared): Shared_, headers: HeaderMap) -> Response {
    if shared.authorize(&headers).is_none() {
        return session_lost();
    }
    // SQLite and the calendar use the desktop's local zone. A tablet needs
    // the zone name, since the offset can differ for each practice instant.
    let zone = json!(iana_time_zone::get_timezone().ok());
    let script = format!("{SHIM_JS}\n;window.__LAN_TIME_ZONE__ = {zone};\n");
    let mut response = Response::new(Body::from(script));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(JS));
    response
}

/// "iPad", "Android"...: only for the desktop's "who is connected" line.
fn device_name(headers: &HeaderMap) -> &'static str {
    let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    [("iPad", "iPad"), ("iPhone", "iPhone"), ("Android", "Android"), ("Macintosh", "iPad / Mac"), ("Windows", "Windows")]
        .into_iter()
        .find(|(needle, _)| agent.contains(needle))
        .map_or("浏览器", |(_, name)| name)
}

#[derive(Deserialize)]
struct PairBody {
    secret: String,
}

fn granted(token: &str) -> Response {
    let mut response = json(StatusCode::OK, &json!({ "ok": true }));
    let cookie = format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_MAX_AGE}");
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

/// The reservation lives exactly as long as the HTTP request. On success
/// finish_pair has already moved it to Connected, so cancellation is inert.
struct Reservation<'a> {
    shared: &'a Shared,
    id: String,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        lock(&self.shared.auth).resolve_pair(&self.id, false);
        self.shared.host.emit_state();
    }
}

pub(super) async fn wait_for_desktop(shared: &Shared, request: PairRequest, device: &str, timeout: Duration) -> Response {
    let reservation = Reservation { shared, id: request.id };
    shared.host.emit_state();
    if let Ok(Ok(())) = tokio::time::timeout(timeout, request.approval).await {
        let token = lock(&shared.auth).finish_pair(&reservation.id, device);
        if let Some(token) = token {
            return granted(&token);
        }
    }
    fail(StatusCode::PRECONDITION_FAILED, "lan.desktop-not-ready")
}

pub(crate) async fn pair(State(shared): Shared_, headers: HeaderMap, body: Bytes) -> Response {
    let Ok(body) = serde_json::from_slice::<PairBody>(&body) else {
        return fail(StatusCode::BAD_REQUEST, "lan.bad-request");
    };
    let result = lock(&shared.auth).pair(&body.secret, Instant::now());
    shared.arm_unlock();
    match result {
        Ok(request) => wait_for_desktop(&shared, request, device_name(&headers), PAIR_TIMEOUT).await,
        Err(PairError::Invalid) => fail(StatusCode::UNAUTHORIZED, "lan.pair-invalid"),
        Err(PairError::Busy) => fail(StatusCode::CONFLICT, "lan.busy"),
        Err(PairError::Locked) => {
            let mut response = fail(StatusCode::TOO_MANY_REQUESTS, "lan.pair-locked");
            response.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("30"));
            response
        }
    }
}

#[derive(Deserialize)]
struct InvokeBody {
    cmd: String,
    #[serde(default)]
    args: Value,
}

/// A finished command, or whitespace while it runs so idle-fetch killers stay quiet.
fn invoke_stream(task: tokio::task::JoinHandle<Value>, shutdown: tokio::sync::watch::Receiver<bool>) -> Body {
    let steps = stream::unfold(Some(task), move |state| {
        let mut shutdown = shutdown.clone();
        async move {
            let mut task = state?;
            tokio::select! {
                _ = shutdown.changed() => None,
                done = &mut task => {
                    let value = done.unwrap_or_else(|_| json!({"ok": false, "error": {"code": "lan.command-failed"}}));
                    Some((Ok::<_, std::convert::Infallible>(Bytes::from(value.to_string())), None))
                }
                _ = tokio::time::sleep(KEEP_ALIVE) => Some((Ok(Bytes::from_static(b" ")), Some(task))),
            }
        }
    });
    Body::from_stream(steps)
}

pub(crate) async fn invoke(State(shared): Shared_, headers: HeaderMap, body: Bytes) -> Response {
    let Some(session) = shared.authorize(&headers) else {
        return session_lost();
    };
    let Ok(call) = serde_json::from_slice::<InvokeBody>(&body) else {
        return fail(StatusCode::BAD_REQUEST, "lan.bad-request");
    };
    let worker = Arc::clone(&shared);
    // Detached on purpose: a tablet that drops the connection must not cancel the command.
    let task = tokio::spawn(async move {
        bridge::run(&*worker.host, worker.allowed, &session.hub, &call.cmd, call.args).await
    });
    let mut response = Response::new(invoke_stream(task, shared.shutdown.clone()));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

pub(crate) async fn events(State(shared): Shared_, headers: HeaderMap, uri: Uri) -> Response {
    let Some(session) = shared.authorize(&headers) else {
        return session_lost();
    };
    let Some((replay, rx)) = session.hub.attach(sse::resume_point(&headers, &uri)) else {
        return session_lost();
    };
    shared.host.emit_state();
    sse::response(&shared, replay, rx)
}

pub(crate) async fn audio(State(shared): Shared_, headers: HeaderMap, uri: Uri) -> Response {
    if shared.authorize(&headers).is_none() {
        return session_lost();
    }
    let rest = uri.path().strip_prefix("/__lan/audio").unwrap_or("");
    let Some(asset_id) = asset_id_from_path(rest) else {
        return status_only(StatusCode::BAD_REQUEST);
    };
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let (parts, bytes) = shared.host.audio(asset_id, range).await.into_parts();
    Response::from_parts(parts, Body::from(bytes))
}

pub(crate) async fn frontend(State(shared): Shared_, headers: HeaderMap, uri: Uri) -> Response {
    let path = uri.path();
    if shared.authorize(&headers).is_none() {
        return if path == "/" { redirect("/pair") } else { session_lost() };
    }
    if path.starts_with("/__lan/") || path.to_ascii_lowercase().contains("recovery") {
        return status_only(StatusCode::NOT_FOUND);
    }
    assets::serve(&*shared.host, path)
}
