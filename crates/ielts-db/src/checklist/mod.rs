//! The checklist: every task the learner, the daily rules or Nina put down.
//!
//! A task's list is its category. `armed_at` says from when a submission may
//! complete it (NULL: only by hand); `receipt_id` names the submission that did.
//! Scores are read from that submission, never copied, so a deleted attempt
//! leaves the task done but without a score, and proves nothing to the weekly
//! report.

mod edits;
mod evidence;
mod lists;
mod nina;
mod sessions;
mod suggest;
mod tasks;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

use crate::weekly_report::skills::next_week_plan::skill_label;
use crate::{DbError, DbResult};

pub use evidence::weekly_checks;
pub(crate) use evidence::restore_daily_receipts;
pub use edits::{edit_schedule, undo_edits, Edited, EDITS_PER_TURN};
pub use nina::agenda;
pub use tasks::{NewTask, Origin};

const INBOX: &str = "inbox";
/// Closed tasks stay in the snapshot for this many local days.
const CLOSED_DAYS: i64 = 7;
/// Six weeks, the most a month view spans.
const RANGE_DAYS: i64 = 42;
pub const STALE_OCCURRENCE: &str = "checklist.stale_occurrence";

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    /// The snapshot, after adding today's suggestions if they are due.
    Read,
    /// What the calendar shows from `from` to `to`, both included. Writes
    /// nothing but automatic check-ins.
    Range { from: String, to: String },
    Add { task: NewTask },
    Update { id: String, patch: TaskPatch },
    /// Drag and drop: a new place among its neighbours, perhaps under another
    /// parent or on another day.
    Move {
        id: String,
        patch: TaskPatch,
        anchor: Option<Anchor>,
    },
    Complete { id: String, occurrence: Option<String> },
    Abandon { id: String },
    Reopen { id: String },
    SkipCycle { id: String, occurrence: Option<String> },
    PostponeOverdue,
    Remove { id: String },
    Launch { id: String },
    Focus { id: String, occurrence: Option<String>, seconds: u32 },
    AddList { name: String, color: String },
    UpdateList { id: String, name: String, color: String },
    RemoveList { id: String },
}

/// The task to land next to.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub id: String,
    /// Below the anchor; otherwise above it.
    pub after: bool,
}

/// Absent fields stay as they are; an explicit null clears.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub note: Option<String>,
    pub list_id: Option<String>,
    #[serde(deserialize_with = "present")]
    pub parent_id: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub due_date: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub start_minute: Option<Option<u32>>,
    #[serde(deserialize_with = "present")]
    pub repeat: Option<Option<Repeat>>,
    #[serde(deserialize_with = "present")]
    pub repeat_until: Option<Option<String>>,
    pub priority: Option<u8>,
    pub pinned: Option<bool>,
    #[serde(deserialize_with = "present")]
    pub minutes: Option<Option<u32>>,
    pub auto_check: Option<bool>,
}

fn present<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// The weekdays a task returns on, one bit each from Monday. Written as their
/// numbers: "1234567" is daily, "12345" the working week.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(try_from = "String")]
pub struct Repeat(u8);

impl TryFrom<String> for Repeat {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        raw.chars()
            .try_fold(0, |days, digit| match digit {
                '1'..='7' => Some(days | 1 << (digit as u8 - b'1')),
                _ => None,
            })
            .filter(|days| *days != 0)
            .map(Self)
            .ok_or("repeat days must be digits from 1 to 7")
    }
}

impl Repeat {
    fn text(self) -> String {
        (0..7).filter(|day| self.0 & 1 << day != 0).map(|day| char::from(b'1' + day)).collect()
    }

    fn on(day: NaiveDate) -> Self {
        Self(1 << day.weekday().num_days_from_monday())
    }

    fn includes(self, day: NaiveDate) -> bool {
        self.0 & 1 << day.weekday().num_days_from_monday() != 0
    }

    /// The first day on this rule after both `due` and `today`.
    fn next(self, due: NaiveDate, today: NaiveDate) -> NaiveDate {
        let mut day = due.max(today) + Duration::days(1);
        while self.0 & 1 << day.weekday().num_days_from_monday() == 0 {
            day += Duration::days(1);
        }
        day
    }
}

#[derive(Clone)]
struct Task {
    id: String,
    list_id: String,
    parent_id: Option<String>,
    title: String,
    note: String,
    due_date: Option<String>,
    start_minute: Option<u32>,
    repeat: Option<Repeat>,
    repeat_until: Option<String>,
    occurrence: Option<String>,
    priority: u8,
    pinned: bool,
    minutes: Option<u32>,
    origin: Origin,
    probe: Option<Value>,
    why: Option<String>,
    status: String,
    closed_at: Option<String>,
    armed_at: Option<String>,
    receipt_id: Option<String>,
    focus_seconds: u32,
    created_at: String,
    position: i64,
}

