# 任务书：套题练习切题 / 选题流程回归参考实现

> 日期：2026-12-04 ｜ 参考实现：`F:\workspace\IELTS Atlas`（静态网页版，同一产品的上一代）
> 目标：让 Tauri 版套题的**选题入口**和**切题方式**跟参考实现保持同一套逻辑。题内的作答 UI 照雅思官方机考来做。把多余的自建设计删掉，不新增功能。

---

## 0. 结论先行

- **核心判断：✅ 值得做。** 选题算法后端已经对齐（`crates/ielts-db/src/modes/suite_workflow.rs:84 prepare_suite` 每个 Part 优先抽未做题，全做过就允许重复）。问题全在前端流程：自建了“组卷预览”中间步骤、顶部篇章条、套题中转页，换篇要整页跳路由。官方机考的切题入口是**底部题号栏 + 右侧上一篇/下一篇箭头**，现在这条路被削弱了。
- **原则：只删、只改接线，不重写。** 不动 Rust，不改数据结构，不重写 `PracticeReadingPage.vue`（2373 行，碰了必回归）。

## 1. 参考实现的行为（对齐基准）

| 环节 | 参考实现（`F:\workspace\IELTS Atlas`） | 位置 |
|---|---|---|
| 进入套题 | 一个弹窗：点三种流程之一（模拟 / 经典 / 驻足）**立即开始**；同一弹窗里用下拉框选抽题范围（仅高频 / 高频+次高频 / 全部 / 自由组卷）。随机组卷**没有预览步骤** | `js/app/suitePracticeMixin.js:248 startSuitePractice`、`js/utils/suitePreference.js` |
| 选题 | P1/P2/P3 各抽 1 篇，先抽未做过的，全做过就放宽并提示 | `suitePracticeMixin.js:333-365` |
| 模拟模式切题 | 三篇在同一页。**底部题号栏三个 Part 都显示题号**，点别的 Part 或它的题号就切到那篇并定位到该题；**右侧浮动 ← → 箭头**切上一篇/下一篇；全卷只交一次 | `js/runtime/unifiedReadingPage.js:3598 buildQuestionNav`、`:4063 navigateToPart`、`:4147 attachPassageNavListeners`、`:8084 dispatchSimulationNavigate` |
| 经典模式 | 一篇一篇做，交卷后自动进下一篇；底部其他 Part 的题号是 disabled 状态 | 同上 `canSwitchParts = suite.inline \|\| simulationMode` |
| 驻足模式 | 交卷后**留在当前页**，进入只读回看，再进下一篇 | `unifiedReadingPage.js:7181 enterSubmittedReadOnlyState('stationary-review')` |
| 切篇时的 URL | 用 `history.replaceState`，浏览器后退**不会**一篇篇往回退 | `unifiedReadingPage.js:1888` |

## 2. 现状与差距（Tauri 版 `apps/writing-vue/src`）

| # | 问题 | 位置 |
|---|---|---|
| G1 | 入口多了一步：`SuiteComposer.vue` 先选“自由/随机”，再“生成三篇预览”，再选模式，最后“开始练习”。而对齐参考实现的 `ReadingSuiteSelector.vue` **还在，但没人引用** | `modules/practice-reading/components/SuiteComposer.vue`、`ReadingSuiteSelector.vue`、`views/PracticeLibraryPage.vue:157,861,921` |
| G2 | 题页顶部自建了“套题篇章”条（P1/P2/P3 按钮 + 保存并退出），跟底部栏重复，官方没有 | `views/PracticeReadingPage.vue:194-198` |
| G3 | 底部栏非当前 Part 是占位条，**不显示题号**，只能点 Part 名切篇，不能点题号直达 | `modules/reading-unified/components/UnifiedPracticeNav.vue`（`placeholder` 分支 `questions: []`） |
| G4 | 切篇走 `router.push`：先停计时、存草稿、再跳路由，题页重新挂载，`suite-pause-cover` 可能闪一下；后退键会一篇篇回退 | `PracticeReadingPage.vue:2088 openSuitePart`、`:199 suite-pause-cover` |
| G5 | 右侧箭头 `SuitePassageNav` 是按“复盘导航”命名接线的（`navigateSuiteReview`）。模拟模式作答中是否可见、是否可用，需要实测确认 | `PracticeReadingPage.vue:304-309,2062` |
| G6 | “继续未完成套题”先进套题中转页（`PracticeReadingSuitePage`），还要再点“继续当前篇”；参考实现是直接回到题页 | `PracticeLibraryPage.vue:55` |
| G7 | 驻足模式交卷后跳到单独的 `PracticeReadingSuiteReview` 页，不是留在原页只读 | `modules/practice-reading/useReadingModeFlow.ts:461` |

