// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

mod anthropic;
pub(super) mod chat;
pub(super) mod ir;
mod responses;

use serde_json::Value;

use ielts_domain::dto::WireProtocol;
use ir::{CanonicalEvent, CanonicalRequest};

pub(super) fn adapter(protocol: WireProtocol) -> &'static dyn WireAdapter {
    match protocol {
        WireProtocol::OpenAiChat => &chat::ChatAdapter,
        WireProtocol::OpenAiResponses => &responses::ResponsesAdapter,
        WireProtocol::AnthropicMessages => &anthropic::AnthropicAdapter,
    }
}

pub(super) trait WireAdapter: Sync {
    fn endpoint(&self, base_url: &str) -> String;
    fn build(&self, request: &CanonicalRequest, base_url: &str) -> Value;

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

pub(super) trait StreamDecoder: Send {
    fn decode_sse(
        &mut self,
        event: Option<&str>,
        data: &str,
    ) -> Result<Vec<CanonicalEvent>, String>;
}
