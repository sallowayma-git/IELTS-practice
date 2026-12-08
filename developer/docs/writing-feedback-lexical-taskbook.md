# 写作批改升级任务书：片段批注 + 近义词 + 高分词 + 话题词伙

> 版本 v1 · 2026-12-04 · 分支建议：`codex/writing-feedback-lexical`（从 `main` 切）
> 本文同时是需求文档（第 1–4 章）和开发文档（第 5–12 章）。执行方是专属开发 agent，按第 11 章的任务顺序实施，每个任务都有验收标准。
> 竞品参考：ielts9.me 的写作批改页。证据来自它公开的示例批改和前端 bundle，没有提交过任何作文，也没有花积分。**不要把竞品的示例作文、批注原文复制进仓库**，测试夹具必须自己写。

---

## 0. 一句话目标

写作评测结果从「整句高亮 + 几条笼统建议」升级成竞品同级的四个标签页：**批改**（片段级批注，好的地方和要改的地方都标）、**近义词**、**高分词**、**话题词伙**。四项评分每项都补上「怎么提升」。三个词汇功能都能一键加入生词本。只多一次 LLM 调用，而且这次调用和评分并行，总耗时基本不变。

**大作文和小作文都做，同一条流水线，按题型换提示词片段和规则词库。** 小作文另外要先补上「图表数据」：评测时模型必须拿到图表的文字数据（第 5.4 节、T11），否则就不评数据准确性，并且明确告诉用户。

不做（本期范围外，见第 13 章）：范文生成、观点/提纲生成、用视觉模型自动把图表转成文字、写作复盘长报告、提分对比、OCR、翻译按钮。

---

## 1. 竞品反推结论（证据 → 推断）

### 1.1 调用架构

在前端 bundle（`page-*.js`）里找到的接口：

| 功能 | 接口 | 证据 |
|---|---|---|
| 评分（四项 + 综合点评 + 分项点评） | `POST /api/v2/score-stream` | Vercel AI SDK `useCompletion`，流式文本 |
| 片段批注 | `POST /api/v3/comment` | 自定义事件流：`attempt_start` / `reset` / `delta` / `complete` / `translation_ready`；请求体可带 `translationOnly` |
| 高分词 | `POST /api/v2/high-score-words` | 独立调用 |
| 话题词伙 | `POST /api/v2/collocation` | 独立调用 |
| 近义词 | `POST /api/v2/synonym` | 独立调用 |
| 范文 | `POST /api/v2/rewrite` | 必须先有评分；返回 `{essay, reason}`，只生成一次并缓存 |
| 观点 / 提纲 | `/api/v2/view-point`、`/api/v2/outline` | 只拿题目当输入 |
| Task 1 图表 | `/api/v2/task1-vision` | 示例题目里带一段 `Image description`：先把图转成文字，再按纯文本评分 |
| 加生词本 | `/api/add-to-wordbook`、`/api/add-synonym-to-wordbook`、`/api/add-collocation-to-wordbook` | 三个词汇功能各自能入库 |
| 翻译 | `/api/translate-essay-comment`、`/api/translate-collocation` | 「点击翻译」按需调用 |
| 提分对比 | `/api/is-score-improved?hash=` | 和同题上一次的分数比 |
| 连词助手 | 无接口 | 前端静态弹窗，可复制短语 |

编排方式（函数 `ri`）：作文保存拿到 hash 后，`Promise.all` **同时发 5 个请求**：score、comment、high-score-words、collocation、synonym。任何一项为空就弹「评分出错，再试一次」，最多重试 3 次。历史记录只补缺失的那几项。所有 `/api/v2/*` 和 `/api/v3/comment` 都走 RSA-OAEP + AES-GCM 加密传输，所以看不到提示词原文，只能从输出反推。

### 1.2 各功能的输出结构（嵌入的示例数据）

```text
comments[]:   { originText, uuid, comment(EN), commentCN, type: "good" | "bad" }
words[]:      { replacedWord, replacedWordSentence, newWord, newWordExample, replaceReason, fixedCollocation, addedToWordbook }
synonyms[]:   { originalWord, originalWordSentence, synonymWords: "a/b/c", meaning: "v. 中文释义" }
collocationResult[]: { category, categoryTranslation, collocations[]: { text, example, textTranslation, exampleTranslation } }
scoreResult:  { band, completion, coherence, lexicalResource, grammaticalRangeAndAccuracy,
                consultantComment(HTML: Strengths/Priorities/列表/练习), *Comment, *CommentTranslation }
```

### 1.3 每个功能是 AI 还是规则？（回答「是不是规则匹配」）

| 功能 | 判断 | 依据 |
|---|---|---|
| 批注 | **AI，一轮生成**（2026-12-04 实测已修正之前的推断） | 示例里「这里已有句号，问题是缺空格」「倒装本身成立，问题是时态」这类表达，原先推测是第二轮校验在纠正第一轮。实测发现批注是一次流式生成的，没有 `reset`，最终文本和流式文本逐字相同。所以这些表达来自**提示词里的校准规则**；`reset` / `attempt` 只是失败重试。线上只返回英文，中文是用户点「翻译」时才另调接口生成。详见 `ielts9-live-probe-20261204.md`。 |
| 高分词 | **AI** | `replaceReason` 结合上下文（「'Choosing to' 本身就正确」「先说清结论推荐的是什么」），例句也是现写的，不是查表能得到的。 |
| 近义词 | **AI（大概率用便宜模型）** | 选的是短语级单位（`try to discover`、`yearn to`），释义带 `phrv.`，而且按上下文取义（witness 释义是「目睹，经历，见证」）。查词典给不出短语词性和按语境裁剪过的释义。 |
| 话题词伙 | **AI 抽取为主，不是固定词库** | 3 个分类里 8/13 条直接取自用户原文（`save time to learn new things`、`yearn to taste`、`pick up a new hobby`）。只有 `break the daily routine`、`barriers to change`、`develop existing skills` 这类是补充的。固定词库不会收 `save time to learn new things` 这种低价值短语。分类名（Travel & Exploration…）可能来自固定列表，但条目是生成的。 |
| 连词助手 | 规则 / 静态 | 没有接口。 |

**结论：** 用户的直觉（近义词/高分词/词伙是规则匹配）在竞品身上不成立，它们都是 LLM 生成的。但这个直觉对我们是对的方向：**我们用「规则预选 + 一次合并 LLM 调用 + 静态话题词库」来做，比竞品便宜，而且没有 API key 时也能出一部分内容。**

### 1.4 从竞品输出里提炼的提示词规律（写进我们的提示词）

1. 批注锚点是原文里 **3–8 个词的短片段**，不是整句。
2. 正面批注大约占 20–25%，每条都说清楚「为什么好」。
3. 每条问题批注 = 判断 + 原因 + 一个具体改法（改写放在引号里）。
4. 校准规则很严：语法正确的不判错，只说「可以更好」；把标点/空格问题和语法问题分开；不推荐为了显得高级而替换简单词（竞品原文意思是「准确和自然搭配比显得复杂更重要」）。
5. 高分词带 `替换原因 + 新词例句 + 常用搭配`。如果原词本来就对，要明说「原词也正确」。
6. 话题词伙按主题分组，每条带例句和中文。

### 1.5 小作文（Task 1）怎么做的

证据来自 `aw.task1` 示例数据和提交函数 `rh`：

