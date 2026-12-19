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
        Err(ielts_db::DbError::Validation(code)) if code == ielts_db::checklist::STALE_OCCURRENCE => {
            CommandResponse::failure(ErrorEnvelope::new(
                code,
                "无法确认当前任务期次，操作未保存。请重新打开最新版清单，核对日期后再试。",
                false,
            ))
        }
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            "checklist.rejected",
            error.to_string(),
            false,
        )),
    }
}
