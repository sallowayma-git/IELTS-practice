# IELTS Atlas 发行

运行变更先完成 `opensource` 的构建与验收并整合到 `main`。发布准备时，先在 `main` 更新应用版本、生成产物、中英文 README 和对应版本说明，完成签名提交与推送，再冻结源码构造 `release` 的精简运行树和签名标签。默认分支负责发布入口。同步源码时保留 `main` 中的双产品 README、`.github/workflows/`、`.github/actions/evo-latest/`、本指南以及 Atlas 发布工具和测试。Web 与 EVO 可使用相同数字版本。

1. 按 [Atlas 构建说明](../../README.zh-CN.md#构建与发布)打包并冻结运行树，完成源代码和候选版本验收。冻结前使用正式下载文案，移除发布后会过期的临时标签及提示。签名的 `vX.Y.Z` 标签必须指向远端 `release` 当前提交。保留 [v0.6.4 的验证报告格式](https://github.com/sallowayma-git/IELTS-practice/releases/tag/v0.6.4)，包括运行文件清单、SHA-256、Git blob、验收状态和候选提交。支持历史四段版本号。
   `release` 使用双父签名提交：原 `release` 为第一父提交，冻结的 `main` 为第二父提交。按默认运行 ZIP 清单选择文件，另保留许可证、Git 元数据、两份 README、当前版本双语说明、OneDrive 指南、三个 README GIF 和六个历史阅读兼容文件；替换旧版本说明。开发源码、测试、工作流和本地题源不进入该树。先验收导出的确切候选，快进推送 `release`，再创建并验证指向其尖端的签名标签。

2. 在已验收的产物目录用以下命令创建草稿。版本号按实际替换。保留发布正文和三项附件，避免直接点击 GitHub 的发布按钮。

   ```bash
   v=0.6.4.1
   gh release create "v$v" --repo sallowayma-git/IELTS-practice --verify-tag --draft --latest=false \
     --title "IELTS Atlas v$v" --notes-file "RELEASE_NOTE-$v.md" \
     "ielts-practice-$v.zip" "release-verification-v$v.json" SHA256SUMS
   ```

3. 在 Actions 的 **Publish IELTS Atlas** 选择 `main`，输入草稿标签。流程与 EVO 的最终发布和题库更新共用 `ota-channel` 锁。先用 EVO 公钥核验稳定通道并恢复 Latest，再检查 Atlas 标签签名、冻结提交、附件和 ZIP 内容。使用 `--latest=false` 发布稳定版并复核 Latest。若已公开，先检查远端状态，禁止覆盖已发布资产。
4. 通过版本直链复验下载，核对中英文 README 和更新说明与冻结文档一致。Latest 保留给 `evo-vX.Y.Z`。手工发布可能绕开工作流，尤其是精简标签树没有工作流文件时。管理员若手工误改，请从 `main` 运行 **Restore IELTS EVO Latest**。它仅使用公钥，核对签名快照、正式通道文件和桌面标签。若通道写入中断，先重跑原 EVO 发布任务。
5. 题库单独更新时在 **OTA content** 选择 `IELTS-EVO` 分支。默认分支的同名入口只提供表单和选错分支的提示。`Release` 的手动入口用于在 `IELTS-EVO` 检查桌面构建。桌面正式版只由 [EVO 发布手册](https://github.com/sallowayma-git/IELTS-practice/blob/IELTS-EVO/developer/docs/phase10-release-runbook.md)中的 `evo-vX.Y.Z` 标签触发。

Web 发布工具支持本地只读验证。Python 3.11 以上及已登录的 GitHub CLI 可运行 `python developer/tests/ci/publish_web_release.py vX.Y.Z --check 产物目录`。该命令要求验收的标签仍指向 `release` 分支尖端。
