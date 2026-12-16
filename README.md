# IELTS EVO

在同一个桌面应用里做阅读、改作文、复习生词。练习记录和草稿保存在本机，使用 AI 评测前请先配置模型服务。

**[下载 IELTS EVO 最新稳定版](https://github.com/sallowayma-git/IELTS-practice/releases/latest)** · [功能演示](#功能演示) · [从源码构建](#开发前置) · [IELTS Atlas 网页版](https://github.com/sallowayma-git/IELTS-practice/tree/main)

## 下载与使用

| 系统 | 选择的文件 | 首次使用 |
| --- | --- | --- |
| Windows x64 | `Setup.exe` | 运行安装程序。社区版没有 Authenticode 签名，Windows 可能提示“未知发布者”。 |
| macOS（Apple 芯片） | `.dmg` | 双击镜像内的 `2-首次打开.command`，助手会尝试安装并打开应用。若脚本被拦，可直接拖入“应用程序”并从那里打开。 |
| Linux x64 | `.AppImage` | 在文件属性中允许作为程序执行，再双击打开。 |

**Mac 首次打开**　社区版未经 Apple 公证。如果脚本被拦，先手动安装，再尝试打开已安装的 IELTS EVO。若提示 Apple 无法检查应用，即使同时提到“需要更新”，也请先确认来源。仅在信任该应用时关闭提示，立即前往“系统设置 → 隐私与安全性 → 安全性”，找到 **IELTS EVO**，点击“仍要打开”并确认。若系统明确提示会损害电脑或文件损坏，请停止安装。参阅[首次打开指南](assets/release/macos/mac-first-launch-guide.txt)和 [Apple 说明](https://support.apple.com/zh-cn/102445)。

安装后可在应用内使用“检查更新”。EVO 会验证更新清单和安装包签名，题库也能单独更新。GitHub 上标为预发布的 OTA 文件供应用自动读取，无需手动下载安装。

## 功能演示

以下动图录自 EVO 界面，使用示例练习数据和预设的写作评测结果。

### 阅读 · 给原文加笔记

在左侧选中一句话，点击 **Note** 记下线索。打开右上角的笔记列表，就能按原文找回这处标记。

![选中茶叶起源的时间和地点，写下中文笔记，再从笔记列表定位原句](.github/assets/evo/reading.gif)

### 写作 · 从批改到积累

点击作文中标记的短语，查看对应的修改建议。切换到“高分词”，可以把想复习的表达直接加入生词本。

![选择作文批注，查看替换表达 unfamiliar destinations 并加入生词本](.github/assets/evo/writing.gif)

### 生词 · 练习听写

从听力错词里开始一轮听写，输入拼写并回车提交。完成后查看一次答对的词数和需要复习的词数。

![听写 blueberry 和 cedar，查看进度与最终正确率](.github/assets/evo/dictation.gif)

## 数据管理

打开 **设置 → 数据 → 数据管理 → 管理**。默认打开「本地存储」，按实际文件大小显示数据库、备份、题图和事务日志的占比。这里可查看同步快照占用、清理过期文件或在满足条件时压缩数据库。同步快照已经计入备份。

阅读题库可按 P1、P2、P3 浏览，写作题库可按 Task 1、Task 2 管理。练习记录按科目列出可清理的作答次数，套题按单篇计。可进入历史记录挑选条目，也可以按科目输入确认词后清理。进行中的套题、草稿和背词模式记录会保留。从打开确认框到实际清理前，所选范围内的记录只要有增减或替换，即使总数不变，也需要重新确认。

在 **设置 → 数据 → 导入与导出** 中选择导入或导出，再选择学习数据或仅阅读练习记录。导入 EVO 备份前可预览替换范围。单独导入阅读记录会合并到本机。

**时光机** 显示最近的自动保存时间。点「立即保存」可额外创建本地保存点，保留最近 3 个手动保存点。点「恢复」查看历史版本或设置镜像目录。要长期保留某个版本，请导出文件并妥善保存。

## 多设备协同

打开 **设置 → 通用 → 多设备协同 → 管理设备**。每台电脑都有一个音乐名称。点「换一个」可随机换名，点「自定义」可输入自己的名字。配对前也能改名，重启后会保留。两台电脑都升级后，下次同步就能看到对方的新名称。

在两台电脑上点「添加设备」。一端选择局域网发现的地址或输入对方的私网 IPv4，双方核对代码与合并预览。每台电脑最多配对六台，遇到重名可核对指纹后六位。双方确认前可取消添加，已有配对会保留。首次合并可能带回之前删除的历史。

保持两端运行。私网互通时通常几秒内同步，断网后各自保存，重新连通时双向补齐。不同网络需要已有的私网连接，例如互通的 VPN。没有云端中转。AI 只读副本和自建题图需要双方额外开启。

换机前先保存并退出练习，等两端核对完成。已有草稿在打开时合并。日常同步只传变化，配对前与用户确认的恢复或删除前才创建整库同步快照，两类各留最近三份。详见[同步范围与恢复说明](developer/docs/multi-device-sync.md)。

## 平板访问

电脑上的 EVO 可以让同一个 Wi-Fi 里的平板直接用浏览器做题，适合在沙发上做阅读和听力。

1. 在电脑上打开 **设置 → 通用 → 平板访问**，打开开关。页面会显示二维码、6 位配对码和网址。
2. 平板连上同一个 Wi-Fi，扫二维码，或在浏览器输入网址和配对码。
3. 一次只能连一台平板。需要换设备或不想让平板继续使用时，在电脑端点“收回控制”，或关掉开关。

注意：

- 电脑要保持开机、不休眠，EVO 保持打开。数据仍只存在电脑上，平板不保存练习记录。
- 连接没有加密，请只在家里或信任的 Wi-Fi 里使用。开关默认关闭，重启应用后也需要重新打开。
- 平板上没有设置页、爱听写、批量删除和导出。这些请在电脑上操作。
- Windows 防火墙若弹出提示，需要允许专用网络，平板才连得上。公共 Wi-Fi 的“客户端隔离”会让两台设备互相找不到。
- 平板使用期间，电脑端会显示提示，窗口不要关闭。

## 开发前置

clean clone 和 GitHub source ZIP 都需要先冻结 Python agent runtime sidecar，再编译 Tauri。源码不包含可直接使用的 sidecar 可执行文件；已有的 Windows `.sha256` 文件也不能代替本机构建。

先安装以下工具，并确保当前终端能找到 `python`、`node`、`npm`、`cargo` 和原生编译器：

- Python **3.12**，解释器架构与下表目标一致；CI 使用同一 Python 次版本。
- Node.js **20 或更新的受支持版本**及 npm；CI 使用 Node.js 20。
- Rust stable 与 Cargo，使用宿主平台对应的 toolchain。
- [Tauri 2 系统依赖](https://v2.tauri.app/start/prerequisites/)：Windows 需要 Visual Studio C++ Build Tools（Desktop development with C++、Windows SDK）和 WebView2 Runtime；macOS 需要 Xcode Command Line Tools；Linux 需要 WebKitGTK 4.1 等开发库。
- Git（clone 路径需要；解压后的源码构建不依赖 `.git`）。

| 原生构建环境 | Python 架构 | Rust / sidecar target |
| --- | --- | --- |
| Windows x64 | x64 | `x86_64-pc-windows-msvc` |
| macOS Apple Silicon | arm64 | `aarch64-apple-darwin` |
| Linux x64（发布 CI：Ubuntu 22.04） | x64 | `x86_64-unknown-linux-gnu` |

Ubuntu 22.04 的依赖准备命令如下；其他发行版按 Tauri 官方说明安装对应包：

```bash
sudo apt-get update
sudo apt-get install -y build-essential curl wget file pkg-config libssl-dev libxdo-dev libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
```

### 获取源码

clone 当前开发分支：

```bash
git clone --branch IELTS-EVO --single-branch https://github.com/sallowayma-git/IELTS-practice.git
cd IELTS-practice
git rev-parse HEAD
```

也可以下载 [IELTS-EVO source ZIP](https://github.com/sallowayma-git/IELTS-practice/archive/refs/heads/IELTS-EVO.zip)，解压后进入含有 `Cargo.toml`、`package.json`、`agent-runtime-python/` 的目录。复现指定版本时，clone 后执行 `git checkout <完整提交 SHA>`；ZIP 使用 `https://github.com/sallowayma-git/IELTS-practice/archive/<完整提交 SHA>.zip`，记录该 SHA 和下载文件的 SHA-256。ZIP 无需执行 `git init`。

以下命令全部在源码根目录执行。两个来源使用相同的依赖、冻结和构建步骤；不要复制其他工作区的 `target/`、`dist/` 或 sidecar。

### 安装依赖并冻结 sidecar

创建独立 Python 3.12 环境。Windows PowerShell：

```powershell
python -m venv .tmp/venv
$env:PATH = (Join-Path $PWD '.tmp/venv/Scripts') + ';' + $env:PATH
$env:PYTHONUTF8 = '1'
python --version
```

macOS / Linux shell：

```bash
python3.12 -m venv .tmp/venv
. .tmp/venv/bin/activate
python --version
```

然后在同一终端按顺序执行，任一步失败都应先解决再继续：

```bash
npm --prefix apps/writing-vue ci --no-fund --no-audit
npm install --global @tauri-apps/cli@2.11.4 --no-fund --no-audit
python -m pip install --disable-pip-version-check -r agent-runtime-python/requirements-build.lock -r agent-runtime-python/requirements.lock
python developer/tests/ci/build_agent_runtime_sidecar.py
```

`tauri` 是上面安装的 npm CLI，版本与发布 workflow 一致；npm 的全局可执行目录也需要在 `PATH` 中。若使用已有的 `cargo tauri` 或根目录 `npm run dev` / `npm run build`，另需安装 Cargo CLI：`cargo install tauri-cli --version 2.11.4 --locked`。

冻结脚本自动识别表中的原生宿主。也可以显式指定匹配目标，例如在 Apple Silicon 上运行 `python developer/tests/ci/build_agent_runtime_sidecar.py --target aarch64-apple-darwin`；`--target` 不提供交叉编译，Python 架构、Rust target 和宿主必须匹配。

脚本执行干净的 PyInstaller freeze 和完整协议 smoke，通过后才发布 `src-tauri/binaries/ielts-agent-runtime-<target>[.exe]` 及 `ielts-agent-runtime-<target>.sha256`。本次 smoke 指标写入 `target/agent-runtime-sidecar/smoke-report.json`（不提交；CI 将该新生成的报告作为证据上传）。`src-tauri/build.rs` 在每次相关编译时验证可执行文件与 SHA-256 manifest；不要手工填入 hash、跳过 smoke 或复用其他目标的文件。修改 runtime 源码或依赖锁后重新冻结。

只做 Rust/Vue 开发时可以跳过冻结：缺少（或不匹配、或只是占位文件的）sidecar 时，`build.rs` 打印 `cargo:warning`，照常编译并运行 `cargo build` / `cargo test`，但该构建的 AI 运行时会拒绝启动并提示先冻结 sidecar。发布与打包必须设置 `IELTS_REQUIRE_FROZEN_SIDECAR=1`（release workflow 已设置），此时缺少、哈希不符或占位的 sidecar 会直接使构建失败，不可能被打包发布。

两个 Python lock 文件安装第三方依赖。当前冻结入口配置了 `agent-runtime-python/src`，smoke 使用独立的六项能力合同，不导入源码包，因此这条构建路径无需额外 `pip install -e` 或设置 `PYTHONPATH`。

## 开发与本地构建

完成上述准备后启动原生开发窗口：

```bash
tauri dev
```

构建本机 release 可执行程序（与 release shipping gate 使用同一路径）：

```bash
tauri build --ci --no-bundle
```

Tauri CLI 会运行 Vue 的 `beforeBuildCommand`。默认产物位于 `target/release/`，Windows 主程序为 `ielts-evo-tauri.exe`。需要本地安装包时执行 `tauri build --ci`，产物位于 `target/release/bundle/`；正式签名、updater 和发布流程见[发布运行手册](developer/docs/phase10-release-runbook.md)。

直接运行 Cargo workspace 检查和测试时，还需先生成 Vue `frontendDist`：

```bash
npm --prefix apps/writing-vue run build
cargo check --workspace --locked
cargo test --workspace --locked
```

需要真实 AI 运行时或发布级验证时，sidecar 准备必须早于 `tauri dev/build`、`cargo tauri dev/build`、上述 workspace 命令，以及会编译 Tauri 的静态门禁；用 `IELTS_REQUIRE_FROZEN_SIDECAR=1` 运行这些命令可确认确实使用了已冻结的 sidecar。

### Windows 必需回归

当前静态 suite 使用 `npm.cmd`，原生练习流程使用 Windows WebView2/EdgeDriver；这对回归命令在 Windows 上执行，不能作为 macOS/Linux 本地回归成功的依据。

先完成 sidecar 和 `tauri build --ci --no-bundle`，再准备原生驱动。以下 PowerShell 命令通过仓库脚本下载与已安装 WebView2 精确匹配、且 Authenticode 校验通过的 EdgeDriver：

```powershell
cargo install tauri-driver --version 2.0.6 --locked
./developer/tests/ci/install_edge_webdriver.ps1 -Destination .tmp/edgedriver
$env:TAURI_DRIVER = (Get-Command tauri-driver).Source
$env:TAURI_NATIVE_DRIVER = (Resolve-Path .tmp/edgedriver/msedgedriver.exe).Path
$env:TAURI_APP_BINARY = (Resolve-Path target/release/ielts-evo-tauri.exe).Path
python developer/tests/ci/run_static_suite.py
python developer/tests/e2e/suite_practice_flow.py
```

两条回归命令必须按此顺序执行。报告为 `developer/tests/e2e/reports/static-ci-report.json` 和 `suite-practice-flow-report.json`，截图也在该目录。原生流程会实际启动 Tauri；这里不需要 Playwright。CI 独立的浏览器视觉门禁及其 Playwright 依赖由 workflow 准备。

## 目录

- `apps/writing-vue/`：阅读、写作和 Agent 工作台 Vue 界面。
- `src-tauri/`：Tauri commands、AI runtime、权限和桌面宿主。
- `crates/ielts-domain/`：领域合同和序列化类型。
- `crates/ielts-db/`：SQLite schema、迁移、业务查询和学习事件账本。
- `assets/resource-pack/`：运行时题目资源包。
- `developer/tests/ci/`、`developer/tests/e2e/`：当前静态门禁和打包 E2E。

## 文档

- [IELTS EVO 中文发布操作手册](developer/docs/evo-release-guide.zh-CN.md) · 题库热更新、应用升级、重装引导、发布验收与故障恢复
- [Agent 自进化总任务书](developer/docs/IELTS_Atlas_Agent_Self_Evolution_Engineering_Plan_v1.5.md)
- [Tauri Phase 10 发布运行手册](developer/docs/phase10-release-runbook.md)
- [架构 ADR](docs/architecture/)
- [M0 评估](docs/evaluations/agent-m0-baseline-eval.md)
- [Tauri cutover 迁移记录](docs/rewrite/phase10-cutover.md)

总任务书是 Agent 自进化路线的唯一权威计划。`docs/rewrite/` 中的 Phase 文档仅作为迁移历史和数据合同记录，不代表当前开发状态。

## 产品边界

Electron、Fastify、根目录静态 HTML 和旧 `js/` 运行时已经从 shipping 树移除。当前前端通过 Tauri invoke 调用 Rust commands；SQLite 是练习、历史、评估、Coach 和 Agent 运行数据的持久化真相源。

## 许可证

代码采用 GNU GPL v3，详见 [LICENSE](LICENSE)。题库内容仅供学习使用，版权归原作者所有。
