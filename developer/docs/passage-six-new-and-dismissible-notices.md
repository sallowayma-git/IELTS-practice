# 六篇新增题源与可关闭错误提醒

工作目录为 `F:/workspace/IELTS-Atlas-OpenSource`，分支 `opensource`。此前题库对齐的六篇未匹配来源现已全部新增；旧同步报告保留为当时的审计快照。

## 新增题源

| 永久题目 ID | 标题 | 题数 |
| --- | --- | ---: |
| p2-low-252 | Goya's portraits / Goya的肖像画 | 13 |
| p2-low-253 | IQ Scores / 智商分数 | 13 |
| p1-high-254 | Traditional Maori Fish Hooks / 传统毛利鱼钩 | 13 |
| p3-high-255 | Songs of Ourselves / 属于我们自己的歌 | 14 |
| p3-high-256 | The controversy about the origins of money – did it really originate from bartering? / 关于货币起源的争论 | 14 |
| p1-high-257 | The Sunlight Soap Story / 阳光牌肥皂 | 13 |

六个 `assets/generated/reading-exams/<ID>.js` 使用项目的 `ReadingExamSourceV1` 格式；六个 `assets/generated/reading-explanations/<ID>.js` 使用 `ReadingExplanationV1`。两份 manifest 均已登记。全部 `hasPdf:false`、PDF 地址为空，不创建占位 PDF。原有 Maori Fish Hooks 保留为独立题目。

共 17 个题组、80 题/80 分，覆盖信息匹配、特征匹配、标题匹配、单选、多选、判断、观点判断、笔记填空及摘要填空。来源没有图题或附加图像资源，无需另造示意图。Songs 保留九个自然段所属的 A–E 五个逻辑部分。

全文中文释义来自 HTML 内嵌的翻译 sidecar，逐单元核验英文、中文和 SHA256 绑定。六个中文标题写入题目标题，49 个正文/导语/注释译文按运行时段落顺序保存，避免把标题译文错误插入正文第一段。80 个逐题解析保留答案、原文定位、证据引文、译文及中文解释。

可重复导入命令：

```powershell
python developer/tests/tools/reading-json/sync_passage_release.py '<原始HTML完整路径>' --include-new --apply --report '<报告路径>'
```

固定 ID 不随今后的频率变化而重命名。重复审计目前为零新增、零频率变化、零内容变化，184 个来源全部对应。

## 错误提醒关闭

持久错误提醒增加“关闭提示”按钮，点击后关闭整块提醒区。关闭只影响呈现，不改保存结果、不删除诊断记录、不触发重试。同一已关闭事件的后续刷新不会让它重新出现；新事件仍正常显示。原有详情弹窗与诊断历史的关闭、焦点返回行为保留。

实现位于 `js/presentation/incident-center.js`，运行时 bundles 和诊断构建清单已重新生成。

## 新增题源检查

六篇真实主页面打开、填答、提交和满分计分全部通过；另逐项确认 49 个译文卡片对应原文段落、80 个答案解释可见、PDF 不可用。245 篇题库完整性、题目/解析关联、目录唯一性、词汇阅读器段落基线检查通过。

## 错误提醒检查

通知单元测试通过；本地文件、HTTP、子路径三种浏览器环境均验证直接关闭、保留历史、已关闭事件不重现、新异常可见，原有通知场景也通过。清空重置和套题浏览器流程通过。

[新增来源审计](evidence/passage-2026-12-01-r2-six-new-sources.json) · [完整验证证据](evidence/passage-six-new-and-dismiss-validation.json)。此前全量静态套件存在其他基线守卫问题及旧审计超时，本报告仅声明上述实际通过的专项检查。
