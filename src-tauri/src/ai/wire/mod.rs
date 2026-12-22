// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

mod anthropic;
mod gemini;
pub(super) mod chat;
pub(super) mod ir;
mod responses;

use serde_json::Value;

use ielts_domain::dto::WireProtocol;
use ir::{CanonicalEvent, CanonicalRequest};

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_protocols.rs");

pub(super) fn adapter(protocol: WireProtocol) -> &'static dyn WireAdapter {
    match protocol {
        WireProtocol::OpenAiChat => &chat::ChatAdapter,
        WireProtocol::OpenAiResponses => &responses::ResponsesAdapter,
        WireProtocol::AnthropicMessages => &anthropic::AnthropicAdapter,
        WireProtocol::Gemini => &gemini::GeminiAdapter,
    }
}

/// Routing helps cache reuse. Every adapter must still send the actual history.
/// A custom endpoint may reject optional fields that it doesn't implement.
fn apply_routing(body: &mut Value, base_url: &str, protocol: WireProtocol, key: Option<&str>) {
    let (Some(key), Ok(url)) = (key, reqwest::Url::parse(base_url)) else { return };
    let Some(host) = url.host_str() else { return };
    let field = match (host, protocol) {
        ("api.openai.com", WireProtocol::OpenAiChat | WireProtocol::OpenAiResponses) => "prompt_cache_key",
        ("chatgpt.com", WireProtocol::OpenAiResponses)
            if url.path().trim_end_matches('/') == "/backend-api/codex" => "prompt_cache_key",
        ("openrouter.ai", _) => "session_id",
        _ if host.ends_with(".openrouter.ai") => "session_id",
        _ => return,
    };
    body[field] = Value::String(key.into());
}

pub(super) trait WireAdapter: Sync {
    fn endpoint(&self, base_url: &str, model: &str, stream: bool) -> String;
    fn requires_terminal_event(&self) -> bool { true }
    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value;

    fn separates_stream_reasoning(&self, _url: &reqwest::Url) -> bool {
        false
    }

    fn client_builder(&self, builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        builder
    }

    fn authenticate(
        &self,
        request: reqwest::RequestBuilder,
        api_key: &str,
    ) -> reqwest::RequestBuilder {
        request.bearer_auth(api_key)
    }

    fn enable_stream(&self, body: &mut Value) {
        body["stream"] = Value::Bool(true);
    }

    fn decode_json(&self, _body: &Value) -> Result<Vec<CanonicalEvent>, String> {
        Err("AI protocol has no canonical JSON decoder".into())
    }

    fn decoder(&self) -> Box<dyn StreamDecoder>;
}

// reqwest strips only standard authentication headers on cross-origin redirects.
fn same_origin(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    use reqwest::redirect::Policy;
    builder.redirect(Policy::custom(|attempt| {
        if attempt.previous().last().is_some_and(|url| url.origin() != attempt.url().origin()) {
            return attempt.stop();
        }
        Policy::limited(10).redirect(attempt)
    }))
}

fn api_key_header(
    request: reqwest::RequestBuilder,
    header: &'static str,
    api_key: &str,
) -> reqwest::RequestBuilder {
    let Ok(mut key) = reqwest::header::HeaderValue::from_str(api_key) else {
        return request.header(header, api_key);
    };
    key.set_sensitive(true);
    request.header(header, key)
}

pub(super) fn is_direct_https(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

pub(super) trait StreamDecoder: Send {
    fn decode_sse(
        &mut self,
        event: Option<&str>,
        data: &str,
    ) -> Result<Vec<CanonicalEvent>, String>;
}
