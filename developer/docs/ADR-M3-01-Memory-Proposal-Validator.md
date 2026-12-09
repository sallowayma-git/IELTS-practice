# ADR-M3-01：M3 Memory Proposal Contract 与 Rust Validator

- 状态：Implemented（proposal 合同与 validator 不变；persistence/promotion/audit/Tauri command 已在此边界内落地）
- 日期：2026-08-14
- 范围：严格遵循 [v1.3 历史基线](https://github.com/sallowayma-git/IELTS-practice/blob/76aa89ec5eee00e778716efdb9b7c1e6f49b113a/developer/docs/IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.3_Post_M2_Python_First_RAG.md) 的 M3-01 至 M3-07 边界

## 决策

M3 的 Memory 合同仍是“Python 生成不可信 proposal、Rust 做确定性校验”。validator 合同（namespace、scope wire shape、九种操作、source class 规则、disposition 枚举）保持不变。

Rust domain 暴露固定的七个一级 namespace：`knowledge`、`language`、`strategy`、`behavior`、`metacognition`、`preference`、`goal`。leaf key 可以演化，但必须使用对应 namespace 前缀和小写 ASCII 段。scope 当前只允许显式的 activity scope，线上 wire shape 固定为：

```json
{"type":"activity","key":"reading"}
```

proposal 只能引用稳定的 `obs-*` observation ID 或 `mem-*` target ID；禁止使用 array index mutation。支持任务书规定的九种操作：`ADD`、`REINFORCE`、`REFINE`、`IMPROVE`、`REGRESS`、`CONTRADICT`、`SUPERSEDE`、`ARCHIVE`、`NOOP`。

source class 不由模型输入控制。已于 2026-12 D 轮起 `memory_items.source_class` 只剩 `user_explicit` 与 `consolidated`，`inferred`/`predicted`/`observed`/`system_policy` 及 `PredictedHypothesis` 路径已删除，见 data-layer-round-d-memory-pipeline.md。

validator 在落库前执行：schema/version 与数量边界、namespace/key、稳定 ID、证据存在性、同用户、scope 一致性、Active target、敏感证据、确定性投影 trust、prompt-injection/secret marker、重复 identity 检查。结果只能是 `pending`、`duplicate`、`rejected`、`quarantined` 或 `noop`；validator 不执行 mutation。

## 已在此 authority 边界内补齐

M3-01 原稿把 persistence/promotion/migration 列为“非目标”，现已全部落地且与 validator 同一边界：

> 候选表（`memory_candidate_batches`/`memory_candidates`）、`persist_memory_candidate_batch`/`promote_memory_candidate`、`memory_auto_candidates_v1` 与 Python candidate extractor（`tool.invoke`）已于 2026-12 D 轮删除；每周汇总在周报同一事务内直接写 `memory_items` + `memory_mutations`，见 data-layer-round-d-memory-pipeline.md。

## 取舍与非目标（现状）

- 不在 Rust 添加第二套 extractor、RAG backend、vector store 或 semantic reranker；这些仍属 Python-first derived path。
- 不引入 embedding/Dream/自动 promotion；候选必须经显式 promotion 才进入 Active Memory。
- 证据与 observation 复用 M2.1 cognitive read 的 bounded snapshot；validator 只接受 `normal + deterministic_projection` 的证据进入自动 proposal，敏感或含安全标记的内容直接 quarantine。

## 可验证性

- wire schema：`schemas/memory_proposal/proposal.schema.json`
- fixtures：`schemas/memory_proposal/fixtures/v1/`
- domain contract：`crates/ielts-domain/src/memory.rs`
- Rust authority：`crates/ielts-application/src/memory/validator.rs`
- persistence：`crates/ielts-db/src/memory.rs`，migration `crates/ielts-db/migrations/0001_baseline.sql`
- gates：
  - `cargo test -p ielts-application --lib memory`
  - `cargo test -p ielts-application --test memory_proposal_contract`
  - `cargo test -p ielts-application --test memory_service_contract`
  - `cargo test -p ielts-db --test memory_profile_core`
  - `python developer/tests/ci/check_m3_contracts.py`
