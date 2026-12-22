# IELTS EVO 发布操作手册

适用于 `sallowayma-git/IELTS-practice` 的 `IELTS-EVO` 分支。以下用已发布的 `0.1.0` 和候选 `0.1.1` 举例。示例版本不代表已批准发布。命令在仓库根目录用 PowerShell 执行，任一步失败先停下排查。

## 一分钟选流程

| 本次改动 | 应该发什么 | 用户看到什么 |
| --- | --- | --- |
| 只增补或纠正兼容的阅读题、写作题目 | [一级 · 题库热更新](#一级题库热更新)。运行一次 **OTA content**，应用保持 `0.1.0` | “立即更新题库”，无需重启 |
| 只改颜色、字体、图标、Vue、CSS，或改 Rust、Python 运行时、听力资源、词典等 | [二级 · 应用更新](#二级应用更新)。发 `evo-v0.1.1` | “下载更新” → “安装并重启” |
| 题库和外观一起改，允许用户一起升级 | 发一次二级，确认新题库已在打标提交中 | 升到 `0.1.1` 后使用内置新题库。留在旧版的用户不会因此收到独立题库包 |
| 题库和外观一起改，旧版也要先拿到兼容题库 | 先发一级并验收，再把同一份题库和外观放入后续的二级发布提交 | 旧版可先更新题库，随后自行安装应用更新 |
| 新题库依赖新解析器或新数据格式 | 先发二级并内置匹配的题库。以后单发该格式的内容包时填 `min_app_version=0.1.1` | 旧版不能单独应用不兼容包 |
| 已验证旧安装无法原地升级，确需手工覆盖安装 | [三级 · 引导重装](#三级引导重装)。改兼容策略后发二级同款完整安装包 | 受影响的旧版显示“需要重新安装”和指定版本下载入口 |

**外观随应用一起构建。** 当前只开放 `reading` 和 `writing-topics` 两个数据包。前端构建目录由 [Tauri 配置](../../src-tauri/tauri.conf.json)的 `frontendDist` 指定，没有单独的 UI 热更新包或差分补丁。补丁版本号不会改变这个边界。

**stable 是固定入口。** `ielts-evo-ota-stable` 保存签名策略、更新索引、快照和独立内容包。一级发布要刷新这里的内容和签名，沿用原有应用版本及 `latest.json`。二级和三级更新应用索引，安装文件放在对应版本的 Release。客户端无需订阅测试版。

**concurrency 管排队。** 题库发布、桌面最终发布、Atlas 发布和 Latest 修复共用 `ota-channel`。队列避免同时改写通道，不能拆分应用，也不保证业务上的先后依赖。若两次发布有依赖，等第一次验收通过再启动第二次。排队期间不要重复点击 Run workflow。

## 发布前共同检查

1. 确认改动范围、候选提交、上一版、兼容的最低应用版本和一条可实际验收的变化，例如“阅读题 ID … 的第 3 题答案已修正”。对比的是上次实际发布的内容，题库可能比上次应用标签更新。
2. 在 [Actions](https://github.com/sallowayma-git/IELTS-practice/actions) 核对候选提交在 `IELTS-EVO` 上由 `push` 触发的 `tauri-ci` 和 `CI result`。等整条工作流通过后，再给同一提交打标。查看有无进行中或中断的发布，先处理未完成的发布。
3. 在已登录 GitHub CLI 的维护环境运行以下只读检查。记录原 Latest、稳定通道最新快照名和 `latest.json` 摘要，便于发布后对照。只看密钥名称，沿用已装客户端信任的密钥对。

```powershell
git fetch --no-tags origin IELTS-EVO
git status -sb
git rev-parse HEAD origin/IELTS-EVO
gh repo view --json nameWithOwner
gh secret list
gh api repos/sallowayma-git/IELTS-practice/releases/latest --jq .tag_name
gh release view ielts-evo-ota-stable --json isDraft,isPrerelease,assets --jq '.assets[] | [.name,.size,.digest]'
```

预期当前分支为 `IELTS-EVO`、工作区干净、两行 SHA 一致，远端仓库正确，Latest 为上一个正式的 `evo-v…`。Actions Secrets 应包含 `TAURI_UPDATER_PUBKEY`、`TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。不要在文档、日志或终端中展示私钥和密码。

4. 在 Windows 按 [开发前置](../../README.md#开发前置)和 [Windows 必需回归](../../README.md#windows-必需回归)准备冻结运行时、当前构建与驱动。功能变更按顺序运行下面两项，检查退出码和 `developer/tests/e2e/reports/` 下的 `static-ci-report.json`、`suite-practice-flow-report.json`。两项都须通过。用正式安装版验收在线更新，开发构建可能显示未配置。

```powershell
python developer/tests/ci/run_static_suite.py
python developer/tests/e2e/suite_practice_flow.py
```

## 一级题库热更新

**每月阅读题库走自动同步。** 只在 `opensource` 更新题目、详解和 manifest。**Sync reading bank** 会为 `main`、`product/multi-device` 和 `IELTS-EVO` 各开一个同步 PR。`IELTS-EVO` 的同步 PR 合并后，**Publish reading bank** 自动运行 **OTA content**，只发 `reading`，不限制最低应用版本。合并即发布，所以合并前要完成下方检查。同步 PR 混入题库以外的文件时不会自动发布，其他 PR 也不会触发。写作题目、需要限制最低版本的题库和补发仍按下文手动操作。新题的长难句分析和词汇注释不在 OTA 包内，随下次应用更新发布。

**不改应用版本、不打标签、不建桌面 Release。** 在分支上合入要发送的完整题库目录，检查其中没有临时文件。工作流发送所选目录的完整内容，无法只发送某个提交的差异。

| `packs` | 发布源与必查项 |
| --- | --- |
| `reading` | `assets/resource-pack/reading/`。核对 `manifest.json`、题目 ID、文件路径和 SHA-256。保留已发布应用和上一份阅读包中的所有考试 ID，避免破坏历史记录 |
| `writing-topics` | `assets/generated/writing-topics/`。当前只接受一个名为 `bc-task2-2024-12_2025-01.catalog.json` 的题单，`topics` 必须非空 |
| `reading,writing-topics` | 一次发布两个包，共用说明和最低应用版本。两者兼容门槛不同可分开发布 |

**本地专项检查。** 阅读包执行第一条，写作包执行第二条。其余两条检查通道合并、签名约束、失败恢复和客户端交互。阅读旧题 ID 的跨版本比对由工作流在取得已发布的两份基线后完成。

```powershell
python developer/tests/ci/verify_reading_resources.py
python -B -c "import sys; from pathlib import Path; sys.path.insert(0, 'developer/tests/ci'); from ota_channel import validate_slot; validate_slot('writing-topics', Path('assets/generated/writing-topics'), []); print('writing-topics OK')"
python developer/tests/ci/ota_channel_test.py
node --test developer/tests/js/appUpdates.test.mjs developer/tests/js/readingUpdateRecovery.test.mjs
```

**正式操作，会立即更新生产通道。** 进入 [OTA content](https://github.com/sallowayma-git/IELTS-practice/actions/workflows/ota-content.yml) → Run workflow → 选择 **IELTS-EVO**。默认分支 `main` 只登记表单。提交前复核分支尖端就是已验收的提交。

| 输入 | 只修阅读题的示例 | 填写规则 |
| --- | --- | --- |
| `packs` | `reading` | 只选本次变更的题库 |
| `min_app_version` | `0.1.0` | 能正确加载该包的最低客户端版本，省略表示不额外限制。不要填尚未发布的版本 |
| `notes` | 修正阅读题答案与解析 | 在更新窗口展示，说明题目范围和用户可见变化 |

确认后运行一次。首次发布该内容应依次看到 **Recover the last signed publication**、**Build content packs**、**Sign the channel manifest**、**Publish to GitHub and mirror** 成功。检查构建日志打印的 `ota.json`，核对 `app.version` 不变，所选 `content[]` 的 ID、版本、文件、大小、摘要、兼容门槛和说明正确，未选题库保持原样。

**预期结果**

- 包版本用 UTC 分钟 `YYYYMMDDHHMM`，由 CI 生成。同一分钟冲突时可能等到下一分钟。每个所选题库新增 `content-<id>-<时间戳>-<sha256>.tar.gz`。稳定通道新增快照、刷新 `ota.json` 和 `ota.json.sig`。应用 `latest.json` 摘要和 GitHub Latest 不变。
- 在兼容且题库较旧的正式版进入 **设置 → 检查更新 → 立即更新题库**。确认无需重启即可打开新增题或查看修正，历史记录和已有笔记正常。若有进行中的阅读练习阻止更新，按提示先处理对应作答再重试。再检查一次，同一包不应重复出现。重启后复核结果。
- 包版本必须高于本地版本且满足 `minAppVersion`。不兼容时客户端不会提供该包的直接安装按钮。新应用内置题库按打标提交的 UTC 分钟标记，更新且兼容的已下载包可能优先于内置包。混合发布时要核对实际生效的题目。

## 二级应用更新

### 准备 0.1.1 候选

1. 将外观、代码和需要内置的题库一起纳入候选。确认 `0.1.1` 高于当前通道中的应用版本。修改 [tauri.conf.json](../../src-tauri/tauri.conf.json) 的 `version` 和 [Cargo.toml](../../src-tauri/Cargo.toml) 的 `[package].version`。按下列命令同步 Vue 版本和锁文件，审查差异，避免无关依赖变化。
2. 用 [上一版说明](release-notes/v0.1.0.md)作参考，新建 `developer/docs/release-notes/v0.1.1.md`，写清用户可见变化、兼容性和操作要求，控制在 4,000 字符内。签名通道和公开说明取自打标提交。
3. 常规升级保留 [release-policy.json](../../src-tauri/ota/release-policy.json) 的 `minOtaVersion: "0.1.0"`、`minSupportedVersion: null` 和精确标签下载链接。把门槛跟着每个补丁版本提高，会迫使旧版用户重装。

```powershell
npm --prefix apps/writing-vue version 0.1.1 --no-git-tag-version
cargo update --workspace
git diff -- src-tauri/tauri.conf.json src-tauri/Cargo.toml Cargo.lock apps/writing-vue/package.json apps/writing-vue/package-lock.json
python developer/tests/ci/prepare_tauri_release.py --check-version --tag evo-v0.1.1
python developer/tests/ci/release_contract_test.py
python developer/tests/ci/publish_release_assets_test.py
python developer/tests/ci/ota_channel_test.py
```

版本检查应输出 `0.1.1`。将候选改动、说明及锁文件一起提交并合入 `IELTS-EVO`，完成[发布前共同检查](#发布前共同检查)。如需额外检查，可手动在 [Release](https://github.com/sallowayma-git/IELTS-practice/actions/workflows/release.yml) 选择 `IELTS-EVO`，仅运行质量检查，手动运行不会发布安装包。

### 打标前只读核对

```powershell
$version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
$tag = "evo-v$version"
git fetch --no-tags origin IELTS-EVO
git status --short
$candidate = git rev-parse --verify origin/IELTS-EVO
git rev-parse HEAD
$candidate
git tag --list $tag "ota-$tag"
git ls-remote --tags origin "refs/tags/$tag" "refs/tags/ota-$tag"
python developer/tests/ci/prepare_tauri_release.py --check-version --tag $tag
```

检查上一段每条命令成功。工作区、两条标签查询均无输出，两行提交 SHA 相同且匹配通过 CI 的候选，版本输出符合预期。若发现同名标签或已有草稿，先查原工作流，勿覆盖。Atlas 的 `vX.Y.Z` 用于网页版。

### 确认发布后才执行

以下命令会创建并推送正式标签。沿用上一段已核对的变量和提交，只推送一个 `evo-v…` 标签，其他标签和 Release 由 CI 管理。

```powershell
if (!$candidate -or $candidate -ne (git rev-parse HEAD)) { throw 'Recheck the release commit' }
git tag -a $tag $candidate -m "IELTS EVO $version"
if ($LASTEXITCODE -eq 0) { git push --no-follow-tags origin "refs/tags/$tag" }
```

在 **Actions → Release** 打开对应标签的 `push` 运行，核对提交 SHA。按下表验收新版本。

`shipping-gate`、`rust-test` 和 `visual-regression` 并行，全部通过才允许预检。视觉作业独立构建 Vue，执行完整的浏览器回归并上传 `release-visual-evidence`。静态报告和原生 WebView 验收记录保留在 `release-gate-evidence`。

发布标签只复用同仓库同一提交的 `IELTS-EVO` 最新推送。核对工作流、轮次、全部作业与步骤、制品摘要、检查名称、顺序和结果。镜像编号变化时仍核对 Windows 版本、MSVC、编译器与链接器摘要、SDK、Rust、Python、Node、npm 和冻结运行时输入。仅镜像编号变化可完整复用。原生工具链或 Windows 版本变化时只复用 Node 和部分 Python 源码检查，重新构建 Vue 并执行全部 Cargo 等检查，报告的 `partialReuse` 记录来源和复用项。其他环境差异、旧报告、查询或校验失败都触发全量检查。无论是否复用，正式发布都重新验证冻结运行时、Rust 工作区、原生 WebView、视觉回归和正式安装包。

手动 Release 默认全量检查。分支 CI 成功后，可运行 `gh workflow run release.yml --ref IELTS-EVO -f verify_reuse=true` 演练复用。手动运行不会签名或发布。

Windows 静态检查和 Rust 工作区测试仅关闭 dev/test 调试符号，保留调试断言和溢出检查。静态报告记录两项配置及各命令耗时（秒）。静态检查独立缓存依赖，分支和 Release 的工作区测试使用同一缓存键。GitHub 限制跨分支、标签的缓存读取，新标签仍可能冷构建。可在 Rust 缓存步骤核对命中键和体积。桌面验收和正式安装包的 release 编译配置保持不变。

| 作业 | 看什么 | 预期 |
| --- | --- | --- |
| `shipping-gate`、`rust-test` | Windows 静态、原生 WebView、Rust 工作区 | 均通过。失败时先看对应步骤和 `release-gate-evidence` |
| `visual-regression` | 独立 Vue 构建、视觉断言和回归矩阵 | 检查 `release-visual-evidence` 内的报告和截图 |
| `release-preflight` | 分支历史、版本一致、已有草稿或冻结状态 | 新版进入构建。恢复冻结发布时构建矩阵可能跳过 |
| `tauri-release` | Windows x64、macOS arm64、Linux x64 | 三平台分别通过运行时验证、打包和更新签名检查。macOS 还验证 DMG 内的应用标识、启动助手、安装说明和 Applications 链接 |
| `publish-release` | 锁内复查、签名清单、附件发布、最后的 **Publish OTA channel** | 两份版本 Release 可下载，固定通道已更新，EVO 正式版成为 Latest |
| `dispatch-mirrors` | 已配置 GitCode 或 Gitee 时，启动独立的 **OTA mirrors-only** 工作流 | 确认已派发，再分别查看两个站点的同步结果 |

**客户端验收。** 用保存有示例历史、未完成草稿和设置的旧版测试环境，先做备份。点击 **设置 → 检查更新**，确认新版本号和说明，选择 **下载更新 → 安装并重启**。确认重启后版本为 `0.1.1`、外观已变、题库正确、历史和草稿能打开，重复检查不再提示同版。应用更新会继承通道已有内容条目，不会自动把内置题库另发成独立热更新包。

## 三级引导重装

仅在旧版无法安全原地升级、已验证覆盖安装和数据恢复方案时使用。**仍按二级发布一次完整应用**，区别是打标前审查签名策略。以 `0.1.0` 用户升级到 `0.1.1` 为例。

| 配置 | 作用 | 示例 |
| --- | --- | --- |
| `minOtaVersion` | 当前版本低于此值时改走覆盖安装，等于门槛仍可原地升级 | 设为 `0.1.1`，则 `0.1.0` 显示重装引导 |
| `minSupportedVersion` | 低于此值且存在新版时显示必需更新标记，不决定安装途径 | 保留 `null` 不标必需。只设此项为 `0.1.1` 且保留旧 OTA 门槛，仍走应用内升级 |
| 题库的 `min_app_version` | 只限制指定内容包的加载资格 | 无法用它强制应用重装 |

两个应用门槛都不能高于目标版本。保留 `downloadPages` 中的 `{repository}` 和 `{tag}`。在隔离环境验证门槛以下、等于门槛和已是最新版三种情况。旧版应显示 **需要重新安装**，下载按钮直达 `evo-v0.1.1` 对应的正式页。确认备份可恢复，覆盖安装后检查版本、历史、草稿、设置和题库。不要在生产通道投放测试版本或临时提高门槛做实验。

## 发布后核对

### GitHub 附件清单

先在 [Releases](https://github.com/sallowayma-git/IELTS-practice/releases) 查看，或用以下只读命令列出元数据，无需下载安装包。把示例版本替换为本次验收的应用版本。仅发题库时仍填原应用版本。

```powershell
$version = '0.1.1'
foreach ($ref in @("evo-v$version", "ota-evo-v$version", 'ielts-evo-ota-stable')) {
    gh release view $ref --json tagName,isDraft,isPrerelease,assets --jq '{tag: .tagName, draft: .isDraft, pre: .isPrerelease, files: [.assets[] | [.name,.state,.size,.digest]]}'
}
gh api repos/sallowayma-git/IELTS-practice/releases/latest --jq .tag_name
```

所有 Release 都应已退出草稿，附件均为 `uploaded` 且大小大于零。下表只计上传附件，忽略 GitHub 自动生成的源码归档。

| 位置 | 预期 |
| --- | --- |
| [正式版 Latest](https://github.com/sallowayma-git/IELTS-practice/releases/latest) · `evo-v0.1.1` | 正式版，3 件。公共前缀为 `IELTS-EVO-0.1.1-`，后缀分别为 `Windows-x64-Setup.exe`、`macOS-Apple-Silicon.dmg`、`Linux-x64.AppImage` |
| `ota-evo-v0.1.1` | 预发布，12 件。MSI、macOS `.app.tar.gz`、DEB、RPM，加 6 份 `.sig`、`frozen-build.json`、`latest.json`。其余两种更新文件复用正式版 EXE 和 AppImage。macOS 应用内升级使用归档，DMG 供手动安装 |
| [固定稳定通道](https://github.com/sallowayma-git/IELTS-practice/releases/tag/ielts-evo-ota-stable) | 预发布，数量随历史增长。必须有 `ota.json`、`ota.json.sig`、`latest.json` 和 `ota-snapshot-<12 位序号>-<运行 ID>.json`，以及当前清单引用的独立内容包 |

交叉核对 **Build content packs** 或 **Compose OTA channel manifest** 日志与附件。正常新发布的 `publication.id` 对应 Actions 运行 ID，`sequence` 递增。检查 `channel`、`app.version`、兼容门槛、说明和下载地址。固定通道与版本专属的 `latest.json` 摘要须一致，并匹配 `publication.updaterSha256`。GitHub 的摘要可能带 `sha256:` 前缀。内容包的文件名、字节数和摘要须对应 `content[]`。附件列表只能确认发布结构，不能代替客户端验签与安装测试。

### 多源下载和三平台验收

[来源配置](../../src-tauri/ota/sources.json)包含 GitHub、ghproxy.net、ghfast 和 gh-proxy。发布构建按仓库变量另行加入 GitCode、Gitee 和对象存储。下面的脚本只检查传入配置中的线路。

应用或题库发布成功后，已启用的 GitCode、Gitee 在独立的 [OTA content](https://github.com/sallowayma-git/IELTS-practice/actions/workflows/ota-content.yml) 运行中并行同步。每个站点单独排队，不占用 `ota-channel`。检查 `sync-mirrors (gitcode)`、`sync-mirrors (gitee)` 的结果和日志中的发布序号。Gitee 跳过超过 100,000,000 字节的附件，保留已签名的完整索引，超限包由其他来源提供。

若 `dispatch-mirrors` 失败，先核对 GitHub 通道和 Latest，再单独重跑派发任务。单个站点失败可只重跑该站点。也可执行以下命令补同步当前签名通道，无需重新打标、签名或发布题库。确认 `packs` 为 `mirrors-only`，表单默认值 `reading` 会发布题库。

```powershell
gh workflow run ota-content.yml --ref IELTS-EVO -f packs=mirrors-only
```

旧版工作流仍使用旧的通道锁。切换后补发镜像请用上面的命令，避免重跑旧版同步任务。若确需恢复旧标签的中断发布，等正在写入的镜像任务结束，再恢复原发布，最后按当前分支重新核对镜像。

应用发布时检查签名清单的 `app.installerChunks` 是否覆盖六个安装包。0.1.2 及以前的客户端仍按原流程下载整包。新客户端下载带有匹配签名、至少 8 MiB 的安装包时，最多并行使用三条线路。设置页的清单来源只表示更新信息来自哪里。下载分片时再依据实测速度分配工作，忽略 Range 的线路仍可用于整包下载。

在隔离环境中暂停下载，再点继续。重启应用后点下载也会复用通过复验的分片。核对断网后重试、错误分片替换、所有线路不支持 Range 时退回整包，以及撤回授权后禁止安装。只在点击安装并重启后才启动安装流程。缓存分片保留七天，过期后在检查更新或下载时清理。

需要逐线排查时，在具备 Python 3.12、`minisign` 和可信发布公钥的维护环境运行以下只读命令。先将原有 **Base64 公钥**配置到当前进程环境变量 `TAURI_UPDATER_PUBKEY`。无需私钥。仅取三份小文件，在内存中比较清单并调用仓库验签函数。将结果与目标应用版本、快照序号和运行 ID 对照，防止三个来源同时返回旧数据。

```powershell
@'
import json, os, sys
from pathlib import Path
from urllib.request import urlopen
sys.path.insert(0, "developer/tests/ci")
from ota_channel_publish import verified_publication

if not os.environ.get("TAURI_UPDATER_PUBKEY"):
    raise SystemExit("Missing trusted release public key")
config = json.loads(Path("src-tauri/ota/sources.json").read_bytes())
results = []
for source in config["sources"]:
    def read(name):
        url = config["canonical"].format(file=name)
        target = source["template"].format(file=name, url=url)
        with urlopen(target, timeout=20) as response:
            data = response.read(256 * 1024 + 1)
        if len(data) > 256 * 1024:
            raise ValueError("Oversized channel file")
        return data
    try:
        p = verified_publication(read("ota.json"), read("ota.json.sig"), read("latest.json"))
        print(source["id"], p.manifest["app"]["version"], p.sequence, p.run_id)
        results.append(p.body)
    except Exception as error:
        print(source["id"], "FAILED", error)
if len(results) != len(config["sources"]) or len(set(results)) != 1:
    raise SystemExit("Unavailable, invalid or inconsistent channel")
'@ | python -B -
```

全新安装与旧版升级分开记录。Windows x64 检查社区版的未知发布者提示和启动。Apple 芯片 Mac 使用此前未授权过该版本的测试账户，通过浏览器下载公开 DMG。确认镜像中有 IELTS EVO、Applications、「2-首次打开.command」和「首次打开必读.txt」。按[首次打开指南](../../assets/release/macos/mac-first-launch-guide.txt)分别测试双击助手自动复制、已安装匹配版本、旧版不覆盖、脚本受阻后手动拖入、应用受阻后前往设置确认。启动后推出镜像并从安装位置再打开。记录 macOS 版本、提示原文、是否出现「仍要打开」、确认后是否进入主界面，以及退出后能否再次启动。明确报恶意软件或损坏时停止。CI 挂载镜像并执行校验程序无法覆盖此流程。

Linux x64 检查 AppImage 执行权限和启动，涉及 DEB/RPM 的变更还要验证对应安装路径。每个平台记录实测或未测，CI 通过不能代替实机结果。

## 失败恢复

### 数据库已升级时如何撤回有问题的功能

1. 核对受影响用户的应用版本、当前库结构和最近一次正常打开时间。保留整个数据目录，包含 `db/active-database` 指向的文件、WAL 和备份。不要用旧库覆盖用户升级后新增的练习。
2. 快照失败时先解决磁盘空间或写权限，再重试。迁移事务失败时原库保持原结构。确认原库仍为结构 9 才能考虑使用支持该结构的旧程序。
3. 首次升级到结构 10 后，0.1.2 无法直接打开该库。以兼容结构 10 的代码为基础撤回问题功能，保持数据库迁移、备份格式、IPC 和前端匹配。使用更高版本号和更高通道序号发布修复包。用已升级且新增过练习的库和结构 9 的库分别验收。
4. 无法进入应用内更新时，使用同版本或更高的兼容安装包覆盖安装。数据库损坏时才考虑恢复页的备份切换。先核对备份日期与练习数，向用户说明恢复点之后的记录不会出现在恢复库中。保留原库以便后续找回数据。

| 现象 | 操作 |
| --- | --- |
| 选错分支或作业跳过 | 核对事件和 SHA。独立题库选 `IELTS-EVO`。手动运行 Release 只检查。推正式标签才会进入发行。先排除已冻结或已有更新快照的情况 |
| 题库构建报缺少旧考试 ID、摘要不符或格式错误 | 修正源文件和清单，重新验证并合入。新内容使用新的工作流运行和更高的包版本，保留既有 ID |
| 发布因网络或上传中断，已出现草稿、冻结记录或快照 | 在原 Actions 运行中重跑，保留原标签和运行 ID。CI 会验证冻结产物并用最新有效快照修复固定文件。已被后续版本取代时，核对较新版本，不强行恢复旧版 |
| 签名无效、清单与包不匹配、仅部分线路返回旧序号 | 暂停后续发布，检查原任务、可信公钥、签名快照及代理缓存。单线路滞后时待缓存刷新后复测，禁止跳过验签、换钥或手改附件 |
| 通道已正确，但 Latest 错指 Atlas 或旧版 | 在 [Restore IELTS EVO Latest](https://github.com/sallowayma-git/IELTS-practice/actions/workflows/evo-latest.yml) 选择 `main`，核验通过后恢复已签名通道对应的 EVO 正式版。通道写入中断先重跑原任务 |
| 内容有误，部分用户已更新 | 修好内容并发更高时间戳的完整包。不要删旧题 ID、降低包版本或覆盖旧附件 |
| 已公开的应用有严重回归 | 基于已知正常代码修复，保留已发布数据的兼容性，例如将修复发为 `0.1.2`。走完整发行流程，不移动旧标签、不强制降级 |

## 发布记录模板

复制到本次维护记录。只有实际完成的检查才打勾。

```text
日期 / 负责人 / 发布级别 / 用户可见变化
候选 SHA / 上一应用版本 → 目标版本 / 题库 ID 与版本
兼容门槛 / 发布前检查结果 / Actions 运行链接
[ ] 目标提交、版本及发布说明正确
[ ] 正式版、机器预发布、稳定通道和 Latest 符合本次预期
[ ] 签名、摘要、快照序号、运行 ID 及三线路核对
[ ] 旧版检查更新、应用变更、重复检查及数据保留
Windows / macOS / Linux 实测结果、未测项、异常及修复记录
```

工程依据见 [桌面发行工作流](../../.github/workflows/release.yml)、[题库工作流](../../.github/workflows/ota-content.yml)、[客户端决策](../../crates/ielts-ota/src/policy.rs)、[OTA 设计](ADR-OTA-Tiered-Updates.md)和 [Phase 10 构建与签名手册](phase10-release-runbook.md)。静态网页版使用 [IELTS Atlas 独立发行流程](https://github.com/sallowayma-git/IELTS-practice/blob/main/developer/doc/Web-Release.md)。
