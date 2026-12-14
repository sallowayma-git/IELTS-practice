# IELTS EVO 工程文档索引

更新时间：2026-12-12

[Agent 自进化工程计划 v1.5](IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md) 描述当前 Tauri 主链和运行约束。实现状态以当前代码、测试和打包回执为准。ADR 和 Stage Gate 记录当时的决策与验收范围。

## 已落地

[多设备同步设计与当前范围](multi-device-sync.md) 记录多台桌面端的后台配对、草稿接力、冲突处理、签名转发与结构 11 的恢复边界。

| 范围 | 当前状态 | 工程入口 |
|---|---|---|
| M0–M4 · 学习数据与记忆 | 练习事件、观察投影、Rust 读网关、记忆校验和学习者模型已接入。Sidecar 按需启动，候选生成仅开发构建可用，“技能”页默认关闭。 | [读网关 ADR](ADR-M2.1-Cognitive-Read-Gateway.md) · [M3 Gate](M3_STAGE_GATE_REPORT.md) · [M4 Gate](M4_STAGE_GATE_REPORT.md) |
| M5–M6 · 练习证据与 Coach | Rust 解析练习证据。阅读 AI 复盘由用户触发，已有完成结果时复用。Coach 已接入流式回复、按需证据工具、教学笔记与偏好确认。 | [Coach ADR](ADR-M6-Reading-Coach-Closed-Loop.md) · [后续闭环审计](coach-soul-memory-loop-2026-11-04.md) |
| M7–M9 · 日记、周记与札记 | 日记保存事实与可选 AI 短评，周末漏开可在工作日补整。周记已接通调度、统计、v3 叙事、记忆更新和札记展示。旧 Memory Center 路由转到札记。 | [日记 ADR](ADR-M7-Daily-Journal-Daily-Dream.md) · [周整合 ADR](ADR-M8-Weekly-Dream-Consolidation.md) · [周记接入回执](weekly-integration-690c87f5.md) |
| M12 · 线程与学习计划 | 宿主保留线程和学习计划接口。完整工作台默认关闭，札记读取最近一份计划。 | [线程与计划 ADR](ADR-M12-Agent-Threads-Planner-Controlled-Actions.md) · [M12 Gate](M12_STAGE_GATE_REPORT.md) |
| 数据保护与历史 | 删除门、破坏性操作前快照、默认不限历史、恢复预览和清空令牌已实现。当前数据库基线 9，备份格式 29。统一历史已接入阅读、写作和听力。 | [数据保护与验证](IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md#数据保护) |
| 发布与更新 | Tauri 打包验证与 OTA 分级更新。 | [中文发布操作手册](evo-release-guide.zh-CN.md) · [Phase 10 发布手册](phase10-release-runbook.md) · [OTA ADR](ADR-OTA-Tiered-Updates.md) |

## 已退役

- **M5** 独立 Python 检索、上下文编译与检索评估。产品 Coach 使用 Rust 证据路径。 [M5 历史 ADR](ADR-M5-Retrieval-Context-Materialization.md)
- **M7/M9** 每日模型候选、逐条候选审批及旧 Memory Center。日记和札记负责当前用户入口。 [M9 历史 Gate](M9_STAGE_GATE_REPORT.md)
- **M10/M11** 旧教学策略演化、Prompt/Skill 注册发布、shadow/canary 与相关开发命令已移除。Coach 从内置策略目录选择并向周整合提供教学笔记。 [M10 历史 ADR](ADR-M10-Teaching-Strategy-Evolution.md) · [M11 历史 ADR](ADR-M11-Prompt-Skill-Eval-Evolution.md)

## 待验收

- **真实 provider 的 Weekly 全链路**。现有打包回归使用本地假模型。真实模型的输出合法率、失败恢复、耗时和写入记忆的质量待实测。
- **旧练习回看统计**。当前以旧阅读记录上新开 Coach 线程近似，直接打开历史记录未计入。

11 月 29 日的本地验收在 WR2 修复提交前的同一组代码上记录静态 **78/78**、打包 **28/28**。复跑顺序为 `python developer/tests/ci/run_static_suite.py`，然后 `python developer/tests/e2e/suite_practice_flow.py`。

## 审计证据

- [Round 3 审计](PLAN_V1.3_ADVERSARIAL_AUDIT_ROUND3_REPORT.md) · [分阶段整改回执](ROUND3_PHASE_REMEDIATION_20261002.md) · [早期后端审计原始记录](https://github.com/sallowayma-git/IELTS-practice/blob/2acf8cac5224e79c105bc2dcac479dd307ba8cb2/.planning/agent_backend_audit_20260824/findings.md)
