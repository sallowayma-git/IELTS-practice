# 订阅插件化、Codex 登录与三协议漏斗交付

## 1. 提交记录

本地分支 `codex/ai-subscription-codex` 基于 `origin/IELTS-WRITING-FEAT` 的 `472c2bb2`。首个提交 `06f16964acee9f8c4b89354e0c5bf420ac8e3874` 仅包含任务书。基线至交付之间保留了同时写入该分支的独立 idictation 提交 `138b3b1787f023d2d5f6b72175b9329ac23b82f1`。

| 任务 | Commit | 内容 |
| --- | --- | --- |
| T1 | `6c552d36b5a0c1352d1898d098e823e0e5096e9a` | 拆分凭据来源与协议，兼容旧配置 |
| T2 | `ac7f60fb8fcb27bcb82d94d571feaffda0f02065` | 抽出 Chat 适配器，验证请求体字节一致 |
| T3 | `369a7f2fccd66a27e6cc018ed140d86ecfc715b7` | 加入 OpenAI Responses 适配器 |
| T4 | `04b9e67230911b80b3b2d47bf3449f25d1d7d70c` | 加入 Anthropic Messages 适配器 |
| T5 | `4d75f543b72b379352c5ddf91cd0f5f86b6de7fe` | 接入三协议连接探测和用量账本 |
| T6 | `52029e91a4e995e626e1f9600ee894edf3bf8aa5` | 注册表、账号元数据和 keyring 令牌存储 |
| T7 | `f3c2ce9a2746c909a72a351c239508b865f7e12c` | PKCE 浏览器登录、回环和粘贴回调 |
| T8 | `ec91d56dfec65b705f94107a2c0f3eb401998d9d` | 设备码登录和限时轮询 |
| T9 | `06f63fbb233ea684834a27cc3286b342160016ed` | 按账号单飞刷新、写入顺序和客户端请求头 |
| T10 | `d661a596c02a75499e7b4b669ec085afbb0aac83` | 模型缓存、动态上下文窗口和内置提示词 |
| T11 | `43d9ee5e05868223a997730d6d071d919d175e75` | 上游请求整形、强制 SSE 和 JSON 回退 |
| T12 | `11d0a8e7d5b97f7ee42f9d61144319ced85e2cd3` | 订阅错误分类和 API Key 引导 |
| T13 | `1ad6c71ac14148b3f6c07e66abf2c035603e3d15` | 账号接入共享配置和运行时 |
| T14 | `d8ec55736463244ad66093d42edba3d4f510c879` | 设置页登录弹窗和错误跳转 |
| T15 | `94a4044eb42d3166076ed29d8fc86fc38b752899` | 注册九条 Tauri 命令，逐条放行并验证 mock 流程 |

参考版本为 Magpie `fc8eb2d2`。Rust 实现的来源和内置提示词的 Apache-2.0 许可见 [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) 与 [提示词来源](../../src-tauri/src/ai/subscription/codex_prompt.NOTICE)。

## 2. T2 重构前后请求体

重构前从原请求构造器记录五份请求体，重构后对序列化结果逐字节断言。五份请求体的字节数和 SHA-256 前后一致。原始请求体可直接查看 [JSONL 快照](../tests/fixtures/chat-request-bodies.jsonl)。

| 场景 | 字节数 | 前后相同的 SHA-256 |
| --- | ---: | --- |
| 写作 JSON | 213 | `c55751a532275ff23c48d7c130872240083519652d7707359940f48c849ced62` |
| Coach SSE | 302 | `497af141841b1b7428eb4d96774cf1ed442bf725234d3154fbbbbe26f930b539` |
| Agent 工具 | 510 | `1303620f96f862d707daf3c2f2fbe0fd7f7127a795217202a1f6d6a1ab9406f7` |
| OpenAI o 系列 | 191 | `7cd9e20f327f452fa370c969c25b76be5bb51e9b1fc535b1999ef761df501184` |
| OpenRouter | 249 | `b298da327ae8afbcd7fcbd6292f459af34f01a90f28b634362560de1b7ecd178` |

