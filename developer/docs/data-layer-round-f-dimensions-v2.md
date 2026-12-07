# 规格书 F 轮：维度 v2，以及把维度接进自进化调度

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 前置：A–E 轮已提交
> 原则同 A 轮（见 `learner-dimensions-v1.md` §0）：只测量不猜测；目录封闭（上限 16）；偏离由宿主判断；参照值放在取值的自然边界上，让维度天然单边；不建表、不缓存、不哈希；纯读。

## F1. 新增 3 个维度，替掉 2 条特殊路径

每个维度都必须写成"现有持久化数据上的计数或比率"。先读懂被替换的旧代码，再移植它的口径，不要自己发明。

| key | activity | 来源与公式 | reference / scale | min_n |
|---|---|---|---|---|
| `coach.feedback_pattern` | 全局 | 替换 `coach/profile.rs` 的 `teaching_note_lines` 和 `TEACHING_NOTE_MAP`。窗口 30 天内，coach 回答收到的非 `thumbs_up` 反馈加上 re-ask（`coach_feedback` UNION `coach_reask_links`，口径照抄 `teaching_note_lines`），取出现最多的那一种；value = 这种反馈的条数 / 窗口内被评价过的回答数。statement 用 `TEACHING_NOTE_MAP` 里这种反馈对应的那句指令改写成事实句，例如 `Coach feedback: 40% of rated answers were marked too long.` | 0 / 0.5 | 3（被评价过的回答数） |
| `reading.redo_fix_share` | Reading | M2 观察 `reading.repeat.corrected` 和 `reading.repeat.still_wrong`（窗口 30 天）；value = still_wrong / (corrected + still_wrong)，即"重做之后还是错"的比例。statement：`Reading redo: 45% of previously missed questions were still wrong on redo.` | 0 / 0.6 | 5（重做的题数） |
| `vocabulary.chronic_misses` | Vocabulary | 替换 `cross_module.rs` 的 Rule B（"慢性错词"）。口径照抄 Rule B 的判定条件；value = 满足条件的词数 / 复习过的词数。statement 最多列出 3 个词作例子（词本身先过 `is_safe_for_prompt`）。 | 0 / 0.3 | 20（复习过的词数） |

**删除**：

- `LearnerProfileSnapshot.teaching_notes` 字段、`teaching_note_lines`、`TEACHING_NOTE_MAP`、`PROFILE_MAX_TEACHING_NOTES`、`fit()` 里对它的处理、`COACH_PROFILE_LABEL` 里描述它的句子（如果有）。旧的冻结画像里有 `teachingNotes` 时，反序列化必须照常成功（struct 没有 `deny_unknown_fields`，先确认这一点并写一个测试）。
- `cross_module.rs` 的 Rule B：删除它写入的 vocab 散文记忆、`structured_json`，以及每周的刷新和归档逻辑。Rule A 不动。
- `PROFILE_MAX_DIMENSIONS` 从 4 改为 5：teaching notes 原来有 3 个名额，现在并进维度里。

**偏向策略的维度（`coach.strategy_lean`）这一轮不做**：先确认 coach 策略的"有效/无效"结果是否已经可靠地落盘（`coach_messages.structured_payload.teachingNotes[].outcome` 或 `coach_strategy_assignments_v0`）。如果能写成干净的计数，在报告里给出建议的公式，不实现；写不出来就说明原因。

## F2. 把维度全量结果写进 weekly pack

- `weekly_pack.rs` 新增字段 `learnerDimensions`：调用 `measure_dimensions_at(conn, now)`，输出每个证据充分的维度的 `{key, statement, salience}`。不加 `value`：数字已经写在 statement 里，不要给模型第二种格式。按 salience 降序排列，受一个小的 token 预算约束（照 pack 里其他段落的写法新加一个常量，例如 400 token）。
- Python `agent-runtime-python/src/ielts_agent/dream/weekly.py`：
  - pack 的类型或解析接受 `learnerDimensions`；
  - 提示词里加一句：这些是宿主测量的行为事实，用来安排下周的重点；不要写成记忆，也不要用文字复述里面的数字。
  - 如果 Python 端有严格的 schema（例如 pydantic `extra='forbid'`），同步更新。
- 周报 / study plan 的规划路径（`planner/study_plan.py`，以及 `src-tauri/src/cognitive_runtime.rs` 里 `planner.study_plan` 用到的 host 输入）：同样提供 `learnerDimensions`，让计划能读到练习天数、词汇待复习比例这类信号。如果改动面超过 2 个文件、或者需要改协议版本，就只做 weekly pack，把 planner 的部分写进报告作为建议。

## 测试

- 3 个新维度各自：证据不足时不出现；种好数据时 value 和 statement 正确；窗口边界正确。种数据走生产写入路径（coach 反馈命令或函数、重做作答的投影、词汇复习函数）。
- 旧画像里有 `teachingNotes` 时照常反序列化；新画像不再包含 `teachingNotes`。
- Rule B 删除后，不再产生慢性错词记忆；`cross_module` 的其他测试照常通过。
- weekly pack 包含 `learnerDimensions`，按 salience 排序，受预算约束；E 轮的 pack 快照测试相应更新，只允许多出这个字段。
- Python：weekly 提示词契约测试覆盖新字段和新指令。

## 验收

- `cargo test -p ielts-db -j 1`、`cargo test -p ielts-application -j 1`、`cargo test -p ielts-practice-tauri --lib -j 1` 全绿。
- `agent-runtime-python` 下运行 `PYTHONPATH=src python -m pytest tests -q` 通过。
- `python developer/tests/ci/run_static_suite.py` 退出码为 0，并附上 report json 的汇总。
- 同步更新 `learner-dimensions-v1.md` 的目录表（或者新写一份 v2 目录），确保文档和代码一致。

## 接入范围

周包在原证据行预算分配完成后填充维度。独立 Study Planner 涉及 Rust 输入、Python 类型及规划逻辑三个文件，保留后续接入。慢性错词按词条 ID 读取复习状态，保持 Rule B 的无词表累计错误和两份素材门槛。词表内和词表外的已复习词条均计入分母。