// A repeat and its children reuse their ids. Their scheduled occurrence is the
// owner and its due day, even if a child has a different date or none at all.
// Unlike updated_at this identity stays valid across consecutive focus saves.
const TASK_COLUMNS: &str = "id,list_id,parent_id,title,note,due_date,repeat_days,priority,pinned,
    estimated_minutes,origin,skill_probe,why_text,status,closed_at,armed_at,receipt_id,focus_seconds,created_at,position,repeat_until,start_minute,
    CASE WHEN t.repeat_days IS NOT NULL THEN t.id || '@' || t.due_date
         WHEN t.parent_id IS NOT NULL THEN (SELECT p.id || '@' || p.due_date FROM checklist_tasks p
                                            WHERE p.id = t.parent_id AND p.repeat_days IS NOT NULL) END";

impl Task {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let repeat: Option<String> = row.get(6)?;
        let origin: String = row.get(10)?;
        let probe: Option<String> = row.get(11)?;
        Ok(Self {
            id: row.get(0)?,
            list_id: row.get(1)?,
            parent_id: row.get(2)?,
            title: row.get(3)?,
            note: row.get(4)?,
            due_date: row.get(5)?,
            repeat: repeat.and_then(|days| Repeat::try_from(days).ok()),
            repeat_until: row.get(20)?,
            start_minute: row.get(21)?,
            occurrence: row.get(22)?,
            priority: row.get(7)?,
            pinned: row.get(8)?,
            minutes: row.get(9)?,
            origin: Origin::parse(&origin),
            probe: probe.and_then(|raw| serde_json::from_str(&raw).ok()),
            why: row.get(12)?,
            status: row.get(13)?,
            closed_at: row.get(14)?,
            armed_at: row.get(15)?,
            receipt_id: row.get(16)?,
            focus_seconds: row.get(17)?,
            created_at: row.get(18)?,
            position: row.get(19)?,
        })
    }

    fn skill(&self) -> &str {
        self.probe
            .as_ref()
            .and_then(|probe| probe["skillKey"].as_str())
            .unwrap_or("")
    }

    fn display_title(&self) -> String {
        if self.title.is_empty() {
            skill_label(self.skill())
        } else {
            self.title.clone()
        }
    }

    fn is_open(&self) -> bool {
        self.status == "open"
    }

    /// An unused suggestion is gone after its day instead of piling up.
    fn expired(&self, today: &str) -> bool {
        self.is_open()
            && self.origin == Origin::Rule
            && self.due_date.as_deref().is_some_and(|due| due < today)
    }

    fn view(&self, receipt: Option<&Value>) -> Value {
        json!({
            "id": self.id, "listId": self.list_id, "parentId": self.parent_id,
            "title": self.display_title(), "note": self.note, "dueDate": self.due_date, "startMinute": self.start_minute,
            "repeat": self.repeat.map(Repeat::text), "repeatUntil": self.repeat_until, "priority": self.priority, "pinned": self.pinned,
            "minutes": self.minutes, "origin": self.origin.as_str(), "skill": self.skill(), "why": self.why,
            "status": self.status, "closedAt": self.closed_at, "autoCheck": self.armed_at.is_some(),
            "automatic": self.receipt_id.is_some(), "receipt": receipt, "focusSeconds": self.focus_seconds,
            "createdAt": self.created_at, "position": self.position, "occurrence": self.occurrence,
        })
    }
}

fn invalid() -> DbError {
    DbError::Validation("任务已变化，请刷新后重试".into())
}

fn rejected(message: &str) -> DbError {
    DbError::Validation(message.into())
}

fn date(raw: &str) -> DbResult<NaiveDate> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        // Dates are compared as text, so only the canonical form may be stored.
        .filter(|date| day_text(*date) == raw)
        .ok_or_else(|| rejected("日期无效"))
}

fn day_text(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn instant(raw: &str) -> DbResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|at| at.with_timezone(&Utc))
        .map_err(|_| invalid())
}

fn local_day(at: &DateTime<Utc>) -> String {
    crate::local_day::local_day_of(at)
}

fn select_tasks(
    conn: &Connection,
    filter: &str,
    values: impl rusqlite::Params,
) -> DbResult<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM checklist_tasks t WHERE {filter} ORDER BY t.created_at, t.rowid"
    ))?;
    let tasks = stmt
        .query_map(values, Task::from_row)?
        .collect::<Result<_, _>>()?;
    Ok(tasks)
}

fn find(conn: &Connection, id: &str) -> DbResult<Task> {
    conn.query_row(
        &format!("SELECT {TASK_COLUMNS} FROM checklist_tasks t WHERE t.id = ?1"),
        [id],
        Task::from_row,
    )
    .optional()?
    .ok_or_else(invalid)
}

/// Check in the same transaction as the write. Only tasks without a recurring
/// owner can safely accept an id alone.
fn open_occurrence(conn: &Connection, id: &str, occurrence: Option<String>) -> DbResult<Task> {
    let task = find(conn, id)?;
    if !task.is_open() || task.occurrence != occurrence {
        return Err(rejected(STALE_OCCURRENCE));
    }
    Ok(task)
}

