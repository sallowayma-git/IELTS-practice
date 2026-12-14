//! Small response builders shared by the handlers.

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};

pub(crate) fn status_only(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
}

pub(crate) fn json(status: StatusCode, value: &Value) -> Response {
    let mut response = Response::new(Body::from(value.to_string()));
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

pub(crate) fn fail(status: StatusCode, code: &str) -> Response {
    json(status, &json!({ "ok": false, "error": { "code": code } }))
}

pub(crate) fn session_lost() -> Response {
    fail(StatusCode::UNAUTHORIZED, "lan.session-lost")
}

pub(crate) fn text(mime: &'static str, body: &'static str) -> Response {
    let mut response = Response::new(Body::from(body));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    response
}

pub(crate) fn redirect(to: &'static str) -> Response {
    let mut response = status_only(StatusCode::FOUND);
    response.headers_mut().insert(header::LOCATION, HeaderValue::from_static(to));
    response
}