## 3. 任务清单（按顺序，每项一个小提交）

**T0 实测基线（只读，先做）**
启动 dev server（`.claude/launch.json` 里的 `writing-vue`，带 `VITE_TAURI_MOCK=1`），在模拟 / 经典 / 驻足三种模式下各走一遍：开套题 → 切篇 → 交卷。截图，记下 G4/G5 的真实表现。**如果某个 G 项实测不存在，就跳过它，并在报告里写明。**

**T1 入口回到单弹窗（G1）**
- 练习库的套题入口改用 `ReadingSuiteSelector.vue`：点流程立即开始；下拉框加一项“自由组卷”（走现有 custom 选题流程）。题源下拉（全部 / 内置 / 已导入）是新项目新增的，保留，放进同一个弹窗。
- 随机组卷在前端**依次调用** `suiteWorkflow.prepare` → `suiteWorkflow.start`，用户看不到预览这一步。如果返回了 `repeatedCategories`，用现有的消息/提示机制提示一句即可。
- 不再引用 `SuiteComposer.vue` 后就删掉（先用 grep 确认没有别处引用）。

**T2 删顶部篇章条（G2）**
- 删 `PracticeReadingPage.vue:194-198`。“保存并退出”由底部栏已有的 Exit 承担（`UnifiedPracticeNav` 的 `showExit`），套题时确认 Exit 可见。

**T3 底部栏三个 Part 都显示题号（G3）**
- 数据**已经有了**：`suiteSession.workflow.passages[i].displayMap` 存着每篇的题号映射。把它通过 `suitePartSummaries` 带给 `UnifiedPracticeNav`，非当前 Part 也渲染 `q-item`。
- 模拟模式（以及已完成套题的回看）：点别的 Part 的题号 → `openSuitePart` 切篇，切过去后滚到该题（复用现有 `question` query 或 `scrollToQuestion`）。经典模式：其他 Part 的题号渲染成 disabled，跟参考实现一致。
- 其他 Part 只显示“x of N”和题号，**不做**逐题已答标记（要读其他篇的草稿，代价不值）。
- 不新开组件，改 `partSections` 的 placeholder 分支即可。

**T4 切篇无感（G4、G5）**
- `openSuitePart` 里套题内切篇改用 `router.replace`。
- 套题计时以 suite 为准（`suiteTimerSource`），切篇时不应出现暂停遮罩闪烁，也不应重置时间。只修 T0 实测到的闪烁或重置，不重构计时。
- 模拟模式作答中，右侧 ← → 箭头可见可用，到首篇/末篇时 disabled。可以把 `navigateSuiteReview` 改名为 `navigateSuitePassage`，逻辑不变。

**T5 继续套题直达题页（G6）**
- 练习库“未完成套题”链接直接进当前篇：`PracticeReading` + `suiteSessionId` + `suiteContinue=1`。`PracticeReadingSuitePage` 保留，作为结果/记录页，**不删**（历史记录和复盘都链到它）。

**T6 驻足模式（G7）——可选，T0 实测后再决定**
- 如果 `PracticeReadingSuiteReview` 里嵌的就是同一个题页壳（`embeddedSuiteReview`），有底部栏和箭头，用户感觉上就是“留在原页”，**就不改**。只有出现明显的跳页割裂时，才改成交卷后留在原页只读，用右箭头进下一篇。

### 非目标（禁止做）
- 不改 Rust / SQLite / Tauri command，不加字段。
- 不把三篇做成参考实现那样的单页多槽位（inline slots），那是对 2373 行页面的重写。
- 不改题内作答 UI、配色、纸张风格，不改 `EvaluatingPage` 动画。
- 不加“篇章导航显示/隐藏”这类新偏好项。

## 4. 子代理派发

主代理只做三件事：协调、读 diff、验收。实现交给子代理（`model: haiku`），**一个子代理只做一个 T 项**，prompt 里写清具体文件和行号：

