# IELTS EVO 工程文档索引

更新于 2026-12-21。

[Agent 自进化工程计划 v1.5](IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md) 描述当前 Tauri 主链和运行约束。实现状态以当前代码、测试和打包回执为准。ADR 和 Stage Gate 记录当时的决策与验收范围。

## 发布数据兼容性

发布前按 [AGENTS.md](../../AGENTS.md#released-data-compatibility) 和[数据持久性与备份约定](data-durability.md)核对以下项目。

| 范围 | 当前规则 | 核对入口 |
|---|---|---|
| 数据库结构 | 0.1.0–0.1.2 创建的结构 9 是冻结基线（`0001_baseline.sql`）。当前为结构 12（`0004_practice_sets.sql`，自建题与三科套题），`sync_layout` 为 3。支持结构 9 至 12，其中 9、10、11 已随发布版冻结。已发布的 SQL 保持原样，结构变更须追加迁移步骤并覆盖上一发布版的升级测试。 | [迁移清单 STEPS](../../crates/ielts-db/src/migrate/mod.rs) |
| 首次升级 | 宿主先生成并校验 `pre-migrate-*.db`，失败即停止迁移。所有缺失步骤在同一事务中自动完成，保留原有学习行。被替代的旧行约一个月后才可由后续版本清理，具体条目和最早日期见持久性约定第 6 节。 | [宿主升级入口](../../src-tauri/src/app/state.rs) · [持久性约定](data-durability.md) |
| 逻辑备份 | 当前格式 30 对应最终布局的结构 11 和结构 12，含共享题池、题图清单和题图附件；自建听力音频不进备份。兼读格式 29，适用于结构 9、10 和早期开发版 11，不含上述存储表及附件。恢复旧备份时沿用升级的数据搬运逻辑。 | [BACKUP_SCHEMA_VERSION、LEGACY_FORMAT 与 validate_backup](../../crates/ielts-db/src/backup/mod.rs) |
| 文件大小与保留 | 设置页恢复、手动保存点和 JSON 导出均限 512 MiB，JSON 内嵌附件计入大小。自动及操作前快照可超限，操作前快照按操作各保留 3 份。移动 SQLite 快照须一并保留同级的 `chart-files`。超限恢复入口及轮转规则见持久性约定第 3、5 节。 | [快照策略与 MAX_BACKUP_BYTES](../../crates/ielts-db/src/safety/snapshot.rs) · [恢复流程](data-durability.md) |

**历史规格仅供追溯。** 数据层 [B 轮](data-layer-round-b-read-path.md)、[C 轮](data-layer-round-c-memory-correctness.md)、[D 轮](data-layer-round-d-memory-pipeline.md)、[E 轮](data-layer-round-e-fact-sources.md)中的未发布假设和直接修改基线的做法均已失效。[多设备同步设计](multi-device-sync.md#当前实现)以“当前实现”一节为准，后面的调研保留当时的结构与格式记录。

## 已落地

[自建题与三科套题](practice-sets.md) 记录自建题的数据规则、PDF 导入和套题的命令约定。代码已写完，尚未验收。

[多设备同步设计与当前范围](multi-device-sync.md) 记录多台桌面端的后台配对、草稿接力、冲突处理、签名转发与结构 11 的恢复边界。

| 范围 | 当前状态 | 工程入口 |
|---|---|---|
| M0–M4 · 学习数据与记忆 | 练习事件、观察投影、Rust 读网关、记忆校验和学习者模型已接入。Sidecar 按需启动，候选生成仅开发构建可用，“技能”页默认关闭。 | [读网关 ADR](ADR-M2.1-Cognitive-Read-Gateway.md) · [M3 Gate](M3_STAGE_GATE_REPORT.md) · [M4 Gate](M4_STAGE_GATE_REPORT.md) |
| M5–M6 · 练习证据与 Coach | Rust 解析练习证据。阅读 AI 复盘由用户触发，已有完成结果时复用。Coach 已接入流式回复、按需证据工具、教学笔记与偏好确认。 | [Coach ADR](ADR-M6-Reading-Coach-Closed-Loop.md) · [后续闭环审计](coach-soul-memory-loop-2026-11-04.md) |
| M7–M9 · 日记、周记与札记 | 日记保存事实与可选 AI 短评，周末漏开可在工作日补整。周记已接通调度、统计、v3 叙事、记忆更新和札记展示。旧 Memory Center 路由转到札记。 | [日记 ADR](ADR-M7-Daily-Journal-Daily-Dream.md) · [周整合 ADR](ADR-M8-Weekly-Dream-Consolidation.md) · [周记接入回执](weekly-integration-690c87f5.md) |
| M12 · 线程与学习计划 | 宿主保留线程和学习计划接口。完整工作台默认关闭，札记读取最近一份计划。 | [线程与计划 ADR](ADR-M12-Agent-Threads-Planner-Controlled-Actions.md) · [M12 Gate](M12_STAGE_GATE_REPORT.md) |
| 数据保护与历史 | 删除门、破坏性操作前快照、默认不限历史、恢复预览和清空令牌已实现。统一历史已接入阅读、写作和听力。 | [发布数据兼容性](#发布数据兼容性) · [数据保护与验证](IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md#数据保护) |
| 发布与更新 | Tauri 打包验证与 OTA 分级更新。 | [中文发布操作手册](evo-release-guide.zh-CN.md) · [Phase 10 发布手册](phase10-release-runbook.md) · [OTA ADR](ADR-OTA-Tiered-Updates.md) |

## 已退役

- **M5** 独立 Python 检索、上下文编译与检索评估。产品 Coach 使用 Rust 证据路径。 [M5 历史 ADR](ADR-M5-Retrieval-Context-Materialization.md)
- **M7/M9** 每日模型候选、逐条候选审批及旧 Memory Center。日记和札记负责当前用户入口。 [M9 历史 Gate](M9_STAGE_GATE_REPORT.md)
- **M10/M11** 旧教学策略演化、Prompt/Skill 注册发布、shadow/canary 与相关开发命令已移除。Coach 从内置策略目录选择并向周整合提供教学笔记。 [M10 历史 ADR](ADR-M10-Teaching-Strategy-Evolution.md) · [M11 历史 ADR](ADR-M11-Prompt-Skill-Eval-Evolution.md)

## 待验收

- **真实 provider 的 Weekly 全链路**。现有打包回归使用本地假模型。真实模型的输出合法率、失败恢复、耗时和写入记忆的质量待实测。
- **旧练习回看统计**。当前以旧阅读记录上新开 Coach 线程近似，直接打开历史记录未计入。

11 月 29 日的本地验收在 WR2 修复提交前的同一组代码上记录静态 **78/78**、打包 **28/28**。该回执仅覆盖当时的代码。按 [AGENTS.md](../../AGENTS.md#test--ci-expectations) 取得验收确认后，先运行 `python developer/tests/ci/run_static_suite.py`，再运行 `python developer/tests/e2e/suite_practice_flow.py`。

## 审计证据

- [Round 3 审计](PLAN_V1.3_ADVERSARIAL_AUDIT_ROUND3_REPORT.md) · [分阶段整改回执](ROUND3_PHASE_REMEDIATION_20261002.md) · [早期后端审计原始记录](https://github.com/sallowayma-git/IELTS-practice/blob/2acf8cac5224e79c105bc2dcac479dd307ba8cb2/.planning/agent_backend_audit_20260824/findings.md)
