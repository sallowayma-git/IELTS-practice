//! Rust-owned writing evaluation prompt policy.
//!
//! This aggregate owns the one-active-prompt-per-task invariant in SQLite.


use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use uuid::Uuid;

use ielts_domain::domain::WritingTaskType;
use ielts_domain::dto::{
    ImportWritingPromptsCommand, UpsertWritingPromptCommand, WritingPromptDto,
    WritingPromptImportReport,
};

use crate::attempts::writing_task_type_str;
use crate::sqlite::{DbError, DbResult};

const MAX_PROMPT_ID_LEN: usize = 160;
const MAX_PROMPT_VERSION_LEN: usize = 160;
const MAX_PROMPT_BODY_LEN: usize = 256 * 1024;
const MAX_IMPORT_PROMPTS: usize = 500;

#[derive(Debug)]
struct PreparedPrompt {
    id: String,
    task_type: WritingTaskType,
    version: String,
    body: String,
    requested_active: Option<bool>,
}

pub fn list_writing_prompts(
    conn: &Connection,
    task_type: Option<WritingTaskType>,
) -> DbResult<Vec<WritingPromptDto>> {
    let mut prompts = Vec::new();
    if let Some(task_type) = task_type {
        let mut stmt = conn.prepare(
            "SELECT id, task_type, version, body, is_active, created_at, updated_at
             FROM writing_prompts WHERE task_type = ?1
             ORDER BY is_active DESC, updated_at DESC, id ASC",
        )?;
        let rows = stmt.query_map(params![writing_task_type_str(task_type)], map_prompt_row)?;
        for row in rows {
            prompts.push(row?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, task_type, version, body, is_active, created_at, updated_at
             FROM writing_prompts ORDER BY task_type ASC, is_active DESC, updated_at DESC, id ASC",
        )?;
        let rows = stmt.query_map([], map_prompt_row)?;
        for row in rows {
            prompts.push(row?);
        }
    }
    Ok(prompts)
}

pub fn get_writing_prompt(conn: &Connection, id: &str) -> DbResult<Option<WritingPromptDto>> {
    load_prompt_by_id(conn, validate_id(id)?)
}

pub fn active_writing_prompt(
    conn: &Connection,
    task_type: WritingTaskType,
) -> DbResult<Option<WritingPromptDto>> {
    conn.query_row(
        "SELECT id, task_type, version, body, is_active, created_at, updated_at
         FROM writing_prompts WHERE task_type = ?1 AND is_active = 1",
        params![writing_task_type_str(task_type)],
        map_prompt_row,
    )
    .optional()
    .map_err(Into::into)
}

pub fn upsert_writing_prompt(
    conn: &Connection,
    command: &UpsertWritingPromptCommand,
) -> DbResult<WritingPromptDto> {
    let report = import_writing_prompts(
        conn,
        &ImportWritingPromptsCommand {
            prompts: vec![command.clone()],
        },
    )?;
    report
        .items
        .into_iter()
        .next()
        .ok_or_else(|| DbError::Message("writing prompt upsert returned no item".into()))
}

pub fn import_writing_prompts(
    conn: &Connection,
    cmd: &ImportWritingPromptsCommand,
) -> DbResult<WritingPromptImportReport> {
    let prepared = prepare_prompts(&cmd.prompts)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let now = chrono::Utc::now().to_rfc3339();
    let mut created = 0u32;
    let mut updated = 0u32;
    let mut items = Vec::with_capacity(prepared.len());

    for prompt in &prepared {
        let existing: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT task_type, version, is_active FROM writing_prompts WHERE id = ?1",
                params![prompt.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if let Some((task_type, _, _)) = existing.as_ref() {
            if task_type != writing_task_type_str(prompt.task_type) {
                return Err(DbError::Validation(
                    "writing prompt task type cannot change after creation".into(),
                ));
            }
            updated += 1;
        } else {
            created += 1;
        }

        let is_active = prompt
            .requested_active
            .unwrap_or_else(|| existing.as_ref().is_some_and(|(_, _, active)| *active != 0));
        if is_active {
            tx.execute(
                "UPDATE writing_prompts SET is_active = 0, updated_at = ?1
                 WHERE task_type = ?2 AND id != ?3 AND is_active = 1",
                params![now, writing_task_type_str(prompt.task_type), prompt.id],
            )?;
        }

        tx.execute(
            "INSERT INTO writing_prompts (
                id, task_type, version, body, is_active, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT(id) DO UPDATE SET
               version = excluded.version,
               body = excluded.body,
               is_active = excluded.is_active,
               updated_at = excluded.updated_at",
            params![
                prompt.id,
                writing_task_type_str(prompt.task_type),
                prompt.version,
                prompt.body,
                is_active as i64,
                now,
            ],
        )?;
        items.push(
            load_prompt_by_id(&tx, &prompt.id)?.ok_or_else(|| {
                DbError::Message("writing prompt disappeared during import".into())
            })?,
        );
    }

    tx.commit()?;
    Ok(WritingPromptImportReport {
        created,
        updated,
        items,
    })
}

pub fn activate_writing_prompt(conn: &Connection, id: &str) -> DbResult<WritingPromptDto> {
    let id = validate_id(id)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let task_type: String = tx
        .query_row(
            "SELECT task_type FROM writing_prompts WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| DbError::Validation(format!("writing prompt not found: {id}")))?;
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE writing_prompts SET is_active = 0, updated_at = ?1
         WHERE task_type = ?2 AND is_active = 1",
        params![now, task_type],
    )?;
    tx.execute(
        "UPDATE writing_prompts SET is_active = 1, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    let prompt = load_prompt_by_id(&tx, id)?
        .ok_or_else(|| DbError::Message("writing prompt disappeared during activation".into()))?;
    tx.commit()?;
    Ok(prompt)
}

pub fn delete_writing_prompt(conn: &Connection, id: &str) -> DbResult<bool> {
    let id = validate_id(id)?;
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let deleted = tx.execute("DELETE FROM writing_prompts WHERE id = ?1", params![id])?;
    tx.commit()?;
    Ok(deleted > 0)
}

fn prepare_prompts(commands: &[UpsertWritingPromptCommand]) -> DbResult<Vec<PreparedPrompt>> {
    if commands.is_empty() {
        return Err(DbError::Validation("writing prompt import is empty".into()));
    }
    if commands.len() > MAX_IMPORT_PROMPTS {
        return Err(DbError::Validation(format!(
            "at most {MAX_IMPORT_PROMPTS} writing prompts may be imported at once"
        )));
    }
    let mut ids = HashSet::new();
    let mut active_tasks = HashSet::new();
    let mut prepared = Vec::with_capacity(commands.len());
    for command in commands {
        let id = match command.id.as_deref() {
            Some(id) => validate_id(id)?.to_string(),
            None => format!("prompt-{}", Uuid::new_v4()),
        };
        if !ids.insert(id.clone()) {
            return Err(DbError::Validation(format!(
                "duplicate writing prompt id: {id}"
            )));
        }
        if command.is_active == Some(true) && !active_tasks.insert(command.task_type) {
            return Err(DbError::Validation(format!(
                "only one active writing prompt may be imported for {}",
                writing_task_type_str(command.task_type)
            )));
        }
        prepared.push(PreparedPrompt {
            id: id.clone(),
            task_type: command.task_type,
            version: normalize_version(command.version.as_deref(), &id)?,
            body: normalize_body(&command.body)?,
            requested_active: command.is_active,
        });
    }
    Ok(prepared)
}

fn validate_id(raw: &str) -> DbResult<&str> {
    let id = raw.trim();
    if id.is_empty() || id.chars().count() > MAX_PROMPT_ID_LEN || id.chars().any(char::is_control) {
        return Err(DbError::Validation("invalid writing prompt id".into()));
    }
    Ok(id)
}

fn normalize_version(value: Option<&str>, id: &str) -> DbResult<String> {
    let version = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("prompt-{id}"));
    if version.chars().count() > MAX_PROMPT_VERSION_LEN || version.chars().any(char::is_control) {
        return Err(DbError::Validation("invalid writing prompt version".into()));
    }
    Ok(version)
}

fn normalize_body(value: &str) -> DbResult<String> {
    let body = value.trim();
    if body.is_empty() || body.chars().count() > MAX_PROMPT_BODY_LEN {
        return Err(DbError::Validation(
            "writing prompt body cannot be empty or oversized".into(),
        ));
    }
    Ok(body.to_string())
}

fn load_prompt_by_id(conn: &Connection, id: &str) -> DbResult<Option<WritingPromptDto>> {
    conn.query_row(
        "SELECT id, task_type, version, body, is_active, created_at, updated_at
         FROM writing_prompts WHERE id = ?1",
        params![id],
        map_prompt_row,
    )
    .optional()
    .map_err(Into::into)
}

fn map_prompt_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WritingPromptDto> {
    let task_type: String = row.get(1)?;
    let task_type = WritingTaskType::parse_loose(&task_type).ok_or_else(|| {
        rusqlite::Error::InvalidColumnType(1, "task_type".into(), rusqlite::types::Type::Text)
    })?;
    Ok(WritingPromptDto {
        id: row.get(0)?,
        task_type,
        version: row.get(2)?,
        body: row.get(3)?,
        is_active: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}
