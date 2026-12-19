# 平板访问（LAN）

默认关闭的功能：桌面端在局域网开一个 HTTP 服务，平板浏览器加载同一份前端，所有 Tauri 命令经桌面端 webview 转发。不写数据库、不改 schema、不持久化任何开关。

## 结构

| 部分 | 位置 |
|---|---|
| 服务、鉴权、白名单、事件中枢 | `src-tauri/src/lan/`（`server.rs` 路由，`guard.rs` Host/Origin，`auth.rs` 配对与会话，`allowlist.rs` 命令白名单，`hub.rs` SSE 重放缓冲，`bridge.rs`/`channels.rs` 流式 Channel） |
| 平板端传输层与配对页 | `src-tauri/src/lan/web/{shim.js,pair.html,pair.js,pair.css}`（`include_str!`） |
| 桌面端设置卡片与接管提示 | `apps/writing-vue/src/modules/settings/Lan*.vue`、`composables/useLanState.js` |
| 平板端功能关闭 | `apps/writing-vue/src/utils/lan-mode.js`（所有页面级开关都在这里） |
| 桌面命令 | `lan_status` / `lan_start` / `lan_stop` / `lan_disconnect` / `lan_resolve_pair`，只在桌面 webview 可用，不在白名单里 |
| 测试 | `developer/tests/rust/lan_*.rs`（随 `lan::tests` 编译）、`developer/tests/js/lan*.test.mjs`、`developer/tests/e2e/lan_tablet_flow.py` |

接口约定：`GET /pair` 配对页；`POST /__lan/pair` 用 6 位码或二维码 token 换会话 cookie；`POST /__lan/invoke` 执行命令；`GET /__lan/events` 是 SSE（Channel 消息与两个日记事件，`Last-Event-ID` 续传）；`GET /__lan/audio/<id>` 听力音频（Range/206）。除配对页和它的静态文件外，所有 `/__lan/` 端点缺会话一律 401 `lan.session-lost`。

## 接管顺序

配对码或二维码通过校验后，服务器为这次 HTTP 请求保留唯一名额，轮换配对码。此时桌面的 `lan_status` 只有 `pendingPairId`，没有设备会话。桌面通过正常路由离开当前页，让保存和离页守卫完成。成功进入设置页并锁定桌面后，桌面调用 `lan_resolve_pair` 批准对应的请求。原请求仍在等待时才能取得会话 cookie。

离页被否决、守卫抛错、请求取消、断开访问或等待超过 30 秒都会释放名额。平板在收到 HTTP 412 后可用最新配对码重试。只有已建立的会话被收回时才刷新桌面。

## 安全边界

- 端口优先 47821，被占用则换空闲端口；监听 `0.0.0.0`；明文 HTTP。
- 一次只允许一台设备。配对码 6 位，错误次数过多会锁定一段时间；收回控制会换码、换 token、吊销会话并关闭事件流。
- 所有请求先检查 `Host`（必须是 IP 字面量或 localhost，且端口相符，防 DNS 重绑定）；非 GET 必须是 `application/json`，带 `Origin` 时必须与 Host 一致。
- **命令白名单是唯一的权限边界。** 转发的调用带着主窗口的全部权限，所以不在 `allowlist.rs` 中的命令一律在到达 webview 之前被拒绝（`lan.forbidden`）。`plugin:*` 和 `lan_*` 永远不进白名单。
- 少数命令只在特定参数下安全（`list_settings` 限命名空间、`upsert_setting` 限键、`vocab_remove_list_items` 必须带 `itemId`、`coach_notebook_preference_queue` 只允许 `list/seen/undo`）。`permits` 检查的就是被转发的那个 `Value`，读不懂的参数按拒绝处理。
- 前端页面的隐藏（`lan-mode.js`）只是体验层，不是安全措施。

## 给白名单加一个命令

1. 确认该命令平板确实需要，且不会泄漏密钥、不会改 AI 配置/数据库级别的状态、不会写任意路径、不会打开系统窗口或调用 `plugin:*`。
2. 在 `ALLOWED` 里按字母序加入名字（用 `binary_search`，乱序会失效；单测会检查排序）。
3. 命令只在部分参数下安全时，在 `permits` 里加参数检查，并在 `developer/tests/rust/lan_allowlist.rs` 补通过与拒绝两组用例。
4. 页面需要而命令不能放行时，不要放宽白名单，改在 `lan-mode.js` 关闭对应入口。
5. 跑 `cargo test --workspace --locked` 和 `python developer/tests/e2e/lan_tablet_flow.py`，后者会列出本次运行中每个 `lan.forbidden`。

## 已知限制

- 桌面窗口必须保持运行：命令经主窗口 webview 转发，窗口被关闭时平板得到 `lan.unavailable`。
- 平板端没有设置页、爱听写、批量删除/清空/CSV 导出、恢复生词进度、阅读 AI 对比；这些在 `lan-mode.js` 里关闭。
- SSE 重放缓冲有上限（`hub.rs` 的 `REPLAY`），平板休眠太久后错过的更早的流式片段不会补回，页面需要刷新。
- 没有 TLS：只适用于可信网络。Windows 防火墙首次会询问，需要用户自己允许专用网络；路由器的客户端隔离会让平板连不上。
- 浏览器端在非安全上下文运行（没有 `crypto.randomUUID`、Service Worker 等），`shim.js` 补了前者。
- 真机行为（iPadOS Safari 的触摸选中、音频自动播放策略、后台标签休眠、横竖屏切换）自动化无法确认，需要真机试一遍。
