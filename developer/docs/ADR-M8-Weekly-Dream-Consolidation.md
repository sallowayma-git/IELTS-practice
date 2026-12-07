# ADR-M8: Weekly Dream + Cross-scope Pattern + Memory Consolidation

日期：2026-08-16
状态：Accepted
基线：[v1.3 历史基线](https://github.com/sallowayma-git/IELTS-practice/blob/76aa89ec5eee00e778716efdb9b7c1e6f49b113a/developer/docs/IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.3_Post_M2_Python_First_RAG.md) 第 M8 章（行 8396-8666）

> **2026-10-05 修订**：weekly 调度已改为仅本地周末、自上次完成起的窗口（≤28 天）、有界重试，幂等键为周末所在 ISO 周，不再是“上一个已完成 ISO 周”。当前运行合同（含每个周末的失败上限）见 [v1.5 日记、周记与札记](IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md#日记周记与札记)。

> **2026-12 修订（Round C）**：D7 改为“最后一条 active support 退出才归档 pattern，SUPERSEDE 时复制 support 边”；D8 改为单一周度 sweep（`STALE_DAYS`），删除 per-kind policy / `memory_capacity_state` / `consolidation_archive_stale`；周度 dream 只能写 knowledge/language/strategy，且只能对这三个 namespace 的记忆做定向修改。

## Context

M7 Daily Dream 完成后，引入跨题型/跨文章/跨时间的可证伪学习模式发现。这是 TechSpar Stage 3 对我们价值最大的部分：从分散低层 observation/memory 发现 cross-scope pattern。但必须比 TechSpar 更强地保留 evidence identity、并发安全和 promotion gate。M8 是 Python orchestration / Rust promotion gate。

## Decisions

### D1. Stable-ID validation，不复制 TechSpar index-based support（M8-02）
TechSpar consolidation 用 `supporting_wp_indices` 并在 LLM 返回后通过文本检查列表是否变化（`memory.py:1634`）。IELTS 给 LLM stable `mem-*` IDs + summaries，LLM 返回 `supportingMemoryIds`，Rust validator 从 DB 重新加载这些 IDs（不信任 LLM index），hallucinated ID → 整条 pattern 拒绝（M8-01 宁可 0 pattern）。

### D2. 四条 pattern gate + 宁可 0 pattern（M8-01，R2 clean-room）
保留 TechSpar `memory.py:1590-1705` 四 gate 思想：跨≥2 独立 scope/topic、抽象层次高于原 observation、有用户未显式意识到的新价值、可被未来证据证伪。系统 prompt 编码「prefer zero over wrong」。Python 侧预校验，Rust 重验（双 gate）。

### D3. 保守阈值，config 化（M8-03）
默认：min_supports=3、min_new_evidence=3、min_distinct_assets=2、min_distinct_scopes=2（cross-cutting）、cooldown=6d。不复制 TechSpar 数值；config 化供 longitudinal fixtures 调整。

### D4. Pattern 类型固定 5 种，禁止诊断类（M8-05）
允许：cross_skill_strategy/metacognitive_pattern/behavior_pattern/stable_learning_preference/recurrent_language_pattern。禁止 medical/personality/intelligence/mental_health。DB CHECK + Rust enum + Python allow-list 三重校验。新跨领域高阶 pattern 留 M8 已覆盖（cross_skill_strategy/metacognitive_pattern）；TechSpar 的「更高阶」实际不需额外类型。

### D5. Consolidation 不物理删除，保留 lineage + 可 reverse（M8-06，§23.17）
`apply_consolidation`：新建 consolidated memory（source_class='consolidated'），每个 support 插入 `memory_relations(support→consolidated, supports_consolidation)` + 标 superseded（不删除）。保留 statement/mutation history/supersedes_id。归档也不删除。

### D6. Independent evidence（M8-04）
同一题连做 3 次不算 3 个独立 support。diversity 用 `subject_key`（asset identity）+ scope + namespace 判定。

### D7. Improvement/regression propagation（M8-07，不文本匹配 supports）
`propagate_support_change_in_transaction(memory_id)`：support 退出后，没有任何 active support 的 pattern 随之归档（沿 `supports_consolidation` 传递，不跨用户；不删除）。pattern 只要还有一条 active support 就保持 active。按 stable memory_id，不按文本匹配（TechSpar `memory.py:965` 的反模式）。support 被 SUPERSEDE 时，同一事务把旧行的 `supports_consolidation` 边（作为 source 与作为 target）复制给新行（受 UNIQUE 约束保护）。不再有 improved 触发的 confidence decay。

### D8. 周度遗忘 sweep（M8-08，现行）
`sweep_forgotten_memories`：一次确定性 sweep，按 `STALE_DAYS`（behavior 21、metacognition 60、strategy 60、preference 90、knowledge/language 120 天；goal 不因安静而遗忘）、`valid_to` 到期、improved 21 天归档 inferred 记忆；`user_explicit`/`system_policy` 不动。没有 per-kind policy 表，没有 `memory_capacity_state`，也没有 `archive_stale` 命令。归档不删除（status='archived'）。

### D9. User feedback backend（M8-09，stable memory_id）
`record_memory_feedback(memory_id, kind)`：6 种 kind（accurate/inaccurate/partially_accurate/outdated/not_about_me/acknowledged）。`inaccurate` 是强 contradiction，触发 M8-07 decay，但**不删 learning facts**（只记 feedback 行）。`outdated`/`not_about_me` archive 不删除。

### 2026-10-01 生命周期纠偏（覆盖 D7/D9 的旧实现描述）

用户 `inaccurate`、`outdated`、`not_about_me` 反馈在同一事务记录反馈、归档源记忆和其全部同用户 `supports_consolidation` 派生结论；普通无派生记忆也必须停止进入 active context。归档保留正文、证据和关系，并写 mutation audit；绝不删除 canonical learning facts。支持失效按稳定 ID 递归传播（UNION 去重），兼容已有循环/自环，不能跨用户节点继续遍历，任何 SQL 失败回滚全部动作。stale sweep、显式归档、候选 ARCHIVE 与 forget 共用该传播路径；forget 保持独立脱敏语义。

### D10. Predicted hypothesis 禁止自动 promotion（M8-10）
`source_class='predicted'` 的 support 直接 reject（`predicted_only_support`）。必须有 observed support 才能晋升 active learner belief。

### D11. Rust 拥有 promotion gate；Python 只产 candidate
Python Weekly Dream 只产 `PatternProposal` candidate 提交给 `dream.run_weekly` reverse-RPC；Rust validator 重验 + apply。Python 从不直接写 active memory（no bypass）—— consolidation 通过 `apply_consolidation` 写新 consolidated memory，promotion 走 M3 路径。

## TechSpar clean-room 边界
- R2：借 `memory.py:1590-1705` 四 gate 思想，不复制 index-based support（D1）、不复制 process-local task_status（M7）、不复制 mutable profile.json truth。
- R2：`memory.py:965` decay 思想保留，但不按文本匹配 supports（D7，用 stable ID）。
- R2/R3：`memory.py:1492 apply_pattern_feedback` 思想保留，用 stable memory_id（D9）。

## 当前限制
- `memory.candidate_pool` reverse-RPC 当前 sample reading activity slice（bounded pool）；full cross-activity pool 是 M9 diagnostic surface。
- weekly dream 未做 live model E2E（与 M3/M5/M6/M7 一致：验 contract/protocol/persistence 边界 + 确定性测试）。
- `STALE_DAYS` 是基线，未跨数据量验证。
- `dream_runs.scope` 列未添加（改用 background_jobs.job_kind 区分 weekly/daily；ALTER TABLE ADD COLUMN 非幂等，省略以保 migration replay-safe）。

## Capabilities（供 Python 对齐）
- `dream.run_weekly` v1 — 入参 `{query: WeeklyDreamQuery{userId, journalId}, patterns: PatternProposal[]}`，出参 `WeeklyDreamResult{runId, query, report, receipts}`。
- `memory.candidate_pool` v1 — 入参 `{window: string}`，出参 `{candidates: [{memoryId, key, pendingVerification}], truncated}`。
- 复用既有 v1：`model.invoke`（weekly pattern discovery LLM）、`dream.run_daily`/`journal.build_daily`（M7）。
