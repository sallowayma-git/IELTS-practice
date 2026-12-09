//! Automatic snapshot policy and its status: the daily/weekly local copies, the
//! optional mirror directory (another disk, a synced folder; copies go to its
//! `IELTS Atlas Snapshots/<computer>` subfolder), and the startup integrity verdict.
//! The snapshot mechanics live in `ielts_db::safety`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, TimeZone, Utc};
use ielts_db::{DbError, DbResult};
use serde::Serialize;

use super::state::{AppDb, AppPaths, IntegrityStatus};

const MIRROR_NAMESPACE: &str = "backup";
const MIRROR_KEY: &str = "mirror_dir";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    pub integrity: &'static str,
    pub integrity_detail: Option<String>,
    pub read_only: bool,
    pub backups_dir: String,
    pub mirror_dir: Option<String>,
    /// `None` when no mirror is configured; `Some(false)` when its folder
    /// cannot be read right now (an unplugged disk).
    pub mirror_reachable: Option<bool>,
    pub mirror_latest: Option<SnapshotInfo>,
    pub latest_daily: Option<SnapshotInfo>,
    pub latest_weekly: Option<SnapshotInfo>,
}

/// The configured mirror directory; absent or `null` means off.
pub fn mirror_dir(db: &AppDb) -> DbResult<Option<PathBuf>> {
    let entry = db.with_conn(|conn| ielts_db::get_setting(conn, MIRROR_NAMESPACE, MIRROR_KEY))?;
    Ok(entry
        .and_then(|entry| entry.value.as_str().map(PathBuf::from))
        .filter(|path| !path.as_os_str().is_empty()))
}

/// Validate and store the mirror directory, or turn the mirror off with `None`.
pub fn set_mirror_dir(db: &AppDb, paths: &AppPaths, path: Option<&str>) -> Result<(), String> {
    let stored = match path {
        Some(path) => Some(validate_mirror_dir(path, &paths.app_data)?),
        None => None,
    };
    db.with_conn(|conn| match &stored {
        Some(dir) => ielts_db::upsert_setting(
            conn,
            MIRROR_NAMESPACE,
            MIRROR_KEY,
            &serde_json::Value::String(dir.to_string_lossy().into_owned()),
        )
        .map(|_| ()),
        None => ielts_db::delete_setting(conn, MIRROR_NAMESPACE, MIRROR_KEY).map(|_| ()),
    })
    .map_err(|error| error.to_string())
}

/// An absolute, existing, writable directory outside the app's own data, as a
/// plain canonical path (no verbatim prefix).
pub fn validate_mirror_dir(path: &str, app_data: &Path) -> Result<PathBuf, String> {
    let dir = PathBuf::from(path);
    if !dir.is_absolute() {
        return Err("the mirror folder must be an absolute path".into());
    }
    if !dir.is_dir() {
        return Err("the mirror folder does not exist or is not a folder".into());
    }
    let real = dir.canonicalize().map_err(|error| error.to_string())?;
    let own = app_data.canonicalize().map_err(|error| error.to_string())?;
    if real.starts_with(&own) {
        return Err("the mirror folder must be outside the app's own data folder".into());
    }
    probe_writable(&dir)?;
    Ok(strip_verbatim(real))
}

/// `\?\C:\x` -> `C:\x`. UNC (`\?\UNC\...`) and everything else stay as they are.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") && rest.get(1..2) == Some(":") => PathBuf::from(rest),
        _ => path,
    }
}

fn probe_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!(".ielts-write-probe-{}", uuid::Uuid::new_v4()));
    std::fs::write(&probe, b"probe")
        .and_then(|_| std::fs::remove_file(&probe))
        .map_err(|error| format!("the mirror folder is not writable: {error}"))
}

fn snapshot_info(dir: &Path, op: &str) -> Option<SnapshotInfo> {
    let (stamp, path) = ielts_db::latest_snapshot(dir, op).ok().flatten()?;
    Some(SnapshotInfo {
        path: path.to_string_lossy().into_owned(),
        created_at: Utc.timestamp_millis_opt(stamp).single()?.to_rfc3339(),
    })
}

pub fn status(db: &AppDb, paths: &AppPaths) -> BackupStatus {
    let detail = match db.integrity() {
        IntegrityStatus::Ok => None,
        IntegrityStatus::Corrupt { detail } => Some(detail.clone()),
    };
    let mirror = mirror_dir(db).ok().flatten();
    BackupStatus {
        integrity: if detail.is_some() { "corrupt" } else { "ok" },
        read_only: detail.is_some(),
        integrity_detail: detail,
        backups_dir: paths.backups.to_string_lossy().into_owned(),
        mirror_dir: mirror.as_ref().map(|dir| dir.to_string_lossy().into_owned()),
        mirror_reachable: mirror.as_ref().map(|dir| std::fs::read_dir(dir).is_ok()),
        mirror_latest: mirror
            .as_ref()
            .and_then(|dir| snapshot_info(&ielts_db::mirror_subdir(dir), "daily")),
        latest_daily: snapshot_info(&paths.backups, "daily"),
        latest_weekly: snapshot_info(&paths.backups, "weekly"),
    }
}

