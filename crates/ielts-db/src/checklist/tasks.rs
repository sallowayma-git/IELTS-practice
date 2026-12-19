//! Every write to a task.
use super::*;

const MAX_OPEN: usize = 500;
const DAY_MINUTES: u32 = 24 * 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    User,
    Rule,
    Nina,
}

impl Origin {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Rule => "rule",
            Self::Nina => "nina",
        }
    }

    pub(super) fn parse(raw: &str) -> Self {
        match raw {
            "rule" => Self::Rule,
            "nina" => Self::Nina,
            _ => Self::User,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NewTask {
    pub title: String,
    pub list_id: Option<String>,
    pub parent_id: Option<String>,
    pub due_date: Option<String>,
    pub start_minute: Option<u32>,
    pub repeat: Option<Repeat>,
    pub repeat_until: Option<String>,
    pub priority: u8,
    pub minutes: Option<u32>,
    /// Let a later submission in this category complete the task.
    pub auto_check: bool,
    #[serde(skip)]
    pub(super) probe: Option<Value>,
    #[serde(skip)]
    pub(super) why: Option<String>,
}

pub(super) fn require_one(changed: usize) -> DbResult<()> {
    if changed == 1 {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn check_title(raw: &str) -> DbResult<&str> {
    let title = raw.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(rejected("任务名称需为 1 到 200 个字"));
    }
    Ok(title)
}

fn check_numbers(priority: u8, minutes: Option<u32>) -> DbResult<()> {
    if priority > 3 || minutes.is_some_and(|value| !(1..=600).contains(&value)) {
        return Err(rejected("优先级或预计时间无效"));
    }
    Ok(())
}

/// A task that may hold subtasks: open, and not a subtask itself.
fn open_parent(conn: &Connection, id: &str) -> DbResult<Task> {
    let task = find(conn, id)?;
    if task.parent_id.is_some() || !task.is_open() {
        return Err(rejected("子任务只能挂在未完成的主任务下"));
    }
    Ok(task)
}

/// Expired suggestions remain visible on their original calendar day only.
pub(super) fn available_slots(conn: &Connection, today: &str) -> DbResult<usize> {
    let open = conn.query_row(
        "SELECT count(*) FROM checklist_tasks WHERE status='open'
         AND (origin<>'rule' OR due_date IS NULL OR due_date>=?1)",
        [today],
        |row| row.get(0),
    )?;
    Ok(MAX_OPEN.saturating_sub(open))
}

pub(super) fn add(
    conn: &Connection,
    new: NewTask,
    origin: Origin,
    now: &DateTime<Utc>,
) -> DbResult<String> {
    // Only a suggestion may go untitled: it shows its skill label.
    let title = if new.probe.is_some() {
        ""
    } else {
        check_title(&new.title)?
    };
    check_numbers(new.priority, new.minutes)?;
    if let Some(due) = &new.due_date {
        date(due)?;
    }
    let list_id = match &new.parent_id {
        Some(id) => open_parent(conn, id)?.list_id,
        None => new.list_id.unwrap_or_else(|| INBOX.into()),
    };
    lists::require(conn, &list_id)?;
    if available_slots(conn, &local_day(now))? == 0 {
        return Err(rejected("未完成的任务太多了，请先清理一些"));
    }
    let id = format!("task-{}", uuid::Uuid::new_v4());
    let stamp = now.to_rfc3339();
    conn.execute(
        "INSERT INTO checklist_tasks (id, list_id, parent_id, title, due_date, priority, estimated_minutes,
            origin, skill_probe, why_text, armed_at, created_at, updated_at, position)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, COALESCE(max(position), 0) + 1
         FROM checklist_tasks",
        params![
            id,
            list_id,
            new.parent_id,
            title,
            new.due_date,
            new.priority,
            new.minutes,
            origin.as_str(),
            new.probe.map(|probe| probe.to_string()),
            new.why,
            new.auto_check.then_some(&stamp),
            stamp
        ],
    )?;
    if new.repeat.is_some() || new.start_minute.is_some() {
        let patch = TaskPatch {
            start_minute: Some(new.start_minute),
            repeat: Some(new.repeat),
            repeat_until: Some(new.repeat_until),
            ..TaskPatch::default()
        };
        update(conn, &id, patch, now)?;
    }
    Ok(id)
}

pub(super) fn update(
    conn: &Connection,
    id: &str,
    patch: TaskPatch,
    now: &DateTime<Utc>,
) -> DbResult<()> {
    let before = find(conn, id)?;
    let mut task = before.clone();
    set_text(&mut task, patch.title, patch.note)?;
    set_place(conn, &mut task, patch.list_id, patch.parent_id)?;
    set_schedule(&mut task, patch.due_date, patch.repeat, now)?;
    set_repeat_end(&mut task, patch.repeat_until)?;
    task.priority = patch.priority.unwrap_or(task.priority);
    task.pinned = patch.pinned.unwrap_or(task.pinned);
    task.minutes = patch.minutes.unwrap_or(task.minutes);
    check_numbers(task.priority, task.minutes)?;
    set_start(&mut task, patch.start_minute, now)?;
    let stamp = now.to_rfc3339();
    if let Some(auto_check) = patch.auto_check {
        task.armed_at = auto_check.then(|| task.armed_at.unwrap_or_else(|| stamp.clone()));
    }
    let goal = |task: &Task| (task.display_title(), task.list_id.clone(), task.repeat);
    if goal(&before) != goal(&task) {
        // A changed goal starts a new observation interval, without the rule's hypothesis.
        task.title = task.display_title();
        task.armed_at = task.armed_at.map(|_| stamp.clone());
        if task.origin == Origin::Rule {
            (task.origin, task.probe, task.why) = (Origin::User, None, None);
        }
    }
    conn.execute(
        "UPDATE checklist_tasks SET list_id=?2, parent_id=?3, title=?4, note=?5, due_date=?6, repeat_days=?7,
            priority=?8, pinned=?9, estimated_minutes=?10, origin=?11, skill_probe=?12, why_text=?13,
            armed_at=?14, updated_at=?15, repeat_until=?16, start_minute=?17 WHERE id=?1",
        params![
            id,
            task.list_id,
            task.parent_id,
            task.title,
            task.note,
            task.due_date,
            task.repeat.map(Repeat::text),
            task.priority,
            task.pinned,
            task.minutes,
            task.origin.as_str(),
            task.probe.map(|probe| probe.to_string()),
            task.why,
            task.armed_at,
            stamp,
            task.repeat_until,
            task.start_minute
        ],
    )?;
    conn.execute(
        "UPDATE checklist_tasks SET list_id=?1, updated_at=?2 WHERE parent_id=?3 AND list_id<>?1",
        params![task.list_id, stamp, id],
    )?;
    Ok(())
}

/// Put a task right above or below `anchor`, making room by shifting the rest.
pub(super) fn place(conn: &Connection, id: &str, anchor: &Anchor) -> DbResult<()> {
    if anchor.id == id {
        return Err(invalid());
    }
    let target = find(conn, &anchor.id)?.position + i64::from(anchor.after);
    conn.execute(
        "UPDATE checklist_tasks SET position = position + 1 WHERE position >= ?1",
        [target],
    )?;
    require_one(conn.execute(
        "UPDATE checklist_tasks SET position = ?1 WHERE id = ?2",
        params![target, id],
    )?)
}

fn set_text(task: &mut Task, title: Option<String>, note: Option<String>) -> DbResult<()> {
    if let Some(title) = title {
        let title = check_title(&title)?;
        // Saving the shown label back is not a rename.
        if title != task.display_title() {
            task.title = title.into();
        }
    }
    if let Some(note) = note {
        if note.chars().count() > 10_000 {
            return Err(rejected("描述太长了"));
        }
        task.note = note;
    }
    Ok(())
}

/// A subtask lives in its parent's list: moving it alone detaches it, and
/// attaching a task moves it.
fn set_place(
    conn: &Connection,
    task: &mut Task,
    list_id: Option<String>,
    parent_id: Option<Option<String>>,
) -> DbResult<()> {
    if let Some(list_id) = list_id.filter(|id| *id != task.list_id) {
        lists::require(conn, &list_id)?;
        task.parent_id = None;
        task.list_id = list_id;
    }
    let Some(parent_id) = parent_id else {
        return Ok(());
    };
    if let Some(parent_id) = &parent_id {
        let has_children: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM checklist_tasks WHERE parent_id = ?1)",
            [&task.id],
            |row| row.get(0),
        )?;
        if has_children || *parent_id == task.id {
            return Err(rejected("已有子任务的任务不能再挂到别的任务下"));
        }
        task.list_id = open_parent(conn, parent_id)?.list_id;
        task.repeat = None;
    }
    task.parent_id = parent_id;
    Ok(())
}

