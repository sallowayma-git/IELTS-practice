// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

pub(super) mod chat;
pub(super) mod ir;

use serde_json::Value;

use ir::{CanonicalEvent, CanonicalRequest};

pub(super) trait WireAdapter {
    fn endpoint(&self, base_url: &str) -> String;
    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value;
    fn enable_stream(&self, body: &mut Value);
    fn decode_sse(&self, event: Option<&str>, data: &str) -> Result<Vec<CanonicalEvent>, String>;
}