- **提交前必须有图表文字描述。** Task 1 没传图片会报错「Please upload an image file for task 1」，描述没生成也会报错「Chart analysis failed, please retry」。图片先走 `/api/v2/task1-vision`，转成一段 `Image description`，内容是逐项数字（"In the UK, expenditure on leisure increased significantly from 27% to 34%…"）。然后把 `题目 + <img> + Image description` 拼成新的「题目」，后面 5 个调用都只看这段文字。**所有下游模型都没有看图，看的是描述文字。**
- 批改多了一类「数据准确性」正面批注："Accurately reports the UK's leisure increase from 27% to 34%"。这只能拿作文去对照描述里的数字才能写出来。
- 小作文问题批注集中在：时间区间介词（`between 1980 to 2008`）、正式度（`&` → `and`）、数据句时态（`keep the lowest level` → `remained`）、被动（`ranked second` → `was ranked second`）、`which` 指代不清。
- 话题词伙分成两类：**图表主题词**（"Household Spending"：household expenditures、spending patterns…）和 **数据描述语言**（"Formal Writing Style"：over a period of、remained at the lowest level、was ranked second、remained stable）。
- 近义词以趋势动词和占比表达为主：`account for → constitute/represent/comprise/make up`、`rose → increased/climbed/grew`、`saw a decrease → experienced a decline…`。**这一类是真正可以用规则词表做的。**
- 评分字段名一样（`completion` 在界面上标为 TA），四项点评关注点：TA 看概述、两个国家和两个年份是否都覆盖、数字是否准确、比较是否系统、是否保持客观不加个人观点；CC 看「概述 → 分国家细节」的顺序、概述是否单独成段、各国顺序是否一致；LR 看数据描述词和趋势词是否多样；GRA 看数据句时态和比较结构。

### 1.6 右侧评分点评的结构 → 反推评分 / 点评提示词

大作文示例（2026 年生成）的 `scoreResult` 结构非常固定：

```text
consultantComment (HTML):
  <h4>Strengths</h4><p>引用原文作为证据（双引号），列出相关观点</p>
  <h4>Priorities</h4><p>最大的问题 + "Clarify these ideas instead of relying on more elaborate vocabulary."</p>
  <ul><li>3 条可以直接操作的改法</li></ul>
  <p>Practise …（一个具体练习）</p>
每项点评 (HTML)，固定两段：
  第 1 段 = 判断：引用原文说明做得好和不好的地方
  第 2 段 = 怎么改：给具体改写；GRA 用 <ul> 逐条列错误 + 改法，最后一句给自查方法
*Translation：逐句忠实翻译，保留 HTML 结构，英文引文去掉引号直接嵌在中文里
```

从文字里能反推出的提示词规则：

| 现象（示例原文） | 反推出的规则 |
|---|---|
| 每项点评都在引号里引用原文 | 每个判断都要引用原文证据 |
| "This is not a subject-verb agreement error in 'did'." / "'to the' is not inherently wrong" | 纠错时要说清错在哪里、哪里**没有**错，防止误判和过度纠错 |
| "makes the final position uncertain rather than proving that it has reversed" | 区分「不清楚」和「自相矛盾」，不能夸大问题 |
| "a hypothetical traveller could revisit…" | 举例要标明是假设的，不能替学生编经历 |
| "the displayed response is one paragraph" | 原文分段可能在粘贴时丢失，措辞要留余地 |
| LR、Priorities、高分词理由里反复出现「不要自动把简单词换成长词」 | 全局规则：准确和自然搭配优先于显得复杂 |
| GRA 点评里列的错误和片段批注一一对应 | 点评和批注共用同一份问题清单（同一次调用，或者有共享的校验步骤） |
| 点评里不写分数理由（没有 "band 6 because"） | 评分和点评分开：分数先定，点评只解释、只教怎么改 |

**竞品的提示词迭代过（这一点对我们最有用）：** 小作文示例是 2024-05 生成的（数据里带 `createdAt`），风格明显是旧版：
- 高分词推荐 `increased → escalated`、`categories → sectors`，理由是 "more advanced vocabulary"。这正是新版明令禁止的炫技换词。
- 综合点评写 "To reach Band 7, focus on: … More sophisticated vocabulary (plummeted, surged)"。
- 中文翻译是口语化的意译（「看得出来你下了功夫」「想冲 7 分的话」）。

2026 年的大作文示例把这些全改了：禁止炫技换词、加了上面整套校准规则、翻译改成忠实直译。旧版小作文示例里还有拼凑痕迹：同一句点评复制给了两个片段（uuid 5 和 8）；近义词 `saw a decrease` 对应的原句里根本没有这个短语。这说明它**不校验锚点**，我们必须校验（7.1）。

**我们的取舍：** 直接采用新版规则，不重走旧版的弯路；数据准确性批注要保留，但只在拿到图表数据时才做。

### 1.7 实测（2026-12-04，花 1 积分，完整记录见 `ielts9-live-probe-20261204.md`）

用一篇我们自己写的 6 分档作文（23 个埋点问题 + 4 个陷阱 + 5 个优点）跑了一次真实批改，并在浏览器里抓到了解密后的全部收发内容：

- **线上 ≠ 示例。** 评分接口还是旧版提示词：Markdown 格式，有幻觉（建议替换作文里根本不存在的 good），TR/CC 各高 1 分，总分高 0.5。批注接口是新版，质量最好：直接命中 17/23，陷阱零误判，但缺空格、连接词误用、代词指代三类全漏，优点只标了 1 条。
- **评分和批注互相矛盾**：批注指出结论偏离了立场，评分却说立场「清楚一致」并给 TR 7。两次调用互相看不见。
- 请求体只有 `hash`，作文先明文存到服务端，提示词全部在服务端；5 个调用同时发出，批注最慢（36 秒）。
- 高分词只有 3 条，而且全部和批注重复；话题词伙全部是新生成的 C2 炫技短语，没有一条来自原文。

这些结论已经写进第 7、9、11 章（见「实测补充」标记）。

---

## 2. 我们现状（代码走查）

调用链：`writing_start_evaluation`（`src-tauri/src/commands/writing.rs`）→ `WritingEvaluationService::execute`（`crates/ielts-application/src/writing_evaluation.rs`）→
1. `collect_samples`：并行 2 次评分，分歧 ≥1 band 时加第 3 次，取中位数。系统提示词 = `eval_resolve.rs` 的 examiner 政策 + `SCORING_CONTRACT`。然后由宿主套用官方封顶规则（ceilings）。**这一层是好的，本期不动。**
2. `review`：1 次调用，`REVIEW_SYSTEM_PROMPT` 输出 `{overall, plan, paragraphs, sentences[{sentence, correction, kind}], rewrites}`。
3. `store.finish` 落库 `WritingEvaluationV4`；前端 `ResultPage.vue` + `utils/evaluation-result.js` 渲染。

问题清单：

