//! State shared by every request handler of one running server.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderMap};
use serde_json::{json, Value};
use tokio::sync::watch;

use super::auth::{lock, Auth, Session};
use super::host::Host;

pub(crate) const COOKIE: &str = "lan_session";

pub(crate) struct Shared {
    pub host: Arc<dyn Host>,
    pub auth: Mutex<Auth>,
    pub port: u16,
    pub allowed: fn(&str, &serde_json::Value) -> bool,
    pub shutdown: watch::Receiver<bool>,
}

impl Shared {
    /// The live session named by the request's cookie.
    pub fn authorize(&self, headers: &HeaderMap) -> Option<Arc<Session>> {
        let cookie = cookie_value(headers)?;
        lock(&self.auth).authorize(&cookie)
    }

    /// Take control back (also used on stop). The tablet gets `revoked` first.
    pub fn revoke(&self) {
        let session = lock(&self.auth).revoke();
        if let Some(session) = session {
            session.hub.close();
            self.host.emit_state();
        }
    }

    /// Forward a desktop event to the tablet, if one is connected.
    pub fn push_event(&self, name: &str, payload: Value) {
        let session = lock(&self.auth).session().cloned();
        if let Some(session) = session {
            session.hub.push(json!({ "type": "event", "event": name, "payload": payload }).to_string());
        }
    }

    /// After a lock-out, rotate the secrets once the cooldown is over.
    pub fn arm_unlock(self: &Arc<Self>) {
        let delay = lock(&self.auth).take_unlock_delay(Instant::now());
        let Some(delay) = delay else { return };
        let shared = Arc::clone(self);
        let mut shutdown = self.shutdown.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = tokio::time::sleep(delay + Duration::from_millis(50)) => {}
                _ = shutdown.changed() => return,
            }
            if lock(&shared.auth).unlock_if_due(Instant::now()) {
                shared.host.emit_state();
            }
        });
    }
}

fn cookie_value(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_owned())
}