fn set_schedule(
    task: &mut Task,
    due_date: Option<Option<String>>,
    repeat: Option<Option<Repeat>>,
    now: &DateTime<Utc>,
) -> DbResult<()> {
    if let Some(due_date) = due_date {
        match &due_date {
            Some(due) => drop(date(due)?),
            None => task.repeat = None,
        }
        task.due_date = due_date;
    }
    let Some(repeat) = repeat else { return Ok(()) };
    if repeat.is_some() && task.parent_id.is_some() {
        return Err(rejected("子任务不能重复"));
    }
    task.repeat = repeat;
    if repeat.is_some() {
        task.due_date.get_or_insert_with(|| local_day(now));
    }
    Ok(())
}

/// A start time needs a day, and the task ends by that day's midnight.
fn set_start(task: &mut Task, start: Option<Option<u32>>, now: &DateTime<Utc>) -> DbResult<()> {
    if let Some(start) = start {
        task.start_minute = start;
        if start.is_some() {
            task.due_date.get_or_insert_with(|| local_day(now));
        }
    }
    if task.due_date.is_none() {
        task.start_minute = None;
    }
    let Some(start) = task.start_minute else { return Ok(()) };
    if start >= DAY_MINUTES || start + task.minutes.unwrap_or(0) > DAY_MINUTES {
        return Err(rejected("任务时间不能超过当天 24:00"));
    }
    Ok(())
}

