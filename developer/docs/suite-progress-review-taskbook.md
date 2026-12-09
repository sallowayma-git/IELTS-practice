# 任务书：套题进度页只用于续做 + 整套复盘把空间还给正文

> 日期：2026-12-04 ｜ 基线分支：`codex/reading-suite-alignment`（接在上一份任务书 `suite-practice-alignment-taskbook.md` 之后）
> 范围：只改前端路由入口和 `PracticeReadingSuiteReviewPage.vue` 的布局。不动 Rust，不改题内作答 UI。

## 0. 结论先行
- **核心判断：✅ 值得做。** 两个问题都是实际看到的：
  1. 进度页（`PracticeReadingSuitePage`，“套题记录 / PASSAGES”那页）从 6 个地方都能进来，包括**整套交卷之后**。可交卷后用户要看的是复盘，不是进度。
  2. 复盘页的正文区只剩下不到半屏。上方的篇章按钮行和 40 个题号按钮，跟嵌入题页底部栏的功能完全重复。AI 复盘区块还默认展开。
- **原则：** 进度页只在“续做未完成套题”时出现；复盘页的切篇和跳题只走底部栏 + 右侧箭头，与上一份任务书保持一致。

## 1. 进度页现在的入口（全部列出）
| # | 入口 | 位置 | 改成 |
|---|---|---|---|
| E1 | 经典模式最后一篇交卷，整套完成 | `modules/practice-reading/useReadingModeFlow.ts:278`（`maybeAdvanceSuitePassage`） | 进 `PracticeReadingSuiteReview` |
| E2 | 交卷恢复时发现整套已完成 | `useReadingModeFlow.ts:310`（`recoverSuiteSubmission`） | 进 `PracticeReadingSuiteReview` |
| E3 | 模拟模式整套交卷 | `useReadingModeFlow.ts:339`（`submitAnswers` 的 workflow 分支） | 进 `PracticeReadingSuiteReview` |
| E4 | 题页“返回套题进度”（`returnRoute` / `returnLabel`，旧版题面不可用的横幅也用它） | `views/PracticeReadingPage.vue:850-854` | 有历史来源就回历史，否则回练习库；文案改成“返回练习记录 / 返回练习库” |
| E5 | 复盘页头部的“整套概览”链接 | `views/PracticeReadingSuiteReviewPage.vue:5` | 删掉。复盘页本身就是整套概览 |
| E6 | 练习库“继续套题”区块的兜底分支 | `views/PracticeLibraryPage.vue:53-55,833-842` | 见 §2 T2 |
| 保留 | 练习记录里未完成套题的卡片（“继续练习”按钮） | `modules/history/records.js:133`（非 completed 进 `PracticeReadingSuite`） | **不变**。这就是进度页唯一的正门 |

整套交卷后要先 `await` 后端返回的 `completed` 状态，再跳转。复盘页 `load()` 读的是已提交数据，跳早了会看到空数据。

## 2. 任务清单（每项一个提交）

**T1 交卷后直达复盘（E1–E3）**
- 三处 `router.push({ name: 'PracticeReadingSuite' … })` 改成 `router.replace({ name: 'PracticeReadingSuiteReview', params: { sessionId }, query: { suiteSessionId: sessionId } })`。用 replace，浏览器后退就不会回到已经交卷的题页。
- `PracticeReadingSuitePage.vue` 里 `suite.status === 'completed'` 的分支（“套题结果”标题、“整套复盘”按钮）保留，兼容旧链接，不用删。

**T2 未完成套题只从练习记录进**
- 删掉练习库的“继续套题”区块（`PracticeLibraryPage.vue:53-55`）和 `resumeSuiteRoute`，`activeSuites` 不再用的话也一起删。
- 练习记录卡片已经会显示“进行中 x/3 · 继续练习”，点开进进度页（`records.js:133`）。这条路径不改，只验证。
- 进度页的“继续当前篇”按钮是续做主按钮，保持不变。

**T3 题页返回路径（E4）**
- `returnRoute`：有 `historyReturnPath(route)` 就回历史，否则回 `PracticeLibrary`。`returnLabel` 的“返回套题进度”这一档删掉。
- 底部栏 Exit（上一份任务书 T2 给套题加的）走同一个返回路径，存草稿逻辑不变。