pub fn apply(conn: &Connection, action: Action) -> DbResult<Value> {
    let now = Utc::now();
    let suggestions = match action {
        Action::Read => suggest::due(conn, &now)?,
        _ => vec![],
    };
    let tx = conn.unchecked_transaction()?;
    let mut extra = None;
    match action {
        Action::Read => suggest::plant(&tx, suggestions, &now)?,
        Action::Range { from, to } => {
            evidence::reconcile(&tx, &now)?;
            let result = range_view(&tx, &from, &to)?;
            tx.commit()?;
            return Ok(result);
        }
        Action::Add { task } => {
            let id = tasks::add(&tx, task, Origin::User, &now)?;
            extra = Some(("createdId", json!(id)));
        }
        Action::Update { id, patch } => tasks::update(&tx, &id, patch, &now)?,
        Action::Move { id, patch, anchor } => {
            tasks::update(&tx, &id, patch, &now)?;
            if let Some(anchor) = anchor {
                tasks::place(&tx, &id, &anchor)?;
            }
        }
        Action::Complete { id, occurrence } => {
            tasks::complete(&tx, &open_occurrence(&tx, &id, occurrence)?, &now, None)?;
        }
        Action::Abandon { id } => tasks::abandon(&tx, &id, &now)?,
        Action::Reopen { id } => tasks::reopen(&tx, &id, &now)?,
        Action::SkipCycle { id, occurrence } => {
            tasks::skip_cycle(&tx, &open_occurrence(&tx, &id, occurrence)?, &now)?;
        }
        Action::PostponeOverdue => tasks::postpone_overdue(&tx, &now)?,
        Action::Remove { id } => tasks::remove(&tx, &id)?,
        Action::Launch { id } => {
            extra = Some(("assetId", evidence::launch(&tx, &find(&tx, &id)?, &now)?));
        }
        Action::Focus { id, occurrence, seconds } => {
            open_occurrence(&tx, &id, occurrence)?;
            tasks::add_focus(&tx, &id, seconds, &now)?;
        }
        Action::AddList { name, color } => {
            let id = lists::add(&tx, &name, &color, &now)?;
            extra = Some(("createdId", json!(id)));
        }
        Action::UpdateList { id, name, color } => lists::update(&tx, &id, &name, &color, &now)?,
        Action::RemoveList { id } => lists::remove(&tx, &id, &now)?,
    }
    evidence::reconcile(&tx, &now)?;
    let mut result = snapshot(&tx, &now)?;
    if let Some((key, value)) = extra {
        result[key] = value;
    }
    tx.commit()?;
    Ok(result)
}

fn snapshot(conn: &Connection, now: &DateTime<Utc>) -> DbResult<Value> {
    let today = local_day(now);
    let first_closed_day = day_text(date(&today)? - Duration::days(CLOSED_DAYS - 1));
    let (since, _) = crate::local_day::day_bounds(&first_closed_day)?;
    let mut tasks = select_tasks(
        conn,
        "t.status = 'open' OR julianday(t.closed_at) >= julianday(?1)
         OR t.parent_id IN (SELECT id FROM checklist_tasks WHERE status = 'open')",
        [&since],
    )?;
    tasks.retain(|task| !task.expired(&today));
    Ok(json!({"today": today, "lists": lists::all(conn)?, "tasks": views(conn, &tasks)?}))
}

/// Tasks planned in these days, undated ones finished in them, and repeating
/// ones that may still reach them, beside the practice that was really done.
fn range_view(conn: &Connection, from: &str, to: &str) -> DbResult<Value> {
    if !(0..RANGE_DAYS).contains(&(date(to)? - date(from)?).num_days()) {
        return Err(rejected("日期范围无效"));
    }
    let (start, _) = crate::local_day::day_bounds(from)?;
    let (_, end) = crate::local_day::day_bounds(to)?;
    let tasks = select_tasks(
        conn,
        "t.due_date BETWEEN ?1 AND ?2
         OR (t.repeat_days IS NOT NULL AND t.status = 'open' AND t.due_date < ?1)
         OR (t.due_date IS NULL AND t.status = 'done' AND julianday(t.closed_at) >= julianday(?3)
            AND julianday(t.closed_at) < julianday(?4))",
        params![from, to, start, end],
    )?;
    Ok(json!({"from": from, "to": to, "tasks": views(conn, &tasks)?,
        "sessions": sessions::overlapping(conn, &start, &end)?}))
}

fn views(conn: &Connection, tasks: &[Task]) -> DbResult<Vec<Value>> {
    let receipts = evidence::receipts(conn, tasks)?;
    Ok(tasks
        .iter()
        .map(|task| task.view(receipts.get(&task.id)))
        .collect())
}

#[cfg(test)]
include!("../../../../developer/tests/rust/checklist.rs");

#[cfg(test)]
include!("../../../../developer/tests/rust/checklist_schedule.rs");