| # | 问题 | 后果 |
|---|---|---|
| P1 | `sentences` 只有整句 + 一个 correction，没有片段位置。`evaluation-result.js:132-147` 兜底时把 `range` 设成 `0..original.length` | 前端整句涂色，用户看不出错在哪个词。这是垃圾数据结构：位置信息从源头就丢了，前端只能乱猜。 |
| P2 | review 的 kind 只有 5 个（grammar/spelling/word_choice/sentence_structure/coherence），前端 `errorKinds.js` 和周记决策用的是 13 类 taxonomy，Rust 侧没有任何地方定义这 13 类 | 同一个概念三处各说各话。周记按 13 类聚合时实际拿不到数据。 |
| P3 | 没有正面批注 | 只挑错，体验差，也不符合 IELTS 「指出可保留的优点」的教学方式。 |
| P4 | `rewrites` 有生成、`evaluation-result.js` 也解析成 `rewrite_suggestions`，但 `ResultPage.vue` 没有展示 | 白烧输出 token。 |
| P5 | 没有近义词 / 高分词 / 话题词伙 | 与竞品差距最大的部分。 |
| P6 | 没有锚点校验：模型引用的句子不在原文里，也照样落库 | 幻觉引用会直接展示给用户。 |
| P7 | 生词本已经有了（`vocab_upsert`，带 `tags`/`example`/`source_attempt_id`，缺释义时自动用 ECDICT 补），写作页没接 | 可直接复用，不用建新表。 |
| **P8（致命）** | **小作文评测时模型看不到图表。** `PreparedEvaluation` 只有 `prompt: Option<String>`；`ChatMessage.content` 只能是纯文本；题目上的 `image_path`（data URL）从来没进入评测。可 `TASK1_EXAMINER` 却要求模型检查 "whether comparisons and figures are accurate"、"whether an overview exists and covers the key features"。 | 小作文的 TA 分数和概述判断全靠模型拿作文猜作文，数据写错了也查不出来。这是假装在评分。 |
| P9 | 四项只有「评分依据」（scoring 样本的 rationale），没有「怎么提升」；综合建议只是一段 `overall` + `plan` | 用户知道自己几分，但不知道每一项具体怎么改。竞品每项都有第二段专门讲怎么改。 |
| P10 | `ResultPage.vue` 的 CRITERIA 写死成「任务回应 TR」，小作文也这么显示 | 小作文应该是「任务完成 TA」。小问题，顺手改。 |

可复用资产：`BundledDictionary`（ECDICT 子集，有中文释义 + 变形表）、`assets/wordlists/ielts_core.json`（3610 词，带 meaning/example/freq）、题库 7 个 category（education/society/technology/environment/economy/government/culture）、`EvaluationDegradation.missing`、`DeterministicProvider`（离线路径）。

---

## 3. 需求（PRD）

### 3.1 用户故事

- U1 提交作文后，在原文上看到彩色片段高亮：绿色是写得好的，另外四种颜色分别对应 TR/CC/LR/GRA 四项问题。点高亮，右侧对应卡片滚动到可见并高亮；点卡片，左侧原文对应片段闪一下。
- U2 「批改」卡片显示：类型标签（中文 kind）、原文片段、中文说明、建议改法（英文，可复制）。区分「错误」和「可以更好」。
- U3 「近义词」卡片：原文词/短语、词性 + 中文释义、3–4 个可替换词，按钮「加入生词本」。
- U4 「高分词」卡片：`原词 → 新词`，原句里原词划掉、新词插入显示，附新词例句、替换原因（中文）、常用搭配，按钮「加入生词本」。
- U5 「话题词伙」：按主题分组（中文主题名 + 英文名）。每组列词伙 + 中文 + 例句 + 例句中文。标出「原文已用」的条目，整组可以一键加入生词本。
- U6 标签页标题带数量：`批改 20 · 近义词 10 · 高分词 6 · 话题词伙 3`（词伙数的是主题组数）。
- U7 词汇部分失败时，评分和批改照常显示，词汇标签页显示「词汇分析没有生成」和「重新生成」按钮（只重跑词汇这一次调用）。
- U8 历史作文（新功能上线前评测的）打开时，词汇标签页显示「生成词汇分析」按钮，按需补跑。不自动补跑，不偷偷花钱。
- U9 没有 API key（Deterministic 路径）时：批改照旧走现有确定性兜底，话题词伙用静态词库命中结果显示，近义词/高分词显示「需要连接 AI 才能生成」。小作文的趋势词近义词可以直接从数据描述词库给出（规则匹配）。
- U10 四项评分卡片 = 分数 + 「评分依据」（现有 rationale）+ 「怎么提升」（2–4 条，新增）。综合区分成 **优点 / 改进重点 / 提分计划 / 10 分钟练习** 四块。
- U11 小作文：结果页评分项标签显示「任务完成 TA」。如果评测时有图表数据，批改里会出现「数据准确」的正面批注和「数据错误」的问题批注；没有图表数据时，评分卡顶部提示「本题没有图表数据，数据准确性未核对」，同时不出现任何数据准确性批注。
- U12 小作文出题 / 自定义题目时，可以填写「图表数据」文本框（逐项数字和趋势，见 5.4）。上传了图片但没填数据，提交前提示一次：「没有图表数据时，数据准确性无法核对」。用户可以选择继续提交。

### 3.2 数量与质量约束（由宿主强制执行，不靠模型自觉）

| 项 | Task 2 | Task 1 |
|---|---|---|
| 批注总数 | `clamp(词数 / 14, 8, 25)` | `clamp(词数 / 12, 6, 18)` |
| 正面批注 | ≤ 30%，至少 1 条 | 同左 |
| 近义词 | 6–10 | 4–8 |
| 高分词 | 4–8 | 3–6 |
| 话题主题组 | 2–4 组，每组 3–6 条 | 固定 2 组：数据描述语言（词库，6–8 条）+ 图表主题词（AI，≤5 条） |

### 3.3 视觉

遵循 `developer/docs/design-system.md` 当前版本（纸张底 + serif 标题；按 10 月 19 日 v3：12px 卡片、pill 标签、柔和阴影）。**保留现有四色错误高亮的色系**（`opensource-skin.css:175-184`），改成按 criterion 分四色，加一个绿色作正面色。阅读考试的三个冻结路由一像素都不能动。

---

## 4. 交互与布局

- 宽屏（≥1280px）三栏：左原文（高亮）｜中标签页卡片流｜右评分卡（现有总分 + 四项表 + 封顶说明 + rationale + 整体建议 + 提分计划）。
- 中屏（768–1279px）两栏：左原文｜右标签页；评分卡移到页头下方，横向排列。
- 窄屏：从上到下依次是评分 → 原文 → 标签页。
- 原文高亮跟随当前标签页：批改 → 批注片段；近义词 → 词条（蓝色虚下划线）；高分词 → 原词（橙色下划线）；话题词伙 → 原文已用的词伙（淡底色）。
- 原文渲染只用宿主算好的 `start/end`（UTF-16），前端不再做任何字符串查找。
- 删除旧的「原文 / 逐句批注」切换按钮，原文默认就是带高亮的版本。
- `WritingCoachPanel` 和「段落详评」保留，放在右栏评分卡下面。
- 右栏评分卡：总分 → 四项分数（小作文第一项显示「任务完成 TA」，大作文显示「任务回应 TR」）→ 每项可展开：「评分依据」（rationale）+「怎么提升」（`criteria.*` 列表）→ 综合区四块：优点 / 改进重点 / 提分计划 / 10 分钟练习 → 封顶说明。
- 小作文结果页的题目区显示图表缩略图（已有 `image_path`）。下面折叠显示「图表数据」，让用户能看到批改是拿什么数据核对的。没有数据时显示 U11 的提示。

---

## 5. 数据结构（先改这里，其他都从这里推出来）

### 5.1 统一的问题类型：`WritingIssueKind`（Rust 唯一真源，ts-rs 导出）

放到 `crates/ielts-domain/src/dto/evaluation.rs`（或新文件 `dto/writing_feedback.rs`），`#[serde(rename_all = "snake_case")]`：

```text
GRA: article, subject_verb_agreement, tense, plural, comma_splice, word_form, punctuation, sentence_structure
LR : collocation, spelling, register, word_choice
CC : referencing, linking, topic_sentence, paragraphing
TR : position_clarity, development, relevance, overview, data_accuracy     # 后两个只用于 Task 1
无  : other
```

