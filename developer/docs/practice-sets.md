# 自建题与三科套题（issue 373）

用户可以手写或从 PDF 导入阅读、听力题，写作沿用现有题目管理，再把三科题目组成套题。

## 数据

- `authored_exams` 存正在编辑的草稿，格式见 `crates/ielts-domain/src/authored.rs`。
- 发布会生成 `authored_versions` 的一行和一条 `practice_assets`（`source_kind = 'imported'`，id 为 `user-<exam id>-v<n>`）。发布后的版本不再改动，旧练习一直指向它做的那一版。
- `payload_json` 是考试页面内容的唯一来源。`practice_assets.content_ref` 指向的 `<app data>/authored/<asset id>.json` 只是副本，启动和恢复备份后缺失或内容不一致就重写。
- 音频放在 `<app data>/authored/audio/<sha256>.<ext>`，不进备份；缺失时界面提示重新选择。
- 自建题不进随机抽题、阅读套题、题库列表和题库搜索，只出现在“我的题目”和“我的套题”里。练习记录和错题本照常显示。
- 套题的成员是普通练习。考试页面不知道套题存在。
- 六张新表、自建题的练习，以及生词来源、错题备注、词表进度里属于自建题的来源信息都不参与设备同步。普通词条和其他词表继续同步。AI 对话提到自建题编号、练习编号，或对话本身就在自建题下时留在本机。新建的自建题练习编号以 `authored-attempt-` 开头，删除练习后仍能识别引用。只提到标题或转述内容的仍会同步。

## 套题规则

- 内置阅读题必须可判分。听力和阅读题的文件必须在本机。候选列表、增添成员和开始新练习共用这些条件。

- 一次提交只属于一道成员题。它归给提交之前最近打开过的那一题（限进行中的练习里还没完成、题目相同的成员）。已经关联过的记录不会再次关联，`attempt_id` 上有唯一索引。
- 打开成员时先关联已提交的记录，再把打开时间记为现在，所以以最后一次打开为准；接着草稿做完再提交仍然算数。
- 关联按提交时间处理所有进行中的练习，和先读哪一个无关。套题练习、默写、无尽模式、写作模拟和导入记录不算。取消前先关联一次。
- 已完成的成员在记录被删除后仍算完成。
- 结束时间：取消记取消时刻，全部完成记最后一次提交的时间。最近结束的练习按结束时间排序和显示。
- 录音不在本机的自建听力题不能加入套题，含它的套题不能开始新练习，进行中的练习也不能打开这一题（`practice_sets.audio_missing`）。套题仍可改名、排序和换题，已提交的成员仍可查看。到“我的题目”重新选择音频并发布即可恢复；进行中的练习用的是旧版本，需要选同一个文件（文件名是内容的 sha256）。

## 命令

| 命令 | 参数 | 返回 |
|---|---|---|
| `authoring` | `{ action }` | 见下 |
| `authoring_pick_audio` | 无 | `{ file, name }`，取消时为 `null` |
| `practice_sets` | `{ action }` | 见下 |
| `exam_import_run` | `{ input, onEvent }` | `{ examIds: string[] }` |
| `exam_import_cancel` | `{ importId }` | `null` |

`authoring` 的 `action.kind`：

- `list` → `{ exams: [{ id, activity, title, revision, publishedRevision, latestAssetId, publishedAudioMissing, questionCount, updatedAt }] }`
- `get { id }` → `{ id, paper, revision, publishedRevision, latestAssetId, problems, audioMissing, publishedAudioMissing }`。草稿缺录音看 `audioMissing`，练习入口看已发布版的 `publishedAudioMissing`。
- `create { paper }`、`save { id, revision, paper }` → 同 `get`。`revision` 不是最新时返回错误码 `authoring.conflict`。
- `publish { id, revision }` → 同 `get`。还有问题时返回错误码 `authoring.incomplete`，不发布。
- `delete { id }` → `{ deleted: true }`。软删除，旧记录仍可回看。

`practice_sets` 的 `action.kind`：

- `list` → `{ sets: [PracticeSet], sessions: [Session] }`，先是进行中的，再是最近结束的 10 次
- `candidates { activity }` → `{ items: [{ assetId, activity, title, category, authored, audioMissing }] }`，自建题只给最新版
- `create { title, assetIds }`、`update { id, title, assetIds }` → `{ set: PracticeSet }`
- `delete { id }` → `{ deleted: true }`
- `start { id }` → `{ session: Session }`
- `session { id }` → `{ session: Session }`，读取时关联新提交的练习（`list`、`start`、`open`、`cancel` 也会）
- `open { sessionId, position }` → `{ session: Session }`，记下打开时间；录音缺失时返回 `practice_sets.audio_missing`
- `cancel { sessionId }` → `{ session: Session }`

`PracticeSet` 为 `{ id, title, items: [{ assetId, activity, title, missing, audioMissing }], updatedAt }`。`missing` 指已删除或无法作答。
`Session` 为 `{ id, setId, title, status, startedAt, endedAt, items: [{ position, activity, assetId, title, taskType, openedAt, attemptId, submittedAt, correctCount, questionCount, scoreValue, audioMissing }] }`。进行中时 `endedAt` 为 `null`。

错误码：`practice_sets.title`、`practice_sets.count`、`practice_sets.repeated`、`practice_sets.missing_paper`、`practice_sets.audio_missing`、`practice_sets.not_found`、`practice_sets.closed`，其余为 `practice_sets.failed`。

`exam_import_run` 的 `input` 为 `{ importId, activity, fileName, pages: [{ number, text, image }] }`，`image` 是 JPEG 的 data URL 或 `null`。
`onEvent` 收到 `{ stage: 'reading' | 'recognising' | 'saving', done, total }`。取消返回错误码 `import.cancelled`。
AI 漏掉且能从题号范围推断的题会补成空题，用户填好或删除后才能发布。配图只从对应文章的来源页选取，排除已识别的答案页，题号匹配到多张图时留空。一份听力 PDF 的题目页有两个不同的 “Test N” 标题，或在 31-40 题之后又出现带答题要求、从第 1 题开始的题目页时，报 `import.several_tests`；遇到听力原文或阅读文章就不再往后判断题号重排。请求次数用完报 `import.too_many_calls`。多篇中有一篇失败或返回空结果时整次失败，不留部分草稿；没有标题、文章和题目的空条目（封面、答案页、写作页）跳过。答案只从 PDF 里取，没有就留空。
题目和答案印在同一页时，答案标题之前的题号照常计入。断流的 AI 请求重发一次，其他可重试的失败由 AI runtime 处理。阅读页出现表格或流程图填空时附上页面图片，因为两栏宽表格的文字层和两栏正文分不开。模型拒收图片时，若这次请求里带图的页面都有可用的文字层，就不带图重发一次，本次导入之后的请求也不再带图；其中有扫描页时报 `import.no_images_support`。草稿里的配图不受影响。
