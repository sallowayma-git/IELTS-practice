//! Nina's view of the checklist: the plan, the practice really done, and the
//! hours still free, computed here so the model never has to.
use std::collections::HashMap;

use chrono::{Local, Timelike};

use super::*;

/// How many tasks and practice sessions she reads at once.
const AGENDA_LIMIT: usize = 30;
const SESSION_LIMIT: usize = 20;
/// The tool channel cuts anything above 8 KiB without regard for its content.
const PLAN_BYTES: usize = 7_600;
/// The longest range she may ask for, in days.
const PLAN_DAYS: i64 = 14;
const DAY: u32 = 24 * 60;
/// How long a task without an estimate is drawn on the calendar.
const DEFAULT_LENGTH: u32 = 30;
/// Free time is looked for between these minutes of the day.
const FREE_FROM: u32 = 7 * 60;
const FREE_UNTIL: u32 = 23 * 60;
const MIN_FREE: u32 = 30;
const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

/// The learner's local day and minute of the day.
pub(super) struct Clock {
    pub day: String,
    pub minute: u32,
}

impl Clock {
    pub(super) fn at(now: &DateTime<Utc>) -> Self {
        let local = now.with_timezone(&Local);
        Self {
            day: day_text(local.date_naive()),
            minute: local.hour() * 60 + local.minute(),
        }
    }
}

pub(super) fn clock_text(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn weekday_name(day: NaiveDate) -> &'static str {
    WEEKDAYS[day.weekday().num_days_from_monday() as usize]
}

/// The minutes of its day a timed task takes.
pub(super) fn span(task: &Task) -> Option<(u32, u32)> {
    let start = task.start_minute?;
    Some((start, (start + task.minutes.unwrap_or(DEFAULT_LENGTH)).min(DAY)))
}

/// Whether the task is on `day`, counting the days a repeat reaches.
pub(super) fn occurs_on(task: &Task, day: &str) -> bool {
    let Some(due) = task.due_date.as_deref() else {
        return false;
    };
    if due == day {
        return true;
    }
    let (Some(rule), Ok(on)) = (task.repeat, date(day)) else {
        return false;
    };
    due < day && task.repeat_until.as_deref().is_none_or(|until| until >= day) && rule.includes(on)
}

fn drop_nulls(mut row: Value) -> Value {
    if let Some(fields) = row.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
    }
    row
}

/// A task as the model reads it.
pub(super) fn plan_row(task: &Task, lists: &HashMap<String, String>) -> Value {
    let time = span(task);
    drop_nulls(json!({
        "id": task.id, "title": task.display_title(), "list": lists.get(&task.list_id),
        "date": task.due_date, "start": time.map(|(start, _)| clock_text(start)),
        "end": time.map(|(_, end)| clock_text(end)), "minutes": task.minutes,
        "status": task.status, "repeat": task.repeat.map(Repeat::text),
    }))
}

/// Free stretches of at least `MIN_FREE` minutes from `floor` to `FREE_UNTIL`.
pub(super) fn free_slots(mut busy: Vec<(u32, u32)>, floor: u32) -> Vec<(u32, u32)> {
    busy.sort_unstable();
    let mut free = Vec::new();
    let mut at = floor;
    for (start, end) in busy {
        let gap_end = start.min(FREE_UNTIL);
        if gap_end.saturating_sub(at) >= MIN_FREE {
            free.push((at, gap_end));
        }
        at = at.max(end);
    }
    if FREE_UNTIL.saturating_sub(at) >= MIN_FREE {
        free.push((at, FREE_UNTIL));
    }
    free
}

/// A practice session on the learner's local clock.
struct Session {
    day: String,
    start: Option<u32>,
    end: u32,
    title: String,
    score: Option<String>,
}

impl Session {
    fn read(raw: &Value) -> Option<Self> {
        let end = instant(raw["end"].as_str()?).ok()?.with_timezone(&Local);
        let start = raw["start"].as_str().and_then(|at| instant(at).ok()).map(|at| at.with_timezone(&Local));
        let same_day = |at: &DateTime<Local>| at.date_naive() == end.date_naive();
        let (title, score) = match raw["words"].as_object() {
            Some(words) => (
                format!("单词练习 {} 个", words["count"]),
                Some(format!("{}/{}", words["correct"], words["count"])),
            ),
            None => (
                raw["record"]["title"].as_str()?.to_owned(),
                (raw["record"]["scoreEstimate"] != true && raw["record"]["scoreValue"].is_number())
                    .then(|| raw["record"]["scoreDisplay"].as_str().map(str::to_owned))
                    .flatten(),
            ),
        };
        Some(Self {
            day: day_text(end.date_naive()),
            start: start.map(|at| if same_day(&at) { at.hour() * 60 + at.minute() } else { 0 }),
            end: end.hour() * 60 + end.minute(),
            title,
            score,
        })
    }

