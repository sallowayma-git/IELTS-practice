//! Nina's side of the checklist: what she reads, and what she may add.
use std::collections::HashMap;

use super::*;

/// How many tasks she reads at once.
const AGENDA_LIMIT: usize = 40;
/// How many tasks one answer may add.
pub const TASKS_PER_TURN: usize = 5;

/// Overdue, the coming week, undated, and what was finished today. Read-only.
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    title: String,
    list: String,
    due_date: Option<String>,
    minutes: Option<u32>,
    #[serde(default)]
    auto_check: bool,
}

/// Put `tasks` on the checklist, all or none. Returns their ids in order. An
/// open task Nina already added is returned as is, so a retried answer does
/// not plan the same work twice.
pub fn add_for_nina(conn: &Connection, tasks: &Value) -> DbResult<Vec<String>> {
    let requests: Vec<Request> = serde_json::from_value(tasks.clone())
        .map_err(|_| rejected("任务格式无效：需要 title 和 list，日期为 YYYY-MM-DD"))?;
    if requests.is_empty() || requests.len() > TASKS_PER_TURN {
        return Err(rejected("一次添加 1 到 5 条任务"));
    }
    let now = Utc::now();
    let today = local_day(&now);
    let tx = conn.unchecked_transaction()?;
    let names = lists::names(&tx)?;
    let mut ids = Vec::new();
    for request in requests {
        let list_id = find_list(&names, &request.list)?;
        if request.due_date.as_ref().is_some_and(|due| *due < today) {
            return Err(rejected(&format!("日期不能早于今天（{today}）")));
        }
        let same = select_tasks(
            &tx,
            "t.status = 'open' AND t.origin = 'nina' AND t.title = ?1 AND t.list_id = ?2 AND t.due_date IS ?3",
            params![request.title.trim(), list_id, request.due_date],
        )?;
        if let Some(task) = same.first() {
            ids.push(task.id.clone());
            continue;
        }
        let task = NewTask {
            title: request.title,
            list_id: Some(list_id),
            due_date: request.due_date,
            minutes: request.minutes,
            auto_check: request.auto_check,
            ..NewTask::default()
        };
        ids.push(tasks::add(&tx, task, Origin::Nina, &now)?);
    }
    tx.commit()?;
    Ok(ids)
}

/// The model names a list the way the learner sees it, or by its built-in id.
fn find_list(names: &HashMap<String, String>, wanted: &str) -> DbResult<String> {
    let wanted = wanted.trim();
    let found = names.iter().find(|(id, name)| *id == wanted || *name == wanted);
    found.map(|(id, _)| id.clone()).ok_or_else(|| {
        let mut all: Vec<_> = names.values().map(String::as_str).collect();
        all.sort_unstable();
        rejected(&format!("没有「{wanted}」这个清单，可选：{}", all.join("、")))
    })
}
