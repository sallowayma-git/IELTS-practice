//! Everything the LAN server needs from the desktop app, behind one trait so
//! the server can be tested without a window.

use async_trait::async_trait;
use ielts_domain::{CommandErrorKind, ErrorEnvelope};
use serde_json::{json, Value};
use tauri::http::Response;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, InvokeResponseBody, OwnedInvokeResponder};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Emitter, Listener, Manager, Runtime};
use tokio::sync::oneshot;

use crate::app::audio_protocol;

/// The origin Tauri treats as the bundled frontend; anything else is remote and denied.
const LOCAL_ORIGIN: &str = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };
const MAIN_WEBVIEW: &str = "main";

pub(crate) struct Asset {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub csp: Option<String>,
}

pub(crate) type Unlisten = Box<dyn FnOnce() + Send>;

#[async_trait]
pub(crate) trait Host: Send + Sync + 'static {
    /// Run a command exactly as the main window would. `Err` is the raw rejection.
    async fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value>;
    /// Listening audio with `Range` support.
    async fn audio(&self, asset_id: String, range: Option<String>) -> Response<Vec<u8>>;
    fn asset(&self, path: &str) -> Option<Asset>;
    fn listen(&self, event: &'static str, handler: Box<dyn Fn(Value) + Send>) -> Unlisten;
    /// Tell the desktop UI that `lan_status` changed.
    fn emit_state(&self);
}

pub(crate) struct TauriHost<R: Runtime>(pub AppHandle<R>);

fn unknown_outcome(code: &str, message: &str) -> Value {
    json!(ErrorEnvelope::classified(code, message, CommandErrorKind::OutcomeUnknown))
}

#[async_trait]
impl<R: Runtime> Host for TauriHost<R> {
    async fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        let webview = self
            .0
            .get_webview_window(MAIN_WEBVIEW)
            .ok_or_else(|| json!(ErrorEnvelope::classified(
                "lan.unavailable", "桌面端窗口未就绪", CommandErrorKind::Temporary,
            )))?
            .as_ref()
            .clone();
        let request = InvokeRequest {
            cmd: cmd.to_owned(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: LOCAL_ORIGIN.parse().expect("static origin"),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: self.0.invoke_key().to_owned(),
        };
        let (tx, rx) = oneshot::channel();
        let responder: Box<OwnedInvokeResponder<R>> = Box::new(move |_, _, response, _, _| {
            let _ = tx.send(response);
        });
        // Sync commands run inline on this thread and may panic or block.
        tauri::async_runtime::spawn_blocking(move || webview.on_message(request, responder));
        match rx.await {
            Ok(InvokeResponse::Ok(InvokeResponseBody::Json(json))) => {
                serde_json::from_str(&json).map_err(|_| unknown_outcome("lan.bad-result", "命令返回了无法解析的结果"))
            }
            Ok(InvokeResponse::Ok(InvokeResponseBody::Raw(_))) => {
                Err(unknown_outcome("lan.bad-result", "命令返回了二进制结果"))
            }
            Ok(InvokeResponse::Err(error)) => Err(error.0),
            // The responder was dropped unanswered: the command panicked.
            Err(_) => Err(unknown_outcome("lan.command-failed", "命令执行失败")),
        }
    }

    async fn audio(&self, asset_id: String, range: Option<String>) -> Response<Vec<u8>> {
        let app = self.0.clone();
        let served = tauri::async_runtime::spawn_blocking(move || {
            audio_protocol::resolve(&app, &asset_id).map(|(path, mime)| audio_protocol::serve(path, mime, range))
        });
        match served.await {
            Ok(Some(response)) => response,
            _ => audio_protocol::reply(tauri::http::StatusCode::NOT_FOUND),
        }
    }

    fn asset(&self, path: &str) -> Option<Asset> {
        let asset = self.0.asset_resolver().get(path.to_owned())?;
        Some(Asset { bytes: asset.bytes, mime: asset.mime_type, csp: asset.csp_header })
    }

    fn listen(&self, event: &'static str, handler: Box<dyn Fn(Value) + Send>) -> Unlisten {
        let id = self.0.listen_any(event, move |event| {
            handler(serde_json::from_str(event.payload()).unwrap_or(Value::Null));
        });
        let app = self.0.clone();
        Box::new(move || app.unlisten(id))
    }

    fn emit_state(&self) {
        let _ = self.0.emit("lan-state", ());
    }
}
