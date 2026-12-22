# 爱听写连接排查 #377

2026-12-22 · 发布版 `evo-v0.1.5`（`323892d6`）与 `debug`（`67132abe`）

## 目前能确认什么

**可以直接从原站响应取得题源。** 登录后在[学习中心](https://www.idictation.cn/main/book)观察到目录和试卷详情是分开的 JSON 请求。一次剑雅 A 类目录响应可以生成读、听、写三个列表。打开一科后才拿到对应题面。仅打开首页不足以取得完整试卷。

**[反馈 #377](https://github.com/sallowayma-git/IELTS-practice/issues/377) 的根因仍未确定。** 反馈缺少错误原文、截图和失败步骤。未登录时学习中心返回 HTTP 200 后跳到登录页。重新登录后，网页的账号、词书和真题请求都成功。内置浏览器与 EVO 的专用 WebView 不共享登录状态，原站成功也不能证明 EVO 自行构造的请求成功。此次未在报告者环境复现。

0.1.5 已包含 `138b3b17`，入口文件改名不会直接触发旧版的版本拒绝。从 0.1.5 到本次基线，账号验证及词书请求没有实质变化。现有桥仍会读取网页入口脚本，且在当前文档中缓存解析结果。这一依赖和业务接口兼容性要分别排查。

## 2026-12-22 登录后实测

用户自行完成登录。通过内置浏览器操作原站页面，观察该标签页自然发起的同源 XHR。在内存中对照 `values` 的结构、数量和关联关系。下列样本均为 HTTP 200、业务状态 0。表中省略公共前缀 `/api/study/`。没有复制登录会话、重放请求或保存完整响应。

| 原站动作 | 响应路径 | 实测结果 |
| --- | --- | --- |
| 打开学习中心 | `customer/v1/login/msg` | 有效数字 ID、字符串会员状态。页面可能重复查询账号 |
| 回到学习中心 | `lexicon/v1/group/list` | `s_id=2`，共 7 条，其中 6 条为词书，6 个 ID 唯一 |
| 打开词书 → 留学 / 雅思 | 同上 | `s_id=158`，289 本词书，ID 唯一，均有名称、章节数量与购买标记。两种目录均带 `scene_type=1`、`check_data=1`，与 EVO 相同 |
| 点开“号码与编码” | `lexicon/v2/chapter/list` | 1 组 3 章，归属一致，分别为 12、9、6 词。只查看章节目录 |
| 真题 → 机经 A 类 | `zhenti/v1/combined/jijing/list` | 180 个听力试卷 ID，693 个 Part。其中 164 套有 4 个 Part，5 套有 3 个，11 套有 2 个 |
| 真题 → 剑雅 A 类 | `zhenti/v1/combined/jianya/list` | 18 本、72 套。三科各有 72 个唯一的数字试卷 ID，72 套都提供两道写作题纸 ID。重复进入计数一致，未包含完整题面 |

### 同一套试卷的三次详情读取

选择剑雅 21 Test 2，逐科打开后返回。三科的 `test_id` 都与目录选中项相符。读听的 Part、题组及逐题 ID 均有效且在各自层级唯一。每科 40 个题号覆盖 1–40，Part 题号清单与题组顺序一致，40 个 `display_answer` 均非空。未输入答案或交卷，观察期间没有捕获到交卷或草稿请求。站点自身可能记录访问、最近练习或时长。

| 科目 | 详情路径 | 本次取得的数据 | 当前 EVO 的兼容缺口 |
| --- | --- | --- | --- |
| 阅读 | `yuedu-zhenti/v1/jianya/test/show/{id}` | 3 篇、9 组、13＋13＋14 题。第一、三篇用段落数组，第二篇按 A–G 顺序取正文 | 第 20–21 题是原站类型 7，五选二，共享 5 个选项。两条标准答案相同，均为逗号分隔的组合。[题型映射](../../plug/idictation/exam.rs#L118)缺少此分支 |
| 听力 | `zhenti/v1/test/show/{id}` | 4 个 Part、9 组、每 Part 10 题。138 条带起止时间的原文，含整卷音频地址，未验证音频播放 | 第 15–20 题同为类型 7，实际是地图题，题组含必需图片。[题型映射](../../plug/idictation/exam.rs#L118)和[题图检查](../../plug/idictation/exam_markup.rs#L13)均未支持 |
| 写作 | `xiezuo-zhenti/v1/test/show/{id}` | 两道题干齐全，书册和两个题纸 ID 均与目录相符。Task 2 无图 | Task 1 的唯一 PNG 地址来自 `xxf-audio.oss-cn-beijing.aliyuncs.com`，会被[同源图表检查](../../plug/idictation/product-bridge.js#L95)拒绝 |

以上是原站数据与现有代码的对照，尚未通过桌面端逐题复现。它们发生在选择试卷之后，不能解释账号验证失败。

**题型必须按科目和类型联合识别。** 阅读五选二还要核对[分组提交](../../plug/idictation/exam.rs#L362)与[逐题回执](../../plug/idictation/exam_result.rs#L108)如何对应。没有真实回执前，不能只加一个题型分支就宣称可交卷。听力地图和写作图表应分别核对来源、类型、尺寸与内容，不能为兼容直接放开所有外域。

## 一次连接涉及四次业务请求

| 顺序 | 调用位置 | 成功条件 |
| --- | --- | --- |
| 1 | [连接按钮](../../plug/idictation/IdictationAccountPanel.vue#L50) → [idictation_connect](../../plug/idictation/service.rs#L107) | 专用窗口就绪、账号响应带有效 ID，随后收起窗口 |
| 2 | [idictation_books](../../plug/idictation/service.rs#L149) | 读取目录前复核账号 |
| 3 | 同一命令中的 books | 取得所选范围的词书数组 |
| 4 | 同一命令中的 verify_vocabulary → catalog | 复核仍是同一账号，再验证目录、建立授权 |

第一步成功后，设置页立即加载“我的词书”。看到“账号已验证”开头的错误应先查第 2–4 步。阅读和听力题库单独验证账号，不依赖词书加载成功。

### 两个会干扰定位的行为

- [桥接错误分类](../../plug/idictation/product-bridge.js#L620)优先检查页面是否停在登录路由。即使是 HTTP 429、服务异常或解析失败，也可能显示会话过期。其他多种失败又都进入[通用登录和权限提示](../../plug/idictation/transport.rs#L197)。
- [窗口轮询](../../plug/idictation/transport.rs#L172)把结果尚未就绪和请求槽消失都看成空值。若原站发生整页导航，旧请求槽随文档消失，客户端可能等满 55 秒。单页应用的路由变化本身不会销毁文档。

## 静态引用与实测差异

公开 [入口模块](https://www.idictation.cn/assets/index-a7b260e0.js) → [学习中心](https://www.idictation.cn/assets/index-9bd98a02.js) → [套题模块](https://www.idictation.cn/assets/index-ace7a4ed.js)。文件名仅用于复查，后续部署可能移除这些文件。网页代码和实际请求都显示剑雅套题分支传 `with_practice_summary: 1`。[阅读](../../plug/idictation/reading.rs#L158)、[听力](../../plug/idictation/listening.rs#L231)、[写作](../../plug/idictation/writing.rs#L280)均传空对象。没有对原站重放对照请求，无法断言该参数是必填项。

## 减少后续适配

1. 先保留可定位的失败信息。在现有连接提示中区分页面加载、账号验证、目录读取、账号复核和字段校验。优先展示明确的 HTTP 限制、网络错误或非 JSON 响应。只返回阶段、操作名、数值状态和错误类别，不保存正文、身份、请求头、查询参数或题目内容。
2. 复用[专用 WebView](../../plug/idictation/transport.rs#L13)的原站会话。借鉴九分学长的[统一请求分类](../../plug/jiufen/service.rs#L192)和[目录归属校验](../../plug/jiufen/catalog.rs#L109)。保留读取前后账号核验，区分登录成功与某个目录不可用。九分使用独立 API 与令牌，认证方式不能直接套用。
3. 用浏览器观察原站自然产生的只读请求。先在开发侧按业务动作核对同源路径、状态、字段类型、目录层次和数量。网页结构、样式、脚本文件名或压缩符号变化，且这些业务信息不变时，不应要求发版。发现新路径时只报告差异，不把它直接加入生产白名单。
4. 若原站已经加载了本次用户选择的目录，评估复用该次响应。只接受当前账号、当前页面与相同范围的结果，经过现有字段投影和 Rust 校验。原站不一定请求所有分类，单靠被动观察无法覆盖跨页详情，也不能用缓存账号替代写入前核验。交卷、收藏、保存和练习提交不自动重试。

## 在桌面端接收原站数据流

仓库锁定了 Tauri 2.11.5 和 webview2-com 0.38.2。应把“网页怎样发出请求”和“EVO 怎样校验收到的题目”分开。开发时用内置浏览器观察原站动作，发布时复用专用窗口，不需要用户安装调试工具。

| 入口 | 能力与限制 |
| --- | --- |
| [Tauri on_web_resource_request](https://docs.rs/tauri/2.11.5/tauri/webview/struct.WebviewWindowBuilder.html#method.on_web_resource_request) | 仅覆盖 Tauri 协议，不能用来读取爱听写 HTTPS 响应 |
| [WebView2 WebResourceResponseReceived](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_2#add_webresourceresponsereceived) 和 [GetContent](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2webresourceresponseview#getcontent) | Windows 原生事件可以观察响应并异步取得内容。适合在独立窗口中按操作接收特定 JSON，不改网页网络函数。需在首次导航前注册，窗口销毁时撤销 |
| [Tauri initialization_script](https://docs.rs/tauri/2.11.5/tauri/webview/struct.WebviewWindowBuilder.html#method.initialization_script) | 跨平台备选。在主文档初始化时为同源 XHR 和 fetch 加观察逻辑。需要保证原页面照常接收响应，且不能把整份响应暴露到主窗 |

### 最小接入范围

1. 在用户发起读取时限定窗口、账号会话代次、操作和材料范围。只在范围匹配时接收一次新鲜响应。拒绝其他来源、重定向、非成功业务状态、过大响应和缺少关键字段的内容。登录、支付、写入、复盘和统计不采集。不要读请求头或保存整份网络记录。
2. 目录按入口区分。词书和精听共用 `group/list`，不能仅凭路径或 `type=lexicon` 识别分类。剑雅的读听写共用套题目录，可在同一账号下从同一份响应投影出三个列表。切换账号或离开对应页面后，未完成的接收作废。
3. 仅接受目录内选定的试卷或章节。详情响应里的试卷 ID 必须匹配目录授权。[现有转换器](../../plug/idictation/exam.rs#L146)还要求阅读 3 篇、听力 4 个 Part、题组和逐题 ID 不重复、题号完整、题型受支持、标准答案非空。复用这些校验，不能根据数组长度猜题面有效。
4. 原站没有发出目标请求时，先提供“在原站选择试卷”的显式入口。拒绝把没收到响应判成空题库或会话失效。需要纯后台按需读取时，保留已核验的接口路径，禁止自动试探未知接口或重放写操作。

### 历史样本可提供哪些题源字段

按[认证观察](idictation-live-research-20261120.md)中剑雅 21 Test 1 的[脱敏样例](../tests/fixtures/idictation/observed-exams.json)逐层统计 `parts[].question[].list[]`。两科各有 40 个不同题目 ID、40 个不同题号，所有题的 `display_answer` 都非空。无需从页面正文或渲染后的输入框反推题号。答案保留在判分和复盘所需的受限数据中。

| 科目 | 各 Part 题量 | 题组数 | 原站题型编号 |
| --- | --- | --- | --- |
| 阅读 | 13、13、14 | 8 | 1、2、3、5、8、10 |
| 听力 | 10、10、10、10 | 7 | 1、2、5、8 |

这是历史证据，不能代替当前登录态实测。原站可能自动统计学习时间、保存草稿或触发购买流程，不应为收集资料遍历整站。

## 下一步如何定位 #377

- 在同一个 EVO 专用窗口、同一账号下，分别记录原站正常加载和 EVO 主动验证的阶段与状态。两者都失败先看导航、网络或会话。只有 EVO 请求失败再核对请求构造。两者都成功却在本地失败，检查字段投影和 Rust 校验。
- 桌面端独立核实同一次连接的失败阶段。现有[连接专项](../tests/e2e/idictation_connection_flow.py#L43)的登录态检查以阅读目录为主，匿名分支[把所有目录拒绝都标为需要登录](../tests/e2e/idictation_connection_flow.py#L168)，不能据此排除网络故障或接口变动。
- 验证边界包括会话过期、登录页上的 HTTP 429、HTTP 200 返回 HTML、整页导航、账号切换和目录结构变化。未取得有效账号及目录前，不能将原站页面可达记作 EVO 连接成功。
