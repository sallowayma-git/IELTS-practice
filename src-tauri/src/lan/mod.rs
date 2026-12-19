//! Opt-in LAN access: a tablet on the same Wi-Fi uses the desktop's frontend
//! and a fixed allowlist of its commands. Off until `lan_start`; nothing is
//! persisted, nothing listens while stopped.

mod allowlist;
mod assets;
mod auth;
mod bridge;
mod channels;
pub mod commands;
mod guard;
mod host;
mod hub;
mod net;
mod responses;
mod routes;
mod server;
mod shared;
mod sse;
mod status;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex;

use host::Host;
use server::{Config, Running};
use status::LanStatus;

pub use channels::interceptor;

const PREFERRED_PORT: u16 = 47821;
const PAIR_COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Lan {
    running: Mutex<Option<Running>>,
}

impl Lan {
    pub(crate) async fn status(&self) -> LanStatus {
        self.running.lock().await.as_ref().map(|r| status::snapshot(&r.shared)).unwrap_or_default()
    }

    pub(crate) async fn start(&self, host: Arc<dyn Host>) -> io::Result<LanStatus> {
        let mut running = self.running.lock().await;
        if running.is_none() {
            let config = Config { port: PREFERRED_PORT, cooldown: PAIR_COOLDOWN, allowed: allowlist::permits };
            *running = Some(server::start(Arc::clone(&host), config).await?);
            host.emit_state();
        }
        Ok(running.as_ref().map(|r| status::snapshot(&r.shared)).unwrap_or_default())
    }

    pub(crate) async fn stop(&self) {
        let running = self.running.lock().await.take();
        if let Some(running) = running {
            let host = Arc::clone(&running.shared.host);
            running.stop().await;
            host.emit_state();
        }
    }

    pub(crate) async fn disconnect(&self) {
        if let Some(running) = self.running.lock().await.as_ref() {
            running.shared.revoke();
        }
    }

    pub(crate) async fn resolve_pair(&self, request_id: &str, approved: bool) -> LanStatus {
        let running = self.running.lock().await;
        let Some(server) = running.as_ref() else { return LanStatus::default() };
        auth::lock(&server.shared.auth).resolve_pair(request_id, approved);
        status::snapshot(&server.shared)
    }
}

/// Called on `RunEvent::Exit`.
pub fn shutdown<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    tauri::async_runtime::block_on(app.state::<Lan>().stop());
}

#[cfg(test)]
mod tests {
    mod support {
        include!("../../../developer/tests/rust/lan_support.rs");
    }
    mod allowlist {
        include!("../../../developer/tests/rust/lan_allowlist.rs");
    }
    mod auth {
        include!("../../../developer/tests/rust/lan_auth.rs");
    }
    mod bridge {
        include!("../../../developer/tests/rust/lan_bridge.rs");
    }
    mod server {
        include!("../../../developer/tests/rust/lan_server.rs");
    }
}
