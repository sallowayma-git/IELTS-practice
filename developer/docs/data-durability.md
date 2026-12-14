# 数据持久性与备份约定

用户库是 `%APPDATA%\IELTS EVO\db\ielts-evo-v2.db`（SQLite）。本文是工程规则，不是用户手册。

## 1. 数据分类（A/B/C/D）

定义见 `crates/ielts-db/src/safety/mod.rs`：

| 类 | 含义 | 备份 | 处理 |
|----|------|------|------|
| A 原始真相 | 作答、写作原文、评分与 Coach 文本 | 必须 | 删除受 `delete_gate` 保护，只有用户显式路径才开闸 |
| B 持久派生 | 学习账本、记忆、日志、周报 | 必须 | 永不裁剪，不得从 A 级联丢失 |
| C 可重建投影 | learner_observations、learner_skill_state 等 | 不备份 | 按需从 `learning_events` 重建 |
| D 运维记录 | run 轨迹、`llm_invocations`、已结束 job | 视表而定 | 按 `OPERATIONAL_RETENTION_DAYS` 清理 |

## 2. 写入持久性

- `journal_mode = WAL`，`synchronous = FULL`：提交返回即落盘，断电不丢已提交事务。
- WAL 意味着活动库由 `.db` + `-wal` + `-shm` 三个文件共同构成。

## 3. 快照策略

快照用 `VACUUM INTO` 生成一致性副本，位于备份目录（`backupsDir`）：

| 前缀 | 触发 | 保留 |
|------|------|------|
| `pre-<op>-*` | 破坏性操作之前（恢复、清空、批量删除、迁移） | 每种 op 保留 3 份 |
| `pre-daily-*` | 每日首次启动 | 最近 7 天各 1 份，再往前 4 周每周 1 份 |

- 这些快照和手动导出的 `ielts-evo-backup-*.json` 在同一个目录，由 `list_backups` 列成一份时间点，`read_restore_point` 统一读取，都能在「设置 → 时光机」恢复。恢复前照常拍 `pre-restore-*`。
- 0.1.2 及以前还会把 daily 复制成 `pre-weekly-*`。它们现在算同一个系列，按同样的规则逐步清理，不再新增。
- 破坏性操作前拍快照失败则中止操作，不允许"没备份也继续"。
- 时钟：晚于"现在"的快照戳（时钟曾被调错）不算"今天已有 daily"。
- `snapshot_daily` 是唯一持有数据库锁的一步（`VACUUM INTO` + 校验）。镜像同步在 `sync_mirror(dir, root, now)` 里，不需要连接，不占数据库锁。
- daily worker 每个本地日只在**成功**后记为完成；失败后至少 30 分钟再重试。

### 镜像目录

