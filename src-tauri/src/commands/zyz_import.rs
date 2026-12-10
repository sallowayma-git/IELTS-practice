//! The public boundary for the ZYZ history preview and import.

use ielts_db::reading::zyz_import::{self, ZyzImportPreview, ZyzImportResult};
use ielts_db::DbResult;
use ielts_domain::dto::CommandResponse;
use ielts_domain::ErrorEnvelope;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::app::state::AppDb;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzPreviewCommand {
    payload_text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZyzCommitCommand {
    payload_text: String,
    plan_id: String,
}

async fn run<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&rusqlite::Connection) -> DbResult<T> + Send + 'static,
) -> CommandResponse<T> {
    let task = tauri::async_runtime::spawn_blocking(move || app.state::<AppDb>().with_conn(action));
    let message = match task.await {
        Ok(Ok(value)) => return CommandResponse::success(value),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    CommandResponse::failure(ErrorEnvelope {
        code: "reading.zyz_import".into(),
        message,
        retryable: false,
        context: None,
        cause_id: None,
    })
}

#[tauri::command]
pub async fn reading_preview_zyz_import(
    app: AppHandle,
    cmd: ZyzPreviewCommand,
) -> CommandResponse<ZyzImportPreview> {
    run(app, move |conn| {
        zyz_import::preview(conn, &cmd.payload_text)
    })
    .await
}

#[tauri::command]
pub async fn reading_commit_zyz_import(
    app: AppHandle,
    cmd: ZyzCommitCommand,
) -> CommandResponse<ZyzImportResult> {
    run(app, move |conn| {
        zyz_import::commit(conn, &cmd.payload_text, &cmd.plan_id)
    })
    .await
}
