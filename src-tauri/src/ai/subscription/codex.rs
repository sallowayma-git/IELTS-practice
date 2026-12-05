// Portions adapted from yetone/magpie (MIT), commit fc8eb2d2

use std::sync::Arc;

use ielts_domain::dto::WireProtocol;

use super::store::AccountStore;
use super::{LoginMethod, PluginManifest, SubscriptionPlugin};

static MANIFEST: PluginManifest = PluginManifest {
    id: "codex",
    display_name: "ChatGPT（Codex 订阅）",
    protocol: WireProtocol::OpenAiResponses,
    login_methods: &[LoginMethod::Browser, LoginMethod::DeviceCode],
    experimental: true,
};

struct CodexPlugin {
    store: AccountStore,
}

pub(super) fn create(store: AccountStore) -> Arc<dyn SubscriptionPlugin> {
    Arc::new(CodexPlugin { store })
}

impl SubscriptionPlugin for CodexPlugin {
    fn manifest(&self) -> &PluginManifest {
        &MANIFEST
    }
}