- 设置页「数据安全」用**原生文件夹选择器**（Rust 命令 `backup_mirror_dir_pick`）选择镜像目录；webview 没有 `dialog` 权限。「停用」调用 `backup_mirror_dir_set(null)`。
- 存储的是规范化后的纯绝对路径（去掉 `\?\` 前缀，UNC 保持原样），必须存在、可写、且在应用自己的数据目录之外。
- 副本写入 `<镜像目录>/IELTS EVO Snapshots/<电脑名>/`，电脑名取 `COMPUTERNAME`（或 `HOSTNAME`），只保留 `[A-Za-z0-9._-]`，缺省 `this-pc`。轮转和清理 `.tmp` 只发生在这个子文件夹；用户所选文件夹本身及其它电脑的子文件夹里的文件一律不碰。
- 追赶：每次 `sync_mirror`（每日一次，以及设置/选择镜像目录后立即一次，后台线程、不占数据库锁）都把本地最新的自动快照复制到子文件夹（目标不存在才复制），再轮转子文件夹。所以后配置镜像、或移动硬盘重新接上，下一次同步就补齐。
- 镜像根目录不存在（硬盘未连接）时同步失败并记日志，不会创建该目录；本地快照不受影响。`backup_status_get` 的 `mirrorReachable` 为 `false`，UI 提示"镜像目录当前不可用"。
- `backup` 命名空间的设置（`backup/mirror_dir`）是本机属性：**不导出、不恢复**。恢复时保留本机现有的镜像设置，包里即使带有 `backup` 行也被忽略。

## 4. 启动完整性检查

启动时执行 `PRAGMA quick_check`：

- 通过：正常迁移、正常轮转快照。
- 失败：数据库以**只读**方式打开；**不执行迁移**，**不轮转快照**（避免用损坏数据挤掉好快照）。UI 显示损坏警告，并在设置 → 数据安全里给出备份目录和恢复步骤；损坏期间应用内恢复不可用，写入类命令返回 `db.corrupt_read_only`。
- 损坏时**所有启动期写库步骤都被跳过**（`AppDb::writable()` 为假）：后台任务/线程恢复、内容包播种、听力包播种、中断会话/Dream/Agent 恢复，且不启动 daily worker。这些步骤集中在 `src-tauri/src/app/startup.rs`，由 `lib.rs` 用同一个判断守住，否则只读连接上的写入失败会让 setup 中止，应用根本打不开，用户看不到警告。

### 多设备同步

结构 11 一次性增加同步表，保留结构 9、10 的全部原始行。`sync_revisions`、`sync_schedules`、`sync_focus` 进入格式 29 逻辑备份，保存分支与归档、复习基线与原学习日、专注片段。`sync_binding`、`sync_changes`、`sync_origins`、`sync_grants` 仅用于本机配对、变化追踪和转发验证，恢复时清除。设备私钥和可信对端指纹留在系统凭据存储中。首次同步前，两端各自生成并验证 `pre-sync-*.db` 快照。同步使用独立只读连接生成快照，不在等待网络时持有练习连接。

应用内恢复会在恢复事务中清除本机绑定与索引，恢复预演不改变它们。恢复后重新配对，并先核对合并预览。物理快照保留当时的索引，手工换库前应在可用的设备上解除配对。启动检测到缺失凭据、未完成的配对或低于已记录水位的索引时暂停同步。详见[多设备同步](multi-device-sync.md)。

## 5. 手动恢复流程

数据库能打开时用时光机即可；以下步骤只用于数据库损坏、应用内无法恢复的情况。

1. 完全关闭应用（确认托盘/后台无残留进程）。
2. 在备份目录或镜像目录的 `IELTS EVO Snapshots/<电脑名>/` 里选一个快照（优先最近的 `pre-daily-*`，或出问题前最后一个 `pre-<op>-*`）。
3. 把它复制覆盖到 `%APPDATA%\IELTS EVO\db\ielts-evo-v2.db`。
4. **删除** 同目录下的 `ielts-evo-v2.db-wal` 和 `ielts-evo-v2.db-shm`。
5. 重新打开应用。

不要只拷贝活动库的 `.db`：未 checkpoint 的数据在 `-wal` 里，只拷 `.db` 得到的是缺数据甚至不一致的副本。需要拷活动库时用应用内备份，或先关闭应用。

## 6. 开发规则

**(a) 新表必须分类。** 每张新表要么加入 `crates/ielts-db/src/backup/mod.rs` 的 `CANONICAL_TABLES`（用户数据），要么加入 `BACKUP_EXCLUDED_TABLES` 并写明理由（可重建/迁移自有/运维）。测试 `every_table_is_classified_for_backup` 会对未分类、重复分类、陈旧条目直接失败。用户可写入的数据不得排除。

**(b) 大文件不进用户库。** 听力音频等远程大文件放内容寻址文件缓存：文件名为 sha256，先写 tmp 再 rename。数据库只存索引，以及作答时刻的题目/答案快照。**不要把音频等存成 BLOB**：每个 `VACUUM INTO` 快照和每日/每周镜像都会随之膨胀，备份成本按快照数倍增。

**(c) 哈希只在下载/安装时校验一次。** 内容哈希在下载或安装完成时校验，通过后文件名即其哈希，不在每次读取时重算。损坏的缓存文件删除后重新下载即可，缓存不是用户数据。

**(d) 题包载荷：入库时校验，运行时信任索引。** `practice_assets.fingerprint` 只在写入索引时计算，写入时机包括启动 seed、OTA 安装、导入。之后的加载（自动保存、提交、复盘、组卷）只解析文件，不重算哈希。版本身份一律以索引指纹为准：作答记录的 `submitted_asset_fingerprint` 与索引比对，资源被替换时 seed 会改写索引指纹，旧作答因此会清楚地失败。需要判断"旧索引背后的文件是否已被原地覆盖"的路径（启动 seed 保留旧题、`preserve_bundled_reading_sessions`）必须用 `load_verified_reading_payload` 实际比对文件。任何写文件的代码都不能留下"索引指纹已更新、文件却是旧内容"的状态：要么同一步重写文件，要么不更新索引。

**(e) 可重建投影用变更计数判断新鲜度。** 学习投影是否过期，看 `learning_ledger_epoch` 计数器：`learning_events` / `learner_observations` 的触发器每次写入都会把它加一。读路径只比较一个整数，不再全量哈希账本。重建这两张表的迁移（建新表、拷贝、DROP 旧表、改名）必须重建 `trg_ledger_epoch_*` 触发器，`tests/cognitive_read.rs` 会检查这些触发器是否存在。

技能投影重建后记录同一个 epoch。技能状态、技能观察、观察证据、技能目录或题型映射变化时，由 `trg_learner_marker_*` 触发器移除技能投影的标记。复习需求从技能状态派生，显式核验仍完整比较投影。

**(f) 每次提交都是一次 fsync（`synchronous=FULL`）。** 同一个用户动作里的多次写入要放进一个事务。只写不读的记录（例如草稿幂等行）不要写。

**(g) 已发布的数据库结构只追加、不修改。** 0.1.0–0.1.2 创建的都是结构 9（`0001_baseline.sql`），该文件已冻结，测试 `the_shipped_baseline_is_frozen` 会核对哈希。结构变化时在 `crates/ielts-db/src/migrate/mod.rs` 的 `STEPS` 追加一步：一份建表 SQL，一份搬运 SQL。

- 首次打开旧库时自动升级，不弹窗。先写 `pre-migrate-*` 快照，快照失败则不迁移并进入恢复页。
- 所有缺少的步骤在同一个事务里完成，中途失败时原库不变。
- 旧版本的备份文件可以直接恢复。恢复后执行同一份搬运 SQL，结果与原地升级一致。
- 升级测试使用冻结基线造出的旧库，逐表逐行比对。

**(h) 待清理的旧数据。** 升级时只复制、不删除，旧行约一个月后由新版本清理：

| 最早清理日期 | 内容 | 来源 |
|------|------|------|
| 2027-01-13 | `study_plans` / `study_plan_items` 中 id 为 `daily:*` 的计划，数据已复制到 `checklist_tasks` | 结构 10 |
| 2027-01-13 | `vocabulary_review_state` 与 `vocabulary_review_receipts`，数据已换算到 `vocabulary_memory` | 结构 10 |
| 2027-01-13 | 结构 9 的 `pre-migrate-*` 快照 | 结构 10 |

