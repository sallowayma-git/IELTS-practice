use chrono::Utc;
use ielts_db::review_queue::{self, ReviewQueue};
use ielts_db::DbResult;
use ielts_domain::srs::Grade;
use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::Manager;

use crate::app::state::AppDb;

/// Finished reading and listening passages, in the order to review them.
#[tauri::command]
pub async fn review_queue(app: tauri::AppHandle) -> CommandResponse<ReviewQueue> {
    answer(app.state::<AppDb>().with_conn(|conn| review_queue::review_queue(conn, &Utc::now())))
}

/// Rate a passage today (0 to 3); `null` takes today's rating back.
#[tauri::command]
pub async fn review_rate(app: tauri::AppHandle, asset_id: String, grade: Option<Grade>) -> CommandResponse<ReviewQueue> {
    answer(app.state::<AppDb>().with_conn(|conn| review_queue::rate_review(conn, &asset_id, grade, &Utc::now())))
}

fn answer(result: DbResult<ReviewQueue>) -> CommandResponse<ReviewQueue> {
    match result {
        Ok(queue) => CommandResponse::success(queue),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new("review_queue.rejected", error.to_string(), false)),
    }
}