| 子代理 | 任务 | 只能碰的文件 |
|---|---|---|
| A | T1 | `PracticeLibraryPage.vue`、`ReadingSuiteSelector.vue`、`SuiteComposer.vue`（删除） |
| B | T2 + T4 | `PracticeReadingPage.vue`、`SuitePassageNav.vue` |
| C | T3 | `UnifiedPracticeNav.vue`、`PracticeReadingPage.vue` 中 `suitePartSummaries` 那一段 |
| D | T5 | `PracticeLibraryPage.vue:55` 一处 |

- B 和 C 都改 `PracticeReadingPage.vue`，**串行**：B 合完 C 再开工。A 和 D 都改 `PracticeLibraryPage.vue`，也串行。A ∥ B 可以并行。
- 每个子代理交回：改了哪些行、为什么、自测截图路径。主代理用 `git diff` 逐项核对，超出文件范围的改动打回。
- T0 和最终验收由主代理自己在浏览器里做，不外包。

## 5. 防回归

改动前先列出可能受影响的流程，每项至少手测一次：
1. 单篇阅读练习（无 `suiteSessionId`）：底部栏、交卷、复盘不变。
2. 无尽模式、背诵模式（memorize）、iDictation 分 Part（`openReadingPart` 的 iDictation 分支不能动）。
3. 套题三种模式：开始 → 切篇 → 草稿保存 → 交卷 → 结果页 → 整套复盘。
4. 自由组卷（custom）流程。
5. 旧版题面不可用（`assetVersionUnavailable`）的提示和结束套题。
6. 历史记录跳进套题复盘（`HistoryRecordCard` → `PracticeReadingSuiteReview`）。
7. 浏览器后退：套题内后退直接回练习库，不会一篇篇往回退。

保留所有 `data-*` 测试锚点（`data-suite-flow-mode`、`data-reading-suite-*`、`data-unified-practice-nav`、`#float-prev-btn` 等）；`developer/tests/e2e/*suite*` 脚本依赖它们。如果删 `SuiteComposer` 让 `data-suite-random` / `data-suite-prepare` / `data-suite-start` 失效，就同步更新 `developer/tests/e2e/reading_suite_selector_visual_check.py`、`reading_custom_suite_visual_check.py` 里的选择器。

## 6. 验证方式（禁止构建）

**不要**跑 `vite build`、`npm run build`、`cargo build`、`tauri build`、debug 构建、全量构建。`run_static_suite.py` 里有 `cargo check --workspace`，`suite_practice_flow.py` 依赖打包好的 Tauri 产物，这两个**开发期都不跑**，留给 CI 或用户最后跑，报告里写明“未运行”。

开发期只用下面这些：
1. Dev server + mock：`preview_start {name: "writing-vue"}`，热更新，在浏览器面板里实测。
2. 类型检查（不产出构建物）：`npm --prefix apps/writing-vue run typecheck`，只在收尾跑一次。
3. 针对性 Playwright 脚本，指向 dev server：
   - `READING_SUITE_VISUAL_BASE_URL=http://127.0.0.1:5173 python developer/tests/e2e/reading_suite_visual_check.py`
   - `python developer/tests/e2e/reading_suite_selector_visual_check.py`、`reading_custom_suite_visual_check.py`（先读脚本头部的 BASE_URL 环境变量名）
   - 跑不通时，先判断是脚本选择器过期，还是功能坏了。不要为了让脚本变绿去改功能。
4. 验收截图：模拟模式底部栏三个 Part 都有题号；点 P3 第 30 题直接落到 P3 的第 30 题；右箭头切篇无遮罩闪烁；入口弹窗点“模拟模式”直接进题页。

## 7. 防过度工程

- 每个 T 项的 diff 原则上不超过约 80 行净改动。超了先停下来，确认是不是在重写。
- 同一个问题试两次还没解决，就记下现象跳过，在报告里列出来。不要钻牛角尖。
- 能删就不改，能改接线就不加组件，能用现有数据（`displayMap`、`answeredCount`）就不加后端字段。
- 嵌套不超过 3 层。不要为了“统一”去抽公共 composable。

## 8. 完成标准

- [ ] T1–T5 完成；T6 有结论（改或不改，附理由）。
- [ ] §5 的 7 条流程逐条手测，附截图。
- [ ] typecheck 通过；针对性 e2e 脚本通过，或说明失败原因。
- [ ] 报告写明：未运行 `run_static_suite.py` / `suite_practice_flow.py`，交给 CI。
- [ ] 每个 T 项一个提交，在新分支上，不推送、不开 PR，等用户确认。
