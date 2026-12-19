# 规格书 B 轮：读路径去掉重复校验和重复重建

> **历史档案，仅供追溯。** 下文保留当时的假设及结论。已发布的 SQL 已冻结，结构变更必须追加迁移。开发与验收遵循 [AGENTS.md](../../AGENTS.md) 和[发布数据兼容性](INDEX.md#发布数据兼容性)。

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 前置：A 轮（learner dimensions v1）已提交
> 目标：一次普通读取（coach 对话、日报、周报、学习者状态工具）不再付出 O(全部历史) 的校验和 hash 成本。verify 函数只保留为手动诊断命令。
> 原则：项目从未发布，baseline schema 可以直接改，不写迁移、不做兼容。

## 现状（已核实）

1. `src-tauri/src/app/application_store.rs:196-206` `learner_profile`：每一轮 coach 对话都无条件调用 `learner_projections_refresh`，然后才调用 `freeze_coach_learner_profile_for_activity`。线程画像冻结后 freeze 什么都不做，所以第 2 轮及以后的 refresh 是纯浪费。
2. `crates/ielts-db/src/cognitive_read.rs:116 ensure_fresh`：epoch 不一致时先 `learning_observations_rebuild`，紧接着又 `learning_observations_verify`（重新加载全部事件、重新构建、重新 hash），等于把刚完成的工作重做一遍。
3. `cognitive_read.rs require_observations_fresh`：epoch 不一致时又跑一次完整 verify。
4. `crates/ielts-db/src/learner.rs:186 fresh_learner_transaction`：每次读取都无条件跑 `learner_model_verify`，内容是全量 `build_skill_observations` + `build_states_and_schedules` + 加载全部存量行 + `hash_derived`，没有任何 epoch 快捷判断；不一致时 DELETE + 全量重插，然后再 verify 一次。
5. `learning_projection_runs` 每次重建插一行，带 `input_hash`（每个事件做一次 canonical_json + sha256）和 `output_hash`，还要 prune。它真正的用途只是新鲜度判断，而 `learning_ledger_epoch` 已经能做这件事。
6. `crates/ielts-db/src/coach/trace.rs`：每轮 coach 写 `agent_context_items`（产品代码里没有读者）；对完整 prompt 做两次 sha256（`hash` 和 `stored_hash`），非 transient 时两者完全相同。
7. `learning_events.content_hash`：只被 `learning_events_verify` 和 `input_hash` 使用。

## 改法

### B1. 冻结线程不再 refresh

`application_store.rs learner_profile`：只有线程还没有冻结画像（`coach_threads.learner_profile_json IS NULL`）时才调用 `learner_projections_refresh`。在 ielts-db 加一个很小的公开函数 `coach_profile_is_frozen(conn, thread_id) -> DbResult<bool>`，或者把 refresh 移进 freeze 的"未冻结"分支，选更简单的那个。冻结时 weak skills 需要新鲜的 learner_skill_state，所以冻结前的 refresh 必须保留。

### B2. 一个机制管所有投影的新鲜度

把 `learning_projection_runs` 收缩成"每个投影一行的新鲜度标记"：

```sql
CREATE TABLE learning_projection_runs (
  projector_key TEXT PRIMARY KEY NOT NULL,
  projector_version INTEGER NOT NULL,
  source_epoch INTEGER NOT NULL,
  finished_at TEXT NOT NULL
);
```

- 去掉 `id/status/input_count/output_count/input_hash/output_hash/started_at/error_json`，去掉 prune，去掉失败 run 行。重建成功后 UPSERT 一行。
- **M2（`learning_observation_v1`）**：`source_epoch` = 重建完成、在同一事务里写完 observations 之后读到的 `learning_ledger_epoch`（observations 写入本身也会触发 epoch 自增，必须在写完之后读）。M2 新鲜 ⇔ 存在该行 且 `projector_version` 等于当前版本 且 `source_epoch == 当前 epoch`。
- **M4（`learner_model_v1`）**：`source_epoch` = 构建 M4 时所依据的 **M2 那一行的 `source_epoch`**，不是"当前 epoch"。M4 新鲜 ⇔ M2 新鲜 且 M4 行的 `source_epoch == M2 行的 source_epoch` 且版本一致。这样两次读之间别的连接写进新数据时，M2 先变不新鲜，M4 跟着变不新鲜，不会被误判为最新。
- 先确认 learner_skill_* 表的写入不会触发 epoch 自增（看 baseline 里的 6 个 trigger）；如果会触发，就在报告里说明，并按"写完之后再读 epoch"的同一规则处理。

### B3. 读路径去掉 verify

- `ensure_fresh`：新鲜 → 返回；不新鲜 → rebuild → 返回。不再 verify，不再 `projection_run_matches`。
- `require_observations_fresh`：删掉。`fresh_learner_transaction` 改成：确保 M2 新鲜 → 开事务 → M4 不新鲜就 `learner_model_rebuild_in_transaction`（写入 M4 标记行）→ 返回事务。读路径上不调用任何 `*_verify`。
- `ProjectionHeader` 里的 `input_hash/output_hash`：先 grep 全部消费者（src-tauri、`agent-runtime-python/`、`apps/writing-vue/src`、`developer/tests/`）。只被测试或 trace 使用 → 删掉，header 只留 `generated_at`（= `finished_at`）。如果 Python sidecar 或前端真的读了 → 停下，在报告里列出位置，不要删。
- `learning_observations_verify` / `learner_model_verify` / `learning_events_verify` 保留为 Tauri 诊断命令。内部改成直接比较结构（Vec 相等），不再计算 hash；返回值里的 hash 字段改成计数或布尔，同步修改命令 DTO 和调用方。

### B4. trace 去掉写放大

- 删除 `agent_context_items` 表、它在 `trace.rs` 的全部写入和读取、`history/mod.rs` 的清理、`backup/mod.rs` 表清单里的条目。前提：先 grep 确认没有产品读者（src-tauri 命令、前端、Python）。有读者 → 停下并报告。
- `stored_hash`：非 transient 时直接复用 `hash`，不再对同一字符串算第二次 sha256。
- `agent_runs.result_json.memoryIdsUsed` 保持不变（它才是真正的记录）。

### B5. 去掉 `learning_events.content_hash`

从 baseline 删掉该列，删掉写入时的 sha256。`learning_events_verify` 改为直接比较 payload 和期望事件。`idempotency_key` 和 `ON CONFLICT DO NOTHING` **保留**（它防的是真实的重复提交）。

## 不做

- 不把 coach 事件排除在 epoch 之外（B1 之后冻结线程已经不再 refresh，剩下的收益不值这个风险）。
- 不做 M4 增量更新，不让 `learner_skill_observations` 不落盘（留到 E 轮评估）。
- 不动备份恢复时的 checksum 校验、快照的 quick_check、OTA 的 sha256、prompt cache key、AI 文件编辑的 `expectedSha256`：这些防的是真实的数据损坏或安全问题。

## 测试

- 新增或改写：
  - 冻结后第二轮不调用 refresh。可以在 application 层用计数 fake，或者断言 M2 标记行的 `finished_at` 没变。
  - 连续两次学习者读取，第二次不重建（M4 标记行不变）。
  - 新增一次作答 → 下一次读取会重建，结果正确。
  - M2 在 M4 构建之后变化 → M4 被判为不新鲜。
- 删除只测 hash 的断言，换成结构比较；不放宽行为断言。
- `developer/tests/ci/` 里如果有静态检查（例如 `check_m4_contracts.py`）依赖被删的列或函数名，同步修改，保持它们检查的仍然是真实契约。

## 验收

- `cargo test -p ielts-db`、`cargo test -p ielts-application` 全绿。
- `cargo test -p ielts-practice-tauri --lib` 或等价命令能编译通过 src-tauri。src-tauri 需要前端产物时，先 `npm --prefix apps/writing-vue ci && npm --prefix apps/writing-vue run build`（或仓库实际使用的构建命令），构建产物不提交。
- `python developer/tests/ci/run_static_suite.py` 通过。