fn set_repeat_end(task: &mut Task, until: Option<Option<String>>) -> DbResult<()> {
    if let Some(until) = until {
        if let Some(until) = &until {
            date(until)?;
            if task.due_date.as_ref().is_some_and(|due| until < due) {
                return Err(rejected("结束日期不能早于任务日期"));
            }
        }
        task.repeat_until = until;
    }
    if task.repeat.is_none() {
        task.repeat_until = None;
    }
    Ok(())
}

/// Close a task at `at`. A repeating task leaves a closed copy behind and moves
/// on to its next date, which is returned; past its last day it just closes.
pub(super) fn complete(
    conn: &Connection,
    task: &Task,
    at: &DateTime<Utc>,
    receipt: Option<&str>,
) -> DbResult<Option<String>> {
    if !task.is_open() {
        return Err(invalid());
    }
    let stamp = at.to_rfc3339();
    let Some(next) = next_date(task, at)? else {
        conn.execute(
            "UPDATE checklist_tasks SET status='done', closed_at=?1, updated_at=?1, receipt_id=?2 WHERE id=?3",
            params![stamp, receipt, task.id],
        )?;
        conn.execute(
            "UPDATE checklist_tasks SET status='done', closed_at=?1, updated_at=?1
             WHERE parent_id=?2 AND status='open'",
            params![stamp, task.id],
        )?;
        return Ok(None);
    };
    let closed = copy_closed(conn, &task.id, &stamp, "done", receipt, None)?;
    advance(conn, task, &next, &stamp, Some(&closed))?;
    Ok(Some(next))
}

fn copy_closed(
    conn: &Connection,
    id: &str,
    stamp: &str,
    status: &str,
    receipt: Option<&str>,
    parent: Option<&str>,
) -> DbResult<String> {
    // The same scheduled occurrence completed offline on two devices has one identity.
    let due: Option<String> = conn.query_row("SELECT due_date FROM checklist_tasks WHERE id=?1", [id], |row| row.get(0))?;
    let copy = match (parent, due) {
        (None, Some(day)) => format!("task-cycle-{}", crate::device_sync::digest(&(id, day))?),
        (Some(parent), _) => format!("task-cycle-{}", crate::device_sync::digest(&(parent, id))?),
        _ => format!("task-{}", uuid::Uuid::new_v4()),
    };
    conn.execute(
        "INSERT INTO checklist_tasks (id, list_id, parent_id, position, title, note, due_date, start_minute, priority,
            estimated_minutes, origin, skill_probe, why_text, status, closed_at, armed_at, receipt_id, focus_seconds, created_at, updated_at)
         SELECT ?1, list_id, ?5, position, title, note, due_date, start_minute, priority, estimated_minutes, origin,
            skill_probe, why_text, ?6, ?2, armed_at, ?3, focus_seconds, created_at, ?2 FROM checklist_tasks WHERE id = ?4",
        params![copy, stamp, receipt, id, parent, status],
    )?;
    conn.execute("UPDATE sync_focus SET task_id=?1 WHERE task_id=?2", params![copy, id])?;
    Ok(copy)
}

fn next_date(task: &Task, at: &DateTime<Utc>) -> DbResult<Option<String>> {
    let (Some(rule), Some(due)) = (task.repeat, &task.due_date) else {
        return Ok(None);
    };
    let next = day_text(rule.next(date(due)?, date(&local_day(at))?));
    let ended = task.repeat_until.as_ref().is_some_and(|until| next > *until);
    Ok((!ended).then_some(next))
}

