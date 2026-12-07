# 规格书 E 轮：同一个事实只有一个来源

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 前置：A–D 轮已提交
> 原则：从未发布，baseline 直接改，不写迁移。用户看得到的输出（周报、日报、weekly pack 内容、词汇复习行为）必须保持不变。改的是数据从哪里来，不是展示什么。

## E1. 周报 facts 和 weekly pack 合并成一套事实

**现状**：`crates/ielts-db/src/weekly_pack.rs`（`reading_lines`、`redo_lines`、`writing_lines`、`coach_lines` 等）和 `crates/ielts-db/src/weekly_report/facts.rs`（`reading_facts`、`miss_facts`、`redo_facts`、`writing_facts`、`coach_week`）都从 `window_observations` 出发，把同一批事实各算一遍，算出两种形状。

**改法**：

- `WeekFacts` 是唯一的周事实集合。weekly pack 的各行改成由 `WeekFacts` 渲染。
- 同一个事实只算一次：阅读成绩和题量、重做纠正情况、写作分项、coach 提问和反馈天数。
- pack 的 token 预算、截断规则和 JSON 形状保持不变。用现有的 weekly pack 测试做回归。改动前先给代表性数据跑出 pack JSON 的快照测试，改动后必须字节一致；确实需要变化的地方要逐条说明理由。

## E2. 作答类事实统一从作答表读

**现状**：活跃天数（`weekly_report/facts.rs` `active_days`、`journal.rs` 按天计数、`learner_dimensions.rs` `practice_active_days`）、用时（`facts.rs attempt_duration`、`journal.rs time_spent`）、写作分项均值（`facts.rs writing_facts`、`weekly_pack.rs` 规范化、`journal.rs` `AVG(json_extract(...overall))`、`learner_dimensions.rs`）各自写 SQL，口径还不一致：周报的活跃天数不含词汇复习，维度里的含。

**改法**：

- 新建一个很小的共享模块，例如 `crates/ielts-db/src/practice_facts.rs`，提供三个函数：按本地日期统计活跃天（作答完成和词汇复习都算）、作答用时、写作四项分（每个作答取最新一次已完成的评估）。
- 周报、日报、维度、weekly pack 都调用这几个函数。
- 口径统一后用户可见的数字可能会变，例如周报活跃天开始计入词汇复习。每一处变化都要在报告里列出来，并更新对应测试的期望值。只允许有意的口径统一导致的变化。
- 不要把 coach 相关的计数塞进这个模块，除非它们真的被两处以上使用。

## E3. 词汇复习状态只存一处

**现状**：带词表的复习状态存在 `settings` 的 `vocabulary-review` 命名空间（key 是 `[listId, itemId]` 的 JSON，value 是序列化的 `ReviewState`），不带词表的复习状态存在 `vocabulary_review_state` 表（`crates/ielts-db/src/vocab/mod.rs:~400-562`，`apply_vocab_review`）。同一个词的同一种状态分两处存，读的人必须合并两处（A 轮的维度就为此写过一段合并逻辑）。

**改法**：

- `vocabulary_review_state` 加 `list_id TEXT NOT NULL DEFAULT ''`（空串表示不带词表），主键改成 `(item_id, list_id)`。带词表的复习状态全部写进这张表。
- 删除 `vocabulary-review` 命名空间的所有读写；删除维度里合并两处的逻辑，改成直接查表。
- 删词条、清空词表、移除标签时清理复习状态的路径，改成删表里的行。
- 备份恢复：settings 里不再有这个命名空间；表结构变了，按 baseline 处理。
- SM-2 的计算逻辑（`crates/ielts-domain/src/vocab_sm2.rs`）不动。
- 停下报告的规则：前端如果直接读写 `vocabulary-review` 这个 settings 命名空间（grep `apps/writing-vue/src`），就停下来报告，不改。

## 不做

- `learner_skill_observations` 不落盘：它被日报的 skill delta 和 background_jobs 使用，收益不够，不做。
- M2 观察层整体瘦身：不做。

## 测试

- E1：weekly pack 快照字节一致（或逐条说明差异）。
- E2：三个共享函数各有单元测试；周报、日报、维度的现有测试只按有意的口径变化更新。
- E3：带词表的复习写进表；不带词表的复习写进表；同一个词在两个词表里各有一行；删词条会清理这些行；维度读表得到的结果和 A 轮测试的期望一致。

## 验收

- `cargo test -p ielts-db -j 1`、`cargo test -p ielts-application -j 1`、`cargo test -p ielts-practice-tauri --lib -j 1` 全绿。
- `agent-runtime-python` 下运行 `PYTHONPATH=src python -m pytest tests -q` 通过。
- `python developer/tests/ci/run_static_suite.py` 退出码为 0，并附上 report json 的汇总。

## 实施范围

周报与 weekly pack 共享周事实。周报活跃天合并完成作答和词汇复习日期，并保留已有阅读与写作事实提供的日期。词汇复习单独出现时沿用现有周报出块规则。

日报的写作统计以评估记录为单位，周报以作文和可引用的评估为单位。日报用时覆盖作答，周报用时覆盖纳入报告的阅读。保留这两项的现有统计口径。

`VocabularyPage.vue` 和 `VocabularyManagementPanel.vue` 仍直接读取词表复习设置，E3 按本规格的停止条件保留现有存储。
