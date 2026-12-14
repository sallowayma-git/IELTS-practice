//! Desktop-only, on-demand storage accounting. No file paths cross IPC.
use crate::app::state::{AppDb, AppPaths};
use ielts_db::{open_connection, DbError, DbOpenOptions, DbResult};
use ielts_domain::{dto::CommandResponse, ErrorEnvelope};
use std::path::Path;
use tauri::{AppHandle, Manager};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    database: u64,
    wal: u64,
    attachments: u64,
    snapshots: u64,
    operational: u64,
    free: u64,
    attempts: u64,
    maintained: Option<String>,
    can_compact: bool,
}

fn size(path: &Path) -> DbResult<u64> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => Ok(m.len()),
        Ok(_) => Ok(0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e.into()),
    }
}
fn folder(path: &Path, backups: bool) -> DbResult<u64> {
    if !path.try_exists()? || path.symlink_metadata()?.is_symlink() {
        return Ok(0);
    }
    let mut total = 0;
    for entry in path.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !backups || (name.starts_with("pre-") && name.ends_with(".db")) {
            total += size(&entry.path())?;
        }
    }
    Ok(total)
}
fn space(c: &rusqlite::Connection) -> DbResult<(u64, u64, bool)> {
    let (total,free): (u64,u64) = c.query_row(
        "SELECT page_size*page_count,page_size*freelist_count FROM pragma_page_size,pragma_page_count,pragma_freelist_count",
        [],|r|Ok((r.get(0)?,r.get(1)?)))?;
    Ok((
        total,
        free,
        free > 32 * 1024 * 1024 && free * 10 > total * 3,
    ))
}
fn inspect(path: &Path, paths: &AppPaths) -> DbResult<Usage> {
    let c = open_connection(&DbOpenOptions::read_only(path))?;
    let (database, free, can_compact) = space(&c)?;
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let operational = c.query_row("SELECT
        (SELECT total(length(CAST(rendered_context AS BLOB))) FROM agent_context_snapshots) +
        (SELECT total(length(CAST(arguments_json AS BLOB))+coalesce(length(CAST(result_json AS BLOB)),0)) FROM agent_tool_calls) +
        (SELECT total(length(CAST(usage_json AS BLOB))) FROM llm_invocations) +
        (SELECT total(length(CAST(checkpoint_json AS BLOB))) FROM background_jobs)",
        [],|r|r.get::<_,f64>(0))? as u64;
    Ok(Usage {
        database,
        free,
        can_compact,
        operational,
        wal: size(Path::new(&wal))?,
        attachments: folder(&paths.db_dir.join("chart-files"), false)?,
        snapshots: folder(&paths.backups, true)?
            + folder(&paths.backups.join("chart-files"), false)?,
        attempts: c.query_row(
            "SELECT count(*) FROM attempts WHERE status NOT IN ('draft','active','cancelled')",
            [],
            |r| r.get(0),
        )?,
        maintained: std::fs::read_to_string(paths.diagnostics.join("storage-maintained")).ok(),
    })
}
fn failed<T>() -> CommandResponse<T> {
    CommandResponse::failure(ErrorEnvelope {
        code: "storage.unavailable".into(),
        message: "Storage operation unavailable".into(),
        retryable: true,
        context: None,
        cause_id: None,
    })
}
#[tauri::command]
pub async fn storage_usage_get(app: AppHandle) -> CommandResponse<Usage> {
    let path = app.state::<AppDb>().path.clone();
    let paths = app.state::<AppPaths>().inner().clone();
    match tokio::task::spawn_blocking(move || inspect(&path, &paths)).await {
        Ok(Ok(usage)) => CommandResponse::success(usage),
        _ => failed(),
    }
}
#[tauri::command]
pub async fn storage_compact(app: AppHandle, confirmed: bool) -> CommandResponse<bool> {
    if !confirmed {
        return failed();
    }
    let result = tokio::task::spawn_blocking(move || -> DbResult<bool> {
        let db = app.state::<AppDb>();
        let paths = app.state::<AppPaths>();
        let guard = db.lock_conn()?;
        if !db.writable() || !space(&guard)?.2 {
            return Ok(false);
        }
        db.snapshot_before_locked(&guard, &paths, "compact")
            .map_err(|_| DbError::Message("snapshot failed".into()))?;
        guard.execute_batch("VACUUM")?;
        ielts_db::check_integrity(&guard)?;
        Ok(true)
    })
    .await;
    match result {
        Ok(Ok(done)) => CommandResponse::success(done),
        _ => failed(),
    }
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/storage_commands.rs"]
mod tests;
