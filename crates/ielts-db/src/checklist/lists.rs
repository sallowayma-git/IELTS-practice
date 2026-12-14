//! Lists. The built-in ones are the practice categories and cannot be changed.
use std::collections::HashMap;

use super::*;

const COLORS: &[&str] = &[
    "cobalt",
    "vermilion",
    "grass",
    "mustard",
    "pink",
    "sky",
    "olive",
    "stone",
];
const MAX_LISTS: i64 = 50;

pub(super) fn all(conn: &Connection) -> DbResult<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, color, builtin FROM checklist_lists ORDER BY position, created_at, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(
            json!({"id": row.get::<_, String>(0)?, "name": row.get::<_, String>(1)?,
            "color": row.get::<_, String>(2)?, "builtin": row.get::<_, bool>(3)?}),
        )
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(super) fn names(conn: &Connection) -> DbResult<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT id, name FROM checklist_lists")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(super) fn require(conn: &Connection, id: &str) -> DbResult<()> {
    let found: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM checklist_lists WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?;
    if found {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn check<'a>(name: &'a str, color: &str) -> DbResult<&'a str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 20 || !COLORS.contains(&color) {
        return Err(rejected("清单名称需为 1 到 20 个字"));
    }
    Ok(name)
}

pub(super) fn add(
    conn: &Connection,
    name: &str,
    color: &str,
    now: &DateTime<Utc>,
) -> DbResult<String> {
    let name = check(name, color)?;
    let count: i64 = conn.query_row("SELECT count(*) FROM checklist_lists", [], |row| row.get(0))?;
    if count >= MAX_LISTS {
        return Err(rejected("清单数量已达上限"));
    }
    let id = format!("list-{}", uuid::Uuid::new_v4());
    conn.execute(
        "INSERT INTO checklist_lists (id, name, color, position, created_at, updated_at)
         SELECT ?1, ?2, ?3, coalesce(max(position), 0) + 1, ?4, ?4 FROM checklist_lists",
        params![id, name, color, now.to_rfc3339()],
    )?;
    Ok(id)
}

pub(super) fn update(
    conn: &Connection,
    id: &str,
    name: &str,
    color: &str,
    now: &DateTime<Utc>,
) -> DbResult<()> {
    let name = check(name, color)?;
    tasks::require_one(conn.execute(
        "UPDATE checklist_lists SET name = ?1, color = ?2, updated_at = ?3 WHERE id = ?4 AND builtin = 0",
        params![name, color, now.to_rfc3339(), id],
    )?)
}

/// Deleting a list never deletes tasks: they move to the inbox.
pub(super) fn remove(conn: &Connection, id: &str, now: &DateTime<Utc>) -> DbResult<()> {
    conn.execute(
        "UPDATE checklist_tasks SET list_id = ?1, updated_at = ?2
         WHERE list_id = (SELECT id FROM checklist_lists WHERE id = ?3 AND builtin = 0)",
        params![INBOX, now.to_rfc3339(), id],
    )?;
    crate::safety::with_delete_gate(conn, || {
        tasks::require_one(conn.execute(
            "DELETE FROM checklist_lists WHERE id = ?1 AND builtin = 0",
            [id],
        )?)
    })
}
