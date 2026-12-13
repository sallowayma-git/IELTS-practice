//! What Nina may do to the schedule, and how the learner takes it back.
use std::collections::{HashMap, HashSet};

use ielts_domain::companion::ScheduleEdit;
use serde_json::Map;

use super::nina::{clock_text, occurs_on, plan_row, span, Clock};
use super::*;

/// How many items one answer may add or change, across all its calls and retries.
pub const EDITS_PER_TURN: usize = 8;
/// The task fields a change may touch and an undo puts back.
const CHANGED: [&str; 6] = ["title", "dueDate", "startMinute", "minutes", "repeat", "repeatUntil"];
/// The task fields an undo compares before it removes an added task.
const ADDED: [&str; 13] = [
    "title", "note", "listId", "parentId", "dueDate", "startMinute", "minutes", "repeat", "priority", "pinned", "focusSeconds", "status", "autoCheck",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddItem {
    title: String,
    list: String,
    date: Option<String>,
    start: Option<String>,
    minutes: Option<u32>,
    #[serde(default)]
    auto_check: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChangeItem {
    id: String,
    title: Option<String>,
    date: Option<String>,
    #[serde(default, deserialize_with = "present")]
    start: Option<Option<String>>,
    minutes: Option<u32>,
    #[serde(default)]
    abandon: bool,
}

impl ChangeItem {
    fn changes_anything(&self) -> bool {
        self.title.is_some() || self.date.is_some() || self.start.is_some() || self.minutes.is_some()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(default)]
    add: Vec<AddItem>,
    #[serde(default)]
    change: Vec<ChangeItem>,
}

pub struct Edited {
    pub edits: Vec<ScheduleEdit>,
    /// What the model reads back.
    pub reply: Value,
}

fn prefix(label: String) -> impl Fn(DbError) -> DbError {
    move |error| match error {
        DbError::Validation(message) => DbError::Validation(format!("{label}：{message}")),
        other => other,
    }
}

/// Add and change tasks as the learner asked this turn, all or none. `used`
/// is how many edits the turn has made already. Nothing may land in the past,
/// only open tasks change, nothing is deleted; overlaps are written and listed.
/// The caller owns the transaction.
pub fn edit_schedule(conn: &Connection, request: &Value, used: usize, now: &DateTime<Utc>) -> DbResult<Edited> {
    let request: Request = serde_json::from_value(request.clone()).map_err(|error| {
        rejected(&format!("参数格式无效（add 需要 title 和 list；change 需要 id）：{error}"))
    })?;
    let wanted = request.add.len() + request.change.len();
    if wanted == 0 || used + wanted > EDITS_PER_TURN {
        return Err(rejected(&format!("一轮合计最多 {EDITS_PER_TURN} 项，本轮已用 {used} 项，这次 {wanted} 项")));
    }
    let clock = Clock::at(now);
    let lists = lists::names(conn)?;
    let mut touched = Vec::new();
    let mut edits = Vec::new();
    for (index, item) in request.add.into_iter().enumerate() {
        let (id, edit) = add_one(conn, &lists, item, &clock, now).map_err(prefix(format!("add 第 {} 项", index + 1)))?;
        touched.push((id, edit.as_ref().map_or("existing", |edit| edit_kind(edit))));
        edits.extend(edit);
    }
    let mut seen = HashSet::new();
    for (index, item) in request.change.into_iter().enumerate() {
        let label = prefix(format!("change 第 {} 项", index + 1));
        if !seen.insert(item.id.clone()) {
            return Err(label(rejected("同一个任务一次只能改一处")));
        }
        let edit = change_one(conn, item, &clock, now).map_err(label)?;
        touched.push((edit.task_id.clone(), edit_kind(&edit)));
        edits.push(edit);
    }
    let conflicts = conflicts(conn, &edits, &lists)?;
    let done = touched
        .into_iter()
        .map(|(id, kind)| {
            let mut row = plan_row(&find(conn, &id)?, &lists);
            row["kind"] = json!(kind);
            Ok(row)
        })
        .collect::<DbResult<Vec<_>>>()?;
    let remaining = EDITS_PER_TURN - used - edits.len();
    Ok(Edited { reply: json!({"done": done, "conflicts": conflicts, "remaining": remaining}), edits })
}

fn edit_kind(edit: &ScheduleEdit) -> &'static str {
    match edit.kind.as_str() {
        "added" => "added",
        "abandoned" => "abandoned",
        _ => "changed",
    }
}

/// "14:00" as the minute of the day.
fn parse_clock(raw: &str) -> DbResult<u32> {
    raw.split_once(':')
        .and_then(|(hour, minute)| Some((hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?)))
        .filter(|(hour, minute)| *hour < 24 && *minute < 60 && raw.len() <= 5)
        .map(|(hour, minute)| hour * 60 + minute)
        .ok_or_else(|| rejected("start 需为 HH:MM，例如 14:00"))
}

fn check_future(clock: &Clock, day: Option<&str>, start: Option<u32>) -> DbResult<()> {
    let Some(day) = day else { return Ok(()) };
    date(day).map_err(|_| rejected("date 需为 YYYY-MM-DD，例如 2026-12-14"))?;
    if day < clock.day.as_str() {
        return Err(rejected(&format!("日期不能早于今天（{}）", clock.day)));
    }
    if day == clock.day && start.is_some_and(|start| start < clock.minute) {
        return Err(rejected(&format!("开始时间已过（现在 {}），请选更晚的时间", clock_text(clock.minute))));
    }
    Ok(())
}

/// The model names a list the way the learner sees it, or by its id. Of two
/// lists with one name the built-in one is meant.
fn find_list(names: &HashMap<String, String>, wanted: &str) -> DbResult<String> {
    let wanted = wanted.trim();
    let found = names.iter().filter(|(id, name)| *id == wanted || *name == wanted);
    let first = found.min_by_key(|(id, _)| (*id != wanted, id.starts_with("list-"), id.as_str()));
    first.map(|(id, _)| id.clone()).ok_or_else(|| {
        let mut all: Vec<_> = names.values().map(String::as_str).collect();
        all.sort_unstable();
        rejected(&format!("没有「{wanted}」这个清单，可选：{}", all.join("、")))
    })
}

fn pick(view: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().map(|key| ((*key).to_owned(), view[*key].clone())).collect())
}