```text
重构前  chat_request_bytes_match_pre_extraction ... ok
        test result: ok. 1 passed; 0 failed
重构后  chat_request_bytes_match_pre_extraction ... ok
        test result: ok. 118 passed; 0 failed
```

完整输出 [重构前](../tests/e2e/reports/ai-subscription/t2-before.log) · [重构后](../tests/e2e/reports/ai-subscription/t2-after.log)。

## 3. T11 `json_output`

**待真实账号确认。** 本机假服务覆盖了两条路径。上游接受 `text.format.type = "json_object"` 时，使用首次请求的结果。上游返回 400 时，重试一次，移除 `text.format`，在 developer 消息中追加只输出单个 JSON 对象的约束，之后复用现有 JSON 提取逻辑。两条路径均验证了非流式写作调用可以接收折叠后的 SSE 响应。

## 4. T6 access token 长度与存储

**待真实账号确认。** 测试验证了 2,500 和 2,501 字节两个边界。refresh token 写入 OS keyring 的 `ai.sub.<id>.refresh_token`。不超过 2,500 字节的 access token 写入 `ai.sub.<id>.access_token`，更长的仅保留在进程内存，重启后的第一次调用用 refresh token 生成新的 access token。刷新先保存新的 refresh token，再交付新的 access token。`id_token` 只用于提取账号元数据。SQLite 的 `ai_sub` 保存账号元数据、模型缓存和风险确认状态。

## 5. 静态 CI 与打包端到端测试

每个阶段结束后及交付前依次运行两条命令。

```powershell
python developer/tests/ci/run_static_suite.py
python developer/tests/e2e/suite_practice_flow.py
```

| 阶段 | 静态 CI | 打包端到端 | 完整输出 |
| --- | --- | --- | --- |
| P1 | 81 项通过 | 31 项通过 | [静态](../tests/e2e/reports/ai-subscription/p1-static.log) · [E2E](../tests/e2e/reports/ai-subscription/p1-e2e.log) |
| P2 | 81 项通过 | 31 项通过 | [静态](../tests/e2e/reports/ai-subscription/p2-static.log) · [E2E](../tests/e2e/reports/ai-subscription/p2-e2e.log) |
| P3 | 81 项通过 | 31 项通过 | [静态](../tests/e2e/reports/ai-subscription/p3-static.log) · [E2E](../tests/e2e/reports/ai-subscription/p3-e2e.log) |
| P4 | 81 项通过 | 31 项通过 | [静态](../tests/e2e/reports/ai-subscription/p4-static.log) · [E2E](../tests/e2e/reports/ai-subscription/p4-e2e.log) |
| 最终交付前 | 81 项通过 | 31 项通过 | [静态](../tests/e2e/reports/ai-subscription/final-static.log) · [E2E](../tests/e2e/reports/ai-subscription/final-e2e.log) |

P2 首次运行时，隔离检出的换行差异导致复制过去的 sidecar 指纹校验失败。在隔离检出内重新构建 sidecar 后，两条命令按顺序通过。[P2 首次失败记录](../tests/e2e/reports/ai-subscription/p2-e2e-fingerprint-failure.json)

P4 首次打包 E2E 发现设置页新增第二个模板根节点后，离开设置页时路由过渡挂起。弹窗已移入设置页根节点，mock 增加了从设置页导航到历史页的检查。[P4 首次失败记录](../tests/e2e/reports/ai-subscription/p4-e2e-route-failure.json)

最终验收的首次打包运行在阅读套题复盘阶段遇到本机 WebDriver 连接超时，随后按原顺序重跑两条命令。[首次超时记录](../tests/e2e/reports/ai-subscription/final-e2e-loopback-timeout.json)

P3 在订阅任务的独立快照 `15930c77` 验证，P4 和最终门禁使用实际分支的 T15 提交。测试机上的原始输出和截图位于 Git 忽略的报告目录。[最终 static-ci-report.json](../tests/e2e/reports/static-ci-report.json)

