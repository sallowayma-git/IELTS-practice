//! The LAN HTTP server: start, stop and the router.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::Router;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::auth::Auth;
use super::guard::guard;
use super::host::{Host, Unlisten};
use super::routes;
use super::shared::Shared;

const BODY_LIMIT: usize = 8 * 1024 * 1024;
const STOP_GRACE: Duration = Duration::from_secs(3);
const FORWARDED_EVENTS: [&str; 2] = ["daily-journal-updated", "weekly-journal-updated"];

pub(crate) struct Config {
    pub port: u16,
    pub cooldown: Duration,
    pub allowed: fn(&str, &serde_json::Value) -> bool,
}

pub(crate) struct Running {
    pub shared: Arc<Shared>,
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
    unlisten: Vec<Unlisten>,
}

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/pair", get(routes::pair_page))
        .route("/__lan/pair.js", get(routes::pair_js))
        .route("/__lan/pair.css", get(routes::pair_css))
        .route("/__lan/pair", post(routes::pair))
        .route("/__lan/shim.js", get(routes::shim))
        .route("/__lan/invoke", post(routes::invoke))
        .route("/__lan/events", get(routes::events))
        .route("/__lan/audio/{*id}", get(routes::audio))
        .fallback(get(routes::frontend))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(from_fn_with_state(Arc::clone(&shared), guard))
        .with_state(shared)
}

fn forward(shared: &Arc<Shared>, event: &'static str) -> Unlisten {
    let target = Arc::clone(shared);
    shared.host.listen(event, Box::new(move |payload| target.push_event(event, payload)))
}

/// Bind the preferred port, else any free one, and serve until `stop`.
pub(crate) async fn start(host: Arc<dyn Host>, config: Config) -> io::Result<Running> {
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await {
        Ok(listener) => listener,
        Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", 0)).await?,
    };
    let port = listener.local_addr()?.port();
    let (stop, mut stopped) = watch::channel(false);
    let shared = Arc::new(Shared {
        host,
        auth: Mutex::new(Auth::new(config.cooldown)),
        port,
        allowed: config.allowed,
        shutdown: stopped.clone(),
    });
    let unlisten = FORWARDED_EVENTS.iter().map(|name| forward(&shared, name)).collect();
    let app = router(Arc::clone(&shared));
    let task = tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = stopped.changed().await;
        });
        let _ = serve.await;
    });
    Ok(Running { shared, stop, task, unlisten })
}

impl Running {
    /// Revoke the tablet, end every stream and release the port.
    pub async fn stop(self) {
        let Running { shared, stop, mut task, unlisten } = self;
        unlisten.into_iter().for_each(|unlisten| unlisten());
        shared.revoke();
        let _ = stop.send(true);
        if tokio::time::timeout(STOP_GRACE, &mut task).await.is_err() {
            task.abort();
            let _ = task.await;
        }
    }
}
