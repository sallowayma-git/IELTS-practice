# 规格书 D 轮：删掉没人调用的记忆写入链路，合并候选流水线，收缩 schema 词汇

> **历史档案，仅供追溯。** 下文保留当时的假设及结论。已发布的 SQL 已冻结，结构变更必须追加迁移。开发与验收遵循 [AGENTS.md](../../AGENTS.md) 和[发布数据兼容性](INDEX.md#发布数据兼容性)。

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 前置：A/B/C 轮已提交
> 原则：从未发布，baseline 直接改，不写迁移。删除前必须用 grep 证明没有产品调用方；发现产品调用方就停下来报告，不硬删。

## D1. 删除 extractor 链路（没有任何产品调用方）

**现状**：`memory_generate_candidates`（`src-tauri/src/commands/memory.rs:~96-268`、`~316-335`）→ `cognitive_runtime.rs generate_memory_candidates`（~978）→ Python `memory_extractor.py` / `memory_manager.py`。唯一的引用方是 `lib.rs` 的注册和 dev mock（`developer/tests/dev-mock/handlers.js`）。

**删除**：

- Tauri 命令、注册、capabilities 和 permission 条目、`src-tauri/gen/schemas` 里对应的条目（通过一次构建重新生成，不手改）。
- `cognitive_runtime.rs` 里的 `generate_memory_candidates`，以及 `runtime.py` 里对应的 RPC 分发。
- `crates/ielts-db/src/memory.rs` 里只为 extractor 服务的函数：`prepare_memory_candidate_input`（~29-190）、`load_candidate_context`（~1940-2046）、observation→namespace 映射（~119-157）等。只删唯一调用方是 extractor 的函数。
- Python：`memory_extractor.py`、`memory_manager.py`、`tests/test_memory_extractor.py`。`memory_proposals.py` 如果只被它们使用也删；被每周汇总复用的部分保留。
- 前端 `apps/writing-vue/src/api/memory-repository.js`（及 `.d.ts`）里的 `promoteMemoryCandidate` 和 extractor 相关的封装（没有消费方）、dev mock 对应的 handler。
- `crates/ielts-db/src/agent/mod.rs` 里只映射 extractor 的 run kind：确认没有其他用途后删除。

## D2. 候选记忆两段式流水线合并成一步

**现状**：每周汇总的路径是 `MemoryService::apply_cognitive_mutations`（`crates/ielts-application/src/memory/service.rs:~180`）→ validator → `persist_memory_candidate_batch`（`memory.rs:~276`）→ `promote_memory_candidate`（~420）→ `apply_proposal`（~1507）。`pending` 状态对用户从来不可见，写入候选后紧接着就晋升；晋升时还要再做一遍快照校验和证据校验（`verify_snapshot_in_transaction` ~1133、`verify_candidate_evidence` / `verify_new_lifecycle_evidence` ~1404-1506）。记忆在周报事务之前就已提交，所以出错路径里写着"记忆已经应用"（`journal.rs:~510`）。

**改法**：

- 每周汇总改成：validator 通过 → 在**周报同一个事务里**直接 `apply_proposal`，每条变更写一行 `memory_mutations`，带上本次周报的 run id（现在传的是 `None`，见 `journal.rs:~470`）。
- 删除 `memory_candidate_batches`、`memory_candidates` 两张表，以及 replay hash、各种 disposition、`reject_pending_candidate`、写入后再校验的那几道检查。宿主端只保留三条校验：证据 id 存在、目标记忆是 active、内容通过 `is_safe_for_prompt`。C 轮的命名空间拦截保留。
- 读候选表的地方（`weekly_report/store.rs:~42`、`journal.rs:~559` 的 `weekly_memory_changes`、`safety/operational.rs`）改成读 `memory_mutations`。
- 备份表清单、history 清理同步。
- `verify_new_lifecycle_evidence` 在证据观察被裁剪后会永久失败（报"rebuild the projection"）：这道检查随流水线一起删除。

## D3. schema 词汇收缩到实际写入的值

根据代码实际写入的值收缩（每一项先 grep 确认没有写入方再删）：

- `memory_items.status` → `active|superseded|archived|deleted`（`candidate/pending_review/rejected/quarantined` 从未写入）。
- `memory_items.source_class` → `user_explicit|consolidated`（`observed/predicted/system_policy` 从未写入）。同步删掉代码里处理它们的分支，例如 `system_context.rs` 里 `source_class != 'predicted'` 这类过滤，以及 `memory.rs` 里对 `system_policy` 的保护。
- `memory_relations.relation_kind` → 只保留 `supports_consolidation`。
- `memory_feedback.feedback_kind` → 只保留真正有行为的：`inaccurate|outdated|not_about_me`。前端如果会发送 `accurate/partially_accurate/acknowledged`，就停下来报告，不删。
- 删除从未被读取或恒为常量的列：`importance`（恒为 0.5/0.6，却是首要排序键 → 排序改成 `confidence DESC, last_observed_at DESC`）、`source_trust`、`successful_use_count`、`valid_from`、`title`、`memory_type`（是 namespace 的 1:1 函数）、`memory_items.sensitivity`（恒为 `normal`，删掉所有对它的过滤）。注意 `learning_events.sensitivity` 是另一张表，**不动**。
- `memory_evidence.evidence_role`、`memory_mutations.operation` 收缩到实际写入的值。
- 重复的 helper：`hash_text`（`cross_module.rs` 与 `memory.rs`）、`normalized_label` / `normalize_label` 合并成一份。

## 不做

- Soul（`soul.companionNotes` 存在 `explicit_user_preferences` 里）：语义不对，但改动面涉及设置页和周叙事，单独评估。
- `cross_module.rs` Rule A：F 轮再评估。
- 词汇复习状态一分为二（settings 与表）：E 轮。

## 测试

- 删除 extractor 相关测试。
- 每周汇总：变更和周报在同一个事务里提交；周报失败时记忆不变（新测试：注入一个周报写入失败，断言 `memory_items` 没变）。
- 周报的"本周记忆变化"从 `memory_mutations` 读出，内容和以前一致。
- 现有记忆测试按新 schema 修改，不放宽行为断言。

## 验收

- `cargo test -p ielts-db -j 1`、`cargo test -p ielts-application -j 1`、`cargo test -p ielts-practice-tauri --lib -j 1` 全绿。
- Python sidecar 测试通过。
- `python developer/tests/ci/run_static_suite.py` 退出码为 0，且 `developer/tests/e2e/reports/static-ci-report.json` 里没有失败项。
