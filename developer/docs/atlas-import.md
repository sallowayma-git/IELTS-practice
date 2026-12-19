# 设置中的数据导入

「设置 → 导入数据」通过桌面文件选择器读取文件，先预览再确认。原来的 ZYZ 阅读入口仍然只接收能核对本地题卷的阅读记录。请勿将两种确认流程合并。

| 文件 | 识别方式 | 操作 |
| --- | --- | --- |
| EVO 备份 | 原有 BackupPackage JSON 或受支持的 SQLite .db 快照 | 校验并预演整库恢复，输入确认词后替换 |
| Atlas V1 | JSON 数组、practice_records、practiceRecords、records、data 下的练习数组或封装、exam_system_practice_records.data | 追加阅读和听力记录 |
| Atlas V2 | ielts-atlas-data-v2 的完整导出、包含三层练习数据的部分导出、外层 data 包装的备份 | 校验快照、各层记录及编号后追加 |
| PASSAGE | zyz-reading-student-records.v1、zyz-reading-personal-backup.v1、passage-recovery-transfer.v1、passage-self-contained-backup.v1 | 追加已提交的阅读及有效手动记录，跳过删除保护名单中的提交 |

设置页导入 EVO 文件、导出 JSON 和手动保存时间点的上限均为 512 MiB。自动快照及旧版导出可能更大，保留方式和启动恢复入口见[快照策略](data-durability.md#3-快照策略)。Atlas 与 PASSAGE JSON 上限为 64 MiB。文件内容变化后需要重新预览。外部记录导入会先保存 pre-import 快照，随后在单个事务中核对计划并写入。预览和重复导入不会生成恢复点。

## 保留范围

- 可核对答案键和题号的阅读记录可进入本地题卷复盘。其余可用记录只展示历史详情，包括听力记录。原始分数缺失时保留未知状态。系统不根据当前题卷重新判分。
- 阅读套题按篇计数。分篇用时来自源文件的分篇数据。只有整套总用时时，不把整套用时重复记在各篇。PASSAGE 无法配对的文本回答随首篇保存，避免猜测题号。
- 对于同一来源编号，已有记录不会被覆盖。V1 没有编号时按记录内容生成标识，编辑过的无编号记录可能被识别为新记录。
- 配置、词库、浏览器存储、题库文件、未完成的进度不迁移。没有可用提交时间、无法识别活动类型或缺少必要数据的练习可能跳过。导入前以预览计数为准。

## 回归样本

- `developer/tests/e2e/fixtures/data-integrity-import-sample.json` 是旧版听力样本。通过 Atlas 的内存测试环境调用 `practice.completeAttempt` 和 `backups.export` 生成 `developer/tests/fixtures/atlas-export-v2.synthetic.json`。两份文件指向同一条练习。
- `developer/tests/fixtures/atlas-passage.synthetic.json` 来自 Atlas 的 `appDataV2.test.js` 合成套题。它包含两篇阅读、手动零分、已删除记录、未提交记录和更新过的批注。
- 数据库回归运行 `cargo test --locked -p ielts-db --lib zyz_import`。桌面端恢复点测试运行 `cargo test --locked -p ielts-evo-tauri --lib commands::backup`。确认流程测试运行 `node --test developer/tests/js/atlasImport.test.mjs`。