/// The new task, or the open one Nina already made the same way, so a retried
/// call does not plan the same work twice.
fn add_one(
    conn: &Connection,
    lists: &HashMap<String, String>,
    item: AddItem,
    clock: &Clock,
    now: &DateTime<Utc>,
) -> DbResult<(String, Option<ScheduleEdit>)> {
    let list_id = find_list(lists, &item.list)?;
    let start = item.start.as_deref().map(parse_clock).transpose()?;
    let day = item.date.or_else(|| start.map(|_| clock.day.clone()));
    check_future(clock, day.as_deref(), start)?;
    let same = select_tasks(
        conn,
        "t.status = 'open' AND t.origin = 'nina' AND t.title = ?1 AND t.list_id = ?2 AND t.due_date IS ?3 AND t.start_minute IS ?4",
        params![item.title.trim(), list_id, day, start],
    )?;
    if let Some(task) = same.first() {
        return Ok((task.id.clone(), None));
    }
    let new = NewTask {
        title: item.title,
        list_id: Some(list_id),
        due_date: day,
        start_minute: start,
        minutes: item.minutes,
        auto_check: item.auto_check,
        ..NewTask::default()
    };
    let id = tasks::add(conn, new, Origin::Nina, now)?;
    let view = find(conn, &id)?.view(None);
    let edit = ScheduleEdit {
        task_id: id.clone(),
        kind: "added".into(),
        title: view["title"].as_str().unwrap_or_default().into(),
        before: json!({}),
        after: pick(&view, &ADDED),
        undo: None,
    };
    Ok((id, Some(edit)))
}

/// "Every Sunday" moved to a Monday becomes every Monday, as in the checklist.
fn move_to(task: &Task, day: &str, patch: &mut TaskPatch) -> DbResult<()> {
    let on = date(day).map_err(|_| rejected("date 需为 YYYY-MM-DD，例如 2026-12-14"))?;
    let repeat = task.repeat.map(|rule| if rule.0.count_ones() == 1 { Repeat::on(on) } else { rule });
    patch.due_date = Some(Some(day.into()));
    patch.repeat = Some(repeat);
    patch.repeat_until = Some(repeat.and(task.repeat_until.clone()).filter(|until| until.as_str() >= day));
    Ok(())
}

fn patch_for(task: &Task, item: ChangeItem, clock: &Clock) -> DbResult<TaskPatch> {
    let start = item.start.as_ref().map(|raw| raw.as_deref().map(parse_clock).transpose()).transpose()?;
    let mut patch = TaskPatch {
        title: item.title,
        minutes: item.minutes.map(Some),
        start_minute: start,
        ..TaskPatch::default()
    };
    if let Some(day) = &item.date {
        move_to(task, day, &mut patch)?;
    }
    if item.date.is_some() || start.is_some() {
        let day = item.date.as_deref().or(task.due_date.as_deref());
        let day = day.or_else(|| start.flatten().map(|_| clock.day.as_str()));
        check_future(clock, day, start.unwrap_or(task.start_minute))?;
    }
    Ok(patch)
}

