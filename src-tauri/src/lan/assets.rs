//! The desktop frontend, served from the embedded bundle.

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;

use super::host::{Asset, Host};
use super::responses::status_only;

const SHIM_TAG: &str = r#"<script src="/__lan/shim.js"></script>"#;

/// Tauri answers any miss with index.html; only the real entry page may be HTML.
fn is_entry(path: &str) -> bool {
    path == "/" || path == "/index.html"
}

/// Put the shim first in <head>, before any app script runs.
fn inject_shim(html: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(html).into_owned();
    let lower = text.to_ascii_lowercase();
    let at = lower
        .find("<head")
        .and_then(|start| lower[start..].find('>').map(|end| start + end + 1))
        .unwrap_or(0);
    format!("{}{SHIM_TAG}{}", &text[..at], &text[at..]).into_bytes()
}

fn build(asset: Asset, html: bool) -> Response {
    let body = if html { inject_shim(&asset.bytes) } else { asset.bytes };
    let mut response = Response::new(Body::from(body));
    let headers = response.headers_mut();
    if let Ok(mime) = HeaderValue::from_str(&asset.mime) {
        headers.insert(header::CONTENT_TYPE, mime);
    }
    if let Some(csp) = asset.csp.as_deref().and_then(|csp| HeaderValue::from_str(csp).ok()) {
        headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    }
    if !html {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    }
    response
}

pub(crate) fn serve(host: &dyn Host, path: &str) -> Response {
    let Some(asset) = host.asset(path) else {
        return status_only(StatusCode::NOT_FOUND);
    };
    let html = asset.mime.starts_with("text/html");
    if html && !is_entry(path) {
        return status_only(StatusCode::NOT_FOUND);
    }
    build(asset, html)
}
