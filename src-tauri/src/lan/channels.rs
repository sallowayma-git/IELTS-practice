//! Tauri channels for the tablet.
//!
//! A command argument `"__CHANNEL__:<id>"` names a callback in the browser
//! that sent it. The id means nothing to the desktop webview, so each one is
//! swapped for a server-issued id before the command runs, and Tauri's channel
//! interceptor turns output for that id into an SSE message.
//!
//! The table only grows: the interceptor must keep claiming an id after its
//! session is gone, or late output would be eval'd into the desktop UI. An
//! entry is a few bytes; only an authenticated tablet can add them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use serde_json::Value;
use tauri::ipc::{CallbackFn, InvokeResponseBody};
use tauri::{Runtime, Webview};

use super::auth::lock;
use super::hub::Hub;

const PREFIX: &str = "__CHANNEL__:";
const FIRST_ID: u32 = 0xC000_0000;

struct Route {
    hub: Weak<Hub>,
    client_id: u32,
}

static ANY_ISSUED: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU32 = AtomicU32::new(FIRST_ID);
static ROUTES: OnceLock<Mutex<HashMap<u32, Route>>> = OnceLock::new();

fn routes() -> &'static Mutex<HashMap<u32, Route>> {
    ROUTES.get_or_init(Default::default)
}

fn issue(hub: &Arc<Hub>, client_id: u32) -> u32 {
    let mut table = lock(routes());
    let mut id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    while table.contains_key(&id) {
        id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    }
    table.insert(id, Route { hub: Arc::downgrade(hub), client_id });
    ANY_ISSUED.store(true, Ordering::Release);
    id
}

fn channel_id(text: &str) -> Option<u32> {
    text.strip_prefix(PREFIX)?.parse().ok()
}

/// Replace every channel string in `args` with a server id routed to `hub`.
pub(crate) fn remap(args: &mut Value, hub: &Arc<Hub>) {
    match args {
        Value::String(text) => {
            if let Some(client_id) = channel_id(text) {
                *text = format!("{PREFIX}{}", issue(hub, client_id));
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| remap(item, hub)),
        Value::Object(map) => map.values_mut().for_each(|item| remap(item, hub)),
        _ => {}
    }
}

/// True when `id` was issued here. Its message then goes to the tablet, or nowhere.
pub(crate) fn intercept(id: CallbackFn, index: usize, body: &InvokeResponseBody) -> bool {
    if !ANY_ISSUED.load(Ordering::Acquire) {
        return false;
    }
    let target = lock(routes()).get(&id.0).map(|route| (route.hub.upgrade(), route.client_id));
    let Some((hub, client_id)) = target else {
        return false;
    };
    // Binary payloads have no JSON form on the wire; no allowlisted command sends them.
    if let (Some(hub), InvokeResponseBody::Json(json)) = (hub, body) {
        hub.push(format!(r#"{{"type":"channel","id":{client_id},"index":{index},"message":{json}}}"#));
    }
    true
}

/// The hook registered on the Tauri builder.
pub fn interceptor<R: Runtime>(
    _webview: &Webview<R>,
    id: CallbackFn,
    index: usize,
    body: &InvokeResponseBody,
) -> bool {
    intercept(id, index, body)
}
