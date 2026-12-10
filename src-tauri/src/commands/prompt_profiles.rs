//! Prompt customization commands. They expose the catalog and the learner's own
//! guidance only; the built-in system prompts never cross this boundary.

use ielts_domain::dto::{CommandResponse, PromptProfileItemDto, PromptProfilesStateDto};
use ielts_domain::{ErrorEnvelope, PromptPoint, PROMPT_POINTS};
use tauri::State;

use crate::app::state::AppDb;

fn map_err(error: ielts_db::DbError) -> ErrorEnvelope {
    let message = match error {
        ielts_db::DbError::Validation(message) => message,
        other => {
            tracing::error!(%other, "prompt profile command failed");
            "保存失败，请重试".to_owned()
        }
    };
    ErrorEnvelope::new("prompt_profile.error", message, false)
}

fn respond<T>(result: ielts_db::DbResult<T>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn prompt_points_list() -> CommandResponse<Vec<PromptPoint>> {
    CommandResponse::success(PROMPT_POINTS.to_vec())
}

#[tauri::command]
pub fn prompt_profiles_state(db: State<'_, AppDb>) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(ielts_db::prompt_profiles_state))
}

#[tauri::command]
pub fn prompt_profile_item_get(
    db: State<'_, AppDb>,
    point_id: String,
) -> CommandResponse<PromptProfileItemDto> {
    respond(
        db.with_conn(|conn| ielts_db::prompt_profile_item_get(conn, &point_id))
            .map(|body| PromptProfileItemDto { body }),
    )
}

#[tauri::command]
pub fn prompt_profile_item_save(
    db: State<'_, AppDb>,
    point_id: String,
    body: String,
) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(|conn| ielts_db::prompt_profile_item_save(conn, &point_id, &body)))
}

#[tauri::command]
pub fn prompt_profile_create(
    db: State<'_, AppDb>,
    name: String,
) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(|conn| ielts_db::prompt_profile_create(conn, &name)))
}

#[tauri::command]
pub fn prompt_profile_activate(
    db: State<'_, AppDb>,
    id: String,
) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(|conn| ielts_db::prompt_profile_activate(conn, &id)))
}

#[tauri::command]
pub fn prompt_profile_rename(
    db: State<'_, AppDb>,
    id: String,
    name: String,
) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(|conn| ielts_db::prompt_profile_rename(conn, &id, &name)))
}

#[tauri::command]
pub fn prompt_profile_delete(
    db: State<'_, AppDb>,
    id: String,
) -> CommandResponse<PromptProfilesStateDto> {
    respond(db.with_conn(|conn| ielts_db::prompt_profile_delete(conn, &id)))
}