`overview`、`data_accuracy` 只出现在 Task 1 的提示词枚举里。`data_accuracy` 只有在提供了图表数据时才允许出现，否则宿主直接丢弃这类批注（在 7.2 加一步）。

`impl WritingIssueKind { pub fn criterion(self) -> Option<Criterion> }`：criterion 由 kind 推导，**模型不输出 criterion**，从根上消灭「kind 和 criterion 对不上」这种特殊情况。前端颜色 = criterion，`other` 用中性灰。`errorKinds.js` 改成读生成的类型和中文标签表（标签表留在前端，但 key 集合必须和 Rust 枚举一致，CI 检查，见 T9）。

旧值兼容：grammar→`sentence_structure`，word_choice→`word_choice`，coherence→`linking`，spelling→`spelling`。只在读旧数据的适配层做这个映射，一处。

### 5.2 批注：`WritingAnnotation`

```rust
pub struct WritingAnnotation {
    pub id: u32,                    // 宿主按 start 排序后从 1 编号
    pub quote: String,              // 原文精确片段（宿主校验过）
    pub start: u32, pub end: u32,   // UTF-16 偏移，宿主计算
    pub polarity: AnnotationPolarity,         // good | issue
    pub kind: WritingIssueKind,
    pub severity: Option<IssueSeverity>,      // issue 才有：error | better
    pub fix: Option<String>,        // 英文建议改法；good 为空
    pub note: String,               // 中文说明
}
```

`WritingFeedbackV4` 改为：

```rust
pub struct WritingFeedbackV4 {
    pub strengths: Option<String>,          // 优点（替代 overall 的前半句）
    pub priority: Option<String>,           // 改进重点：最大的一个问题
    pub plan: Vec<String>,                  // 2-4 条提分计划（保留原字段）
    pub practice: Option<String>,           // 10 分钟练习（新增）
    pub criteria: CriterionAdvice,          // 新增：四项各自「怎么提升」
    pub paragraphs: Vec<ParagraphFeedback>, // 保留
    pub annotations: Vec<WritingAnnotation>,// 新增，替代 sentences
}
pub struct CriterionAdvice { pub task: Vec<String>, pub coherence: Vec<String>, pub lexical: Vec<String>, pub grammar: Vec<String> }
```

- 「评分依据」继续用 scoring 样本产出的 `diagnosis.rationale`；「怎么提升」来自 review 的 `criteria`。**两者分工，不重复**：前者解释为什么是这个分，后者只讲怎么改。这对应竞品每项点评的第 1 段和第 2 段，但我们不用让同一个模型把判断再写一遍。
- 删除 `overall`、`sentences`、`rewrites` 的写入。`overall` 和 `sentences` 保留 `#[serde(default, skip_serializing)]` 只读，给旧数据用；前端适配层把旧 `overall` 显示在「优点」位置。

### 5.3 词汇分析：`WritingLexicalV1`（挂在 `WritingEvaluationV4.lexical: Option<_>`）

```rust
pub struct WritingLexicalV1 {
    pub synonyms: Vec<SynonymEntry>,      // { term, start, end, pos, gloss, alternatives: Vec<String> }
    pub upgrades: Vec<UpgradeEntry>,      // { source, start, end, target, sentence, example, reason, collocations: Vec<String> }
    pub topics:   Vec<TopicGroup>,        // { key, label_zh, label_en, chunks: Vec<TopicChunk> }
    pub source: LexicalSource,            // ai | bank_only
}
pub struct TopicChunk { pub text: String, pub gloss: String, pub example: String, pub example_zh: String,
                        pub used: Option<(u32, u32)>, /* 原文已用时的 UTF-16 位置 */ pub origin: ChunkOrigin /* bank | ai */ }
```

`sentence` 是宿主从原文切出来的那一句（不让模型复述原句，省 token 也不会被改写）。

### 5.4 小作文图表数据：`chart_facts`

做法和竞品一样：所有调用只吃文字，不改 `ChatMessage` 去支持多模态。

- 题目表（`writing_topics`）新增可空列 `chart_facts TEXT`。内容是纯文本，英文，一行一个事实，例如：
  ```text
  Chart type: two pie charts (UK, New Zealand), years 1980 and 2008, unit: % of household spending
  UK leisure: 27 -> 34 (highest in both years)
  UK food and drink: 23 -> 13
  NZ utility bills: 27 -> 31
  Overall: leisure rose in the UK; food and drink fell in both countries
  ```
  上限 2000 字符，宿主做长度校验。
- 评测提交时，`StartEvaluationCommand` 从题目带上 `chart_facts` 快照，写进 attempt 的 prompt snapshot 旁边（新增列 `chart_facts_snapshot`）。理由：题目之后再改，也不影响历史评测的复现。
- `PreparedEvaluation` 新增 `chart_facts: Option<String>`。`user_message` 在 Task 1 时追加：
  ```text
  Chart facts (authoritative; judge data accuracy only against these):
  ...
  ```
  没有数据时追加：`Chart facts: not provided. Do not judge data accuracy or invent figures; judge the overview only by internal consistency.`
- 自定义题目在 `TopicManagePage` / 出题对话框里加「图表数据」文本框（U12）。题库自带的 Task 1 题目，数据离线写好随资源包下发。

### 5.5 评分 checks 扩展（只针对 Task 1）

`SCORING_CONTRACT` 的 `checks` 增加 `"dataAccuracy":"accurate|minor_errors|major_errors|unknown"`。没有图表数据时宿主强制把它当成 `unknown`，不管模型返回什么。新增封顶：

```rust
const DATA_INACCURATE: Ceiling = Ceiling { criteria: &[TASK], limit: 5.0,
    reason: "关键数据多处与图表不符，任务项封顶 5 分（5 分档：数据描述可能不准确）" };
```

只有 `major_errors` 并且确实有 `chart_facts` 时才触发。`minor_errors` 不封顶，只在 rationale 里体现。

### 5.6 Schema 版本

`WritingEvaluationV4::SCHEMA_VERSION` 改成 5（类型名保持 V4，不搞大面积改名）。应用还没发布，没有真实用户数据。旧行能读就行，不写迁移，读适配只放在 `evaluation-result.js` 一处。

---

## 6. 调用编排

```text
              ┌─ score_sample ×2 (+1 if spread≥1) ─┐
prepare ──────┤                                    ├─► review(bands, rationale) ─► finish
              └─ lexical (规则预选 + 1 次 LLM) ─────┘
```

- `evaluate_language_model` 里用 `tokio::join!(collect_samples(..), lexical(..))`。lexical 不依赖分数，所以和评分并行，延迟被评分掩盖。
- lexical 开始前检查 `cancelled()`。lexical 失败 → `lexical = None`，`degradation.missing` 加 `"lexical"`，评分和批改照常完成。
- 不新增 `EvaluationStage`，`EvaluatingPage` 动画不能简化（产品约束）。
- 新命令 `writing_generate_lexical(attempt_id)`：只跑 lexical 一次调用，把结果写回已完成的评测（U7/U8）。幂等：已有结果直接返回，除非传 `force: true`。
- Deterministic 后端：`lexical = run_bank_only(essay, category)`，`source = bank_only`。

成本对比（每篇 Task 2）：

| | 现在 | 新方案 | 竞品 |
|---|---|---|---|
| 调用次数 | 3–4 | 4–5 | 5 + 翻译 + 校验轮 |
| 新增输出 token | — | lexical 约 1.5–2.5k；删掉 rewrites 省约 0.5k | — |
| 端到端延迟 | 评分 + review | 基本不变 | — |