    fn view(&self) -> Value {
        drop_nulls(json!({
            "date": self.day, "start": self.start.map(clock_text), "end": clock_text(self.end),
            "title": self.title, "score": self.score,
        }))
    }
}

fn free_on(day: NaiveDate, tasks: &[Task], sessions: &[Session], clock: &Clock) -> Value {
    let text = day_text(day);
    // Today is free only from the next five minutes on.
    let floor = if text == clock.day { FREE_FROM.max(clock.minute.div_ceil(5) * 5) } else { FREE_FROM };
    let timed = tasks.iter().filter(|task| task.is_open() && occurs_on(task, &text)).filter_map(span);
    let done = sessions.iter().filter(|session| session.day == text).filter_map(|session| Some((session.start?, session.end)));
    let slots: Vec<String> = free_slots(timed.chain(done).collect(), floor)
        .into_iter()
        .map(|(from, to)| format!("{}-{}", clock_text(from), clock_text(to)))
        .collect();
    json!({"date": text, "weekday": weekday_name(day), "free": slots})
}

/// The tasks around `[from, to]`, the practice done in it and the free time
/// left in each day from today on. Read-only. Without a range: today and six
/// days more.
pub fn agenda(conn: &Connection, from: Option<&str>, to: Option<&str>, now: &DateTime<Utc>) -> DbResult<Value> {
    let clock = Clock::at(now);
    let from = from.unwrap_or(&clock.day);
    let first = date(from)?;
    let last = to.map_or_else(|| Ok(first + Duration::days(6)), date)?;
    if !(0..PLAN_DAYS).contains(&(last - first).num_days()) {
        return Err(rejected("日期范围需为 1 到 14 天，格式 YYYY-MM-DD"));
    }
    let to = day_text(last);
    let (today_start, _) = crate::local_day::day_bounds(&clock.day)?;
    let mut tasks = select_tasks(
        conn,
        "(t.status = 'open' AND (t.due_date IS NULL OR t.due_date <= ?1))
         OR (t.status = 'done' AND (t.due_date BETWEEN ?2 AND ?1 OR julianday(t.closed_at) >= julianday(?3)))",
        params![to, from, today_start],
    )?;
    tasks.retain(|task| !task.expired(&clock.day));
    // What the cut may hide last: the asked days, then overdue work, then undated.
    let rank = |task: &Task| task.due_date.as_deref().map_or(2, |due| i32::from(due < from));
    tasks.sort_by_key(|task| (rank(task), task.due_date.clone(), task.start_minute));
    let (start, _) = crate::local_day::day_bounds(from)?;
    let (_, end) = crate::local_day::day_bounds(&to)?;
    let sessions: Vec<Session> = sessions::between(conn, &start, &end)?.iter().filter_map(Session::read).collect();
    let free: Vec<Value> = (0..=(last - first).num_days())
        .map(|offset| first + Duration::days(offset))
        .filter(|day| day_text(*day) >= clock.day)
        .map(|day| free_on(day, &tasks, &sessions, &clock))
        .collect();
    let names = lists::names(conn)?;
    let mut rows: Vec<Value> = tasks.iter().take(AGENDA_LIMIT).map(|task| plan_row(task, &names)).collect();
    let mut shown: Vec<Value> = sessions.iter().rev().take(SESSION_LIMIT).rev().map(Session::view).collect();
    let weekday = weekday_name(now.with_timezone(&Local).date_naive());
    loop {
        let left_out = |all: usize, kept: usize| (all > kept).then(|| all - kept);
        let plan = drop_nulls(json!({
            "today": clock.day, "weekday": weekday, "time": clock_text(clock.minute),
            "from": from, "to": to, "tasks": rows, "omittedTasks": left_out(tasks.len(), rows.len()),
            "sessions": shown, "omittedSessions": left_out(sessions.len(), shown.len()), "free": free,
        }));
        if plan.to_string().len() <= PLAN_BYTES || rows.len() + shown.len() == 0 {
            return Ok(plan);
        }
        // The oldest practice goes first, then the tasks ranked last.
        if shown.is_empty() {
            rows.pop();
        } else {
            shown.remove(0);
        }
    }
}
