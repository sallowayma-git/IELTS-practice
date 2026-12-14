//! Request checks that run before any route: a LAN socket is reachable by
//! every page the tablet's browser has open, so Host and Origin are enforced.

use std::net::IpAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;

use super::responses::{fail, status_only};
use super::shared::Shared;

/// Host must be an IP literal (or localhost) on our port: a DNS-rebound name is refused.
fn host_is_ours(host: &str, port: u16) -> bool {
    let (name, given) = match host.strip_prefix('[') {
        Some(rest) => match rest.split_once("]:") {
            Some(parts) => parts,
            None => return false,
        },
        None => match host.rsplit_once(':') {
            Some(parts) => parts,
            None => return false,
        },
    };
    given.parse::<u16>() == Ok(port) && (name.eq_ignore_ascii_case("localhost") || name.parse::<IpAddr>().is_ok())
}

fn header_str<'a>(request: &'a Request, name: header::HeaderName) -> Option<&'a str> {
    request.headers().get(name)?.to_str().ok()
}

fn check(request: &Request, port: u16) -> Result<(), Response> {
    let Some(host) = header_str(request, header::HOST) else {
        return Err(status_only(StatusCode::BAD_REQUEST));
    };
    if !host_is_ours(host, port) {
        return Err(status_only(StatusCode::BAD_REQUEST));
    }
    if matches!(*request.method(), Method::GET | Method::HEAD) {
        return Ok(());
    }
    let json = header_str(request, header::CONTENT_TYPE)
        .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("application/json"));
    if !json {
        return Err(status_only(StatusCode::UNSUPPORTED_MEDIA_TYPE));
    }
    match header_str(request, header::ORIGIN) {
        Some(origin) if origin != format!("http://{host}") => Err(fail(StatusCode::FORBIDDEN, "lan.bad-origin")),
        _ => Ok(()),
    }
}

fn is_private_path(path: &str) -> bool {
    path == "/" || path == "/pair" || path.starts_with("/__lan/")
}

pub(crate) async fn guard(State(shared): State<Arc<Shared>>, request: Request<Body>, next: Next) -> Response {
    if let Err(response) = check(&request, shared.port) {
        return response;
    }
    let private = is_private_path(request.uri().path());
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if private {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