T15 的 Rust AI 套件通过 142 项测试，P4 路由修复后复跑的 16 项订阅单测也通过。PKCE、授权码换取、设备码 403→200、同账号 10 个并发调用只刷新一次、刷新令牌被拒后的状态变更、401 单次重试及额度耗尽均使用本机假服务覆盖。新增的安全检查验证九条命令逐条放行、前端没有 opener 权限，以及 `ai_sub` 持久化对令牌数据的拒绝。[订阅 Rust 单测输出](../tests/e2e/reports/ai-subscription/p4-subscription-rust.log)

## 6. 真实账号手测与登录弹窗

§8 的 1–7 项均待审计人用 ChatGPT Plus 或 Pro 测试账号执行。登录、换取和刷新测试使用 `127.0.0.1:0` 的假服务。以下截图来自开发 mock。

1. 在设置中打开「供应商登录」，选择 ChatGPT（Codex 订阅），阅读并确认风险提示，使用浏览器登录。核对账号卡片的邮箱和套餐，设为默认，批改一篇写作 Task 2，确认 `llm_invocations` 记录用量。
2. 运行 `python -m http.server 1455 --bind 127.0.0.1` 占用端口。再次用浏览器登录，将浏览器最终停留的回调地址粘贴到应用弹窗中，确认登录成功，然后关闭临时 HTTP 服务。
3. 选择设备码登录，在验证页输入弹窗显示的代码，确认应用轮询到成功并显示账号卡片。
4. 保持订阅为默认，完成一次流式 Coach 对话、一次带工具调用的 Agent 会话，以及一次 sidecar 的周 Dream，核对各自结果。
5. 仅用测试账号改坏 keyring 中的 access token，发起调用并确认刷新成功。再改坏 refresh token 并触发一次需要刷新的调用，核对账号变成「需要重新登录」，界面显示「改用 API Key」，应用日志没有令牌或 `Authorization` 内容。完成后重新登录。
6. 用已有的 OpenAI、OpenRouter、DeepSeek API Key 配置各批改一次。新建一条 Responses 和一条 Anthropic Messages 的 API Key 配置，各批改一次。
7. 重启应用，核对订阅账号仍在。让 access token 缺失或接近过期，再发起第一次调用，确认自动刷新并完成请求。

审计时可用调试器只读取 access token 的字节数，记录 T6 是否超过 2,500 字节。用写作请求核对首次 `json_object` 响应或 400 后的重试结果，记录 T11 实际走的路径。两项只需记录长度和状态。

登录弹窗截图 [供应商列表](../tests/e2e/reports/subscription/provider-list.png) · [风险确认](../tests/e2e/reports/subscription/risk-confirmation.png) · [浏览器登录](../tests/e2e/reports/subscription/browser-login.png) · [粘贴回调](../tests/e2e/reports/subscription/pasted-callback.png) · [设备码](../tests/e2e/reports/subscription/device-code.png) · [账号卡片](../tests/e2e/reports/subscription/signed-in-account.png)。

重新生成截图时，在 Windows 装好项目所需的 Edge WebDriver，在第一个终端启动 mock，再在第二个终端运行脚本。

```powershell
# 终端 1
$env:VITE_TAURI_MOCK = '1'
npm --prefix apps/writing-vue run dev -- --host 127.0.0.1 --port 4318

# 终端 2
python developer/tests/e2e/suite_subscription_ui.py
```

## 7. 共享运行时审计

```text
> git grep -n 'if.*codex' -- src-tauri/src/ai/runtime.rs
[无输出，退出码 1]
```

运行时通过插件接口调用 `prepare()`、`auth()` 和 `classify_error()`。Codex 的请求与错误规则在 `src-tauri/src/ai/subscription/codex.rs`。应用层保留原有模型调用入口，由配置加载器将订阅账号接入共享漏斗。

## 8. 四类错误的 API Key 跳转

四类 mock 错误均验证可通过「改用 API Key」打开设置中的 API 配置表单。