**不做 LLM 校验轮**（竞品做了）。用第 7 章的确定性校验 + 提示词里的校准规则代替，零成本。保留一个开发者开关 `writing.review_verify_pass`（默认关）作为后备，本期不实现，只在代码里留 TODO 注释说明位置。

---

## 7. 宿主规则层（确定性，零成本）

新模块 `crates/ielts-application/src/writing_lexical.rs`（规则 + lexical 调用）和 `writing_anchor.rs`（锚点定位，批注和词汇共用）。

### 7.1 锚点定位 `locate(essay, quote, occurrence) -> Option<(u32,u32)>`

1. 归一化两边用于匹配：弯引号转直引号、连续空白合并成一个、去掉首尾标点空白；同时保留归一化位置到原文位置的映射表。
2. 精确查找第 `occurrence` 次出现（默认 1）。找不到就做大小写不敏感查找。还找不到 → **丢弃这一条**（记 debug 日志，不报错）。
3. 返回原文 UTF-16 偏移。

### 7.2 批注后处理 `finalize_annotations`

按顺序执行，每一步一个小函数：定位 → 丢弃无法定位的 → 没有 `chart_facts` 时丢弃 `kind = data_accuracy` 的批注 → kind 不属于本题型枚举的改成 `other` → `polarity=issue` 且 `fix` 和 `quote` 归一化后相同的丢弃 → 重叠处理（issue 和 issue 重叠时保留 `error` 优先、更短的那条；good 和 issue 重叠时丢 good）→ 按 3.2 的上限截断（截断时 good 先砍到 30%，issue 的 `error` 优先保留）→ 按 start 排序编号。

### 7.3 词汇候选预选（喂给模型，压 token、压幻觉）

- `repeated`：去停用词后出现 ≥3 次的实词（按 ECDICT 变形表归到原形）。
- `basic`：命中内置「基础 / 过度使用词表」的词，新建 `assets/writing/basic-words.v1.json`，约 150 词，例如 good, bad, big, important, think, show, get, make, thing, people, very, a lot of, many, change, bring, help, problem, way…
- 候选列表上限 30 个，用 `term@occurrence` 形式发给模型。模型**优先**从候选里选，最多再自选 3 个。

### 7.4 词汇后处理

- 近义词 / 高分词：`term`/`source` 必须能定位（7.1）；`alternatives` 去重、去掉和原词同形的；`target` 是单词时必须在 ECDICT 里查得到（`BundledDictionary::get`），查不到就丢弃这条。`gloss` 为空时用 ECDICT 释义的第一个义项兜底。
- 同一个原文位置只能出现在近义词或高分词其中一个里，冲突时保留高分词。
- **实测补充：** 高分词的原文片段如果和一条 `severity = error` 的批注重叠，就丢掉这条高分词：那是纠错，不是升级，批注已经讲过了。竞品 3 条高分词全部和批注重复。因为 lexical 和 review 是并行跑的，这一步放在 `finish` 合并的时候做。和 `better` 级批注重叠的可以保留。
- 话题词伙：见第 8 章。

---

## 8. 话题词伙：静态词库 + AI 补充

### 8.1 词库资产 `assets/writing/topic-chunks.v1.json`

```json
{ "version": 1,
  "themes": [
    { "key": "travel_exploration", "category": "culture", "label_zh": "旅行与探索", "label_en": "Travel & Exploration",
      "chunks": [ { "text": "broaden one's horizons", "gloss": "开阔眼界",
                    "example": "Travelling abroad can broaden young people's horizons.",
                    "example_zh": "出国旅行能开阔年轻人的眼界。" } ] } ] }
```

- 至少 24 个主题，覆盖题库 7 个 category。建议：education_school, higher_education, technology_life, ai_automation, internet_media, environment_pollution, climate_energy, wildlife_conservation, economy_work, consumerism, globalization, urbanization_housing, transport, government_policy, crime_law, health_lifestyle, sport_fitness, family_children, ageing_society, gender_equality, culture_tradition, travel_exploration, food_diet, arts_funding。
- 每个主题 18–25 条，雅思 6.5–7.5 档的地道词伙，不收生僻 GRE 词。例句 ≤20 词，原创。
- 由开发 agent 撰写，按 T7 的 CI 校验。

### 8.2 匹配规则 `run_bank_only`

1. 词伙匹配：把词伙和作文都按 ECDICT 变形表归一化（`one's` 匹配 `their/his/her/my/our/your`），在作文里做短语查找，命中的记录 `used` 位置。
2. 主题打分 = 命中条数 × 2 + （题目 category 一致时 +3）。取前 2–4 个主题。
3. 每组输出：已用的条目（`used` 有值）放前面，再补未用的词库条目，凑满 6 条。

### 8.3 AI 补充（在 lexical 那次调用里）

prompt 里给出主题 key 列表（只给 key + label_en，不给条目，省 token）。模型返回 ≤2 个最相关主题的 key，每个主题再给 ≤3 条「这篇作文专用」的词伙，带例句和中文。宿主合并：AI 条目插在已用条目之后（`origin = ai`），去掉和词库重复的。模型返回的 key 不在列表里，就挂到得分最高的主题下。

### 8.4 小作文：数据描述词库（规则为主）

小作文的「话题」其实就两样：图表主题词和数据描述语言。后者高度固定，适合做成规则词库，零 LLM 成本。

新资产 `assets/writing/task1-language.v1.json`：

```json
{ "version": 1,
  "functions": [
    { "key": "trend_up", "label_zh": "上升", "label_en": "Upward trends",
      "chart_types": ["line", "bar", "table"],
      "chunks": [ { "text": "rose steadily from X to Y", "gloss": "从 X 稳步升至 Y", "example": "...", "example_zh": "..." } ],
      "synonyms": { "increase": ["rise", "climb", "grow", "go up"], "rose": ["increased", "climbed", "grew"] } } ] }
```

- function 至少包括：trend_up, trend_down, stability, fluctuation, peak_trough, proportion, comparison, ranking, approximation, time_span, overview_openers, process_sequence, map_change。每个 12–20 条。
- `chart_types` 枚举：line, bar, pie, table, mixed, process, map。题型识别靠规则：在题目文字和 `chart_facts` 第一行里找关键词（line graph / bar chart / pie chart / table / diagram|process / map），都没命中就当 mixed。
- `synonyms` 字段给近义词卡用：作文里命中的趋势/占比词（按 ECDICT 变形表归一化）直接出近义词卡，`origin = bank`，不用模型。每篇最多 6 张，剩下的名额留给 lexical 调用里 AI 选的。
- 小作文的话题词伙 = 1 组「数据描述语言」（按图表类型选 function，已用的标出来）+ AI 给的 1 组「图表主题词」（例如 Household Spending）。AI 部分仍在 lexical 那次调用里。

---

## 9. 提示词（逐字落地，可微调措辞，结构不改）

### 9.1 `REVIEW_SYSTEM_PROMPT` v2（替换 `writing_evaluation.rs:52`）

结构 = 公共主体 + 按题型追加一个块（`REVIEW_TASK1_BLOCK` / `REVIEW_TASK2_BLOCK`）。两个块都是常量，所以系统提示词每种题型只有一个固定版本，prompt cache 照样能命中。

