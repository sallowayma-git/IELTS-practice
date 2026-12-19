# 规格书 C 轮：记忆正确性

> **历史档案，仅供追溯。** 下文保留当时的假设及结论。已发布的 SQL 已冻结，结构变更必须追加迁移。开发与验收遵循 [AGENTS.md](../../AGENTS.md) 和[发布数据兼容性](INDEX.md#发布数据兼容性)。

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 前置：A 轮（维度）、B 轮（读路径）已提交
> 原则：项目从未发布，baseline 直接改，不写迁移、不做兼容。只修已经核实的问题，不扩展功能。

## C1. 被注入的记忆不能自己给自己续命

**现状**：

- 线程冻结画像时，被选中的每条记忆都会执行 `recall_count += 1`、刷新 `last_recalled_at`（`coach/profile.rs` freeze）。
- 每日清理（`consolidation.rs:~145-160`）和每周清理（`memory_forgetting.rs`）都把 `last_recalled_at` 当成新鲜度，把 `recall_count >= 3` 当成免于遗忘的保护。
- `importance` 是常量，所以总是同一批记忆被选中，结果永远不衰减。

**改法**：

- 遗忘判断的新鲜度只看 `COALESCE(last_observed_at, updated_at, created_at)`。去掉 `last_recalled_at` 参与的 MAX，去掉 `recall_count < 3` 保护。
- `recall_count` 和 `last_recalled_at` 继续记录，但只用于展示和诊断，不参与任何保留决策。

## C2. 每周汇总只写"学什么"，不写"怎么学"

**现状**：周汇总的提示词（`agent-runtime-python/src/ielts_agent/dream/weekly.py:~822-878`）给模型开放了全部 7 个命名空间，还要求模型把"学习者偏好"写进 `strategy`。宿主端的 validator 对 CognitiveRuntime 来源没有命名空间限制，`memory.rs:~1675-1715` 还专门给推断出来的 preference/goal 留了淘汰池。

**改法**：

- 宿主端加拦截：在 `crates/ielts-application/src/memory/validator.rs` 的身份校验里，来源是 CognitiveRuntime（每周汇总）时，只允许 `knowledge`、`language`、`strategy`。`behavior`、`metacognition`、`preference`、`goal` 一律拒绝，错误码明确。
- 提示词同步：`weekly.py` 的命名空间列表只给这三个。删掉"把偏好写进 strategy"的指令；`strategy` 只记录"哪种讲法对这个学习者有效或无效"的观察，不写成"该学习者偏好……"。同时删掉要求模型复述写作分项分差（这件事现在由维度 `writing.weakest_criterion` 负责）的指令。Python 端如果有重复的命名空间校验（例如 `memory_proposals.py`），同步收紧。
- 删掉 `DERIVED_PREFERENCES` 淘汰池和 `MAX_DERIVED_PREFERENCE_MEMORIES_PER_SCOPE`（推断偏好已经不可能产生）。
- 排序 CASE 列表（`system_context.rs` 的 `memory_rows`、`question_type.rs`）和 `memory_forgetting.rs` 的 `QUIET_NAMESPACES` 保持可用即可：学习者自己的 `preference`/`goal`（`user_explicit`）仍然存在，不要删这些命名空间本身。

## C3. 只保留一套遗忘清理

**现状**：每日的 `archive_stale_once_per_day`（`consolidation.rs:97-216`，`daily_worker.rs:~348/463` 调用）和每周的 `sweep_forgotten_memories`（`memory_forgetting.rs`）规则重叠而且矛盾（behavior 21 天 vs 90 天）；每日那套无视 `valid_to`，硬编码 `user_id='local'`，违背 `daily_worker.rs:~139` 注释里"每周汇总是唯一的记忆写入者"。`memory_capacity_state` 只在 baseline 里初始化过，从来没人读。

**改法**：

- 保留每周的 `sweep_forgotten_memories`，把需要保留的按命名空间天数放进它的一张 const 表。
- 删除 `archive_stale_once_per_day`、`archive_stale*`、`ArchivePolicy`（`crates/ielts-domain/src/consolidation.rs`）、`ConsolidationService::archive_stale`、Tauri 命令 `consolidation_archive_stale` 及其注册、前端和 mock 里对它的调用、`daily_worker` 里的调用。
- 删除 `memory_capacity_state` 表（baseline、backup 表清单、seed）。

## C4. 自动保存的偏好卡片不算"学习者原话"

**现状**：`src-tauri/src/commands/memory_card.rs:~268-290` `save_due_notebook_preferences` 每天把到期且没被撤销的 coach 卡片自动确认（`auto_enabled` 默认 true），存成 `source_class='user_explicit'`，从此免于衰减和淘汰，排名第一。

**用户决定**：保留自动保存，但自动保存的卡片存成可衰减的普通记忆；只有学习者手动确认的卡片才是 `user_explicit`。

**改法**：

- 确认路径带上"是否手动"。自动保存时 `source_class='consolidated'`，手动确认保持 `user_explicit`。
- 自动保存的记忆照常进画像、照常可以被遗忘清理和每周汇总处理。
- 笔记本界面上卡片状态的展示不变。

## C5. 级联归档改成"全部支撑失效才归档"

**现状**：`consolidation.rs:36-67` `propagate_support_change_in_transaction`：一条汇总规律只要有任意一条支撑记忆被归档或被否定，就把它连同下游全部归档。

**用户决定**：全部支撑都失效才归档。

**改法**：

- 对每个受影响的规律，检查它的 `supports_consolidation` 来源里是否还有 `active` 的支撑。还有 → 不动；一条都没有 → 归档。
- 递归传播保持现有的防环处理。
- 没有调用方传 `"improved"`：删掉这个分支（死代码）。
- 同步 `crates/ielts-domain/src/consolidation.rs` 里描述该规则的文档注释。

## 不做

- 删除 extractor 链路、合并候选记忆两段式流水线、收缩 schema 枚举：D 轮。
- Rule A / Rule B（`cross_module.rs`）：Rule B 在 F 轮改成维度；Rule A 在 D 轮评估。

## 测试

每一项至少一个能证明行为改变的测试：

- C1：一条记忆被反复冻结召回，但很久没有新观察 → 照样被遗忘。
- C2：CognitiveRuntime 提交 behavior/preference 记忆 → 被拒绝；knowledge/language/strategy → 通过。另外有一个 Python 端提示词契约测试（如果已有同类测试，跟着它的写法）。
- C3：每日任务不再归档记忆；每周清理覆盖原来每日清理覆盖的命名空间。
- C4：自动保存 → `consolidated`；手动确认 → `user_explicit`。
- C5：两条支撑归档一条 → 规律保留；两条都归档 → 规律归档。

现有测试只按新规则修改，不放宽。

## 验收

- `cargo test -p ielts-db`、`cargo test -p ielts-application`、`cargo test -p ielts-practice-tauri --lib` 全绿。
- Python sidecar 测试（`agent-runtime-python` 里实际使用的测试命令）通过。
- `python developer/tests/ci/run_static_suite.py` 通过。
