use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::Manager;

use crate::app::state::AppDb;

/// Every checklist read and write. Each call answers with the whole snapshot.
#[tauri::command]
pub async fn checklist(
    app: tauri::AppHandle,
    action: ielts_db::checklist::Action,
) -> CommandResponse<serde_json::Value> {
    let db = app.state::<AppDb>();
    match db.with_conn(|conn| ielts_db::checklist::apply(conn, action)) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            "checklist.rejected",
            error.to_string(),
            false,
        )),
    }
}
