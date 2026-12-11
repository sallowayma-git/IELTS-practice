# IELTS Practice v0.6.4 Release Notes / 更新说明

[English](#english) | [简体中文](#简体中文)

## English

v0.6.4 brings the reviewed static application changes since v0.6.3.2 into a new release: optional OneDrive folder sync, listening review, reading submission and recovery fixes, clearer history/export results, and the December reading-bank update.

### Download and start

- Download [ielts-practice-0.6.4.zip](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/ielts-practice-0.6.4.zip), extract it completely, and open `index.html` in desktop Chrome or Edge. Node.js and build tools are not needed to use the download.
- The same extracted files can run through a local HTTP server or personal static hosting. Preserve the directory structure and allow practice pop-ups when prompted.
- See the [English README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/README.md), [Chinese README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/README.zh-CN.md), [verification report](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/release-verification-v0.6.4.json), and [SHA256SUMS](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/SHA256SUMS).

### Main changes

- **Optional OneDrive folder sync:** the static edition can exchange completed practice and supported learning data through a dedicated folder managed by the OneDrive desktop client. Vocabulary review updates synchronize per word, repeated review logs are compacted, and backup recovery preserves the required write order. Permissions, local resource paths, drafts, and active timers remain device-local. Read the [OneDrive guide (Simplified Chinese)](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/ONEDRIVE_SYNC.md) before connecting devices. Use the same application version on each device and retain separate backups.
- **Listening review:** Listening Review Studio and saved-history replay add answer review and audio-assisted practice when the matching local listening resources are available. The public download still excludes listening question sources and audio.
- **Reading submission and recovery:** fixes improve stalled submission handling, interrupted test-set recovery, and timing diagnostics. Completed and interrupted records remain distinct; recovery information is not presented as a completed score.
- **Consistent records and exports:** history totals and answer outcomes use the reviewed canonical rules, including grouped answers and partial credit. Markdown exports include fuller test-set results, nested legacy answers, and persisted test-set duration. Missing historical detail remains a coverage limitation rather than a guessed result.
- **Reading bank and highlighting:** the December bank update adds six passages and their explanations, refreshes the bank data, and improves overlapping and cross-boundary passage highlighting. Existing canonical-ID aliases and generated HTML practice remain available; this release does not supply missing local PDFs.
- **Vocabulary and interface:** pronunciation controls and rating shortcuts support vocabulary review. First-entry/navigation interactions, heatmap layout, dismissible incident notices, and the seasonal visual assets already present in the reviewed source are included.
- **Version identity:** application metadata, diagnostic bootstraps, and generated diagnostic identities consistently use `0.6.4`.

### Distribution scope

| Download or tree | Contents |
| --- | --- |
| Uploaded runtime ZIP | **564 files:** `index.html`, `css/`, `js/bundles/`, and required runtime `assets/`. No README, release notes, developer source, tests, build tools, dependencies, or local `ReadingPractice/` PDFs. |
| `v0.6.4` tag and `release` tree | **580 files:** the runtime files plus 16 approved extras: `LICENSE`, `.gitattributes`, `.gitignore`, two READMEs, this bilingual note, `ONEDRIVE_SYNC.md`, three README demonstration GIFs, and six retained legacy reading/explanation files. GitHub-generated source archives use this tree. |
| Development source | Includes source JavaScript, `developer/`, `scripts/`, templates, tests, and build recipes. Use the [v0.6.4 runtime source](https://github.com/sallowayma-git/IELTS-practice/tree/b92f936608ffa45acf4551a9661f1d4767c56afd) for build instructions; the verification report records the subsequent documentation freeze and the exact qualified source and candidate commits. |

The standard package uses `INCLUDE_LOCAL_LISTENING=0`. It retains the application wrapper at `assets/generated/listening-exams/listening-practice-unified.html`, while excluding local listening indexes, audio, private banks, and `ListeningPractice/`. The OneDrive guide is published with the tag documentation, outside the runtime ZIP; personal sync files and browser data are never release inputs.

The six legacy files preserve the previous release's compatibility layout. They correspond to `p2-high-192`, `p2-low-051`, and `p2-medium-058` in both reading-exams and reading-explanations, and are not reintroduced into the active reading manifests or runtime ZIP.

`RELEASE_NOTE-0.6.3.1.md` and `RELEASE_NOTE-0.6.3.2.md` are removed from this release tree. This single bilingual note replaces them. Their existing published tags remain unchanged.

### Upgrade and verification

Export your learning data and retain a backup before upgrading. Keep the same browser and entry location where possible: browser data is isolated by profile, protocol, and origin, so moving between `file://` and HTTP may require export/import. Optional listening resources and local PDF files must be supplied separately.

The [release work item](https://github.com/sallowayma-git/IELTS-practice/issues/344) and downloadable verification report record the signed candidate, frozen source/documentation revisions, Windows and Ubuntu package qualification, final exported-tree checks, file hashes, and publication verification. Automated browser evidence is limited to the recorded Chromium versions and environments. Local HTTPS fixtures use test certificates; they do not establish a public deployment or verification of other browser engines.

The two READMEs and this note are prepared and frozen on `opensource` before candidate acceptance. After publication and download verification, the same frozen documentation is promoted to `main`; later unrelated `opensource` changes are outside that promotion.

## 简体中文

v0.6.4 将 v0.6.3.2 之后已评审的静态版变更纳入新版本，包括可选 OneDrive 文件夹同步、听力复盘、阅读提交与恢复修复、更清晰的历史记录／导出结果，以及十二月阅读题库更新。

### 下载与开始使用

- 下载 [ielts-practice-0.6.4.zip](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/ielts-practice-0.6.4.zip)，完整解压后在桌面 Chrome 或 Edge 中打开 `index.html`。使用下载包无需 Node.js 或构建工具。
- 同一份解压文件也可通过本地 HTTP 服务或个人静态托管运行。请保留完整目录结构，并在提示时允许练习弹窗。
- 参阅[英文 README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/README.md)、[中文 README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/README.zh-CN.md)、[验证报告](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/release-verification-v0.6.4.json)及 [SHA256SUMS](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/SHA256SUMS)。

### 主要变化

- **可选 OneDrive 文件夹同步**：静态版可通过 OneDrive 桌面客户端管理的专用文件夹传递已完成练习及支持的学习数据。词汇复习按单词同步，重复复习日志可压缩，备份恢复保持必要的写入顺序。浏览器授权、本地资源路径、草稿和活动计时留在各设备。连接设备前请阅读 [OneDrive 指南](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4/ONEDRIVE_SYNC.md)，各设备使用相同应用版本，并保留独立备份。
- **听力复盘**：听力复盘工作台与历史回放提供答案复习及音频辅助练习，使用时须具备匹配的本地听力资源。公开下载仍不附带听力题源或音频。
- **阅读提交与恢复**：改善提交停滞处理、中断套题恢复及计时诊断。已完成记录与中断记录保持区分，恢复信息不会被当作正式成绩展示。
- **记录与导出一致性**：历史总数和作答结果采用已评审的统一口径，覆盖题组作答与部分得分。Markdown 导出补齐套题结果、嵌套旧答案及已保存的套题时长。缺失的历史细节会体现为数据覆盖限制，不会猜测补全。
- **阅读题库与高亮**：十二月题库增加六篇阅读及配套解析，更新题库数据，改善重叠和跨边界选区高亮。既有规范 ID 别名及生成的 HTML 练习继续可用；本次不补齐缺失的本地 PDF。
- **词汇与界面**：词汇复习增加发音控制及评级快捷操作；纳入已评审源码中的首次进入／导航交互、热力图布局、可关闭的事件提示，以及季节性视觉资源。
- **版本标识**：应用元数据、诊断引导代码和生成的诊断构建标识统一使用 `0.6.4`。

### 分发范围

| 下载或目录树 | 内容 |
| --- | --- |
| 单独上传的运行 ZIP | **564 个文件**：`index.html`、`css/`、`js/bundles/` 和必要的运行 `assets/`。不含 README、更新说明、开发源码、测试、构建工具、依赖或本地 `ReadingPractice/` PDF。 |
| `v0.6.4` 标签及 `release` 树 | **580 个文件**：运行文件加 16 个已批准附加文件，即 `LICENSE`、`.gitattributes`、`.gitignore`、两份 README、本双语说明、`ONEDRIVE_SYNC.md`、三个 README 演示 GIF，以及六个保留的旧阅读／解析文件。GitHub 自动生成的源码归档对应此目录树。 |
| 开发源码 | 还包含 JavaScript 源码、`developer/`、`scripts/`、模板、测试与构建脚本。构建说明适用于 [v0.6.4 运行源码](https://github.com/sallowayma-git/IELTS-practice/tree/b92f936608ffa45acf4551a9661f1d4767c56afd)；验证报告记录后续文档冻结版本及实际验收的源码、候选提交。 |

标准分发使用 `INCLUDE_LOCAL_LISTENING=0`，保留应用包装页 `assets/generated/listening-exams/listening-practice-unified.html`，排除本地听力索引、音频、私有题库和 `ListeningPractice/`。OneDrive 指南随标签文档分发，不放入运行 ZIP；个人同步文件与浏览器数据不属于发布输入。

六个旧文件延续上一版的兼容目录布局，分别对应 reading-exams 和 reading-explanations 下的 `p2-high-192`、`p2-low-051`、`p2-medium-058`，不会重新加入活动阅读清单或运行 ZIP。

本次发布树移除 `RELEASE_NOTE-0.6.3.1.md` 和 `RELEASE_NOTE-0.6.3.2.md`，以这一份双语说明替换。既有已发布标签保持不变。

### 升级与验证

升级前请导出学习数据并保留备份，尽量保持原浏览器和入口位置。浏览器数据按配置文件、协议和来源隔离，`file://` 与 HTTP 之间切换时可能需要导出／导入。可选听力资源及本地 PDF 须另行准备。

[发布工作项](https://github.com/sallowayma-git/IELTS-practice/issues/344)及可下载验证报告记录签名候选、冻结的源码／文档版本、Windows 和 Ubuntu 运行包验收、最终导出树检查、文件哈希及发布验证。自动浏览器证据仅覆盖记录中的 Chromium 版本与环境；本地 HTTPS 测试使用测试证书，不代表已完成公开部署或其他浏览器内核验收。

两份 README 和本说明在候选验收前于 `opensource` 准备并冻结。发布及下载验证成功后，同一份冻结文档再提升到 `main`；其后 `opensource` 的无关修改不随本次提升进入。