fn change_one(conn: &Connection, item: ChangeItem, clock: &Clock, now: &DateTime<Utc>) -> DbResult<ScheduleEdit> {
    let task = select_tasks(conn, "t.id = ?1", [&item.id])?
        .pop()
        .ok_or_else(|| rejected(&format!("没有任务 {}，请用 get_study_plan 查看 id", item.id)))?;
    if !task.is_open() {
        return Err(rejected(&format!("「{}」已完成或已放弃，只能修改未完成的任务", task.display_title())));
    }
    if item.title.is_some() && task.origin == Origin::Rule {
        // A new title would drop the evidence the suggestion stands on.
        return Err(rejected(&format!("「{}」是练习证据给出的建议，不能改名，可以改时间或另加一个任务", task.display_title())));
    }
    let (kind, keys) = if item.abandon {
        if item.changes_anything() {
            return Err(rejected("abandon 不能和其他修改同时使用"));
        }
        tasks::abandon(conn, &task.id, now)?;
        ("abandoned", &["status"][..])
    } else if item.changes_anything() {
        tasks::update(conn, &task.id, patch_for(&task, item, clock)?, now)?;
        ("changed", &CHANGED[..])
    } else {
        return Err(rejected("没有要修改的内容：需要 title、date、start、minutes 或 abandon"));
    };
    let (before, after) = (task.view(None), find(conn, &task.id)?.view(None));
    let (mut was, mut now_is) = (Map::new(), Map::new());
    for key in keys.iter().filter(|key| before[**key] != after[**key]) {
        was.insert((*key).into(), before[*key].clone());
        now_is.insert((*key).into(), after[*key].clone());
    }
    if now_is.is_empty() {
        return Err(rejected(&format!("「{}」已经是这个状态，不需要修改", task.display_title())));
    }
    // The day goes along even when it stays: the card names it, and a task the
    // learner has moved to another day is theirs.
    if kind == "changed" {
        was.insert("dueDate".into(), before["dueDate"].clone());
        now_is.insert("dueDate".into(), after["dueDate"].clone());
    }
    Ok(ScheduleEdit {
        task_id: task.id,
        kind: kind.into(),
        title: after["title"].as_str().unwrap_or_default().into(),
        before: Value::Object(was),
        after: Value::Object(now_is),
        undo: None,
    })
}

/// Timed open tasks that overlap a task this call placed.
fn conflicts(conn: &Connection, edits: &[ScheduleEdit], lists: &HashMap<String, String>) -> DbResult<Vec<Value>> {
    let timed = select_tasks(conn, "t.status = 'open' AND t.start_minute IS NOT NULL AND t.due_date IS NOT NULL", [])?;
    let mut pairs = HashSet::new();
    let mut found = Vec::new();
    for task in timed.iter().filter(|task| edits.iter().any(|edit| edit.kind != "abandoned" && edit.task_id == task.id)) {
        let (Some((start, end)), Some(day)) = (span(task), task.due_date.as_deref()) else { continue };
        for other in timed.iter().filter(|other| other.id != task.id && occurs_on(other, day)) {
            let Some((from, to)) = span(other).filter(|(from, to)| *from < end && start < *to) else { continue };
            let pair = if task.id < other.id { (&task.id, &other.id) } else { (&other.id, &task.id) };
            if pairs.insert(pair) {
                found.push(json!({"task": task.display_title(), "with": other.display_title(), "date": day,
                    "time": format!("{}-{}", clock_text(from), clock_text(to)), "withList": lists.get(&other.list_id)}));
            }
        }
    }
    Ok(found)
}

/// Whether every field `after` names still has that value.
fn unchanged(view: &Value, after: &Value) -> bool {
    after.as_object().is_some_and(|fields| fields.iter().all(|(key, value)| view[key] == *value))
}

fn reopen_with_children(conn: &Connection, task: &Task, now: &DateTime<Utc>) -> DbResult<()> {
    let children = select_tasks(conn, "t.parent_id = ?1 AND t.status = 'abandoned' AND t.closed_at IS ?2", params![task.id, task.closed_at])?;
    children.iter().try_for_each(|child| tasks::reopen(conn, &child.id, now))?;
    tasks::reopen(conn, &task.id, now)
}

fn undo_one(conn: &Connection, edit: &ScheduleEdit, now: &DateTime<Utc>) -> DbResult<bool> {
    let Some(task) = select_tasks(conn, "t.id = ?1", [&edit.task_id])?.pop() else {
        return Ok(false);
    };
    // Subtasks under a new task are the learner's own work as well.
    let built_on = edit.kind == "added" && !select_tasks(conn, "t.parent_id = ?1", [&task.id])?.is_empty();
    // Finished or dropped since: that record is not Nina's to rewrite.
    let closed = edit.kind != "abandoned" && !task.is_open();
    if built_on || closed || !unchanged(&task.view(None), &edit.after) {
        return Ok(false);
    }
    match edit.kind.as_str() {
        "added" => tasks::remove(conn, &task.id)?,
        "abandoned" => reopen_with_children(conn, &task, now)?,
        _ => {
            let patch = serde_json::from_value(edit.before.clone()).map_err(|_| invalid())?;
            tasks::update(conn, &task.id, patch, now)?;
        }
    }
    Ok(true)
}

/// Put back what `edits` changed, newest first, task by task and only where
/// the task still has the values the edit left. Whatever the learner changed
/// since stays. Returns "undone" or "skipped" for each edit. The caller owns
/// the transaction.
pub fn undo_edits(conn: &Connection, edits: &[ScheduleEdit], now: &DateTime<Utc>) -> DbResult<Vec<&'static str>> {
    let mut outcomes = vec!["skipped"; edits.len()];
    for (index, edit) in edits.iter().enumerate().rev() {
        if undo_one(conn, edit, now)? {
            outcomes[index] = "undone";
        }
    }
    Ok(outcomes)
}
