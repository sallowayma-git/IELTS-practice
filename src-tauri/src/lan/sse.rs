//! The `/__lan/events` stream.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{header, HeaderMap, HeaderValue, Uri};
use axum::response::Response;
use futures_util::stream;
use tokio::sync::{mpsc, watch};

use super::hub::Frame;
use super::shared::Shared;

const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// Last-Event-ID, else `?after=`, else nothing (replay the whole buffer).
pub(crate) fn resume_point(headers: &HeaderMap, uri: &Uri) -> Option<u64> {
    let from_header = headers.get("last-event-id").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok());
    from_header.or_else(|| {
        uri.query()?
            .split('&')
            .find_map(|pair| pair.strip_prefix("after="))
            .and_then(|value| value.parse().ok())
    })
}

fn encode((id, data): &Frame) -> Bytes {
    let lines: String = data.lines().map(|line| format!("data: {line}\n")).collect();
    Bytes::from(format!("id: {id}\n{lines}\n"))
}

/// Tells the desktop UI when the stream ends, however it ends.
struct Closing(Arc<Shared>);

impl Drop for Closing {
    fn drop(&mut self) {
        self.0.host.emit_state();
    }
}

struct State {
    pending: VecDeque<Bytes>,
    rx: mpsc::Receiver<Frame>,
    shutdown: watch::Receiver<bool>,
    _closing: Closing,
}

async fn next(mut state: State) -> Option<(Result<Bytes, Infallible>, State)> {
    if let Some(chunk) = state.pending.pop_front() {
        return Some((Ok(chunk), state));
    }
    let chunk = tokio::select! {
        _ = state.shutdown.changed() => return None,
        received = tokio::time::timeout(KEEP_ALIVE, state.rx.recv()) => match received {
            Ok(Some(frame)) => encode(&frame),
            Ok(None) => return None,
            Err(_) => Bytes::from_static(b": keep-alive\n\n"),
        },
    };
    Some((Ok(chunk), state))
}

pub(crate) fn response(shared: &Arc<Shared>, replay: Vec<Frame>, rx: mpsc::Receiver<Frame>) -> Response {
    let mut pending: VecDeque<Bytes> = replay.iter().map(encode).collect();
    pending.push_front(Bytes::from_static(b"retry: 3000\n\n"));
    let state = State { pending, rx, shutdown: shared.shutdown.clone(), _closing: Closing(Arc::clone(shared)) };
    let mut response = Response::new(Body::from_stream(stream::unfold(state, next)));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    response
}
