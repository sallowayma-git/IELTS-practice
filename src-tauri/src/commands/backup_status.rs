//! Backup safety status and the mirror-directory setting.

use ielts_domain::dto::CommandResponse;
use ielts_domain::ErrorEnvelope;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::app::backup_safety::{self, BackupStatus};
use crate::app::state::{AppDb, AppPaths};

#[tauri::command]
pub fn backup_status_get(db: State<'_, AppDb>, paths: State<'_, AppPaths>) -> CommandResponse<BackupStatus> {
    CommandResponse::success(backup_safety::status(&db, &paths))
}

/// Turn the mirror off (`null`) or set it to `path`. The UI only turns it off;
/// choosing a folder goes through [`backup_mirror_dir_pick`].
#[tauri::command]
pub fn backup_mirror_dir_set(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    path: Option<String>,
) -> CommandResponse<BackupStatus> {
    change_mirror(&db, &paths, path.as_deref())
}

/// Native folder picker: the webview never gets a dialog privilege. Cancel
/// returns the current status unchanged.
#[tauri::command]
pub async fn backup_mirror_dir_pick(app: AppHandle) -> CommandResponse<BackupStatus> {
    let db = app.state::<AppDb>();
    let paths = app.state::<AppPaths>();
    if let Err(error) = db.require_writable() {
        return CommandResponse::failure(error);
    }
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return CommandResponse::success(backup_safety::status(&db, &paths));
    };
    let picked = folder.into_path().map_err(|error| error.to_string());
    match picked.as_ref().map(|path| path.to_str()) {
        Ok(Some(path)) => change_mirror(&db, &paths, Some(path)),
        Ok(None) => invalid("the mirror folder path is not valid UTF-8".into()),
        Err(message) => invalid(message.clone()),
    }
}

fn change_mirror(db: &AppDb, paths: &AppPaths, path: Option<&str>) -> CommandResponse<BackupStatus> {
    if let Err(error) = db.require_writable() {
        return CommandResponse::failure(error);
    }
    if let Err(message) = backup_safety::set_mirror_dir(db, paths, path) {
        return invalid(message);
    }
    if path.is_some() {
        backup_safety::sync_mirror_in_background(db, paths);
    }
    CommandResponse::success(backup_safety::status(db, paths))
}

fn invalid(message: String) -> CommandResponse<BackupStatus> {
    CommandResponse::failure(ErrorEnvelope {
        code: "backup.mirror_dir_invalid".into(),
        message,
        retryable: false,
        context: None,
        cause_id: None,
    })
}