| 错误 | 截图 |
| --- | --- |
| 需要重新登录 | [needs_relogin.png](../tests/e2e/reports/subscription/needs_relogin.png) |
| 额度用完 | [quota_exhausted.png](../tests/e2e/reports/subscription/quota_exhausted.png) |
| 登录失败 | [login_failed.png](../tests/e2e/reports/subscription/login_failed.png) |
| 后端拒绝 | [backend_rejected.png](../tests/e2e/reports/subscription/backend_rejected.png) |

## 9. 独立审计与修复复核

独立子代理分别审计凭据与登录、运行时协议、设置与写作恢复。由其他子代理修复后，再独立复核。最后一轮复核确认定向重登、退出后返回普通登录入口，以及待提交的 API Key 设置导航均无未解决的阻断问题。

| 提交 | 修复 |
| --- | --- |
| `c8231e27` | Windows 凭据按 UTF-8 字节保存并兼容旧 UTF-16LE 条目。刷新写失败时保留同一次轮换的待写状态。退出原子清除默认配置镜像，迟到的模型响应无法恢复缓存。 |
| `d76b3802` | 自定义端点的增量输出先缓冲。空回复、未完成的协议响应及无效正文按错误处理并保留订阅恢复提示。明确的零用量与缺失用量分别处理。 |
| `6f7aa42b` | 写作详解降级时保留评分与历史结果，订阅失败显示 API Key 恢复。修复重复打开设置、重登后的陈旧错误、账号退出成功后误报失败。 |
| `324e9066` | 手动回调、浏览器回环与设备码共用登录截止时间。完成前校验账号仍存在。Responses 校验流式终态对象，Anthropic 校验消息是否完整结束。 |
| `617280fd` | 重登绑定所选账号，换票期间退出或错选身份均不会写回。修复定向重登返回入口和设置导航未提交时被评分结果抢占的时序。 |

Anthropic 流终态检查依据消息事件顺序和停止原因，Responses 检查依据完成事件的 `response` 字段。 [Anthropic 流式消息](https://platform.claude.com/docs/en/build-with-claude/streaming) · [Anthropic 停止原因](https://platform.claude.com/docs/en/build-with-claude/handling-stop-reasons) · [OpenAI Responses 流式事件](https://developers.openai.com/api/reference/resources/responses/streaming-events)

首轮集成提交 `6f7aa42b` 通过 81 项静态检查、31 项打包端到端检查和 22 项写作数据库测试。最终定向账号提交中的 25 项订阅 Rust 测试通过，包括独立 Windows 测试凭据、退出与重登竞态和本机延迟令牌服务。 [首轮静态报告](../tests/e2e/reports/ai-subscription/audit-round1-static-ci-report.json) · [首轮打包报告](../tests/e2e/reports/ai-subscription/audit-round1-e2e-report.json) · [首轮写作数据库测试](../tests/e2e/reports/ai-subscription/audit-round1-writing-rust.log)

最终代码提交 `617280fd4d4107146af3e747fb2ccab4b4c0f79f` 依次通过 81 项静态检查和 31 项打包端到端检查。静态检查中的 Tauri 库测试通过 403 项，失败 0 项，6 项沿用既有忽略配置。22 项写作数据库测试、历史结果的 JavaScript 测试、Vue 类型检查和订阅 mock 也通过。mock 验证了定向重登、退出后恢复普通登录、设置导航挂起或被中止时收到评测完成事件，以及四类 API Key 跳转。 [最终静态报告](../tests/e2e/reports/ai-subscription/audit-final-static-ci-report.json) · [最终打包报告](../tests/e2e/reports/ai-subscription/audit-final-e2e-report.json) · [最终写作数据库测试](../tests/e2e/reports/ai-subscription/audit-final-writing-rust.log) · [历史结果测试](../tests/e2e/reports/ai-subscription/audit-final-writing-js.log) · [Vue 类型检查](../tests/e2e/reports/ai-subscription/audit-final-vue-typecheck.log) · [最终订阅 mock](../tests/e2e/reports/ai-subscription/audit-final-subscription-ui.log)

真实账号确认仍按第 3、4、6 节执行。
