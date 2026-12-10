//! Database-independent startup recovery. Only this window owns a restore candidate.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

use ielts_db::{
    create_recovery_backup_package, import_backup, initialize_schema, open_connection, quick_check,
    read_backup_file, DbError, DbOpenOptions, DbResult,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewUrl};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tempfile::{NamedTempFile, TempPath};
use uuid::Uuid;

use super::state::{AppDb, AppPaths, IntegrityStatus};

pub(crate) struct Recovery {
    detail: String,
    staged: Mutex<Option<StagedBackup>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecoveryStatus {
    detail: String,
    data_dir: PathBuf,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupPreview {
    token: String,
    file_name: String,
    attempts: u32,
}

struct StagedBackup {
    id: Uuid,
    file: TempPath,
    preview: BackupPreview,
}

fn stage_backup(paths: &AppPaths, source: &Path) -> DbResult<StagedBackup> {
    let package = if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        read_backup_file(source)?
    } else {
        let mut conn = open_connection(&DbOpenOptions::read_only(source))?;
        let snapshot = conn.transaction()?;
        check_integrity(&snapshot)?;
        let package = create_recovery_backup_package(&snapshot, "local SQLite snapshot")?;
        snapshot.commit()?;
        package
    };

    fs::create_dir_all(&paths.db_dir)?;
    let file = NamedTempFile::new_in(&paths.db_dir)?.into_temp_path();
    let mut options = DbOpenOptions::create(file.to_path_buf());
    // Keep the entire candidate in one file through verification and promotion.
    options.enable_wal = false;
    let mut conn = open_connection(&options)?;
    initialize_schema(&mut conn)?;
    let report = import_backup(&conn, &package, false)?;
    if !report.ok {
        return Err(DbError::Validation(report.errors.join("\n")));
    }
    check_integrity(&conn)?;
    drop(conn);

    let id = Uuid::new_v4();
    let preview = BackupPreview {
        token: id.to_string(),
        file_name: source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        attempts: report.attempt_imported,
    };
    Ok(StagedBackup { id, file, preview })
}

fn check_integrity(conn: &rusqlite::Connection) -> DbResult<()> {
    match quick_check(conn)? {
        Some(detail) => Err(DbError::Validation(detail)),
        None => Ok(()),
    }
}

fn activate_backup(paths: &AppPaths, staged: StagedBackup) -> DbResult<()> {
    // A pointer changes only after the replacement file is complete and durable.
    // Previous SQLite files (including their WAL) remain at their original paths.
    let mut locator = NamedTempFile::new_in(&paths.db_dir)?;
    writeln!(locator, "{}", staged.id)?;
    locator.as_file().sync_all()?;
    OpenOptions::new()
        .write(true)
        .open(&staged.file)?
        .sync_all()?;

    let destination = paths.restored_database_path(staged.id);
    staged
        .file
        .persist_noclobber(&destination)
        .map_err(|failure| failure.error)?;
    if let Err(error) = locator.persist(paths.database_locator()) {
        if let Err(cleanup) = fs::remove_file(destination) {
            tracing::warn!(%cleanup, "could not clean an unpublished recovery candidate");
        }
        return Err(error.error.into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn db_recovery_status(
    state: State<'_, Recovery>,
    paths: State<'_, AppPaths>,
) -> RecoveryStatus {
    RecoveryStatus {
        detail: state.detail.clone(),
        data_dir: paths.app_data.clone(),
    }
}

#[tauri::command]
pub(crate) fn db_recovery_open_directory(
    app: AppHandle,
    _state: State<'_, Recovery>,
    paths: State<'_, AppPaths>,
) -> Result<(), String> {
    let directory = paths
        .app_data
        .ancestors()
        .find(|dir| dir.is_dir())
        .ok_or_else(|| "没有可打开的数据目录。".to_string())?;
    app.opener()
        .open_path(directory.to_string_lossy(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn db_recovery_retry(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let recovery = app
            .try_state::<Recovery>()
            .ok_or_else(|| "恢复窗口未启动。".to_string())?;
        let _operation = recovery.staged.lock().map_err(|error| error.to_string())?;
        let db = AppDb::open(&app.state::<AppPaths>()).map_err(|error| error.to_string())?;
        if let IntegrityStatus::Corrupt { detail } = db.integrity() {
            return Err(detail.clone());
        }
        drop(db);
        app.request_restart();
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn db_recovery_verify_backup(
    app: AppHandle,
) -> Result<Option<BackupPreview>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = app.state::<AppPaths>();
        let recovery = app
            .try_state::<Recovery>()
            .ok_or_else(|| "恢复窗口未启动。".to_string())?;
        let mut pending = recovery.staged.lock().map_err(|error| error.to_string())?;
        let picker = app
            .dialog()
            .file()
            .add_filter("IELTS Atlas", &["json", "db", "sqlite", "sqlite3"]);
        let picker = if paths.backups.is_dir() {
            picker.set_directory(&paths.backups)
        } else {
            picker
        };
        let choice = picker.blocking_pick_file();
        let Some(choice) = choice else {
            return Ok(None);
        };
        *pending = None;
        let source = choice.into_path().map_err(|error| error.to_string())?;
        let staged = stage_backup(&paths, &source).map_err(|error| error.to_string())?;
        let preview = staged.preview.clone();
        *pending = Some(staged);
        Ok(Some(preview))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn take_verified(slot: &mut Option<StagedBackup>, token: &str) -> Result<StagedBackup, String> {
    if slot
        .as_ref()
        .is_some_and(|staged| staged.preview.token == token)
    {
        return slot
            .take()
            .ok_or_else(|| "请先验证要恢复的备份。".to_string());
    }
    Err("请先验证要恢复的备份。".into())
}

#[tauri::command]
pub(crate) async fn db_recovery_restore(app: AppHandle, token: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = app.state::<AppPaths>();
        let recovery = app
            .try_state::<Recovery>()
            .ok_or_else(|| "恢复窗口未启动。".to_string())?;
        let mut pending = recovery.staged.lock().map_err(|error| error.to_string())?;
        let staged = take_verified(&mut pending, &token)?;
        activate_backup(&paths, staged).map_err(|error| error.to_string())?;
        app.request_restart();
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn run(
    paths: AppPaths,
    detail: String,
    mut context: tauri::Context<tauri::Wry>,
) -> tauri::Result<()> {
    context.config_mut().app.windows[0].url = WebviewUrl::App("recovery.html".into());
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .manage(paths)
        .manage(Recovery {
            detail,
            staged: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            db_recovery_status,
            db_recovery_open_directory,
            db_recovery_retry,
            db_recovery_verify_backup,
            db_recovery_restore,
        ])
        .run(context)
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/database_startup_recovery.rs"]
mod tests;
