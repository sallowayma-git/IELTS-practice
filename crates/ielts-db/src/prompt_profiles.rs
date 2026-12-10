//! Learner prompt customization.
//!
//! A profile is a whole set of per-feature guidance (`prompt_profile_items`,
//! keyed by catalog point). At most one profile is active, which SQLite
//! enforces with a unique partial index. Guidance never replaces a built-in
//! system prompt: callers append it with
//! `ielts_domain::with_user_customization`.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use uuid::Uuid;

use ielts_domain::dto::{PromptProfileSummaryDto, PromptProfilesStateDto};
use ielts_domain::{prompt_point, PromptPoint, PROMPT_POINTS, PROMPT_PROFILE_NAME_MAX_CHARS};

use crate::sqlite::{DbError, DbResult};

/// The active profile's guidance for one point: body, profile id, item `updated_at`.
pub type PromptOverride = (String, String, String);

fn invalid(message: &str) -> DbError {
    DbError::Validation(message.to_owned())
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn require_point(point_id: &str) -> DbResult<&'static PromptPoint> {
    prompt_point(point_id).ok_or_else(|| invalid("未知的提示词位置。"))
}

/// `None` for a blank name (the unnamed profile).
fn clean_name(name: &str) -> DbResult<Option<String>> {
    let name = name.trim();
    if name.chars().count() > PROMPT_PROFILE_NAME_MAX_CHARS {
        return Err(invalid(&format!("快照名称不能超过 {PROMPT_PROFILE_NAME_MAX_CHARS} 个字。")));
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

fn begin(conn: &Connection) -> DbResult<Transaction<'_>> {
    Ok(Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?)
}

fn active_id(conn: &Connection) -> DbResult<Option<String>> {
    Ok(conn
        .query_row("SELECT id FROM prompt_profiles WHERE is_active = 1", [], |row| row.get(0))
        .optional()?)
}

fn newest_profile(conn: &Connection) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM prompt_profiles ORDER BY updated_at DESC, created_at DESC, id LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

fn require_profile(conn: &Connection, id: &str) -> DbResult<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM prompt_profiles WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(invalid("找不到这个快照。"))
    }
}

fn activate_row(conn: &Connection, id: &str) -> DbResult<()> {
    conn.execute("UPDATE prompt_profiles SET is_active = 0 WHERE is_active = 1", [])?;
    conn.execute("UPDATE prompt_profiles SET is_active = 1 WHERE id = ?1", [id])?;
    Ok(())
}

fn insert_profile(conn: &Connection, name: Option<&str>, at: &str) -> DbResult<String> {
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at)
         VALUES (?1, ?2, 0, ?3, ?3)",
        params![id, name, at],
    )?;
    Ok(id)
}

pub fn prompt_profiles_state(conn: &Connection) -> DbResult<PromptProfilesStateDto> {
    let mut items: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare("SELECT profile_id, point_id FROM prompt_profile_items")?;
    for row in stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
        let (profile_id, point_id) = row?;
        items.entry(profile_id).or_default().push(point_id);
    }
    let mut stmt = conn.prepare(
        "SELECT id, name, is_active, updated_at FROM prompt_profiles ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get(1)?, row.get::<_, bool>(2)?, row.get(3)?))
    })?;
    let mut state = PromptProfilesStateDto { active_id: None, profiles: Vec::new() };
    for row in rows {
        let (id, name, is_active, updated_at) = row?;
        let held = items.remove(&id).unwrap_or_default();
        let customized_points = PROMPT_POINTS
            .iter()
            .filter(|point| held.iter().any(|id| id == point.point_id))
            .map(|point| point.point_id.to_owned())
            .collect();
        if is_active {
            state.active_id = Some(id.clone());
        }
        state.profiles.push(PromptProfileSummaryDto { id, name, is_active, updated_at, customized_points });
    }
    Ok(state)
}

/// The active profile's body for `point_id`; empty when nothing is saved.
pub fn prompt_profile_item_get(conn: &Connection, point_id: &str) -> DbResult<String> {
    require_point(point_id)?;
    Ok(active_prompt_override(conn, point_id)?.map(|(body, _, _)| body).unwrap_or_default())
}