**T4 复盘页布局（E5 + 截图问题）**
- 删 `suite-review-parts`（P1/P2/P3 按钮行）：切篇交给嵌入题页的底部栏和右侧箭头。上一份任务书已经通过 `reviewDisplayMaps` + `suite-review-part` 事件接好了。
- 删 `suite-review-question-nav`（筛选下拉框 + 40 个题号）：底部栏在复盘模式下已经按 correct / incorrect 着色，点题号也能定位。跟着删掉没人用的 `filter`、`questions`、`blank`。`jump()` 和 `allQuestions` 还被 AI 证据链接用着，**保留**。
- 头部压成一行：左边“整套复盘 · 模式 · 分数 · 用时”；右边“练习记录”、重做模式选择框、“重做这套题”。删掉“整套概览”。
- “整套 AI 复盘”和“同套历次对比”默认**折叠**（去掉 `open`），收在头部下方一行里。展开后最高 40dvh，内部滚动，不再把题页挤下去。
- 目标：1440×900 下，嵌入题页（`#runified-root`）高度 ≥ 视口的 70%。现在大约 45%。

### 非目标（禁止做）
- 不删 `PracticeReadingSuitePage.vue`；不改 Rust / Tauri command / 历史记录数据。
- 不重做复盘页的视觉风格，只删多余的行、压缩头部。
- 不新建“未完成套题”专区；练习记录里已有的卡片就是入口。

## 3. 防回归（逐条手测）
1. 三种模式最后交卷后都落到整套复盘，数据完整；后退不会回到已交卷的题页。
2. 练习记录 → 进行中的套题 → 进度页 → 继续当前篇 → 草稿恢复。
3. 练习记录 → 已完成的套题 → 整套复盘（路径不变）。
4. 复盘页：底部栏点 P2/P3 的题号能切篇并定位；右侧箭头能切篇；AI 证据链接（`jump`）还能跳；“重做这套题”还能用。
5. 旧版题面不可用：进度页的提示和“结束这套练习”还在（只能从练习记录进）。
6. 单篇、无尽、背诵模式的返回路径不变。
7. 练习库页面删掉区块后没有空白和报错。

测试锚点：`developer/tests/e2e/reading_suite_workflow.py:123-128` 用到 `[data-suite-review-open]`（进度页按钮，保留）和 `.suite-review-parts button`（T4 删了）。把这段改成点嵌入题页底部栏的 `.part-nav-section` 或 `#float-next-btn`，断言用 `route.query.part`。保留 `data-suite-review-workspace`。

## 4. 子代理派发（给执行方 agent）
| 子代理 | 任务 | 只能碰的文件 |
|---|---|---|
| A | T1 | `useReadingModeFlow.ts` |
| B | T2 + T3 | `PracticeLibraryPage.vue`、`PracticeReadingPage.vue` 的 `returnRoute` / `returnLabel` 那一段 |
| C | T4 | `PracticeReadingSuiteReviewPage.vue`、`developer/tests/e2e/reading_suite_workflow.py` |

三个子代理没有共用文件，可以并行。主代理核对 diff，越界的改动打回；验收由主代理亲自做。

## 5. 验证（禁止构建）
- 不跑 `vite build`、`cargo build`、`tauri build`、debug 构建、全量构建，也不跑 `run_static_suite.py` / `suite_practice_flow.py`，留给 CI，报告里写明“未运行”。
- 用 dev server（`.claude/launch.json` 的 `writing-vue`，`VITE_TAURI_MOCK=1`）实测；收尾跑一次 `npm --prefix apps/writing-vue run typecheck`；跑 `reading_suite_workflow.py` 和 `reading_suite_visual_check.py`（BASE_URL 指向 dev server）。
- 截图要等动画结束后再截（上一轮的选题弹窗截图截在了淡入动画中间帧）。
- 验收截图：复盘页 1440×900 首屏，正文占大部分；三种模式交卷后的落点；练习记录 → 进度页 → 续做。

## 6. 防过度工程
- 每个 T 项净 diff 约 60 行以内，T4 以删除为主。
- 同一问题试两次没解决，就记下来跳过。
- 不抽组件、不加偏好项、不改样式体系。

## 7. 完成标准
- [ ] T1–T4 每项一个提交，在 `codex/reading-suite-alignment` 上，不推送。
- [ ] §3 七条逐条手测，附截图路径。
- [ ] typecheck 和两个 e2e 脚本通过，或写明失败原因。