```text
You are an IELTS writing tutor. The examiner's bands and rationale in the user message are final: do not re-score, and keep every point consistent with them. Your job is to show the student what works and exactly how to improve.

Return one JSON object only, no markdown fence:
{"feedback":{"strengths":"","priority":"","plan":[],"practice":"",
 "criteria":{"task":[],"coherence":[],"lexical":[],"grammar":[]},
 "paragraphs":[{"paragraphIndex":0,"summary":"","issues":[]}],
 "annotations":[{"quote":"","occurrence":1,"polarity":"issue","kind":"","severity":"error","fix":"","note":""}]}}

Mandatory checks (the commonest misses; scan for each explicitly before writing annotations):
- a missing space after a full stop or comma ("price.Secondly") is a punctuation issue, not a run-on sentence;
- every linking word is checked for meaning, not just presence ("On the contrary" contradicts the previous statement; it cannot introduce the other side of a discussion);
- every pronoun ("it", "this", "they") has a clear referent;
- sentence fragments beginning with "Because", "Which" or "Although".
Good points are required: mark at least two spans the student should keep, chosen from natural collocations, effective concession or contrast, or a specific relevant example.

Evidence and calibration (apply to every field):
- Ground every judgement in the essay: quote the exact words in double quotes.
- When correcting, name precisely what is wrong and, where a learner could misread the fix, what is not wrong (for example: the inversion is valid; the problem is the tense).
- Do not overstate: an unclear position is not a contradiction; a missing space is not a run-on sentence; a valid structure in the wrong tense is a tense issue.
- Accuracy and natural collocation matter more than apparent sophistication. Never recommend a longer or rarer word when the simple one is accurate.
- Never invent facts about the student. Label any example you supply as hypothetical.
- Paragraph breaks may have been lost when the essay was pasted: rely on the measured paragraph count, and if it is 1, say the text "is shown as one paragraph" rather than accusing the student.

Annotations:
- quote is an exact, contiguous span copied from the essay, 2-8 words, the smallest span that shows the point. Never paraphrase, never join text across sentences. occurrence counts from 1 and is needed only when the same span appears more than once.
- Give {TARGET} annotations in essay order. About one in four is polarity "good": say why it works.
- severity: "error" when the span is wrong in standard written English; "better" when it is acceptable but a clearer, more precise or more natural choice exists. If the original is grammatical, say so in the note before suggesting an alternative.
- fix is the corrected or improved English wording for the quoted span (or a short rewrite of its clause). Empty for good points.
- Every problem you mention in criteria must also appear as an annotation, and the important annotations must be reflected in criteria. They are one list seen two ways.
- Cover all four criteria where the essay gives evidence, weighting the lowest-scoring criterion. Prefer points that cost bands over cosmetic ones.

Summary fields:
- strengths: 1-2 sentences naming what already works, with quoted evidence.
- priority: the single biggest problem holding the score down, in 1-2 sentences.
- plan: 2-4 concrete changes most likely to raise the lowest criterion, most valuable first.
- practice: one exercise the student can do in 10 minutes on this essay.
- criteria: for each criterion, 2-4 improvement steps. Do not repeat the examiner's rationale; each step says what to change and gives a short English rewrite or model phrase where useful.
- paragraphIndex counts from 0.

Language: strengths, priority, plan, practice, criteria, summaries, issues and note in Simplified Chinese; quoted essay text, fix and rewrites in English exactly as they should appear.
```

`REVIEW_TASK2_BLOCK`：

```text
Task 2 focus:
- kind is one of: article, subject_verb_agreement, tense, plural, comma_splice, word_form, punctuation, sentence_structure, collocation, spelling, register, word_choice, referencing, linking, topic_sentence, paragraphing, position_clarity, development, relevance, other.
- task: does the essay answer every part of the question, keep one clear position from introduction to conclusion, and develop each main idea with explanation and a relevant example? Flag over-generalisation ("everyone", "always") and undefined abstractions.
- coherence: one central idea per paragraph, linking words chosen for meaning, clear referents.
- good points: natural collocations, effective concession or contrast, a well-supported idea.
```

`REVIEW_TASK1_BLOCK`：

```text
Task 1 focus (report the visual; no opinions):
- kind is one of: article, subject_verb_agreement, tense, plural, comma_splice, word_form, punctuation, sentence_structure, collocation, spelling, register, word_choice, referencing, linking, topic_sentence, paragraphing, overview, data_accuracy, other.
- task: is there a clear overview of the main trends or contrasts? Are all key features and every group or period covered? Are comparisons made, not just figures listed? Is the tone objective with no personal opinion or speculation about causes?
- When chart facts are provided, check each figure and trend against them. Mark correct key figures as good with kind data_accuracy; mark wrong figures, wrong directions or wrong rankings as issue, kind data_accuracy, severity error, and put the correct figure in fix. When chart facts are not provided, never use data_accuracy and never state what the chart shows.
- coherence: overview in its own paragraph, details grouped logically (by category, country or period) in a consistent order.
- lexical: precise data language (proportion, trend, approximation), varied without inflating; prefer "rose steadily" to showy verbs.
- grammar: tense matching the time frame, comparative and superlative forms, prepositions of range (from X to Y, between X and Y), passive where natural.
```

用户消息 = 现有 `user_message`（Task 1 时含 5.4 的图表数据段）+ 最终分数 + rationale + **分段编号的原文**（`[P0] ...\n[P1] ...`）。`{TARGET}` 由宿主按 3.2 计算后替换成具体数字（例如 `14-18`）。注意：`{TARGET}` 会让系统提示词随篇幅变化，影响缓存。所以**把这一行挪到用户消息里**（`Annotation target: 14-18`），系统提示词里只写 "Give the number of annotations requested in the user message"。

### 9.1b 评分侧的小改（`SCORING_CONTRACT`）

**实测补充（立场封顶）：** 竞品给了一篇结论偏离立场的作文 TR 7。官方描述里，TR 7 要求 "presents a clear position throughout"，TR 6 是 "conclusions may become unclear or repetitive"。所以这是可以确定性执行的规则：Task 2 的 `checks` 增加 `"positionShift":"none|unclear|reversed"`，宿主新增封顶：

```rust
const POSITION_UNCLEAR: Ceiling = Ceiling { criteria: &[TASK], limit: 6.0,
    reason: "立场没有贯穿全文（结论偏离或模糊），任务项封顶 6 分（7 分档要求立场始终清楚）" };
```

`unclear` 和 `reversed` 都触发这个封顶。review 的 position_clarity 批注和这个检查是同一个事实，评分在前，review 只负责解释。

评分模型和机制不动，只给 rationale 加三条风格规则，让「评分依据」达到竞品点评第 1 段的质量：

```text
- Each rationale quotes the essay (in double quotes) for both what earns the band and what holds it back, then names the band it supports.
- State precisely what is wrong and avoid over-diagnosis; an unclear point is not a contradiction.
- For Task 1, judge figures only against the chart facts in the user message; if none are given, set checks.dataAccuracy to "unknown" and do not comment on data accuracy.
```

另外，`checks` 加上 5.5 的 `dataAccuracy`；`diagnosis.task` 的 Task 1 键保持不变（task_fulfillment, overview_quality, key_features_coverage, data_support_quality）。

### 9.2 `LEXICAL_SYSTEM_PROMPT` v1（新建）

