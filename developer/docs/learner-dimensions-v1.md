# 规格书：学习者维度向量 v1（Learner Dimensions）

> 日期：2026-12-07 ｜ 分支：`codex/memory-dimensions` ｜ 基线：`563dbeb0`
> 目标：在 coach 冻结画像里加一组**宿主确定性测量**的学习者维度，用短、密、可排序的事实，替代"靠 LLM 汇总出来的一句句行为记忆"。
> 原则：不建表、不加投影、不哈希、不缓存。纯读 SQL，只在线程第一次冻结画像时算一次，然后随线程冻结。

## 0. 硬规则

1. **只测量，不猜测。** 每个维度都必须是现有持久化数据上的计数或比率公式。写不出公式的维度不做（置信度、提示依赖、"要答案"意图、写作用时一律不做）。
2. **目录封闭。** 维度目录是代码里的 `const` 数组，上限 16（单测里断言），v1 共 6 个。模型不能新增维度。
3. **偏离由宿主判断。**
   - 每个维度有 `reference`（参照值）和 `scale`（"明显偏离"的跨度）。
   - **单边由 reference 决定，不加任何方向标志或分支**：reference 放在度量的自然边界上（占比类为 0，活跃天数为 14），所以除 `reading.pace` 外都只在"远离自然边界"一侧显著；只有 pace 以考试节奏 90s 为中心双向。
   - `salience = min(|value - reference| / scale, 1.0)`。
   - 证据不足（`n < min_n`）时，该维度不存在（返回 `None`），不是 0。
4. **注入上限。**
   - `PROFILE_MAX_DIMENSIONS = 4`，只注入 `salience >= 0.5` 的维度（比较时留 `1e-9` 容差，恰好 0.5 要注入）。
   - 排序：`salience` 降序，再按 `key` 升序（确定性）。
   - 维度只取当前 activity 的加上全局的。
5. **零破坏。**
   - 新字段带 `#[serde(default, skip_serializing_if = "Vec::is_empty")]`。
   - 空维度时，画像 JSON 字节与改动前完全一致。
   - 旧的冻结画像照常反序列化。
6. **不新增写路径。** 不加表、不加列、不加后台任务、不加 projection run、不做哈希校验。
7. 每个函数短小；缩进不超过 3 层。所有查询共用同一个已完成作答过滤（`status='completed' AND mode!='memorize'` + 窗口）。

## 1. 数据结构

### 1.1 画像字段（`crates/ielts-db/src/coach/profile.rs`）

在 `LearnerProfileSnapshot` 里新增：

```rust
#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub dimensions: Vec<ProfileStatement>,
```

- 复用 `ProfileStatement { id, statement }`，id 形如 `dim:<key>`（例如 `dim:reading.pace`）。
- `memory_ids()` 只取 `mem-` 开头的 id，因此 `dim:` 天然不计入 recall。这一点要用单测确认。
- `is_empty()` 必须把 `dimensions` 算进去。
- 新增常量 `PROFILE_MAX_DIMENSIONS: usize = 4`。

### 1.2 新模块 `crates/ielts-db/src/learner_dimensions.rs`

```rust
pub struct DimensionSpec {
    pub key: &'static str,             // "reading.pace"
    pub activity: Option<Activity>,    // None = 全局
    pub reference: f64,
    pub scale: f64,
    pub min_n: u32,
    measure: fn(&Connection, DateTime<Utc>) -> DbResult<Option<(f64, usize, String)>>, // (value, n, statement)
}
pub struct MeasuredDimension { pub key: &'static str, pub activity: Option<Activity>, pub value: f64, pub n: u32, pub salience: f64, pub statement: String }

pub const DIMENSION_CATALOG: &[DimensionSpec] = &[ ... ];

/// 目录中所有证据充分的维度（不做 salience 过滤），按 key 排序。供后续周报 / 调度复用。
pub fn measure_dimensions_at(conn: &Connection, now: DateTime<Utc>) -> DbResult<Vec<MeasuredDimension>>;

/// 注入用：当前 activity 加全局，salience >= 0.5，最多 max 个，转成 ProfileStatement（id = "dim:<key>"）。
pub fn salient_dimensions_for_activity(conn: &Connection, activity: Activity, now: DateTime<Utc>, max: usize) -> DbResult<Vec<ProfileStatement>>;
```

`statement` 由各维度的测量函数用固定的英文模板生成：短、中性（不用"最弱""留空""逾期"这类评判词）、不带样本数、窗口和参照值。数值精度：秒取整，百分比取整，band 保留 1 位小数。还要过 `is_safe_for_prompt` 和 300 字符上限。

单机应用：没有 `user_id` 列的表不按用户过滤；有 `user_id` 的表按 `'local'` 过滤，和 `system_context` 的做法保持一致。

## 2. v1 维度目录（6 个）

统一窗口 `WINDOW_DAYS = 30`，以 `now` 为终点（私有常量）。只统计 `status='completed'`、`mode != 'memorize'`、`completed_at` 落在窗口内的作答（29 天算，31 天不算）。"已作答"与 `answer_value_is_given` 一致。

