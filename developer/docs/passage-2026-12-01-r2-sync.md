# Passage 2026-12-01-r2 题库对齐

本次工作位于 `F:/workspace/IELTS-Atlas-OpenSource` 的 `opensource` 分支，基于远端最新 `deded0df`。原工作目录 `F:/workspace/IELTS Atlas` 的未提交修改保留。

## 数据范围

上传 HTML 的 SHA-256、逐篇映射、频率前后值、内容差异和未匹配项见 [同步证据](evidence/passage-2026-12-01-r2-sync.json)。原始文件只作为数据读取：静态解码 Base64，再用 JSON 解析器提取 `__STUDENT_LIBRARY__`、`__STUDENT_MANIFEST__`，不执行其脚本。

| 项目 | 数量 |
| --- | ---: |
| 十二月来源文章 | 184 |
| 当前题库文章 | 239 |
| 稳定 Passage ID 匹配 | 174 |
| 规范化标题补充匹配 | 4 |
| 已同步月份/频率的文章 | 178 |
| 频率实际变化 | 47 |
| 正文、题目、答案或字数限制更新 | 65 |
| 重建的题组 | 52 |
| 正文或独立导语更新 | 42 |
| 答案键变化（含控件值编码变化） | 37 |

## 怎样识别差异

1. 优先按 `zyzPassageId` 匹配，缺失时只接受唯一的规范化英文标题匹配。保留 `examId`、脚本地址、PDF 可用性及退休 ID 别名。
2. 比较题组全部 HTML 字段，包括 `leadHtml`；部分旧题组的题目实际存放于该字段。去掉展示标签、规范化标点/空白，并把填空控件两边的文本分别比较，保留正文和题干中的数字。
3. 独立核对正文（包括 `passage.lead` 导语）、题干/选项、答案和明确的字数限制。选项通过源 `optionId` 映射为既有控件支持的值；正文或题干有实际变化时才更新相应内容。旧三选题的一个数组对应三个分值，不把它误判为缺题。本次还反向检查了保留正文的旧段落，未发现漏处理的删句、删段。
4. 保留已发布的题目 ID 和显示题号；重建内容仅使用当前运行时已支持的 radio、checkbox、text、select 控件。对应解析同步到新题源；正文更新后移除无法保证对应的旧全文翻译，保留题目证据和解释。
5. 重复审计应得到零频率变化、零内容变化。HTML 原文不变时，该流程可重复运行。

典型实际变化：`p2-high-128` 的集中注意力题干重写；`p3-high-159` 的格林童话题干改写；`p3-low-166` 从旧火星地球化内容替换为新版火星生命/陨石内容；`p3-high-167` 的 37–40 题从 `ONE WORD ONLY` 改为 `NO MORE THAN TWO WORDS`。`p1-high-24` 的第 2 题由 `NOT GIVEN` 改为 `TRUE`。

## 保留边界

来源中的六篇未找到可靠的现有对应：Goya's portraits、IQ Scores、Traditional Maori Fish Hooks、Songs of Ourselves、The controversy about the origins of money、The Sunlight Soap Story。本次不自动新建或覆盖相似标题条目。特别是 Traditional Maori Fish Hooks 与现有 Maori Fish Hooks 的正文和题目不同，不能只凭关键词合并。

现有题库的另 61 篇不在这份来源中，保留其原内容和频率，不把缺席解释为低频。已合法接受的旧文本答案表示保留；本次不批量扩充来源新增的拼写、长短表达等可接受答案别名。难度分值未纳入本次同步。

旧 `generate_reading_assets.node.js` 依赖已废弃的来源目录，并会丢失新 manifest 字段，因此本次使用专用的定向同步工具。

## 重现与验证

先审计，确认报告后用相同参数加 `--apply` 写入：

```powershell
python developer/tests/tools/reading-json/sync_passage_release.py '<原始 HTML 的完整路径>' --report '<审计报告路径>'
```

检查入口：

```powershell
python developer/tests/py/test_passage_release_sync.py
python developer/tests/py/test_reading_generated_data_regressions.py
node --test developer/tests/js/readingCatalogIdentity.test.js
python developer/tests/ci/check_reading_data_integrity.py
python developer/tests/ci/check_reading_explanation_quality.py --scope changed
python developer/tests/e2e/passage_release_sync.py
python developer/tests/e2e/full_reset_flow.py
python developer/tests/e2e/suite_practice_flow.py
python developer/tests/ci/run_static_suite.py
```

浏览器专项通过真实主页面打开练习、填答、提交和校验满分；不使用替代的存储或提交实现。其完整结果位于本地 `developer/tests/e2e/reports/passage-release-sync/report.json`。全量解析质量检查的历史问题另与本次修改前快照比较，不能把历史欠账算作新引入问题，也不能把局部检查通过表述为全库无问题。

最终 [验证证据](evidence/passage-2026-12-01-r2-validation.json)：65/65 篇填答、提交、计分通过；7 项导入契约、10 项题库回归、4 项目录身份测试、数据完整性和本次 65 个解析文件检查通过，清空重置及套题浏览器流程也通过。重复审计为零变化。

全量静态检查首轮 133/139 项通过，未达到全绿：原有 CSS、bundle 同步、架构入口及设置覆盖检查失败，旧阅读 UI 审计超时；独立工作区缺失 Playwright 依赖导致的 DataKernel 检查随后已修复环境并单独通过。本次没有修改运行时代码或 bundle。以同一版解析校验器对比，原全库答案声明不一致 55 项，更新后 49 项，没有新增阻断项；历史缺失解析条目由 354 项减少到 317 项。
