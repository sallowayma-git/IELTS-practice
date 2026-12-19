//! Desktop-only commands. None of these are on the tablet allowlist.

use std::sync::Arc;

use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::{AppHandle, Manager};

use super::host::TauriHost;
use super::status::LanStatus;
use super::Lan;

#[tauri::command]
pub async fn lan_status(app: AppHandle) -> CommandResponse<LanStatus> {
    CommandResponse::success(app.state::<Lan>().status().await)
}

#[tauri::command]
pub async fn lan_start(app: AppHandle) -> CommandResponse<LanStatus> {
    match app.state::<Lan>().start(Arc::new(TauriHost(app.clone()))).await {
        Ok(status) => CommandResponse::success(status),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            "lan.start-failed",
            format!("无法启动局域网访问：{error}"),
            true,
        )),
    }
}

#[tauri::command]
pub async fn lan_stop(app: AppHandle) -> CommandResponse<LanStatus> {
    app.state::<Lan>().stop().await;
    CommandResponse::success(LanStatus::default())
}

#[tauri::command]
pub async fn lan_disconnect(app: AppHandle) -> CommandResponse<LanStatus> {
    let lan = app.state::<Lan>();
    lan.disconnect().await;
    CommandResponse::success(lan.status().await)
}

#[tauri::command]
pub async fn lan_resolve_pair(app: AppHandle, request_id: String, approved: bool) -> CommandResponse<LanStatus> {
    CommandResponse::success(app.state::<Lan>().resolve_pair(&request_id, approved).await)
}