/// Copy what the mirror lacks, off the calling thread and without the DB lock.
pub fn sync_mirror_in_background(db: &AppDb, paths: &AppPaths) {
    let Ok(Some(mirror)) = mirror_dir(db) else {
        return;
    };
    let backups = paths.backups.clone();
    std::thread::spawn(move || {
        if let Err(error) = ielts_db::sync_backups(&backups, Local::now(), Some(&mirror)) {
            tracing::warn!(%error, mirror = %mirror.display(), "snapshot mirror sync failed");
        }
    });
}

/// Today's daily snapshot (the only step that holds the DB lock), then its
/// weekly copy and the mirror catch-up. A damaged database is never
/// snapshotted: rotation would evict the good copies.
pub fn run_daily_snapshot(db: &AppDb, paths: &AppPaths, now: DateTime<Local>) -> DbResult<()> {
    if let IntegrityStatus::Corrupt { detail } = db.integrity() {
        return Err(DbError::Message(format!(
            "daily snapshot skipped: the database is damaged ({detail})"
        )));
    }
    let mirror = mirror_dir(db)?;
    let made = db.with_conn(|conn| ielts_db::snapshot_daily(conn, &paths.backups, now))?;
    if let Some(path) = made {
        tracing::info!(path = %path.display(), "daily snapshot written");
    }
    ielts_db::sync_backups(&paths.backups, now, mirror.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::test_support::{test_db, test_paths};

    #[test]
    fn mirror_dir_must_be_absolute_existing_writable_and_outside_app_data() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let app_data = root.path().join("app");
        std::fs::create_dir_all(app_data.join("backups")).unwrap();
        let check = |path: &str| validate_mirror_dir(path, &app_data);

        assert!(check("relative/dir").is_err());
        assert!(check(outside.path().join("missing").to_str().unwrap()).is_err());
        assert!(check(app_data.to_str().unwrap()).is_err());
        assert!(check(app_data.join("backups").to_str().unwrap()).is_err());
        let stored = check(outside.path().to_str().unwrap()).unwrap();
        assert!(!stored.to_string_lossy().starts_with(r"\?\"));
        assert_eq!(stored.canonicalize().unwrap(), outside.path().canonicalize().unwrap());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_mirror_setting_round_trips_and_turns_off() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let paths = test_paths(&root.path().join("app"));
        paths.ensure_layout().unwrap();
        let db = test_db(root.path());

        assert_eq!(mirror_dir(&db).unwrap(), None);
        set_mirror_dir(&db, &paths, outside.path().to_str()).unwrap();
        let stored = mirror_dir(&db).unwrap().unwrap();
        assert_eq!(stored.canonicalize().unwrap(), outside.path().canonicalize().unwrap());
        set_mirror_dir(&db, &paths, None).unwrap();
        assert_eq!(mirror_dir(&db).unwrap(), None);
    }

    #[test]
    fn status_reports_the_newest_daily_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let paths = test_paths(&root.path().join("app"));
        paths.ensure_layout().unwrap();
        let db = test_db(root.path());
        assert!(status(&db, &paths).latest_daily.is_none());
        run_daily_snapshot(&db, &paths, Local::now()).unwrap();
        let status = status(&db, &paths);
        assert_eq!(status.integrity, "ok");
        assert!(status.latest_daily.is_some() && status.latest_weekly.is_some());
        assert_eq!((status.mirror_reachable, status.mirror_latest.is_none()), (None, true));
    }

    #[test]
    fn status_reports_the_mirror_and_whether_it_is_reachable() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let paths = test_paths(&root.path().join("app"));
        paths.ensure_layout().unwrap();
        let db = test_db(root.path());
        set_mirror_dir(&db, &paths, outside.path().to_str()).unwrap();
        run_daily_snapshot(&db, &paths, Local::now()).unwrap();

        let live = status(&db, &paths);
        assert_eq!(live.mirror_reachable, Some(true));
        assert!(live.mirror_latest.is_some());

        drop(outside);
        let gone = status(&db, &paths);
        assert_eq!(gone.mirror_reachable, Some(false));
        assert!(gone.mirror_latest.is_none());
        assert!(gone.latest_daily.is_some());
    }

    #[test]
    fn verbatim_prefixes_are_stripped_but_unc_is_kept() {
        let strip = |text: &str| strip_verbatim(PathBuf::from(text)).to_string_lossy().into_owned();
        assert_eq!(strip(r"\?\C:\Users\me"), r"C:\Users\me");
        assert_eq!(strip(r"\?\UNC\srv\share"), r"\?\UNC\srv\share");
        assert_eq!(strip(r"D:\plain"), r"D:\plain");
    }
}
