# IELTS EVO 首发审计 · 2026-12-12

> [EVO 0.1.0](https://github.com/sallowayma-git/IELTS-practice/releases/tag/evo-v0.1.0) 已发布。下文保留首发时的检查记录。后续版本请使用[桌面发布手册](phase10-release-runbook.md)和 [Atlas 发布流程](https://github.com/sallowayma-git/IELTS-practice/blob/main/developer/doc/Web-Release.md)。

**第一阶段仅发布 IELTS EVO 0.1.0。** 发布提交进入 `IELTS-EVO` 后，按[发布手册](phase10-release-runbook.md)创建 `evo-v0.1.0`。跳过额外三平台演练，保留正式标签的全部质量检查。IELTS Atlas 和 `main` 的改动延至第二阶段。

## 版本与发布权限

- 首发基线为远端 `IELTS-EVO` 已合入的 [PR #345](https://github.com/sallowayma-git/IELTS-practice/pull/345)（`2c740322`）。在此基础上纳入桌面分发修复和右键菜单改动。文本编辑区保留系统菜单，阅读选区使用应用工具栏。
- IELTS Atlas 保留现有 `vX.Y.Z` 标签和版本下载地址。首发不修改 `main` 的中英文 README、静态网站或工作流。第二阶段再接入 Atlas 的独立发布流程，后续发布显式使用 `--latest=false`。
- Tauri、Rust、Vue 和两份锁文件一致。首次推送前远端尚无 `evo-v0.1.0`、`ota-evo-v0.1.0` 或 `ielts-evo-ota-stable`。审计时 Latest 是 IELTS Atlas `v0.6.4`。正式发布完成签名通道后提升 `IELTS EVO v0.1.0`。两个产品可复用数字版本号，重装链接始终指向具体 EVO 标签。
- 已设置发布手册列出的三项 OTA Secrets。用独立 Ed25519 验签检查了本机密钥配对，并回读远端名称。生产签名在 GitHub Runner 上尚未执行。不要轮换公钥或把私钥放进仓库。请将私钥和密码分别保存到可跨机器恢复的安全位置。
- 首次桌面发布直接初始化签名 OTA 通道。按照 [GitHub 手动触发规则](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)，独立题库调度和单独的 Latest 恢复入口需待第二阶段在默认分支接入。目前如发布中断，重跑原标签对应的工作流。
- 可见仓库规则只覆盖分支。建议管理员保护 `v*`、`evo-v*`、`ota-evo-v*`、`ielts-evo-ota-stable` 标签和工作流改动，复核 Actions 写入 Release 的权限。当前账户读取 Actions 权限策略返回 HTTP 403，尚无法确认该项。未更改默认分支、规则或发布状态。

## 验收记录

| 项目 | 结果与边界 |
| --- | --- |
| Windows x64 | 隔离改动前，Tauri CLI 2.11.4 用一次性密钥生成 NSIS EXE 和 MSI。独立验签和 Linux Minisign 验签通过。两包分别解包，主程序核对组件哈希，488 份资源逐字节一致，239 份阅读题通过索引校验。 |
| 冷启动 | 并行编译时 MSI 组件首次耗时 1726 ms，超出 1500 ms。按原门槛单独复测 MSI 1143 ms、EXE 1260 ms。保留门槛，关注新 Runner 的首次耗时。 |
| macOS arm64 | 使用 [Tauri ad-hoc 签名](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)。脚本通过 Bash 语法检查和 ShellCheck。CI 验证归档、挂载镜像、核对说明与打开脚本、验证签名及组件。尚未运行原生构建。 |
| Linux x64 | WSL 下用真实 Type 2 AppImage 运行时、测试组件和一次性 Minisign 签名验证重封装、提取和重复执行。完整应用的 AppImage、DEB、RPM 尚待原生构建。新安装默认数据目录为 `~/.local/share/ielts-evo`，尊重 XDG 配置。旧开发目录保留，未执行迁移。 |
| 内容 | 内置听力清单为空，桌面测试使用专门的测试数据。发布说明不可承诺预装离线听力题库。阅读和写作支持独立热更新。 |
| 本地回归 | 已包含右键菜单改动。隔离后重建 Windows 主程序，静态 91/91、桌面 37/37、视觉 22/22，包括重启、草稿和数据库恢复。这些结果仅作为开发基线。实际发布提交以标签工作流的结果为准。 |
| CI | 发布流程测试 86 项（含 12 项上传测试）、OTA 工具测试 32 项通过。Rust 工作区 2017 项通过，7 项按配置跳过。actionlint 1.7.12 对 [GitHub 已支持的并发队列](https://docs.github.com/en/actions/reference/limits) 在两棵工作树共报出五处 `queue: max` 未识别，排除这一项后无其他错误。 |

IELTS Atlas `v0.6.4` 的[公开验收报告](https://github.com/sallowayma-git/IELTS-practice/releases/tag/v0.6.4)、签名标签、Git 树和 ZIP 已交叉核对，564 个运行文件全部匹配。本地重新打包成功，19 个前端构建输出一致，Atlas 本地发布工具测试 3/3，练习流程通过。控制台报告缺少可选的本地听力清单。补充静态检查 136/139，CSS 清单、旧数据访问和设置按钮三项失败的详细结果与公开验收报告完全相同。未修改 Atlas 运行时代码或放宽检查。

本机验收报告位于 `developer/tests/e2e/reports/`，包含 `evo-windows-bundles.json`、`evo-windows-packaged.json`、`static-ci-report.json`、`suite-practice-flow-report.json` 和 `visual-regression-report.json`。演练安装包仅用于测试，不能上传到正式发布页。

## OTA 验收

- 内容热更新覆盖阅读和写作。整包升级使用签名安装包，安装前重查签名策略。低于 `minOtaVersion` 的版本进入重装引导。当前门槛是 `0.1.0`，`minSupportedVersion` 为空。
- 用六种模拟安装包和一次性签名生成首次发布清单，再合入两种真实题库包。两次签名策略均通过验证。修改 `latest.json` 一个字节后，校验拒绝继续。
- 使用旧版公开的 [SHA256SUMS](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/SHA256SUMS) 探测 GitHub、ghfast、gh-proxy，三条线路均返回 HTTP 200，192 字节内容与 GitHub 公布的 SHA-256 一致。未配置自建镜像。此结果只代表当时的网络可达性。
- 正式通道启用后，核对三条线路返回的签名策略、安装包摘要和下载链接。在隔离通道使用两次递增的签名构建，测试下载中断、重试、安装重启、历史与草稿保留、低版本重装引导。不要在正式通道投放测试版本。

## 合入与首发实机核对

- [x] 已核对提交、版本号、[分支检查](https://github.com/sallowayma-git/IELTS-practice/actions/runs/48917255176)、[三平台发布](https://github.com/sallowayma-git/IELTS-practice/actions/runs/48917255068)和公开附件清单。
- [ ] Windows 在干净账户完成安装、首次启动、重启、恢复练习、备份还原和卸载。核对「未知发布者」提示与发布说明。
- [ ] Apple Silicon 从浏览器下载后拖入应用程序，推出镜像，从「应用程序」直接启动。首发版脚本仅尝试打开已安装的副本，脚本受阻时可跳过。若无法验证开发者，核对[系统确认步骤](https://support.apple.com/zh-cn/102445)。再次启动，验证可写目录内的更新及失败保留旧版。
- [ ] Linux 桌面验证 AppImage 的执行权限和 FUSE、DEB/RPM 的安装与卸载、密钥环跨登录持久化和升级后的数据库路径。
- [ ] 确认可跨机器恢复 OTA 密钥，核对标签冲突、目标提交、发布权限及同版本的发布说明。