| key | activity | 公式 | reference | scale | min_n（n 的含义） | statement 模板 |
|---|---|---|---|---|---|---|
| `reading.pace` | Reading | 已作答且 `elapsed_ms > 0` 的题的 `elapsed_ms` 中位数（秒）；双向 | 90 | 30 | 20（题数），且来自 ≥2 次作答 | `Reading pace: median 128s per answered question.` |
| `reading.answer_change_share` | Reading | 已作答题里 `change_count > 0` 的占比。只统计有时间线的作答（存在 `visit_count > 0` 的题）：部分页面提交空时间线，属于数据有效性过滤 | 0.0 | 0.4 | 20（题数） | `Reading answer changes: 27% of answered questions changed before submitting.` |
| `reading.unanswered_share` | Reading | 空白的 `attempt_answers` 行数 / 这些作答的 `attempt_answers` 总行数（不用加权的 `question_count`：多选题权重 >1 但只有一行）；只统计至少有 1 行的作答 | 0.0 | 0.2 | 3（作答次数） | `Reading unanswered: 14% of questions.` |
| `writing.weakest_criterion` | Writing | 每个 attempt 只取最近一条 `status='completed'` 的 `writing_evaluation_completed`（`json_valid` 守卫），四项分求均值；value = 其余三项均值 − 最低项均值 | 0.0 | 1.0 | 3（不同 attempt 数） | `Writing criteria: Lexical Resource averages 0.8 band below the other three.` |
| `vocabulary.overdue_share` | Vocabulary | 复习过的词里 `due < now` 的占比。数据源：settings 命名空间 `vocabulary-review`（key `[listId, itemId]`，值字段 `dueAt` / `lastReviewedAt`；按词去重，取最近复习的一条）并上没有 settings 条目的 `vocabulary_review_state` 行；无到期日的词不进分子也不进分母 | 0.0 | 0.4 | 20（词数） | `Vocabulary: 46% of reviewed words are due for review.` |
| `practice.active_days_14d` | 全局 | 最近 14 个本地日期（按本地日历日回退，夏令时安全）里，有已完成作答或 `vocabulary_review_completed` 事件的天数 | 14 | 14 | 14（距首次练习的天数），历史不足 14 天则不存在 | `Practice: active on 3 of the last 14 days.` |

已删除：`coach.questions_per_attempt`、`reading.score_spread`、`listening.score_spread`、`listening.unanswered_share`（信号弱或与其他维度重复）。

`activity = None` 的维度在任何 activity 的画像里都可能出现。词汇 coach 走 `Activity::Vocabulary` 时，只会出现 `vocabulary.*` 和全局维度。

## 3. 接入

1. `system_context.rs` 的 `build_coach_system_context_for_activity_at`：
   - 调用 `salient_dimensions_for_activity(conn, activity, now, PROFILE_MAX_DIMENSIONS)`。
   - 结果过一遍 `keep_new(..., &seen)` 去重（和 `recent_signals` 一致），放进 `dimensions`。
2. `fit()` 的删除顺序改为：`recent_signals` → `teaching_notes` → `memories` → `dimensions` → `weak_skills` → `preferences`。理由：测量事实比推断记忆可靠，比学习者原话弱。同步更新 `fit` 的文档注释。
3. `COACH_PROFILE_LABEL` 追加一句：说明 `dim:` 条目是宿主测量的行为事实（不是学习者原话），用来调整节奏和侧重，不要向学习者复述数字。已有的子串（`` `soul:` ``、`` `signal:` ``、`preference and strategy entries`）必须原样保留。
4. 不改冻结逻辑：维度随 `freeze_coach_learner_profile_for_activity` 一起冻结，之后的新作答不影响已冻结的线程。

## 4. 测试（新文件 `crates/ielts-db/tests/learner_dimensions.rs`，加现有测试的必要更新）

新增：
1. 每个维度：
   - 证据不足时 → 不出现。
   - 种好数据 → value 和 n 正确，statement 含预期数字。
   - 写作 degraded 评估被排除，同一 attempt 多条评估只算最近一条。
   - 阅读 memorize 模式被排除。
   - `elapsed_ms = 0` 的题不进 pace。
2. salience：
   - 低于 0.5 不注入。
   - 超过 4 个时按 salience 降序截到 4。
   - 并列时按 key 排序。
3. 隔离：
   - reading 画像里不出现 writing / listening / vocabulary 维度。
   - 全局维度在每个 activity 的画像里都会出现。
4. 冻结：
   - 新线程冻结后带 `dimensions`。
   - 之后新增作答，已冻结的字节不变。
   - `dim:` 不计入 `memory_ids()` 和 recall_count。
5. 空库或无证据时：画像 JSON 不含 `dimensions` 键，字节与旧行为一致。
6. `DIMENSION_CATALOG.len() <= 16`，key 唯一。
7. 边界：29 天内的作答计入、31 天的不计；salience 恰为 0.5 要注入；坏 / 非字符串 `answer_json` 不崩；词汇通过生产写路径（settings 与未限定列表的表行）播种；阅读多选加权题通过 `persist_completed_attempt` 播种；同一 attempt 的两条评估只算一次；活跃天数的 <14 天历史 / 14 of 14 / 0 of 14。

必须更新的现有测试：
- `system_context.rs` 内联的 `the_budget_takes_signals_first_then_memories_weak_skills_and_preferences`（`lists()` 元组加入 dimensions，按新顺序断言）。
- `the_label_still_describes_every_entry_family`（加 `dim:`）。
- 其他因 `is_empty()` 或 fit 顺序变化而失败的测试，只按新规格修，不放宽断言。

## 5. 不做（v1 范围外）

- 不改 `weak_skills`。它是技能粒度的列表，维度是学习者粒度的行为，粒度不同。
- 不接周报 / dream / Python sidecar（v2：把 `measure_dimensions_at` 的全量结果放进 weekly pack，用于自进化调度）。
- 不给前端展示（用户决定：维度只给 Agent 用）。
- 不建任何持久化表。

## 6. 验收

- `cargo test -p ielts-db` 全绿。
- `cargo test -p ielts-application` 全绿。
- `cargo build -p` 涉及 src-tauri 的 crate 能编译通过。
- 然后按 AGENTS.md 跑 `python developer/tests/ci/run_static_suite.py` 和 `python developer/tests/e2e/suite_practice_flow.py`（由主线程执行）。