```text
You build vocabulary study cards from an IELTS essay. Do not score or correct grammar.

Return one JSON object only, no markdown fence:
{"synonyms":[{"term":"","occurrence":1,"pos":"","gloss":"","alternatives":[]}],
 "upgrades":[{"source":"","occurrence":1,"target":"","example":"","reason":"","collocations":[]}],
 "topics":[{"key":"","label":"","chunks":[{"text":"","gloss":"","example":"","example_zh":""}]}]}

Rules:
- Candidates in the user message are words or phrases the host found repeated or overly basic. Choose mainly from them; you may add up to 3 of your own. term and source must be copied exactly from the essay.
- synonyms ({SYN_RANGE} items): words or short phrases worth varying. pos uses n. / v. / adj. / adv. / phrv. / phr.; gloss is a short Chinese meaning that fits this context (max 12 Chinese characters); alternatives are 3-4 options that fit the same sentence with the same register.
- upgrades ({UPG_RANGE} items): a more precise or higher-band word that fits the original sentence without changing its meaning. Never suggest a rare or showy word that a careful examiner would find unnatural. example is a new sentence on the essay topic using target. reason (Simplified Chinese, max 40 characters) says why it fits better here; if the original is already correct, say so. collocations lists 2-3 common collocations of target.
- topics: from the theme keys provided, pick up to 2 that fit the essay. For each, give up to 3 topic-specific collocations an IELTS 7 writer would use on this question and that are not already in the essay. example is an original sentence of at most 20 words; gloss and example_zh in Simplified Chinese.
- Task 1 only: the host already covers data-description language. Return exactly one topics group with key "chart_subject" and label naming the chart's subject in 2-4 English words (for example "Household Spending"), with up to 5 subject-specific collocations useful for describing this visual. Task 2 leaves label empty.
- Do not repeat the same word across synonyms and upgrades.
```

用户消息格式：

```text
Task type: Task 2
Task prompt: ...
Essay:
...
Candidates: discover@1, change@2, bring@1, good@1, ...
Theme keys: travel_exploration (Travel & Exploration), food_diet (Food & Diet), ...
```

Task 1 的用户消息不发 `Theme keys`，改发 `Chart facts:`（有就发）和 `Already covered by host: <宿主已经从数据描述词库出了近义词卡的词>`，避免重复。

参数：temperature 0.3，max_tokens 3072，`cache_key = evaluation_cache_key(LEXICAL_SYSTEM_PROMPT)`。系统提示词固定不变，变量全部放在用户消息里，这样 prompt cache 能命中。

### 9.3 版本号

`prompt_version` 记录 `review-v2+lexical-v1`。评分的 `builtin-rubric-v2` 不变。

---

## 10. 下游消费者（必须一起改，否则就是破坏）

| 消费者 | 改动 |
|---|---|
| `crates/ielts-db/src/coach/context.rs::capped_sentences` | 改成 `capped_annotations`：只取 `polarity=issue`，error 优先，最多 12 条，序列化 `{quote, kind, fix, note}` |
| `crates/ielts-domain/src/view.rs:146`（数 sentences） | 改数 issue 类批注 |
| `crates/ielts-db/src/weekly_pack.rs` / 周记写作错误聚合 | 按 `WritingIssueKind` 聚合 issue 批注（这是 P2 的真正修复点）；没有相关代码就新增一个按 kind 计数的函数，供周记使用 |
| `apps/writing-vue/src/utils/evaluation-result.js` | 新增 `normalizeAnnotations`；旧 `sentences` 转成 issue 批注（没有片段位置时整句定位一次，kind 按 5.1 映射）。删除 `rewrite_suggestions`。 |
| `developer/tests/dev-mock/seed.js` / `handlers.js` | mock 评测换成新结构，并加 lexical 样例 |
| `apps/writing-vue/src/types/generated/` | ts-rs 重新导出 |

---

## 11. 任务清单（按顺序；每个任务独立提交）

> 实施方式按团队现有约定：小任务交给 Haiku 子 agent 实现，Sonnet 子 agent 审 diff 和测试结果后再提交。

**T0 小作文图表数据（先做，P8 是致命问题）**：5.4 + 5.5 全部内容。包括 `writing_topics.chart_facts` 列、attempt 的 `chart_facts_snapshot` 列（应用未发布，直接改 schema，不写兼容迁移）、`PreparedEvaluation.chart_facts`、`user_message` 追加图表数据段、`checks.dataAccuracy` 解析、`DATA_INACCURATE` 封顶、9.1b 的 rationale 规则，以及题目管理页 / 出题对话框里的「图表数据」文本框和提交前提示（U12）。
- 验收：fake model 测试——有图表数据时 user message 包含数据段；没有数据时包含 "not provided" 提示，并且即使模型返回 `major_errors` 也不封顶；有数据且 `major_errors` 时 TA ≤5，封顶理由出现在 `diagnosis.ceilings` 里。题目 upsert / import 的 chart_facts 往返测试，以及超过 2000 字符被拒的测试。

**T1 领域类型**：`WritingIssueKind`（含 `criterion()`、旧值映射函数）、`WritingAnnotation`、`WritingLexicalV1` 及子结构、`WritingFeedbackV4` 字段调整、SCHEMA_VERSION=5、ts-rs 导出。
- 验收：`cargo test -p ielts-domain` 通过；serde 往返测试覆盖新旧 JSON；旧 `sentences` JSON 能反序列化。

**T2 锚点定位** `writing_anchor.rs`：7.1 全部规则。
- 验收：单元测试覆盖弯引号、多空格、重复片段 + occurrence、大小写回退、找不到时丢弃、含中文/emoji 的 UTF-16 偏移。

**T3 review v2**：公共主体 + Task1/Task2 块（9.1）、批注目标数放进用户消息、分段编号的用户消息、`parse_review` 适配新字段（strengths/priority/plan/practice/criteria/annotations）、`finalize_annotations`（7.2）。删掉 rewrites 和 overall 的写入。
- 验收：用 fake `LanguageModel` 的固定输出跑单元测试：无法定位的被丢弃、重叠处理正确、good 占比 ≤30%、数量被截断到上限、编号按位置排序；Task 1 没有图表数据时 data_accuracy 批注被丢弃；Task 2 输出里的 `overview` kind 被改成 other；两种题型的系统提示词各自字节稳定（同题型两次评测 cache_key 相同）。

**T4 lexical**：`writing_lexical.rs`，包括候选预选（7.3）、`basic-words.v1.json`、提示词 9.2、解析、后处理（7.4）、在 `evaluate_language_model` 里和评分 `tokio::join!` 并行、降级写入 `degradation.missing`、取消检查。`store.finish` 增加 lexical 参数并落库。
- 验收：fake model 测试覆盖：lexical 成功；lexical 失败时评分照常完成且 missing 含 lexical；取消后不发 lexical 请求；`target` 不在 ECDICT 时被丢弃；近义词和高分词冲突时只保留高分词。

**T5 话题词库**：`assets/writing/topic-chunks.v1.json`（第 8 章规格）+ `run_bank_only` + AI 条目合并。Deterministic 后端接上 bank_only。
- 验收：`one's` 匹配、变形匹配（broadens → broaden）测试；category 加权测试；无 AI 时 `source = bank_only` 且近义词/高分词为空。

**T5b 小作文数据描述词库**：`assets/writing/task1-language.v1.json`（8.4）+ 图表类型识别 + 词库近义词卡 + 「数据描述语言」组 + 与 AI 的 chart_subject 组合并。
- 验收：五种图表类型的识别测试（题目文字和 chart_facts 都覆盖到）；作文里有 "rose" 和 "account for" 时，不调用模型也能出近义词卡；lexical 用户消息带上 `Already covered by host`，模型返回的重复词条被去掉。

**T6 补跑命令**：`writing_generate_lexical(attempt_id, force?)` Tauri 命令 + capability 注册 + 幂等。
- 验收：`ipc_acl_tests.rs` 覆盖；对已有结果的评测重复调用不会触发模型（fake model 调用计数 = 0）。

