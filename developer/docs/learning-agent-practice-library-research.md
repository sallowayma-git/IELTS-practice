# 学习 Agent 怎样引用本地题库

原有桌面 Coach 已能从已提交作答定位当时的题目、选项与官方答案。学生请求另一份材料做对照时，需要多一步在实际题库中寻找可核验出处。本次对照固定源码版本，使用随包题库和本地模型桩核对调用、结果与界面。

## 开源实现

| 固定源码 | 执行流 | Atlas 取舍 |
| --- | --- | --- |
| [Inno Agent `ed43523e`](https://github.com/hhyqhh/inno-agent/tree/ed43523e796cbbe67bd71c4e40679acd78b5b98a) | Wiki 工具调用 `queryWikiHybridDetailed`。`L2Memory.search` 打开索引，以 FTS5 BM25 取候选，再按 Wiki 链接和共享来源扩展。结果携带页面路径、来源 ID 和命中信号。索引不可用时走字符串查找，查询成功但无命中时返回空结果。 | 沿用结构化出处和空结果语义。Atlas 用练习原有的材料 ID、版本和定位标识。Wiki 图边依赖其页面链接和来源关系。 [工具入口](https://github.com/hhyqhh/inno-agent/blob/ed43523e796cbbe67bd71c4e40679acd78b5b98a/apps/inno-agent/src/memory/l2/l2-tools.ts#L465-L500) · [索引与回退](https://github.com/hhyqhh/inno-agent/blob/ed43523e796cbbe67bd71c4e40679acd78b5b98a/apps/inno-agent/src/memory/l2/wiki-query.ts#L100-L162) · [排序](https://github.com/hhyqhh/inno-agent/blob/ed43523e796cbbe67bd71c4e40679acd78b5b98a/apps/inno-agent/src/memory/l2/l2-search.ts#L51-L151) |
| [Inno Agent L3 `ed43523e`](https://github.com/hhyqhh/inno-agent/blob/ed43523e796cbbe67bd71c4e40679acd78b5b98a/apps/inno-agent/src/memory/l3/recall.ts#L43-L108) | 代理组装提示时可召回历史对话。召回先从 FTS5 多取候选，再按绝对查询词覆盖率过滤，覆盖率相同时用 BM25 排序，当前会话可被排除。 | Atlas 对短语和覆盖词数排序，弱匹配返回空集。Coach 排除当前材料，原题问题仍由绑定作答的证据工具回答。 [代理调用](https://github.com/hhyqhh/inno-agent/blob/ed43523e796cbbe67bd71c4e40679acd78b5b98a/apps/inno-agent/src/agent/inno-extension.ts#L576-L604) |
| [SQLite FTS5 `691c35d7`](https://github.com/sqlite/sqlite/tree/691c35d794903a60e77974f4dfbc658cf2350452/ext/fts5) | 虚表的过滤函数把 `MATCH` 转成 FTS 表达式并遍历候选。`fts5Bm25GetData` 读取库级统计，`fts5Bm25Function` 对行内短语匹配计分并返回负分，升序为相关度优先。 | 作为可复现的词汇检索对照，核对只按原始得分排序会保留多少弱匹配。Atlas 的排序依据为文本覆盖，未引入另一个持久化索引。 [MATCH 实现](https://github.com/sqlite/sqlite/blob/691c35d794903a60e77974f4dfbc658cf2350452/ext/fts5/fts5_main.c#L1475-L1565) · [BM25 实现](https://github.com/sqlite/sqlite/blob/691c35d794903a60e77974f4dfbc658cf2350452/ext/fts5/fts5_aux.c#L645-L776) |

## 核对范围

Tauri 发行资源映射在 `src-tauri/tauri.conf.json`，启动后写入 `practice_assets`。阅读资源清单与 242 个 JSON 文件逐一核对 SHA-256 和 `examId`。其中 10 个 payload 的标题和清单标题文字有差异，练习库注册以清单标题为准。写作清单有 232 道唯一 Task 2，通过 `writing_topics` 关联材料 ID。`writing_prompts` 存储评阅指令。听力发行清单的 `assets` 数组为空。独立桌面使用未改写的打包资源和空应用数据目录启动，SQLite 中三个学科的材料计数与上述清单一致。

九分题源在 `plug/jiufen/remote.rs` 按活动会话取 payload 和解析。课内已绑定的九分复盘可以使用该会话解析的作答证据。本地题库读路径排除九分占位记录和带远端提供方的材料，覆盖量只统计查询范围内的本地资源。打包练习流另有听力专用 fixture，和随包分母需分别解读。

## 配对评测

评测输入和目标以 `11dbf52f` 固定，题库版本为 `2b419576`。从 `A Brief History of Tea` 的 q1 请求原题证据，再从同一个复盘查另一份 `The History of Tea`。为后者分别使用标题、正文关键词和人为改述查询。空结果集覆盖弱词重合和无词重合。写作查询来自实际目录，另有空听力库。练习中与复盘都使用同一材料。

原始 SQLite 对照用 Python 自带的 SQLite 3.49.1，把标题、可见正文与题组文字建成临时 FTS5 表。用 OR 合并不同查询词、按 BM25 排序，保留五条。它与候选共享学科、当前材料排除和阶段规则。三个阅读正向查询和一个写作查询都把目标放在第一位。改述仍有普通词重合。只有 `tea` 重合的负例也返回五条，完全无重合的负例返回空集。样例用于识别这类排序与过滤的差异。没有全库相关性标注，因此材料覆盖量与样例命中应分别看待。

```powershell
python developer/tests/e2e/practice_library_baseline.py
python developer/tests/e2e/practice_library_desktop.py path/to/previous/ielts-practice-tauri.exe --baseline
python developer/tests/e2e/practice_library_desktop.py target/release/ielts-practice-tauri.exe
```

桌面回放启动隔离 Tauri 实例，走阅读页、已提交复盘页和可见的 Coach 输入发送。使用 OpenAI-compatible 本地模型桩控制工具参数，从 HTTP 工具回合记录实际结果。AttemptReview 通过打包应用的正式 IPC 调用，并读取已保存工具回执。基线桌面二进制 SHA-256 为 `23c4f583f69fa41d17d6b27a952d47a05061d54acc627ef2514b628ace03f0a5`。基线练习中隐藏 Coach，复盘时 `get_question_evidence` 找到 q1 的官方作答证据，两条 Agent 入口均未提供跨材料搜索。

Coach 的结构化出处经过宿主校验。宿主根据当前回合确实交付的 `sourceId` 查找对应出处，过滤伪造的 ID 和模型自行附加的保留出处块，再用同一份结果保存正文和结构化答案。范围限定在同学科的其他本地材料。AttemptReview 写入的是只读工具回执，其中保存可核验的材料定位。模型生成的自然语言引用没有经过 Coach 的 `sourceId` 核验。两条链路中的自由正文仍需读者根据证据核对。学习 Agent 的真实模型工具调用率、自然语言引用质量和学习收益仍未测量。

## 候选桌面结果

候选桌面完成 10 个固定场景，另核对显式题号查询和工作区权限边界。候选定位与当前 `practice_assets` 的 ID、学科、标题和修订一致。回放用本地模型桩，候选全套回放约 2.5 秒。

| 场景 | 本地题库候选结果 |
| --- | --- |
| 阅读练习中询问当前题或另一道题 | 页面没有 Coach 入口，模型请求为零。 |
| 阅读复盘询问当前 q1 | 原作答证据工具读取 `p1-high-01` 的 q1 记录和官方答案。Coach 运行前后，分数、答案内容和正误保持一致。 |
| 跨题按标题 `The History of Tea` | 命中 `p1-high-90`，显示并保存 `passage/passage-main/3` 和修订前缀 `91977c91d258`。 |
| 跨题按正文 `Han Dynasty tea containers` | 首条是 `p1-high-90` q1，定位 `questionGroups/group-1/bodyHtml/4`。第二条 `p1-high-79` 只与汉代有关，内容讲丝绸。工具标记有更多候选，界面只引用模型桩选择的第一条。 |
| 跨题改述 `brewed drink vessels in ancient burial chambers` | 目标 `p1-high-90` 未找回。裸 BM25 按整份材料匹配时取得首位，目标仍匹配 `brewed`、`drink`、`vessels`、`in`。候选的定位片段覆盖门槛拒绝了这条查询。 |
| 弱词重合和无词重合 | 均返回空集，宿主显示“这次查询没有返回相关的本地练习预览。”。 |
| 写作题和空听力库 | AttemptReview 对写作返回 `bc-task2-0134` 的 `writing/prompt`，覆盖 232/232。听力无结果，覆盖 0/0。 |

阅读跨题范围排除当前材料后为 241/241。对返回的 Coach 工具结果，模型桩尝试伪造 `sourceId`、直接提交伪结构出处，并在正文中模仿 `Practice sources` 标题和链接。三种输入均未进入可见回复或 SQLite 的保存记录。标题、定位和修订前缀由宿主写入，保存正文与结构化 `answer` 完全一致。

AttemptReview 通过 `p1-high-01` 和 `q1` 精确查到题组定位 `questionGroups/group-1/leadHtml/1`。它的工具回执可以审计，且未暴露工作区的 `read_file`。文件工作区保有 `read_file`，没有题库搜索工具。这里的可核验定位指可按 ID 和修订回到当前题库，复盘原作答仍由原证据链提供。

改述项还比较了卷级 IDF。它可以把目标卷排到第一，但该卷中的 `brewed` 讲掺入的旧茶叶，`vessel` 讲 19 世纪快船。汉代墓葬容器所在片段只有 `drink` 重合。弱词例中的 `entangled` 也只出现于一份物理材料。按整卷少量稀有词提高排序会把无关片段当出处，候选保留段级词面门槛。

附加留出用例只增加测试（`a966013f`）。在相同的 241 篇跨题范围，经 Rust release 入口运行 `New Zealand fiction childhood stories playwright memories`，目标 `p1-high-05` 排第一，返回段落包含 `New Zealand`。同人名但无关的 `Mansfield astrophysical calibration sodium vapor quasar`，以及 `ticket etiquette maritime astronomical manganese`，均为空结果。这个对照表明词面改述可以在片段含有多处共同证据时返回结果，也保留对低证据查询的拒绝。

## 回归门禁

生产修复提交为 `f87116a9`。按顺序运行 `python developer/tests/ci/run_static_suite.py`，80/80 通过，报告时间为 2026-12-03 01:30:16 UTC。随后执行 `python developer/tests/e2e/suite_practice_flow.py`，30/30 通过，报告时间为 01:34:25 UTC。打包门禁重新构建 release，验证宿主与 sidecar 互相匹配，使用 WebView2 `158.0.4370.45` 和 EdgeDriver `158.0.4370.33`。独立桌面回放复用该二进制，SHA-256 为 `78f078ca890434ba16c8c730d8c0f4bd581b42f461cd57ad854e5699f7f863f3`。门禁元数据记录了一份未跟踪的研究报告及构建生成文件换行差异。

`cargo test --release -p ielts-db --test practice_library_search --offline -- --nocapture` 为 3/3。正式种子覆盖全部 242 份阅读，其中 P1 为 74，P2 为 81，P3 为 87。听力夹具 `l1-e2e` 的 q5 返回可见题干，只有答案或解析包含的词没有命中。正式语料在一台 Windows 主机上首次查询约 123 ms，重复查询约 126 ms，指定材料和题号约 0.81 ms，限写作查询约 2 ms。这组计时只覆盖本地的 Rust 检索回放。

## 阅读题库与复盘的后续交付

- **复盘后的相似练习。** 发布构建用 242 篇内置阅读的可见正文计算稀疏 TF-IDF 向量，按篇级余弦选邻居，再从两篇正文中挑选能对照的段落。段落需共享至少三个低文档频率词。两次离线生成字节一致，索引大小 619,362 字节，有 222 篇产生至少一项推荐。已交卷的复盘最多显示三篇，排除当前材料及内容重复项。宿主检查作答记录的材料版本，并验证当前题库文件和候选版本，避免拿旧摘录定位新正文。随包版本缺少覆盖时显示暂不可推荐。
- **默认阅读题库全文搜索。** 可以搜标题、正文及题干。随包材料使用构建时索引，受支持的本地导入材料使用同一可见文字抽取。结果提供原文片段和可直接打开的命中位置。答案键、复盘解析和明确隐藏文字不进入检索内容。
- **Coach 的跨练习请求。** 宿主读取本轮学生文本来开放跨练习工具。请求另一份材料并给出主题时使用题库搜索，明确要相似练习时可优先按当前材料版本读取离线推荐。同题问法继续使用绑定作答的证据。自由正文引用与工具回执仍应分别理解。

离线相似使用正文词汇共现，适合按主题换篇；没有验证对同义改述或同一答题技能的识别。两篇茶史互为第一推荐，配对原文涉及茶传入日本和佛教僧侣。新西兰作家题可以推荐儿童文学，另一篇人物传记未达到严格门槛。丝绸材料首推茶史，两篇仅共享中国朝代与背景词，说明向量相似度仍可能偏离主题。完整相关性与学习收益需要更多标注和实际使用数据。

```powershell
cargo test -p ielts-db --offline --test practice_reading_similarity -- --nocapture
python developer/tests/e2e/reading_similarity_desktop.py target/release/ielts-practice-tauri.exe
```

离线专项 Rust 测试 2/2。在无 AI 配置的独立 Windows WebView 中，`p1-high-01` 作答前没有相似练习入口，作答后显示三条，第一条打开 `p1-high-90` 并定位 `passage/passage-main/5`。回放同时核对了展开时显示的两段原文与宿主返回值一致。

全文搜索专项 Rust 测试 1/1。Windows WebView 的 `Han Dynasty` 查询打开 `p1-high-90` 的 `questionGroups/group-1/bodyHtml/4`，题干在右栏高亮并滚动到位。切换到 P2 后该 P1 结果消失，切回 P1 后恢复。写作题库查询从实际题干唯一定位到 `bc-task2-0134`。共享抽取另用导入材料验证了 `hidden`、`display:none` 和 `visibility:hidden` 中的哨兵词均不可查。

最终源码的独立 WebView 预检复验了全文命中、写作题干和复盘推荐，并确认导入材料的重复表格命中 `passage/table/main/2`，跨相邻单元格高亮正确的第二行。通过本地模型桩强行发送跨题工具调用时，明确限定在当前文章的学生请求收到 `coach.library_out_of_scope`，没有返回跨题结果。这验证的是宿主工具边界，未测真实模型的使用效果。

`742f4eee` 的全仓静态检查为 80/80，随后打包练习流为 30/30。全文、写作、Coach 边界和无 AI 配置的相似练习深跳均再次通过打包后二进制，SHA-256 为 `a1531c78ba91f06b1787e065b3bc7328fedc307e5c48acce3c0b91be98294dd8`。
