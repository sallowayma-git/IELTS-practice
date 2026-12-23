use ielts_db::authoring::{Action, CONFLICT, INCOMPLETE};
use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::Manager;

use crate::app::state::{AppDb, AppPaths};

/// Every read and write of the learner's own papers.
#[tauri::command]
pub async fn authoring(app: tauri::AppHandle, action: Action) -> CommandResponse<serde_json::Value> {
    let db = app.state::<AppDb>();
    let dir = app.state::<AppPaths>().authored.clone();
    match db.with_conn(|conn| ielts_db::authoring::apply(conn, &dir, action)) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(envelope(error)),
    }
}

fn envelope(error: ielts_db::DbError) -> ErrorEnvelope {
    let (code, message) = match error {
        ielts_db::DbError::Validation(code) if code == CONFLICT => {
            (CONFLICT, "这份题目已在别处保存过，请重新打开后再操作。".to_string())
        }
        ielts_db::DbError::Validation(code) if code == INCOMPLETE => {
            (INCOMPLETE, "题目还有未完成的内容，暂时不能发布。".to_string())
        }
        error => ("authoring.rejected", error.to_string()),
    };
    ErrorEnvelope::new(code, message, false)
}