**T7 下游消费者**：第 10 章全部。
- 验收：coach context 快照测试更新；周记 kind 聚合有测试。

**T8 前端**：ResultPage 重构（第 3–4 章，含右栏评分卡新结构、TA/TR 标签按题型切换、小作文图表缩略图和图表数据折叠区）：
- `modules/writing/components/AnnotatedEssay.vue`（按 start/end 切片渲染，跟随当前标签页高亮，双向定位）
- `WritingInsightTabs.vue` + 四个卡片组件 `AnnotationCard` / `SynonymCard` / `UpgradeCard` / `TopicGroupCard`
- 加生词本：调用现有 `enrichment-repository.js` 的 `vocab_upsert`，`tags: ['writing', 'synonym'|'upgrade'|'topic:<key>']`，`source_attempt_id` = 当前作文，`example` = 例句。已加入的显示「已加入」（按 term 查 `vocab_list`，或本地记住）。
- 降级态 / 补跑按钮（U7/U8/U9）
- 删除「原文 / 逐句批注」切换
- 验收：dev-mock 下三种宽度截图正确；键盘可以在高亮和卡片之间切换（高亮用 `button`，带 `aria-controls`）。

**T9 CI 与回归**：
- `developer/tests/ci/` 新增静态检查：`task1-language.v1.json` 结构校验（function 和 chart_types 枚举、每个 function 12–20 条、synonyms 的值非空且不含原词）；`topic-chunks.v1.json` 结构校验（主题 ≥24、每主题 18–25 条、例句 ≤20 词、例句里出现词伙主体词、key 唯一、category 属于 7 类）；`basic-words.v1.json` 校验；`errorKinds.js` 的 key 集合必须等于 Rust `WritingIssueKind` 的变体集合。
- 更新 `developer/tests/e2e/writing_result_visual_check.py`：四个标签页、数量徽标、高亮联动截图。
- 按 AGENTS.md 依次跑：`python developer/tests/ci/run_static_suite.py`，然后 `python developer/tests/e2e/suite_practice_flow.py`；`cargo test --workspace`；前端单测。

**T10 金标准夹具（自动对照）**：把 `developer/docs/ielts9-live-probe-20261204.md` 第 2 章的作文和第 4 章的答案清单做成 `developer/tests/e2e/fixtures/writing_task2_band6.json`，结构为 `{essay, prompt, design_bands, issues:[{id, quote, kinds[]}], traps:[{id, quote}], goods:[{id, quote}]}`。再写 `developer/tests/e2e/writing_answer_key_probe.py`：读取一次真实评测的结果 JSON，按「批注片段和埋点片段有重叠」判定命中，输出命中表。通过线：
- 问题命中 ≥ 19/23（竞品线上是批注 17、全部接口合计 19）
- 陷阱误判 = 0
- 优点命中 ≥ 2/5（竞品是 0）
- E20 必须命中，且 TR ≤ 6（立场封顶生效）
- E6、E10、E21 至少命中 2 个（竞品全漏）
- 四项分数与设计值的差都 ≤ 0.5；总分落在 5.5–6.5

脚本只在手动运行、并且配置了 API key 时执行，不进 CI。

**T10b 真机冒烟（需要 API key，由用户确认后再跑）**：两篇自写夹具。① 大作文约 280 词，埋 10 个以上已知错误：时态、冠词、逗号粘连、搭配、缺空格、立场前后不一致、单段落不分段等。② 小作文约 180 词，配一份自写的图表数据，故意写错 2 个数字、1 个排名，并且不写概述段。各跑一次完整评测，小作文再去掉图表数据跑一次。检查：小作文有数据时 2 个错数字和 1 个错排名都被 data_accuracy 批注抓到、TA 提到缺少概述；无数据时没有任何 data_accuracy 批注，评分卡出现提示；批注定位率 ≥90%（丢弃数看日志）、没有「把正确用法判成错」、高分词没有生僻炫技词、话题词伙 2–4 组。把输出 JSON 存到 `developer/tests/e2e/reports/`（不提交 API key 或个人数据）。

---

## 12. 验收总表（Definition of Done）

- [ ] 一篇 Task 2 评测 = 评分 2–3 次 + review 1 次 + lexical 1 次，lexical 和评分并行（看日志时间戳）；Task 1 调用次数相同
- [ ] 小作文评测的用户消息里有图表数据（有的时候）；没有数据时不出现任何数据准确性判断，界面上有提示
- [ ] 四项评分都有「评分依据」+「怎么提升」；综合区四块齐全；小作文显示 TA
- [ ] 结果页四个标签页都有内容，数量徽标正确
- [ ] 所有高亮都来自宿主计算的偏移；把一个不在原文里的 quote 塞进 fake 输出，它不会出现在 UI 上
- [ ] 三个词汇功能都能加入生词本，并出现在词汇页（带 writing 标签）
- [ ] lexical 失败 / 旧作文 / 无 key 三种状态的 UI 正确
- [ ] coach、周记读取新结构，没有地方再读 `feedback.sentences`（旧数据适配层除外）
- [ ] 阅读冻结路由截图零差异；`EvaluatingPage` 动画不变
- [ ] AGENTS.md 规定的两条命令通过，报告生成

---

## 13. 后续阶段（本期不做，先记规格）

| 阶段 | 功能 | 做法要点 |
|---|---|---|
| P1 | 范文 | 评分完成后按需生成，一篇作文只生成一次并缓存；输出 `{essay, reason}`，reason 说明相对原文改了哪些地方；按原文的立场和思路改写，不另起炉灶 |
| P1 | 观点 / 提纲 | 只用题目当输入，按需生成；结果按题目 id 缓存，所有作文共用 |
| P1 | 连词助手 | 纯静态资产 `assets/writing/linking-phrases.v1.json`（按让步/因果/对比/举例/总结分组），零 LLM |
| P1 | Task 1 图表自动转数据 | 用户上传图片后，用视觉模型生成一次 5.4 格式的 `chart_facts`，**让用户确认或修改后**再存进题目（每题只生成一次）。需要给 `LanguageModel` 加一个可选的图片输入能力，不支持视觉的模型就隐藏这个按钮。评分链路不用改，T0 已经按纯文本接好。题库自带的题目离线预生成。 |
| P2 | 提分对比 | 同题上一次评测的四项分数差，纯规则，接到结果页页头和周记 |
| P2 | 写作复盘报告 | 合并进现有周记 / 札记体系，不单独做「4000 字报告」 |

---

## 14. 需要产品负责人拍板的点（开发 agent 遇到时按默认值走）

1. **批注要不要英文说明？** 默认只出中文说明 + 英文改法（省约 40% 批注 token）。竞品是中英双语。
2. **lexical 是评测时并行跑，还是用户点开标签页时才跑？** 默认并行（体验好，多一次调用）；懒加载更省钱，但首次打开要等 10–20 秒。
3. **话题词库和小作文数据描述词库都由开发 agent 撰写**，上线前需要人工抽查一遍（建议每个主题 / function 抽 5 条）。
4. **小作文没有图表数据时，要不要禁止提交？** 竞品是硬拦截（必须上传图片）。默认不拦截，提示一次后照常评分，只是不评数据准确性。本地 App 里很多题目可能暂时没有数据，硬拦截会直接让小作文没法用。
5. **等待时间。** 竞品最慢的批注接口要 36 秒。我们是先评分（2–3 次并行）再 review，两段串行，预计 40–60 秒。默认接受（评测等待动画本来就是为这个设计的）。如果实测超过 60 秒，再考虑让 review 先和评分并行写批注、拿到分数后只补四项建议，代价是多一次调用。
