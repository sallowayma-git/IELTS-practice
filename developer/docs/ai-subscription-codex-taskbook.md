# 任务书：订阅插件化 + 内置 Codex（ChatGPT）订阅登录 + 三协议漏斗

> 日期：2026-12-05 ｜ 基线分支：`main`（开发请新开分支，例如 `codex/ai-subscription-codex`）
> 参考项目：[yetone/magpie](https://github.com/yetone/magpie)（MIT，Go）。调研时的 commit 是 `fc8eb2d2`。社区插件仓库是 [magpie-community/plugins](https://github.com/magpie-community/plugins)（MIT，JS/Bun）。
> 读者：负责实现的开发。实现完成后交回审计，审计清单见 §9。

---

## 0. 需求复述（按目前的信息，我的理解如下）

1. 在设置页「API 配置」入口旁边加一个**「供应商登录」**入口，点开是弹窗。
2. 学习 magpie 的**订阅插件化**：每种订阅（Codex、Copilot、WorkBuddy…）都是一个插件，负责登录、刷新令牌、列模型和发请求。我们的 AI 运行时只管调用插件。
3. **第一个、也是本期唯一要做的插件：Codex（ChatGPT 订阅）登录**。登录后能在应用里管理账号，并能被写作批改、Coach、Agent、Python sidecar 等现有调用点直接用上。
4. 打通三种协议：**OpenAI Responses**、**Anthropic Messages**，以及已有的 **Chat Completions**。
5. 采用 magpie 的**漏斗结构**：任何入口格式先转成同一种内部表示，再转成上游需要的格式发出去。
6. 不全量学习 magpie。路由组、多账号轮换、脱敏、Agent 配置改写、MCP、用量页等都**不在本期范围**。
7. **订阅只是一种额外的接入方式，API Key 仍是主路径。** 订阅登录失败、额度用完、账号需要重新登录、或者后端拒绝时，界面和错误信息都要明确引导用户“改用 API Key 配置”，并提供一键跳转。订阅出问题不能让应用变得不可用。
8. magpie 已退役的其余 11 个订阅（不含 WorkBuddy）以后也走插件方式接入，但**不在本期**，路线见 §5 P6。

---

## 1. 核心判断

**【核心判断】✅ 值得做，但不能“直接复用模块”。要按 magpie 的设计用 Rust 重写最小子集。**

原因有三条，都是硬约束：

| 约束 | 事实 | 结论 |
|---|---|---|
| 语言不同 | magpie 是 Go，单 `internal/gateway` 目录就有 2175 个文件，和 `settings`、`catalog`、`netproxy` 等包缠在一起。我们的宿主是 Rust/Tauri。 | 拆不出一个能独立链接的 Go 模块。 |
| 整包当 sidecar 不行 | magpie 是一个完整的桌面应用：会改写本机其他 Agent 的配置文件、读取 Codex/Claude 的钥匙串、每天发遥测、自带托盘和 Web UI。 | 塞进我们的安装包就是在用户电脑上装了另一个产品。否决。 |
| 插件运行时太重 | magpie 的订阅插件是 OpenCode 的 npm 插件，跑在 Bun 上（第一次用时下载 Bun，宿主脚本 `internal/plugin/host.js` 有 4452 行）。 | 为了一个 Codex 插件引入 Bun 运行时，复杂度和痛点不匹配。本期否决，接口留好扩展位（§4.2）。 |

真正值得拿的是三样东西：**设计、协议细节、踩坑记录**。Codex 登录和请求这部分，magpie 的 Go 代码去掉多账号、Codex 桌面版伪装、WebSocket、压缩、额度预热等功能之后，核心逻辑大约 600–900 行，用 Rust 重写可控。MIT 协议允许移植，但要保留版权声明（见 §7）。

**【关键洞察】**
- **数据结构**：现在的 `AiConfigDto` 是“供应商 + base_url + key”，协议被写死成 `openai-compatible`（`src-tauri/src/ai/config.rs:262` 直接拒绝其他协议）。只要把它拆成 **凭证来源（api_key | subscription）× 线协议（chat | responses | anthropic）** 两个维度，订阅账号就变成一条普通的配置记录。现有的“默认配置”和“按 configId 调用”都不用改。
- **特殊情况**：Codex 后端有很多特殊要求（不接受 temperature，必须流式，instructions 必须是 Codex 自己的，等等）。这些要全部收进 Codex 插件的 `prepare()` 一个函数里。**运行时主干里不允许出现 `if codex`。**
- **风险**：最大的风险不在技术，而在账号封禁和服务条款，见 §2。

**【Linus 式方案】** 先把数据结构拆成两维 → 把 Chat 发送逻辑抽成线协议适配器，字节级零变化 → 再加 Responses 和 Anthropic 适配器 → Codex 插件只负责鉴权和 `prepare()` → UI 最后做。

---

## 2. 决策记录（P0，开发不要自己改）

**2026-12-05 结论：**
- **D1 已定**：做。定位是“额外的订阅接入方式”，标“实验性”，首次登录前弹风险确认。任何失败都引导回 API Key（§0 第 7 条）。
- **D2 已定**：WorkBuddy 不做。
- **D3 改为路线项**：Copilot 等其余订阅归入 §5 P6，本期不做。
- **D4、D5**：按下表的建议执行。有异议再改。

| # | 决策点 | 我的建议 |
|---|---|---|
| D1 | **Codex 登录的服务条款与封号风险**。magpie 的做法是用 Codex CLI 自己的公开 OAuth client（`app_EMoamEEZ73f0CkXaXp7hrann`），并在请求里自称 `originator: codex_cli_rs`。这不是 OpenAI 官方给第三方的接入方式，OpenAI 随时可以封 client 或封号。magpie 已经因为同类原因，把 12 个内置订阅（含 WorkBuddy）移出主仓库，见其 `AGENTS.md` 的 “Built-in subscriptions that a plugin serves”。我们的应用是分发给学习者的，用户越多，风险越大。 | 做，但要**标“实验性”、默认关闭**。首次登录前弹一次风险确认（“非官方接入，账号可能被限制，后果自负”）。不做宣传，也不作为付费/托管方案的一部分。 |
| D2 | **WorkBuddy**：社区插件 `packages/workbuddy` 带有专门规避厂商“非授权渠道”检测的改写逻辑（见它的 `REFUSED.md`）。 | **不做，也不移植。** 这属于规避厂商风控，我不会为它出设计。 |
| D3 | **VS Code / GitHub Copilot 登录**：社区 `packages/copilot` 走 GitHub 设备码，用的是 VS Code Copilot 的 client。风险性质同 D1。 | 不进本期。框架留好位置，下一期再单独评估。 |
| D4 | **本地 HTTP 网关**（在 127.0.0.1 上对外暴露 `/v1/responses`、`/v1/chat/completions`、`/v1/messages`）。目前应用内所有调用方（包括 Python sidecar 的 `model.invoke`）都走 Rust 内部调用，**没有任何消费者需要 HTTP 端口**。 | 本期只做**内部漏斗**。HTTP 网关列为 P5 可选项，等有真实消费者再开。 |
| D5 | **是否导入本机 Codex CLI 已登录的账号**（`~/.codex/auth.json`）。两个程序共用一个 refresh token 会互相作废（`refresh_token_reused`）。magpie 为处理这个问题写了大量代码。 | 不做。只支持在我们应用里独立登录。 |

---

## 3. 现状（开发需要先读的文件）

| 部分 | 位置 | 要点 |
|---|---|---|
| 设置 UI | `apps/writing-vue/src/views/SettingsPage.vue`（入口 :37，列表 :241-312，表单 :316-352，`saveApiConfig` :1345） | 用 ref 管状态，没有 Pinia。供应商下拉框只有 `openai/openrouter/deepseek` 三项。 |
| 前端 API 层 | `apps/writing-vue/src/api/client.js:88-170`，`settings-repository.js:42-65`，`utils/provider-form.js` | 负责 snake/camel 转换和 `PROVIDER_DEFAULTS`。 |
| DTO | `crates/ielts-domain/src/dto/commands.rs:370-420` | `AiConfigDto`、`AiUpsertConfigCommand`、`SecretRef`。 |
| 持久化 | `crates/ielts-db/src/settings/mod.rs`（`ai/config:<id>`，默认配置镜像到 :234-291，`ai` 命名空间禁止写入疑似密钥的值 :384-440） | 用通用的 `settings` 表。 |
| 密钥 | `crates/ielts-db/src/secrets/mod.rs` | 存在 OS keyring 里（service `com.ieltsatlas.practice`），`vault.json` 只存元数据。 |
| 命令 | `src-tauri/src/commands/ai.rs` | `ai_list_configs / ai_upsert_config / ai_set_default_config / ai_delete_config / ai_test_provider`。 |
| 配置加载 | `src-tauri/src/ai/config.rs`（`provider_defaults` :17，`normalize_base_url` :45，`load_runtime_from_provider_config` :262 拒绝非 openai-compatible） | 唯一需要放开的分叉点。 |
| 运行时 | `src-tauri/src/ai/runtime.rs`（`AiRuntime::new` :97，`send_completion` :578，传输层 :677-733，`apply_output_controls` :1169，`apply_cache_key` :1206，`completion_body` :1214，`agent_request_body` :1225，`send_completion_streaming` :1376，`StreamFold` :1531） | 写死 `{base}/chat/completions`。重试和 Retry-After 逻辑已经有了。 |
| 上下文窗口 | `src-tauri/src/ai/context_window.rs` | 按模型的窗口表。需要加 Codex 模型。 |
| 用量记录 | `llm_invocations` 表，`crates/ielts-db/src/llm_usage.rs`，`runtime.rs:192 usage_ledger` | 每次调用写一行。 |
| 调用点 | 写作 `commands/writing.rs:158,263`；Coach `commands/enrichment.rs:260`；套题复盘 `enrichment.rs:295`；Agent `commands/agent.rs:115,188`；sidecar `cognitive_runtime.rs:1806-1830`；记忆 `commands/memory.rs:150`；周 Dream `app/daily_worker.rs:268` | **全部经过 `AiRuntime`，本期一个都不用改。** |
| 能力与插件 | `src-tauri/capabilities/main.json`，`src-tauri/src/lib.rs:102-110`，CSP `connect-src 'self' ipc:` | 没有 opener 插件。`commands/ota.rs:358` 用的是已废弃的 `shell().open`。 |
| 已有测试 | `developer/tests/ci/check_ai_config_security.py`、`writing_provider_form_contract.cjs`、`rust/writing_provider_route.rs`、`dev-mock/handlers.js`、`crates/ielts-db/tests/ai_config_security.rs` | 都要跟着更新。 |

---

## 4. 目标数据结构

### 4.1 配置拆成两维（先做这个，后面所有任务都依赖它）

```rust
// crates/ielts-domain/src/dto/commands.rs
pub enum WireProtocol { OpenAiChat, OpenAiResponses, AnthropicMessages }   // serde: "chat" | "responses" | "anthropic"
pub enum CredentialSource {
    ApiKey,                                           // 现状：key 在 keyring
    Subscription { plugin_id: String, account_id: String },   // 新增：凭证由插件提供
}
// AiConfigDto 新增字段：protocol: WireProtocol（缺省 chat）、credential: CredentialSource（缺省 ApiKey）
```

- **向后兼容**：旧的 `ai/config:<id>` 记录没有这两个字段，反序列化时默认为 `chat + ApiKey`。**不写迁移脚本，也不改动旧记录。**
- `provider` 字段保留，只用作展示和默认 base URL。真正决定怎么发请求的是 `protocol`。
- API Key 配置的表单新增一个“协议”选择（Chat Completions / Responses / Anthropic Messages）。供应商下拉框增加 `anthropic`（默认 `https://api.anthropic.com`，协议 anthropic）和 `custom`。
- 订阅账号登录成功后，**自动生成一条 `credential = Subscription` 的配置记录**（protocol 固定为 responses，base_url 固定，表单里不可编辑）。设为默认、启用/停用、删除，都复用现有命令。

### 4.2 订阅插件接口（照 OpenCode 的 `auth { provider, methods, loader }` 形状设计，以后可以接 JS 插件宿主）

```rust
// src-tauri/src/ai/subscription/mod.rs
pub struct PluginManifest {
    pub id: &'static str,              // "codex"
    pub display_name: &'static str,    // "ChatGPT（Codex 订阅）"
    pub protocol: WireProtocol,        // Responses
    pub login_methods: &'static [LoginMethod],   // Browser, DeviceCode
    pub experimental: bool,            // true → UI 显示风险确认
}
#[async_trait]
pub trait SubscriptionPlugin: Send + Sync {
    fn manifest(&self) -> &PluginManifest;
    async fn begin_login(&self, method: LoginMethod) -> Result<LoginTicket>;  // url / user_code / callback_blocked
    async fn poll_login(&self, ticket: &str) -> Result<LoginState>;           // waiting | done(AccountInfo) | failed | canceled
    async fn submit_callback(&self, ticket: &str, pasted_url: &str) -> Result<()>;
    async fn cancel_login(&self, ticket: &str);
    async fn auth(&self, account: &AccountRef) -> Result<UpstreamAuth>;  // base_url + headers；内部负责刷新（single-flight）
    fn prepare(&self, req: &mut CanonicalRequest);                        // 该订阅的全部请求特例
    async fn list_models(&self, account: &AccountRef) -> Result<Vec<ModelInfo>>;
    fn classify_error(&self, status: u16, body: &[u8]) -> UpstreamError;   // 需要重新登录 | 额度用完(重置时间) | 可重试 | 致命
}
// 注册表：static PLUGINS: &[&dyn SubscriptionPlugin] = &[&codex::CodexPlugin]; 本期只有一项。
```

### 4.3 漏斗：内部表示 + 线协议适配器

参考 magpie `internal/gateway/ir.go`（`Request`/`Message`/`Part`/`Event`）和每个协议的 `parseX/buildX/decoder`（`responses.go`、`chat.go`、`anthropic.go`）。**只拿我们用得到的字段：**

```rust
// src-tauri/src/ai/wire/ir.rs
pub struct CanonicalRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<Message>,          // role: user|assistant|tool；parts: Text | ToolCall{id,name,args} | ToolResult{id,content}
    pub tools: Vec<ToolSpec>,            // name, description, json_schema
    pub json_output: bool,               // 对应现在的 response_format: json_object
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub cache_key: Option<String>,
    pub reasoning_effort: Option<String>,
    pub stream: bool,
}
pub enum CanonicalEvent { TextDelta(String), ToolCall{ id, name, args_json }, Usage(UsageCounts), Finish(FinishReason), Error(UpstreamError) }

// src-tauri/src/ai/wire/{chat.rs, responses.rs, anthropic.rs}
pub trait WireAdapter {
    fn build(&self, req: &CanonicalRequest, base_url: &str) -> (String /*url*/, serde_json::Value /*body*/);
    fn decode_json(&self, body: &[u8]) -> Result<Vec<CanonicalEvent>>;
    fn decode_sse_line(&mut self, event: Option<&str>, data: &str) -> Result<Vec<CanonicalEvent>>;
}
```

运行时主干只剩一条路：**调用方 → `CanonicalRequest` → [插件 `prepare`] → 适配器 `build` → 传输层（已有的重试） → 适配器 `decode` → `CanonicalEvent` → 现有的 `CompletionReply` / Agent 回复**。

---

## 5. 任务清单（每项一个提交，按顺序做）

### P1 — 漏斗与三协议（不碰订阅）

**T1 两维配置数据结构**
- 给 DTO 加 `protocol`、`credential` 两个字段（§4.1），带 serde 默认值。前端 `normalizeAiConfig / toAiConfigCommand` 同步修改。
- `config.rs::load_runtime_from_provider_config` 不再拒绝非 openai-compatible，改成按 `protocol` 选适配器。`provider_defaults` 新增 `anthropic`、`custom`。
- `normalize_base_url` 按协议处理：chat 去掉粘贴进来的 `/chat/completions`；responses 去掉 `/responses`；anthropic 去掉 `/v1/messages`，不自动补 `/v1`。
- 测试：`fixtures/legacy-provider-configs.json` 里的旧记录读出来必须是 `chat + ApiKey`，行为和现在完全一样。

**T2 把 Chat 发送逻辑抽成 `wire/chat.rs`（纯重构，零行为变化）**
- 把 `completion_body`、`agent_request_body`、`apply_output_controls`、`apply_cache_key`、`StreamFold` 中的协议相关部分移进 `ChatAdapter`。`AiRuntime` 改为先构造 `CanonicalRequest`，再调用适配器。
- **验收硬指标**：对现有每个 body 构造测试（例如 `runtime.rs:2077 completion_body_keeps_json_response_format_and_always_bounds_output`），重构前后生成的 JSON 必须**逐字节相同**。新增一个快照测试，固定 5 种典型请求（写作 JSON、Coach 流式、Agent 带工具、o-系列模型、OpenRouter cache key）。
- 流式拒绝后降级（`STREAM_REFUSALS` :93）、重试、Retry-After、配额耗尽判定，都留在传输层，不进适配器。

**T3 `wire/responses.rs`（OpenAI Responses，API Key 模式）**
- 构造：`instructions` = system；`input` = 消息项（user 用 `input_text`，assistant 用 `output_text`；工具调用 → `{type:"function_call", call_id, name, arguments}`；工具结果 → `{type:"function_call_output", call_id, output}`）；`tools` = 扁平的 `{type:"function", name, description, parameters}`；json 输出 → `text.format = {type:"json_object"}`；`max_output_tokens`；`prompt_cache_key`；`store: false`。
- 解码 SSE：`response.output_text.delta` → TextDelta；`response.output_item.done` 且 item 是 function_call → ToolCall；`response.completed` → Usage（`input_tokens`、`output_tokens`、`input_tokens_details.cached_tokens`、`output_tokens_details.reasoning_tokens`）+ Finish；`response.failed` / `error` → Error。非流式解码 `output[]`。
- 参考：magpie `gateway/responses.go` 的 `buildResponses`（:1400）、`responsesTool`（:1686）、`responsesDecoder`（:1772 起）。**不要搬** WebSocket、compact、search、reasoning 回放这几部分。

**T4 `wire/anthropic.rs`（Anthropic Messages，API Key 模式）**
- 构造：`system` 放顶层；连续同角色的消息合并；工具调用 → `tool_use` 块，工具结果 → user 消息里的 `tool_result` 块（tool_use 和 tool_result 必须成对，这是 magpie `anthropic_tool_pairing` 测试反复修过的坑）；`max_tokens` **必填**（缺省时用 context_window 算出来的上限）；json 输出 → system 末尾追加“只输出 JSON”的约束（Anthropic 没有 json_object 模式），解析时复用现有的 JSON 提取逻辑。
- 请求头：`x-api-key`、`anthropic-version: 2023-06-01`。
- 解码 SSE：`content_block_delta`（text_delta / input_json_delta）、`content_block_stop`、`message_delta`（usage、stop_reason）、`message_stop`、`error`。
- 参考：magpie `gateway/anthropic.go`、`anthropic_shapes.go`。

**T5 连接测试与用量**
- `ai_test_provider` 按协议发探测请求，三种协议都能返回 `reachable / authenticated / latency_ms`。
- 三个适配器的 Usage 都写入 `llm_invocations`。`provider` 列记录 `protocol`，方便以后统计。

### P2 — 订阅插件框架 + Codex 登录

**T6 插件框架与账号存储**
- 新建 `src-tauri/src/ai/subscription/{mod.rs, store.rs, codex.rs}`，实现 §4.2 的接口和静态注册表。
- 账号元数据存在 `settings` 表：命名空间 `ai_sub`，key `account:<id>`，值为 `{id, plugin_id, email, plan, chatgpt_account_id, created_at, last_refresh, status: active|needs_relogin}`。
- 令牌存在 keyring。**分成两个条目**：`ai.sub.<id>.refresh_token` 和 `ai.sub.<id>.access_token`。原因是 Windows 凭据管理器单条上限是 2560 字节，access token 是 JWT，接近这个上限；**id_token 不落盘**，解析出 email、plan、account_id 后就丢掉。实现时实测一次 access token 长度；超过 2500 字节就**只把 refresh token 落盘**，access token 只放内存，启动后第一次调用时刷新。
- `check_ai_config_security.py` 和 `ai_config_security.rs` 增加断言：`ai_sub` 命名空间里不得出现任何 token 字段（复用 `settings/mod.rs:384-440` 的疑似密钥检查）。

**T7 Codex 浏览器登录（PKCE + 本地回调）**
- 授权 URL：`https://auth.openai.com/oauth/authorize`，参数 `response_type=code`、`client_id=app_EMoamEEZ73f0CkXaXp7hrann`、`redirect_uri=http://localhost:1455/auth/callback`、`scope=openid profile email offline_access`、`code_challenge`（S256）、`code_challenge_method=S256`、`id_token_add_organizations=true`、`codex_cli_simplified_flow=true`、`state`、`originator=codex_cli_rs`。参考 magpie `provider/signin.go:345-375`。
- **回调端口固定为 1455**（OpenAI 只允许这个 client 回调到这里）。在 Rust 里用 `tokio::net::TcpListener` 绑定 `127.0.0.1:1455`，只处理 `/auth/callback` 一个路径，校验 `state`，用常量时间比较。返回一个简单的“登录成功，可以关闭此页”的 HTML。超时 10 分钟。
- **端口被占用或被 Windows 保留**（Hyper-V/WSL 经常保留这一段）时登录不能失败：`LoginTicket.callback_blocked = "busy"|"reserved"`，UI 显示“把浏览器最后停留页面的地址粘贴到这里”，再走 `submit_callback`。参考 magpie `signin.go:445 listenCodexCallback`、`signin_pasted.go`。
- 换取令牌：POST `https://auth.openai.com/oauth/token`（form 编码），字段 `grant_type=authorization_code, code, redirect_uri, client_id, code_verifier`。请求头带 Codex 客户端头（见 T9）。参考 `signin.go:850 codexExchange`。
- 解析 id_token（只解 payload，不需要验签，因为令牌直接来自 TLS 连接的 token 端点）：email、`https://api.openai.com/auth.chatgpt_account_id`、`chatgpt_plan_type`。参考 `signin.go:870 codexLogin`。
- 打开浏览器：新增 `tauri-plugin-opener`，**只在 Rust 侧调用**，而且只允许打开 `https://auth.openai.com/` 开头的 URL。前端不加 opener 权限。顺便把 `ota.rs:358` 的 `shell().open` 换成 opener（可选，单独提交）。

**T8 Codex 设备码登录（端口不可用时的第二条路）**
- POST `https://auth.openai.com/api/accounts/deviceauth/usercode`，body `{client_id}`，返回 `{device_auth_id, user_code|usercode, interval}`。返回 404 表示当前不支持设备码，UI 提示改用浏览器登录。
- 让用户打开 `https://auth.openai.com/codex/device` 并输入 user_code。
- 轮询 POST `/api/accounts/deviceauth/token`，body `{device_auth_id, user_code}`：403/404 表示还没输入，继续等；200 返回 `{authorization_code, code_verifier}`。然后用 `redirect_uri = https://auth.openai.com/deviceauth/callback` 走 T7 的换取令牌。轮询间隔至少 1 秒，总时长 15 分钟，连续 5 次网络错误判失败。参考 `provider/codex_device_signin.go` 全文（174 行）。

**T9 令牌刷新与 Codex 客户端头**
- 刷新：POST `https://auth.openai.com/oauth/token`（**JSON 编码**），body `{client_id, grant_type:"refresh_token", refresh_token}`，30 秒超时。返回的新 refresh_token **必须原子地写回 keyring 之后**，才能把新 access token 交给调用方。参考 `provider/account.go:1475 codexRefresh`。
- **每个账号一个 single-flight 锁**（`tokio::sync::Mutex`）。并发刷新会触发 `refresh_token_reused`，账号直接作废。
- 刷新时机：access token 的 JWT `exp` 剩余不到 5 分钟时刷新；上游返回 401 时强制刷新一次再重试，仍然 401 就标记 `needs_relogin`。刷新返回 400/401（invalid_grant、refresh_token_reused、expired）时也标记 `needs_relogin`，并且不再重试。
- 所有发往 auth.openai.com 和 chatgpt.com 的请求都带：`originator: codex_cli_rs`、`User-Agent: codex_cli_rs/<ver> (<OS 名称 版本>; <x86_64|arm64>) WindowsTerminal`、`version: <ver>`。`<ver>` 用常量，取 magpie 当前的 `codexClientVersion`（`provider/codex_models.go:35`，`0.169.1`），**放在一个常量里，方便以后升级**。参考 `provider/codex_request.go:118 codexClientHeaders`、`:238 codexUserAgent`。

### P3 — Codex 作为上游

**T10 Codex 模型列表与 instructions**
- GET `https://chatgpt.com/backend-api/codex/models?client_version=<ver>`，带 T9 的头和 `Authorization`、`chatgpt-account-id`。解析每个模型的 `slug`、显示名、`context_window`（如果有）、`base_instructions`（或 `instructions_template`）。缓存到 `settings` 的 `ai_sub/models:<account_id>`，有效期 6 小时。参考 `provider/codex_models.go:57,100`、`codex_request.go:295 codexPrompts`。
- **instructions 规则（关键坑）**：ChatGPT 后端要求顶层 `instructions` 是 Codex 自己的提示词。**我们自己的 system prompt 要作为第一条 `developer` 消息放进 `input`**。取 instructions 的顺序是：模型列表缓存 → 内置兜底（magpie `internal/codexcat/codex_prompt.md`，它来自 openai/codex，Apache-2.0，需要附 NOTICE，见 §7）。参考 `codex_request.go:387 codexInstructions`、`:448-486`。
- 把模型的 context_window 写入 `context_window.rs` 的查询路径（动态表优先，静态表兜底）。

**T11 `CodexPlugin::prepare()`：Codex 的全部特例都放在这里**
参考 magpie `provider/codex_request.go:423 codexBodyOf`。在 `CanonicalRequest` 或构造好的 Responses body 上做以下处理：
- 删除 `temperature`、`top_p`、`max_output_tokens`、`max_completion_tokens`、`previous_response_id`、`user`、`safety_identifier`、`prompt_cache_options`。后端会拒绝这些字段。
- 强制 `store: false`、`stream: true`、`tool_choice: "auto"`、`parallel_tool_calls: true`（如果未设置）、`text.verbosity: "medium"`（如果未设置）。
- `include` 加上 `"reasoning.encrypted_content"`；`reasoning = {effort: <配置值，默认 "medium">, summary: "auto"}`。effort 为 `none` 时去掉 include。
- `prompt_cache_key` = 我们自己的 cache key。请求头同时带 `session-id` 和 `thread-id`，值等于这个 key（参考 `codex_request.go:218 sessionHeaders`）。
- 请求头：`Authorization: Bearer <access>`、`chatgpt-account-id`、`OpenAI-Beta: responses=experimental`、`Accept: text/event-stream`、`X-Codex-Routing-Hint: model=<model>`，再加 T9 的客户端头。
- URL：`https://chatgpt.com/backend-api/codex/responses`。
- **非流式调用方**（写作批改）：上游仍然走流式，由 Responses 适配器在本地折叠成完整回复。
- **json_output（必须实测）**：先发 `text.format = {type:"json_object"}`。如果后端返回 400，就由插件去掉 format，在 developer 消息末尾追加“只输出一个 JSON 对象”，并依赖现有的 JSON 提取逻辑。实测结果要写进提交说明。
- UI 上，订阅配置的温度设置显示为“该订阅不支持，已忽略”，不要悄悄吞掉。

**T12 Codex 错误分类**
- 401 → 刷新一次后重试（T9）。
- 429，且 body 里有 `usage_limit_reached` 或 `resets_in_seconds` / `resets_at` → `UpstreamError::QuotaExhausted{resets_at}`，**不重试**。UI 和调用方提示“ChatGPT 额度已用完，约 X 分钟后重置”。复用现有的配额耗尽分支（传输层已有不重试的逻辑）。
- 404 “Model not found” → 提示刷新模型列表。
- 5xx / 529 → 交给现有的重试逻辑。
- 所有错误信息里**禁止**出现 token 或 Authorization 头（现有的脱敏逻辑要覆盖到新路径）。
- **引导回 API Key**：`needs_relogin`、`QuotaExhausted`、登录失败、后端 4xx 拒绝（含 client 被封）这四类错误，返回给调用方的用户可读信息统一追加一句：“可以在 设置 → API 配置 中改用 API Key”。错误结构里带上 `suggest_api_key: true`，前端据此显示跳转按钮。**本期不做自动切换到其他配置**（那属于路由/fallback，不在范围）。

**T13 订阅账号接入现有配置系统**
- 登录成功后生成配置记录（§4.1）。`load_runtime_for_config` 遇到 `Subscription` 时，向插件取 `auth()` 和 `prepare` 钩子，组装 `AiRuntime`。
- 设为默认后，写作、Coach、Agent、sidecar、记忆、周 Dream **全部自动可用**，调用点一行都不改。
- 删除订阅配置 = 删除账号 + 删除 keyring 条目（尽力而为，可选调用 revoke）。
- 停用订阅账号后，如果它是默认配置，行为和现在停用一个 API Key 配置完全一样。

### P4 — UI

**T14 「供应商登录」入口与弹窗**
- `SettingsPage.vue` 中，在「API 配置」按钮旁边加「供应商登录」。弹窗内容：
  1. 插件列表（来自 `ai_sub_list_plugins`）。本期只有一张卡片「ChatGPT（Codex 订阅）· 实验性」。
  2. 第一次点击 → 风险确认（D1 的文案）→ 两个按钮：「浏览器登录」（主按钮）和「设备码登录」。
  3. 浏览器登录：显示“已在浏览器打开登录页…”、“复制链接”按钮，以及在 `callback_blocked` 时出现的“粘贴回调地址”输入框和取消按钮。
  4. 设备码登录：大字显示 user_code、复制按钮、“打开验证页”按钮、倒计时。
  5. 成功后：账号卡片（邮箱、套餐、状态），提供「设为默认」「选择模型」「测试」「重新登录」「退出」。
- **API Key 兜底入口**：弹窗底部固定一行“订阅不可用？改用 API Key 配置 →”，点击后关闭弹窗、打开 API 配置表单。登录失败页、账号卡片处于 `needs_relogin` 或额度用完状态时，也显示同一个按钮。写作批改等页面收到 `suggest_api_key` 错误时，弹出的错误提示里也带这个跳转。
- 状态更新：前端每 1.5 秒调用一次 `ai_sub_login_status` 轮询（比加 Tauri 事件简单）。关闭弹窗时调用 `ai_sub_cancel_login`。
- 风格遵循 `developer/docs/design-system.md`（纸感、12px 卡片、pill chip）。**不加新动画。**

**T15 Tauri 命令与权限**
- 新命令：`ai_sub_list_plugins`、`ai_sub_begin_login{plugin_id, method}`、`ai_sub_login_status{ticket}`、`ai_sub_submit_callback{ticket, url}`、`ai_sub_cancel_login{ticket}`、`ai_sub_list_accounts`、`ai_sub_remove_account{account_id}`、`ai_sub_list_models{account_id, refresh?}`、`ai_sub_test{account_id}`。
- 在 `capabilities/main.json` 里逐条放行。CSP **不改**，webview 不直接连外网。
- 同步更新 `developer/tests/dev-mock/handlers.js` 和 `seed.js`，mock 掉全部新命令。

### P5 — 可选（等 D4 拍板）

**T16 本地 HTTP 网关**：只监听 `127.0.0.1`，端口可配置，用随机 bearer key，默认关闭。入口提供 `/v1/chat/completions`、`/v1/responses`、`/v1/messages`、`/v1/models`，**入站解析成 `CanonicalRequest` 后走同一个漏斗**（这就是 magpie 的 `parseX`）。没有真实消费者之前不做。

### P6 — 其余订阅的插件化路线（不在本期，本期只保证接口不挡路）

**为什么不能“Go 转 Rust”**：这 12 个订阅的实现**已经不在 Go 里了**。magpie 退役它们时删掉了内置的登录、模型、请求和用量代码（`internal/provider/migrate.go:321 retiredBuiltins`）。`cursor.go`、`kiro.go` 这类文件只剩读取旧账号、供迁移用的几百行。真正在跑的实现是社区仓库里的 JS 插件，例如 `packages/cursor`（index.mjs 4361 行 + native-session.mjs 2232 行）、`packages/kiro`（约 4000 行）、`packages/qoder`（约 5000 行）。也没有成熟的 Go→Rust 自动转译器，goroutine、GC 和接口语义翻过来的代码没法维护。

**可行的路线（按推荐顺序）**：

| 方案 | 做法 | 代价 |
|---|---|---|
| **A. JS 插件桥（推荐）** | 和 magpie 一样，按需下载 Bun。**原样复用** magpie 的 `internal/plugin/host.js`（MIT，它在 Bun 里模拟 OpenCode 插件 API）和社区插件。我们只用 Rust 重写宿主侧的 stdin/stdout JSON 行协议（magpie 这部分是 `internal/plugin/host.go` 里的 `message` 结构和调用循环），再写一个 `JsPluginBridge` 实现 §4.2 的 `SubscriptionPlugin`。 | Bun 约 60–100 MB，第一次启用插件时下载。插件代码以用户权限运行，必须走白名单（见下）。 |
| B. 逐个手工移植成 Rust | 每个插件实现一遍 `SubscriptionPlugin`。 | 每个几千行，还要追上游改动。只值得给 1–2 个高频订阅做。 |

**P6 的硬性要求**（到时候单独出任务书）：
- **只装白名单插件**：锁定版本和 integrity 哈希，不允许用户随意 `npm install`。插件是任意代码，这是供应链风险。
- **每个插件单独风险确认**：这些订阅是 magpie 因封号和服务条款风险主动移出主仓库的，Antigravity 插件还因为 Google 封号对新用户下架了。
- **规避厂商风控的插件不进白名单**（WorkBuddy 已排除，其他插件进白名单前也要检查）。
- 失败一律引导回 API Key（§0 第 7 条）。

**本期唯一要做的**：§4.2 的 `SubscriptionPlugin` 接口不能假设插件是 Rust 实现。`begin_login`、`poll_login`、`auth`、`prepare`、`list_models` 都必须能被“转发到外部进程”实现，不要传 Rust 闭包或引用进去。

---

## 6. 明确不做（非目标）

- 本期不引入 Bun/Node 插件宿主，不执行 npm 插件（路线见 P6）。
- 不做路由组、多账号轮换、fallback、意图路由、脱敏、额度预热、用量页、Profile、局域网共享、遥测。
- 不读写其他 Agent（Codex CLI、Claude Code）的配置或钥匙串。
- 不移植 WorkBuddy、Copilot 及任何规避厂商检测的逻辑。
- 不做上下文压缩的重构（现有的 Coach 按轮裁剪和 evidence agent 的 10k 上限保持不变）。这一块另开任务书。
- 不改任何调用点（writing / enrichment / agent / sidecar / memory / daily_worker）。

---

## 7. 许可与署名（必须做）

- 从 magpie 移植的逻辑（Codex 登录、刷新、请求整形、适配器结构），在 `src-tauri/src/ai/subscription/` 和 `src-tauri/src/ai/wire/` 的文件头注明 `Portions adapted from yetone/magpie (MIT), commit fc8eb2d2`。
- 新增仓库根目录 `THIRD_PARTY_NOTICES.md`，收录 magpie 的 MIT 全文（Copyright (c) 2026 yetone）。
- 如果内置 Codex 提示词兜底（T10），再收录 openai/codex 的 Apache-2.0 声明，并在文件旁标注来源。
- **不复制** magpie 的品牌、图标和文案。

---

## 8. 测试与验收

**自动化（每个提交都跑）**
- Rust 单测：用 `127.0.0.1:0` 起假服务器（仓库里已有这种写法），覆盖：PKCE 生成与 state 校验；回调端口被占时的粘贴流程；设备码 403→200；令牌换取；刷新的 single-flight（并发 10 次只发出 1 次刷新请求）；refresh_token_reused 被标记为 needs_relogin；401 刷新后重试一次；429 usage_limit 不重试；`prepare()` 后的 body 快照；Responses 和 Anthropic 的 SSE 解码（文本、工具调用、usage、错误）；Chat 适配器字节级快照（T2）。
- 静态 CI：更新 `check_ai_config_security.py`（`ai_sub` 命名空间无 token，新命令都在 capabilities 里）和 `writing_provider_form_contract.cjs`（协议字段、新供应商）。
- 按 AGENTS.md 依次运行：
  ```bash
  python developer/tests/ci/run_static_suite.py
  python developer/tests/e2e/suite_practice_flow.py
  ```

**手测（需要真实 ChatGPT Plus/Pro 账号，写进 PR 描述）**
1. 浏览器登录 → 账号卡片显示邮箱和套餐 → 设为默认 → 写作 Task 2 批改成功，`llm_invocations` 有 usage。
2. 手动占用 1455 端口（`python -m http.server 1455`）→ 浏览器登录 → 粘贴回调地址完成登录。
3. 设备码登录完成。
4. Coach 流式对话、Agent 工具调用、sidecar 的周 Dream 都能走订阅。
5. 把 keyring 里的 access token 改坏 → 自动刷新成功；把 refresh token 改坏 → 状态变成“需要重新登录”，错误提示清楚，日志里不出现 token。
6. 旧的 API Key 配置（openai / openrouter / deepseek）完全不受影响。新建 Responses 和 Anthropic 协议的 API Key 配置，各自批改一次。
7. 重启应用后订阅账号仍然在，第一次调用自动刷新。

---

## 9. 回传审计时请附上（我按这个清单审）

1. 每个任务对应的 commit hash 列表。
2. T2 的字节级快照测试输出（重构前后一致）。
3. T11 中 json_output 的实测结论（json_object 是否被接受）。
4. T6 实测的 access token 字节长度，以及最终采用的存储方式。
5. 两条 CI 命令的输出和 `static-ci-report.json`。
6. 手测 1–7 的结果，加上登录弹窗各状态的截图。
7. `grep -rn "if.*codex" src-tauri/src/ai/runtime.rs` 的结果应该为空，Codex 特例只能出现在 `subscription/codex.rs`。
8. 四类订阅错误（需要重新登录、额度用完、登录失败、后端拒绝）各一张截图，证明都显示了“改用 API Key”的跳转。

审计重点：令牌是否有任何落盘或进入日志的路径；刷新竞态；旧配置是否零回归；运行时主干有没有混进订阅特例；许可声明是否齐全。
