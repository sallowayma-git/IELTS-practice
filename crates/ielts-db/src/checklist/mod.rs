//! The checklist: every task the learner, the daily rules or Nina put down.
//!
//! A task's list is its category. `armed_at` says from when a submission may
//! complete it (NULL: only by hand); `receipt_id` names the submission that did.
//! Scores are read from that submission, never copied, so a deleted attempt
//! leaves the task done but without a score, and proves nothing to the weekly
//! report.

mod evidence;
mod lists;
mod suggest;
mod tasks;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

use crate::weekly_report::skills::next_week_plan::skill_label;
use crate::{DbError, DbResult};

pub use evidence::weekly_checks;
pub use tasks::{NewTask, Origin};

const INBOX: &str = "inbox";
/// Closed tasks stay in the snapshot for this many local days.
const CLOSED_DAYS: i64 = 7;
/// How many tasks Nina reads at once.
const AGENDA_LIMIT: usize = 40;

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
    /// What one day held. Writes nothing but automatic check-ins.
    Day { day: String },
    Add { task: NewTask },
    Update { id: String, patch: TaskPatch },
    Complete { id: String },
    Abandon { id: String },
    Reopen { id: String },
    SkipCycle { id: String },
    PostponeOverdue,
    Remove { id: String },
    Launch { id: String },
    Focus { id: String, seconds: u32 },
    AddList { name: String, color: String },
    UpdateList { id: String, name: String, color: String },
    RemoveList { id: String },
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
    pub repeat: Option<Option<Repeat>>,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekdays,
    Weekly,
}

impl Repeat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
            Self::Weekly => "weekly",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        [Self::Daily, Self::Weekdays, Self::Weekly]
            .into_iter()
            .find(|rule| rule.as_str() == raw)
    }

    /// The first date after `due` on this rule that also lies after `today`.
    fn next(self, due: NaiveDate, today: NaiveDate) -> NaiveDate {
        let step = Duration::days(if self == Self::Weekly { 7 } else { 1 });
        let mut date = due + step;
        while date <= today || (self == Self::Weekdays && is_weekend(date)) {
            date += step;
        }
        date
    }
}

fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

#[derive(Clone)]
struct Task {
    id: String,
    list_id: String,
    parent_id: Option<String>,
    title: String,
    note: String,
    due_date: Option<String>,
    repeat: Option<Repeat>,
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
}

const TASK_COLUMNS: &str = "id,list_id,parent_id,title,note,due_date,repeat_rule,priority,pinned,\
    estimated_minutes,origin,skill_probe,why_text,status,closed_at,armed_at,receipt_id,focus_seconds,created_at";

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
            repeat: repeat.as_deref().and_then(Repeat::parse),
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
            "title": self.display_title(), "note": self.note, "dueDate": self.due_date,
            "repeat": self.repeat.map(Repeat::as_str), "priority": self.priority, "pinned": self.pinned,
            "minutes": self.minutes, "origin": self.origin.as_str(), "skill": self.skill(), "why": self.why,
            "status": self.status, "closedAt": self.closed_at, "autoCheck": self.armed_at.is_some(),
            "automatic": self.receipt_id.is_some(), "receipt": receipt, "focusSeconds": self.focus_seconds,
            "createdAt": self.created_at,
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
        &format!("SELECT {TASK_COLUMNS} FROM checklist_tasks WHERE id = ?1"),
        [id],
        Task::from_row,
    )
    .optional()?
    .ok_or_else(invalid)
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
        Action::Day { day } => {
            evidence::reconcile(&tx, &now)?;
            let result = day_view(&tx, &day)?;
            tx.commit()?;
            return Ok(result);
        }
        Action::Add { task } => {
            let id = tasks::add(&tx, task, Origin::User, &now)?;
            extra = Some(("createdId", json!(id)));
        }
        Action::Update { id, patch } => tasks::update(&tx, &id, patch, &now)?,
        Action::Complete { id } => {
            tasks::complete(&tx, &find(&tx, &id)?, &now, None)?;
        }
        Action::Abandon { id } => tasks::abandon(&tx, &id, &now)?,
        Action::Reopen { id } => tasks::reopen(&tx, &id, &now)?,
        Action::SkipCycle { id } => tasks::skip_cycle(&tx, &id, &now)?,
        Action::PostponeOverdue => tasks::postpone_overdue(&tx, &now)?,
        Action::Remove { id } => tasks::remove(&tx, &id)?,
        Action::Launch { id } => {
            extra = Some(("assetId", evidence::launch(&tx, &find(&tx, &id)?, &now)?));
        }
        Action::Focus { id, seconds } => tasks::add_focus(&tx, &id, seconds, &now)?,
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

/// Put a task on the list for Nina. Returns its id.
pub fn add_for_nina(conn: &Connection, task: NewTask) -> DbResult<String> {
    tasks::add(conn, task, Origin::Nina, &Utc::now())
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

fn day_view(conn: &Connection, day: &str) -> DbResult<Value> {
    date(day)?;
    let (start, end) = crate::local_day::day_bounds(day)?;
    let tasks = select_tasks(
        conn,
        "(t.status = 'done' AND julianday(t.closed_at) >= julianday(?1)
            AND julianday(t.closed_at) < julianday(?2))
         OR (t.status <> 'done' AND t.due_date = ?3)",
        params![start, end, day],
    )?;
    Ok(json!({"day": day, "lists": lists::all(conn)?, "tasks": views(conn, &tasks)?}))
}

fn views(conn: &Connection, tasks: &[Task]) -> DbResult<Vec<Value>> {
    let receipts = evidence::receipts(conn, tasks)?;
    Ok(tasks
        .iter()
        .map(|task| task.view(receipts.get(&task.id)))
        .collect())
}

/// Nina's read of the plan: overdue, the coming week, undated, and what was
/// finished today. Read-only.
pub fn agenda(conn: &Connection) -> DbResult<Value> {
    let today = local_day(&Utc::now());
    let until = day_text(date(&today)? + Duration::days(6));
    let (start, _) = crate::local_day::day_bounds(&today)?;
    let names = lists::names(conn)?;
    let mut tasks = select_tasks(
        conn,
        "(t.status = 'open' AND (t.due_date IS NULL OR t.due_date <= ?1))
         OR (t.status = 'done' AND julianday(t.closed_at) >= julianday(?2))",
        params![until, start],
    )?;
    tasks.retain(|task| !task.expired(&today));
    // Dated work first: the cut must not hide what is due.
    tasks.sort_by_key(|task| (task.due_date.is_none(), task.due_date.clone()));
    let rows: Vec<Value> = tasks
        .iter()
        .take(AGENDA_LIMIT)
        .map(|task| {
            json!({"title": task.display_title(), "list": names.get(&task.list_id),
                "dueDate": task.due_date, "minutes": task.minutes, "done": !task.is_open(), "why": task.why})
        })
        .collect();
    let omitted = tasks.len() - rows.len();
    Ok(json!({"today": today, "tasks": rows, "omitted": omitted}))
}

#[cfg(test)]
include!("../../../../developer/tests/rust/checklist.rs");