/// Move a repeating task to `next` and open its subtasks for the new round.
fn advance(conn: &Connection, task: &Task, next: &str, stamp: &str, closed: Option<&str>) -> DbResult<()> {
    let id = &task.id;
    let linked = select_tasks(conn,
        "t.parent_id=?1 AND (t.receipt_id IS NOT NULL OR (t.focus_seconds>0 AND t.status<>'abandoned'))", [id])?;
    // A skipped round with time already logged needs a home for those segments.
    // Keep it out of completed work. An untouched skip still creates no record.
    let focused = task.focus_seconds > 0 || linked.iter().any(|child| child.focus_seconds > 0);
    let skipped = if closed.is_none() && focused {
        Some(copy_closed(conn, id, stamp, "abandoned", None, None)?)
    } else {
        None
    };
    for child in linked {
        conn.execute("UPDATE checklist_tasks SET receipt_id=NULL WHERE id=?1", [&child.id])?;
        let at = child.closed_at.as_deref().unwrap_or(stamp);
        let status = if child.is_open() && closed.is_none() { "abandoned" } else { "done" };
        copy_closed(conn, &child.id, at, status, child.receipt_id.as_deref(), closed.or(skipped.as_deref()))?;
        conn.execute("UPDATE checklist_tasks SET focus_seconds=0 WHERE id=?1", [&child.id])?;
    }
    conn.execute(
        "UPDATE checklist_tasks SET due_date=?1, updated_at=?2, focus_seconds=0 WHERE id=?3",
        params![next, stamp, id],
    )?;
    // Matching is strictly after armed_at. Midnight itself belongs to the next cycle.
    let (start, _) = crate::local_day::day_bounds(next)?;
    let boundary = instant(&start)? - Duration::nanoseconds(1);
    conn.execute(
        "UPDATE checklist_tasks SET status='open', closed_at=NULL, updated_at=?1,
            armed_at=CASE WHEN julianday(armed_at)<julianday(?3) THEN ?3 ELSE armed_at END
         WHERE parent_id=?2 AND status IN ('open','done')",
        params![stamp, id, boundary.to_rfc3339()],
    )?;
    Ok(())
}

pub(super) fn skip_cycle(conn: &Connection, task: &Task, now: &DateTime<Utc>) -> DbResult<()> {
    let next = next_date(task, now)?.ok_or_else(invalid)?;
    advance(conn, task, &next, &now.to_rfc3339(), None)
}

pub(super) fn abandon(conn: &Connection, id: &str, now: &DateTime<Utc>) -> DbResult<()> {
    let changed = conn.execute(
        "UPDATE checklist_tasks SET status='abandoned', closed_at=?1, updated_at=?1
         WHERE (id=?2 OR parent_id=?2) AND status='open'",
        params![now.to_rfc3339(), id],
    )?;
    if changed == 0 {
        Err(invalid())
    } else {
        Ok(())
    }
}

/// Reopening says the earlier submission did not count, so only later ones may.
pub(super) fn reopen(conn: &Connection, id: &str, now: &DateTime<Utc>) -> DbResult<()> {
    require_one(conn.execute(
        "UPDATE checklist_tasks SET status='open', closed_at=NULL, receipt_id=NULL, updated_at=?1,
            armed_at=CASE WHEN armed_at IS NULL THEN NULL ELSE ?1 END
         WHERE id=?2 AND status<>'open'",
        params![now.to_rfc3339(), id],
    )?)
}

pub(super) fn postpone_overdue(conn: &Connection, now: &DateTime<Utc>) -> DbResult<()> {
    conn.execute(
        "UPDATE checklist_tasks SET due_date=?1, updated_at=?2
         WHERE status='open' AND origin<>'rule' AND due_date<?1",
        params![local_day(now), now.to_rfc3339()],
    )?;
    Ok(())
}

pub(super) fn remove(conn: &Connection, id: &str) -> DbResult<()> {
    crate::safety::with_delete_gate(conn, || {
        require_one(conn.execute("DELETE FROM checklist_tasks WHERE id=?1", [id])?)
    })
}

pub(super) fn add_focus(
    conn: &Connection,
    id: &str,
    seconds: u32,
    now: &DateTime<Utc>,
) -> DbResult<()> {
    if !(1..=3600).contains(&seconds) {
        return Err(invalid());
    }
    require_one(conn.execute(
        "UPDATE checklist_tasks SET focus_seconds=focus_seconds+?1, updated_at=?2 WHERE id=?3",
        params![seconds, now.to_rfc3339(), id],
    )?)?;
    conn.execute("INSERT INTO sync_focus(task_id,segment,seconds) VALUES(?1,?2,?3)",
        params![id, uuid::Uuid::new_v4().to_string(), seconds])?;
    Ok(())
}
