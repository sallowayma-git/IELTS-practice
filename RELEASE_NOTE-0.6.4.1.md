# IELTS Practice / IELTS Atlas v0.6.4.1 Release Notes / 更新说明

[English](#english) | [简体中文](#简体中文)

## English

v0.6.4.1 is a maintenance update to the IELTS Atlas static application, carrying the reviewed reading-content repairs and vocabulary deduplication already integrated into `main` since v0.6.4.

### Download and start

This version is prepared for release. The following asset links become available after the separate GitHub Release publication step; a signed tag alone does not publish the downloads. Until publication, the [v0.6.4 runtime ZIP](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/ielts-practice-0.6.4.zip) remains available.

- Prepared runtime download: [ielts-practice-0.6.4.1.zip](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/ielts-practice-0.6.4.1.zip). Extract it completely and open `index.html` in desktop Chrome or Edge. Node.js and build tools are not required to run it.
- Preserve the directory structure when using the same files with a local HTTP server or personal static hosting, and allow practice pop-ups when prompted.
- Versioned documentation: [English README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/README.md), [Chinese README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/README.zh-CN.md), and [OneDrive guide](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/ONEDRIVE_SYNC.md).
- Prepared evidence downloads: [release-verification-v0.6.4.1.json](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/release-verification-v0.6.4.1.json) and [SHA256SUMS](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/SHA256SUMS).

### Changes since v0.6.4

- **Predator explanations:** restore all 14 explanations for Q27–40 of **How a prehistoric predator took to the skies** (`p3-low-240`) and register the explanation asset in the manifest. The original passage, questions, answer key, and displayed numbering remain unchanged. See [PR #354](https://github.com/sallowayma-git/IELTS-practice/pull/354).
- **Castle translations:** add nine complete Chinese body-paragraph translations for **Building a castle** (`p1-medium-247`), with the English paragraph correspondence and existing 13 question explanations preserved. Translations are visible in passage review. Intensive-reading cards contain the translations, but the existing shared translation visibility control remains follow-up work. See [PR #355](https://github.com/sallowayma-git/IELTS-practice/pull/355).
- **Vocabulary deduplication:** remove the duplicate `contaminate` row from the core word list and regenerate its bundle. The list contains 3,609 distinct headwords; the aligned regression checks are included in the reviewed source promoted by [PR #368](https://github.com/sallowayma-git/IELTS-practice/pull/368).
- **Release identity:** application package metadata, generated diagnostic manifests, and embedded runtime identities use `0.6.4.1`. Existing practice, records, exports, OneDrive folder sync, and optional local listening behavior continue from v0.6.4.

The new explanations and translations were authored and checked against the committed source passage. They are not recovered publisher material, and no independent human editorial review is claimed. The [integrated content qualification](https://github.com/sallowayma-git/IELTS-practice/blob/08f494a99fff4e6960e274d8376ca060c488087d/developer/docs/issue-353-integrated-reading-qualification.md) records the content and visibility boundaries.

### Distribution scope

| Artifact or tree | Contents |
| --- | --- |
| Runtime ZIP | **565 files:** `index.html`, `css/`, `js/bundles/`, and required runtime `assets/`. Excludes documentation, development source, tests, tools, dependencies, and local PDFs or listening media. |
| `v0.6.4.1` tag and `release` tree | **581 files:** the runtime files plus 16 distribution extras: `LICENSE`, `.gitattributes`, `.gitignore`, two READMEs, this bilingual note, `ONEDRIVE_SYNC.md`, three README demonstration GIFs, and six retained legacy reading/explanation files. GitHub-generated source archives use this tree. |
| Development source | Build from the [frozen v0.6.4.1 runtime source](https://github.com/sallowayma-git/IELTS-practice/tree/08f494a99fff4e6960e274d8376ca060c488087d). The verification report identifies the subsequent documentation commit, complete source revision, selected release candidate, and their hashes separately. |

The default package uses `INCLUDE_LOCAL_LISTENING=0`: it retains `assets/generated/listening-exams/listening-practice-unified.html` while excluding local listening indexes, `ListeningPractice/`, private banks, personal sync data, and local `ReadingPractice/` PDFs. The six legacy compatibility files remain outside the runtime ZIP and active reading manifests: `p2-high-192`, `p2-low-051`, and `p2-medium-058` in both reading-exams and reading-explanations.

This tree replaces `RELEASE_NOTE-0.6.4.md` with this note. Previous published tags and their notes remain available unchanged.

### Upgrade and release verification

Export your learning data and retain a backup before upgrading. Keep the same browser profile and entry location where possible: `file://`, HTTP, and different origins have separate browser storage. Supply optional listening resources and local PDFs separately. For folder sync, use the same application version on every connected device and retain independent backups.

The release is prepared on `main`: commit and sign the runtime version and complete documentation first, then select the runtime package and approved extras into a signed two-parent release commit. Its first parent is the previous `release` commit and its second parent is the frozen `main` source. Sign `v0.6.4.1` only after checking the selected tree and advance it to that exact release commit.

The verification report records source CI provenance separately from validation of the final version, runtime archive, and exported candidate. Browser evidence applies only to the recorded Chromium environments; local HTTPS fixtures do not establish public hosting or other browser-engine coverage. Public downloads require the separate **Publish IELTS Atlas** workflow described in the [release guide](https://github.com/sallowayma-git/IELTS-practice/blob/main/developer/doc/Web-Release.md). GitHub Latest remains reserved for IELTS EVO.

## 简体中文

v0.6.4.1 是 IELTS Atlas 静态应用的维护更新，纳入 v0.6.4 之后已合入 `main` 的阅读内容修复与词表去重。

### 下载与开始使用

本版本处于发布准备阶段。以下附件链接将在独立的 GitHub Release 发布步骤完成后生效；创建签名标签本身不会公开下载附件。在此之前仍可使用 [v0.6.4 运行 ZIP](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4/ielts-practice-0.6.4.zip)。

- 预定运行下载：[ielts-practice-0.6.4.1.zip](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/ielts-practice-0.6.4.1.zip)。完整解压后，在桌面 Chrome 或 Edge 中打开 `index.html`，使用时无需 Node.js 或构建工具。
- 通过本地 HTTP 服务或个人静态托管运行时，请保持完整目录结构，并在提示时允许练习弹窗。
- 版本文档：[英文 README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/README.md)、[中文 README](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/README.zh-CN.md)及 [OneDrive 指南](https://github.com/sallowayma-git/IELTS-practice/blob/v0.6.4.1/ONEDRIVE_SYNC.md)。
- 预定验收附件：[release-verification-v0.6.4.1.json](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/release-verification-v0.6.4.1.json) 和 [SHA256SUMS](https://github.com/sallowayma-git/IELTS-practice/releases/download/v0.6.4.1/SHA256SUMS)。

### 相对 v0.6.4 的变化

- **Predator 解析**：补齐 **How a prehistoric predator took to the skies**（`p3-low-240`）Q27–40 的全部 14 道题解析，并在清单中注册解析资源。原文、题目、答案和显示编号保持不变。参见 [PR #354](https://github.com/sallowayma-git/IELTS-practice/pull/354)。
- **Castle 译文**：为 **Building a castle**（`p1-medium-247`）补齐九段完整中文译文，保持英文段落对应关系及既有 13 道题解析。文章复盘中译文可见；精读卡片已正确填充，但现有共用译文显示控制仍属后续工作。参见 [PR #355](https://github.com/sallowayma-git/IELTS-practice/pull/355)。
- **词表去重**：删除核心词表重复的 `contaminate` 并重新生成 bundle，词表包含 3,609 个不同词条。对应回归断言已随 [PR #368](https://github.com/sallowayma-git/IELTS-practice/pull/368) 的源码提升进入 `main`。
- **发布标识**：应用包元数据、生成的诊断清单和内嵌运行标识统一使用 `0.6.4.1`。延续 v0.6.4 的练习、记录、导出、OneDrive 文件夹同步及可选本地听力功能。

新增解析与译文基于已提交原文编写和校核，并非恢复出版方材料，也不声称经过独立人工编辑复核。[内容集成验收记录](https://github.com/sallowayma-git/IELTS-practice/blob/08f494a99fff4e6960e274d8376ca060c488087d/developer/docs/issue-353-integrated-reading-qualification.md)说明了内容及显示范围。

### 分发范围

| 产物或目录树 | 内容 |
| --- | --- |
| 运行 ZIP | **565 个文件**：`index.html`、`css/`、`js/bundles/` 及必要运行 `assets/`。排除文档、开发源码、测试、工具、依赖、本地 PDF 和听力媒体。 |
| `v0.6.4.1` 标签及 `release` 树 | **581 个文件**：运行文件加 16 个分发附加文件，即 `LICENSE`、`.gitattributes`、`.gitignore`、两份 README、本双语说明、`ONEDRIVE_SYNC.md`、三个 README 演示 GIF，以及六个旧阅读／解析兼容文件。GitHub 自动生成的源码归档对应此树。 |
| 开发源码 | 从[冻结的 v0.6.4.1 运行源码](https://github.com/sallowayma-git/IELTS-practice/tree/08f494a99fff4e6960e274d8376ca060c488087d)构建。验证报告分别记录后续文档提交、完整源码版本、所选 release 候选及各自哈希。 |

默认包使用 `INCLUDE_LOCAL_LISTENING=0`，保留应用包装页 `assets/generated/listening-exams/listening-practice-unified.html`，排除本地听力索引、`ListeningPractice/`、私有题库、个人同步数据及本地 `ReadingPractice/` PDF。六个旧兼容文件对应 reading-exams 和 reading-explanations 下的 `p2-high-192`、`p2-low-051`、`p2-medium-058`，仍不进入运行 ZIP 或活动阅读清单。

本次目录树以本说明替换 `RELEASE_NOTE-0.6.4.md`；既有已发布标签及其历史说明保持不变。

### 升级与发布验收

升级前请导出学习数据并保留备份，尽量保持原浏览器配置文件和入口位置；`file://`、HTTP 及不同来源各自隔离浏览器数据。可选听力资源和本地 PDF 另行准备。使用文件夹同步时，各设备保持相同应用版本，并保留独立备份。

本次先在 `main` 完成运行版本与完整文档的签名提交，再将运行包文件和指定附加文件选入带签名的双父提交。第一父提交为原 `release`，第二父提交为冻结后的 `main` 源码。核对所选目录树后，将签名标签 `v0.6.4.1` 指向该 release 提交。

验证报告区分已有源码 CI 证据与最终版本、运行包及导出候选的实际验收。浏览器证据仅适用于记录中的 Chromium 环境；本地 HTTPS 测试不代表公开托管或其他浏览器内核验收。公开下载还需按[发布指南](https://github.com/sallowayma-git/IELTS-practice/blob/main/developer/doc/Web-Release.md)运行独立的 **Publish IELTS Atlas** 流程，GitHub Latest 继续专供 IELTS EVO。