/// What a feature appends to its built-in system prompt, with the profile and
/// item revision that produced it. `None` when no active profile customizes
/// the point.
pub fn active_prompt_override(conn: &Connection, point_id: &str) -> DbResult<Option<PromptOverride>> {
    Ok(conn
        .query_row(
            "SELECT i.body, i.profile_id, i.updated_at
             FROM prompt_profile_items i
             JOIN prompt_profiles p ON p.id = i.profile_id
             WHERE p.is_active = 1 AND i.point_id = ?1 AND TRIM(i.body, ' ' || char(9, 10, 11, 12, 13)) <> ''",
            [point_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Saves guidance into the active profile, creating the unnamed default profile
/// first when none is active. A blank body deletes the item.
pub fn prompt_profile_item_save(
    conn: &Connection,
    point_id: &str,
    body: &str,
) -> DbResult<PromptProfilesStateDto> {
    let point = require_point(point_id)?;
    let body = body.trim();
    if body.chars().count() > point.max_chars as usize {
        return Err(DbError::Validation(format!("自定义内容不能超过 {} 个字。", point.max_chars)));
    }
    let tx = begin(conn)?;
    let at = now();
    let profile = match active_id(&tx)? {
        Some(id) => id,
        None => {
            // Profiles without an active one (it was never set): reuse the newest
            // rather than pile up a second default.
            let id = match newest_profile(&tx)? {
                Some(id) => id,
                None => insert_profile(&tx, None, &at)?,
            };
            activate_row(&tx, &id)?;
            id
        }
    };
    if body.is_empty() {
        tx.execute(
            "DELETE FROM prompt_profile_items WHERE profile_id = ?1 AND point_id = ?2",
            params![profile, point_id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO prompt_profile_items (profile_id, point_id, body, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(profile_id, point_id) DO UPDATE SET
               body = excluded.body, updated_at = excluded.updated_at",
            params![profile, point_id, body, at],
        )?;
    }
    tx.execute("UPDATE prompt_profiles SET updated_at = ?2 WHERE id = ?1", params![profile, at])?;
    tx.commit()?;
    prompt_profiles_state(conn)
}

/// A new named profile holding a copy of the active profile's items; it becomes active.
pub fn prompt_profile_create(conn: &Connection, name: &str) -> DbResult<PromptProfilesStateDto> {
    let name = clean_name(name)?.ok_or_else(|| invalid("请填写快照名称。"))?;
    let tx = begin(conn)?;
    let at = now();
    let source = active_id(&tx)?;
    let id = insert_profile(&tx, Some(&name), &at)?;
    if let Some(source) = source {
        tx.execute(
            "INSERT INTO prompt_profile_items (profile_id, point_id, body, updated_at)
             SELECT ?1, point_id, body, updated_at FROM prompt_profile_items WHERE profile_id = ?2",
            params![id, source],
        )?;
    }
    activate_row(&tx, &id)?;
    tx.commit()?;
    prompt_profiles_state(conn)
}

pub fn prompt_profile_activate(conn: &Connection, id: &str) -> DbResult<PromptProfilesStateDto> {
    let tx = begin(conn)?;
    require_profile(&tx, id)?;
    activate_row(&tx, id)?;
    tx.commit()?;
    prompt_profiles_state(conn)
}

/// A blank name makes the profile unnamed.
pub fn prompt_profile_rename(conn: &Connection, id: &str, name: &str) -> DbResult<PromptProfilesStateDto> {
    let name = clean_name(name)?;
    let tx = begin(conn)?;
    require_profile(&tx, id)?;
    tx.execute(
        "UPDATE prompt_profiles SET name = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, name, now()],
    )?;
    tx.commit()?;
    prompt_profiles_state(conn)
}

/// Deleting the active profile activates the most recently updated remaining one, if any.
pub fn prompt_profile_delete(conn: &Connection, id: &str) -> DbResult<PromptProfilesStateDto> {
    let tx = begin(conn)?;
    require_profile(&tx, id)?;
    let was_active = active_id(&tx)?.as_deref() == Some(id);
    tx.execute("DELETE FROM prompt_profiles WHERE id = ?1", [id])?;
    if was_active {
        if let Some(next) = newest_profile(&tx)? {
            activate_row(&tx, &next)?;
        }
    }
    tx.commit()?;
    prompt_profiles_state(conn)
}
