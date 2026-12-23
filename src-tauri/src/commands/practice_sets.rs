use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::Manager;

use crate::app::state::{AppDb, AppPaths};

/// Every read and write of the learner's sets and their runs.
#[tauri::command]
pub async fn practice_sets(
    app: tauri::AppHandle,
    action: ielts_db::practice_sets::Action,
) -> CommandResponse<serde_json::Value> {
    let db = app.state::<AppDb>();
    let dir = app.state::<AppPaths>().authored.clone();
    match db.with_conn(|conn| ielts_db::practice_sets::apply(conn, &dir, action)) {
        Ok(value) => CommandResponse::success(value),
        Err(ielts_db::DbError::Validation(code)) if code.starts_with("practice_sets.") => {
            CommandResponse::failure(ErrorEnvelope::new(code.clone(), code, false))
        }
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            "practice_sets.failed",
            error.to_string(),
            false,
        )),
    }
}
