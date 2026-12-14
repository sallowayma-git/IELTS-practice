//! Runs one tablet command on the desktop side.

use std::sync::Arc;

use serde_json::{json, Value};

use super::channels;
use super::host::Host;
use super::hub::Hub;

pub(crate) fn forbidden() -> Value {
    json!({
        "ok": false,
        "error": { "code": "lan.forbidden", "message": "该功能请在电脑端使用", "retryable": false }
    })
}

/// The wire envelope: the command's raw result or its raw rejection.
pub(crate) async fn run(
    host: &dyn Host,
    allowed: fn(&str, &serde_json::Value) -> bool,
    hub: &Arc<Hub>,
    cmd: &str,
    mut args: Value,
) -> Value {
    // The allowlist comes first: nothing below may be reached by a denied name.
    if !allowed(cmd, &args) {
        return forbidden();
    }
    if !args.is_object() {
        args = json!({});
    }
    channels::remap(&mut args, hub);
    match host.invoke(cmd, args).await {
        Ok(value) => json!({ "ok": true, "value": value }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}
