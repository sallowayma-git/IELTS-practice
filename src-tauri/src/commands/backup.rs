//! Backup create / dry-run import / import commands (Phase 4).
//!
//! They process entire backups, so none runs on the main thread. The picker
//! must not: macOS shows its panel from that thread, and waiting there for the
//! answer freezes the app before the panel opens.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use ielts_db::reading::zyz_import::{self, ZyzImportCounts, ZyzImportResult};
use ielts_db::safety::snapshot::{is_restore_limit, restore_limit_error};
use ielts_db::safety::MAX_BACKUP_BYTES;
use ielts_domain::dto::{BackupManifest, BackupPackage, CommandResponse, ImportBackupReport};
use ielts_domain::ErrorEnvelope;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

use crate::app::state::{AppDb, AppPaths, AppVault};

const BACKUP_GRANT_TTL: Duration = Duration::from_secs(15 * 60);
const RESTORE_EXTENSIONS: [&str; 2] = ["json", "db"];
const BACKUP_FILE_PREFIX: &str = "ielts-evo-backup-";

fn map_db_err(err: ielts_db::DbError) -> ErrorEnvelope {
    ErrorEnvelope {
        code: if is_restore_limit(&err) { "backup.too_large" } else { "backup.error" }.into(),
        message: err.to_string(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBackupResult {
    pub manifest: BackupManifest,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileEntry {
    pub name: String,
    /// What saved it: `export`, `daily` (automatic), or the operation the
    /// snapshot was taken before (`restore`, `clear-history`, `migrate`...).
    pub source: String,
    pub grant_id: String,
    pub display_path: String,
    pub created_at: Option<String>,
    pub modified_at: Option<String>,
    pub size_bytes: u64,
    pub exceeds_restore_limit: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportGrant {
    pub grant_id: String,
    pub display_path: String,
    pub expires_at: String,
}

#[derive(Clone, Debug)]
struct RestorePlan {
    id: String,
    source: [u8; 32],
    target_version: i64,
    unavailable_reading_assets: Vec<String>,
}

#[derive(Clone, Debug)]
struct BackupGrantRecord {
    path: PathBuf,
    expires_at: Instant,
    restore: Option<RestorePlan>,
}

#[derive(Default)]
pub struct BackupImportGrants {
    grants: Mutex<HashMap<String, BackupGrantRecord>>,
    // data_version is comparable only on the same connection, and only
    // reflects commits by other connections. This reader never writes.
    observer: Mutex<Option<rusqlite::Connection>>,
}

impl BackupImportGrants {
    fn issue(&self, path: &Path) -> Result<BackupImportGrant, ErrorEnvelope> {
        self.issue_with_ttl(path, BACKUP_GRANT_TTL)
    }

    fn issue_with_ttl(&self, path: &Path, ttl: Duration) -> Result<BackupImportGrant, ErrorEnvelope> {
        let canonical = path
            .canonicalize()
            .map_err(|error| map_path_err(format!("invalid backup path: {error}")))?;
        let metadata = canonical
            .metadata()
            .map_err(|error| map_path_err(format!("cannot inspect backup file: {error}")))?;
        if !metadata.is_file() {
            return Err(map_path_err("backup selection is not a file"));
        }
        if canonical
            .extension()
            .and_then(|value| value.to_str())
            .is_none_or(|extension| {
                !RESTORE_EXTENSIONS
                    .iter()
                    .any(|ext| extension.eq_ignore_ascii_case(ext))
            })
        {
            return Err(map_path_err("backup file must be an exported .json or a .db snapshot"));
        }
        if metadata.len() > MAX_BACKUP_BYTES {
            return Err(map_db_err(restore_limit_error().into()));
        }

        let grant_id = uuid::Uuid::new_v4().to_string();
        let expires_at = Instant::now() + ttl;
        let mut grants = self
            .grants
            .lock()
            .map_err(|_| map_path_err("backup path grant store is unavailable"))?;
        grants.retain(|_, grant| grant.expires_at > Instant::now());
        grants.insert(
            grant_id.clone(),
            BackupGrantRecord {
                path: canonical.clone(),
                expires_at,
                restore: None,
            },
        );
        Ok(BackupImportGrant {
            grant_id,
            display_path: canonical.display().to_string(),
            expires_at: (chrono::Utc::now()
                + chrono::Duration::from_std(ttl)
                    .unwrap_or_else(|_| chrono::Duration::minutes(15)))
            .to_rfc3339(),
        })
    }

    fn resolve(&self, grant_id: &str, consume: bool) -> Result<BackupGrantRecord, String> {
        let mut grants = self
            .grants
            .lock()
            .map_err(|_| "backup path grant store is unavailable".to_string())?;
        let now = Instant::now();
        grants.retain(|_, grant| grant.expires_at > now);
        if consume {
            return grants
                .remove(grant_id)
                .ok_or_else(|| "backup path grant is invalid or expired".into());
        }
        let grant = grants.get_mut(grant_id).ok_or("backup path grant is invalid or expired")?;
        // A new preview supersedes the last one, even if parsing now fails.
        grant.restore = None;
        Ok(grant.clone())
    }

    fn bind_restore(
        &self, grant_id: &str, source: [u8; 32], target_version: i64, unavailable_reading_assets: Vec<String>,
    ) -> Result<String, ErrorEnvelope> {
        let mut grants = self.grants.lock().map_err(|_| map_path_err("backup grant store unavailable"))?;
        let grant = grants.get_mut(grant_id)
            .filter(|grant| grant.expires_at > Instant::now())
            .ok_or_else(|| map_path_err("backup path grant is invalid or expired"))?;
        let id = uuid::Uuid::new_v4().to_string();
        grant.restore = Some(RestorePlan { id: id.clone(), source, target_version, unavailable_reading_assets });
        Ok(id)
    }

    fn target_version(&self, db: &AppDb) -> ielts_db::DbResult<i64> {
        let mut observer = self.observer.lock()
            .map_err(|_| ielts_db::DbError::Message("restore observer unavailable".into()))?;
        let reader = match &mut *observer {
            Some(reader) => reader,
            slot @ None => slot.insert(ielts_db::open_connection(&ielts_db::DbOpenOptions::read_only(&db.path))?),
        };
        Ok(reader.query_row("PRAGMA data_version", [], |row| row.get(0))?)
    }
}

fn restore_changed() -> ErrorEnvelope {
    ErrorEnvelope {
        code: "backup.preview_changed".into(),
        message: "The backup or local data changed. Preview it again.".into(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

fn map_path_err(message: impl Into<String>) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "backup.path_grant".into(),
        message: message.into(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

fn backup_path_error(message: impl Into<String>) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "backup.path".into(),
        message: message.into(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

#[tauri::command(async)]
pub fn create_restore_point(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
) -> CommandResponse<()> {
    match db.snapshot_before(&paths, "manual") {
        Ok(()) => CommandResponse::success(()),
        Err(error) => CommandResponse::failure(error),
    }
}

#[tauri::command(async)]
pub fn create_backup(
    app: tauri::AppHandle,
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    app_version: Option<String>,
) -> CommandResponse<CreateBackupResult> {
    let directory = &paths.backups;
    let version = app_version.unwrap_or_else(|| app.package_info().version.to_string());
    match db.with_conn(|conn| ielts_db::create_backup_package(conn, &version)) {
        Ok(package) => {
            let stamp = chrono::DateTime::parse_from_rfc3339(&package.manifest.created_at)
                .map(|date| date.timestamp_millis())
                .unwrap_or_else(|_| chrono::Utc::now().timestamp_millis());
            let id = uuid::Uuid::new_v4();
            let path = directory.join(format!("{BACKUP_FILE_PREFIX}{stamp}-{id}.json"));
            if let Err(error) = ielts_db::write_backup_file(&package, &path) {
                if is_restore_limit(&error) {
                    return CommandResponse::failure(map_db_err(error));
                }
                return CommandResponse::failure(backup_path_error(format!(
                    "cannot write backup to {}: {error}",
                    directory.display()
                )));
            }
            tracing::info!(path = %path.display(), "backup written");
            CommandResponse::success(CreateBackupResult {
                manifest: package.manifest,
                path: path.display().to_string(),
            })
        }
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command(async)]
pub fn list_backups(
    paths: State<'_, AppPaths>,
    grants: State<'_, BackupImportGrants>,
) -> CommandResponse<Vec<BackupFileEntry>> {
    let mut entries = match paths
        .backups
        .canonicalize()
        .and_then(|dir| backup_entries(&dir, &grants))
    {
        Ok(items) => items,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return CommandResponse::failure(backup_path_error(error.to_string())),
    };
    entries.sort_by(|a, b| {
        let timestamp = |entry: &BackupFileEntry| {
            entry
                .created_at
                .as_ref()
                .or(entry.modified_at.as_ref())
                .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
        };
        timestamp(b)
            .cmp(&timestamp(a))
            .then_with(|| a.name.cmp(&b.name))
    });
    CommandResponse::success(entries)
}

fn backup_entries(dir: &Path, grants: &BackupImportGrants) -> io::Result<Vec<BackupFileEntry>> {
    let mut entries = Vec::new();
    for item in std::fs::read_dir(dir)?.flatten() {
        let candidate = item.path();
        let Ok(path) = candidate.canonicalize() else {
            continue;
        };
        let name = item.file_name().to_string_lossy().into_owned();
        let Some((source, created_at)) = restore_point(&name).filter(|_| path == candidate) else {
            continue;
        };
        let (grant_id, exceeds_restore_limit) = match grants.issue(&path) {
            Ok(grant) => (grant.grant_id, false),
            // Old exports and automatic safety snapshots are still useful in
            // startup recovery. List them without issuing a Settings grant.
            Err(error) if error.code == "backup.too_large" => (String::new(), true),
            Err(error) => {
                tracing::warn!(path = %path.display(), error = %error.message, "skipping unauthorized backup entry");
                continue;
            }
        };
        let meta = item.metadata().ok();
        let modified_at = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339());
        entries.push(BackupFileEntry {
            name,
            source,
            grant_id,
            exceeds_restore_limit,
            display_path: path.display().to_string(),
            created_at,
            modified_at,
            size_bytes: meta.map(|m| m.len()).unwrap_or(0),
        });
    }
    Ok(entries)
}

/// What a file in the backups folder says about itself: who saved it and when.
/// `None` when it is not a restore point. An export whose name was changed
/// falls back to the file's own date.
fn restore_point(name: &str) -> Option<(String, Option<String>)> {
    let date = |millis| chrono::DateTime::from_timestamp_millis(millis).map(|at| at.to_rfc3339());
    if let Some((op, stamp)) = ielts_db::op_and_stamp_of(name) {
        return Some((op, date(stamp)));
    }
    let stem = name.strip_suffix(".json")?;
    let created_at = stem
        .strip_prefix(BACKUP_FILE_PREFIX)
        .and_then(|stem| match stem.split_once('-') {
            Some((stamp, suffix)) if uuid::Uuid::parse_str(suffix).is_ok() => Some(stamp),
            Some(_) => None,
            None => Some(stem),
        })
        .and_then(|millis| millis.parse().ok())
        .and_then(date);
    Some(("export".into(), created_at))
}

#[tauri::command(async)]
pub fn pick_backup_import_path(
    app: tauri::AppHandle,
    grants: State<'_, BackupImportGrants>,
) -> CommandResponse<Option<BackupImportGrant>> {
    let file = app
        .dialog()
        .file()
        .add_filter("IELTS Backup", &RESTORE_EXTENSIONS)
        .blocking_pick_file();
    let Some(file) = file else {
        return CommandResponse::success(None);
    };
    let path = match file.into_path() {
        Ok(path) => path,
        Err(error) => return CommandResponse::failure(map_path_err(error.to_string())),
    };
    match grants.issue(&path) {
        Ok(grant) => CommandResponse::success(Some(grant)),
        Err(error) => CommandResponse::failure(error),
    }
}

/// SQLite snapshots are converted into packages with a fresh created_at
/// (and therefore a fresh manifest checksum) on every read. Hash the actual
/// payload being imported, including attachments, without cloning it.
fn restore_source(package: &BackupPackage) -> ielts_db::DbResult<[u8; 32]> {
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &(
        package.manifest.schema_version,
        package.manifest.database_schema_version,
        &package.database,
        &package.settings,
        &package.secret_refs,
        &package.attempts,
        &package.chart_files,
    ))?;
    Ok(digest.finalize().into())
}

fn import_backup_package(
    db: &AppDb,
    paths: &AppPaths,
    grants: &BackupImportGrants,
    grant_id: &str,
    package: &BackupPackage,
    confirmed: Option<RestorePlan>,
) -> Result<FileImportReport, ErrorEnvelope> {
    let source = restore_source(package).map_err(map_db_err)?;
    // Keep the lock through commit so the snapshot captures the exact state
    // the restore replaces. VACUUM INTO runs after the dry-run rollback.
    let conn = db.lock_conn().map_err(map_db_err)?;
    let target_version = grants.target_version(db).map_err(map_db_err)?;
    if confirmed.as_ref().is_some_and(|plan| plan.source != source || plan.target_version != target_version) {
        return Err(restore_changed());
    }
    let restore = |dry_run| {
        let expected = confirmed.as_ref().map(|plan| plan.unavailable_reading_assets.as_slice());
        let report = ielts_db::import_backup_with_reading_check(&conn, package, dry_run, expected)
            .map_err(map_db_err)?;
        if expected.is_some_and(|ids| ids != report.unavailable_reading_assets.as_slice()) {
            return Err(restore_changed());
        }
        Ok(report)
    };
    let report = restore(true)?;
    if !report.ok {
        return Ok(FileImportReport::Restore { report, restore_plan_id: None });
    }
    if grants.target_version(db).map_err(map_db_err)? != target_version {
        return Err(restore_changed());
    }
    if confirmed.is_none() {
        let id = grants.bind_restore(grant_id, source, target_version, report.unavailable_reading_assets.clone())?;
        return Ok(FileImportReport::Restore { report, restore_plan_id: Some(id) });
    }
    db.snapshot_before_locked(&conn, paths, "restore")?;
    if grants.target_version(db).map_err(map_db_err)? != target_version {
        return Err(restore_changed());
    }
    let report = restore(false)?;
    Ok(FileImportReport::Restore { report, restore_plan_id: None })
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum FileImportReport {
    Restore {
        #[serde(flatten)]
        report: ImportBackupReport,
        #[serde(rename = "restorePlanId", skip_serializing_if = "Option::is_none")]
        restore_plan_id: Option<String>,
    },
    Preview {
        #[serde(rename = "atlasPlanId")]
        atlas_plan_id: String,
        format: &'static str,
        counts: ZyzImportCounts,
    },
    Appended {
        appended: ZyzImportResult,
    },
}

enum SelectedImport {
    Restore(BackupPackage),
    History(String),
}

fn selected_import(path: &Path) -> ielts_db::DbResult<SelectedImport> {
    use std::io::{Read, Seek};

    if path.metadata()?.len() > MAX_BACKUP_BYTES {
        return Err(restore_limit_error().into());
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return ielts_db::read_restore_point(path).map(SelectedImport::Restore);
    }
    let mut file = std::fs::File::open(path)?;
    let mut reader = io::BufReader::new((&mut file).take(MAX_BACKUP_BYTES + 1));
    let parsed = ielts_db::parse_backup_reader(&mut reader);
    if reader.get_ref().limit() == 0 {
        return Err(restore_limit_error().into());
    }
    drop(reader);
    let error = match parsed {
        Ok(package) => return Ok(SelectedImport::Restore(package)),
        Err(error) => error,
    };

    // Atlas/PASSAGE plans bind the exact original text. Only that smaller
    // format needs a string, and an invalid EVO package must stay an error.
    if file.metadata()?.len() > zyz_import::MAX_PAYLOAD_BYTES as u64 {
        return Err(ielts_db::DbError::Validation(format!(
            "{error}. Atlas and PASSAGE imports are limited to 64 MiB"
        )));
    }
    file.rewind()?;
    let mut raw = String::new();
    file.take(zyz_import::MAX_PAYLOAD_BYTES as u64 + 1).read_to_string(&mut raw)?;
    #[derive(serde::Deserialize)]
    struct EvoHeader {
        #[serde(rename = "manifest")]
        _manifest: serde::de::IgnoredAny,
    }
    if raw.len() > zyz_import::MAX_PAYLOAD_BYTES
        || serde_json::from_str::<EvoHeader>(raw.trim_start_matches('\u{feff}')).is_ok()
    {
        return Err(error);
    }
    Ok(SelectedImport::History(raw))
}

fn import_history(
    db: &AppDb,
    paths: &AppPaths,
    raw: &str,
    dry_run: bool,
    plan_id: Option<&str>,
) -> Result<FileImportReport, ErrorEnvelope> {
    let conn = db.lock_conn().map_err(map_db_err)?;
    let preview = zyz_import::preview_history(&conn, raw).map_err(map_db_err)?;
    if dry_run {
        return Ok(FileImportReport::Preview {
            atlas_plan_id: preview.plan_id,
            format: preview.format,
            counts: preview.counts,
        });
    }
    if Some(preview.plan_id.as_str()) != plan_id {
        return Err(restore_changed());
    }
    if preview.counts.ready > 0 {
        db.snapshot_before_locked(&conn, paths, "import")?;
    }
    let appended = zyz_import::commit_history(&conn, raw, &preview.plan_id).map_err(map_db_err)?;
    if appended.imported > 0 {
        crate::app::request_daily_rescan();
    }
    Ok(FileImportReport::Appended { appended })
}

fn import_selected(
    db: &AppDb,
    paths: &AppPaths,
    grants: &BackupImportGrants,
    grant_id: &str,
    dry_run: bool,
    atlas_plan_id: Option<&str>,
    restore_plan_id: Option<&str>,
) -> Result<FileImportReport, ErrorEnvelope> {
    // Consume on every commit attempt, including stale or mismatched plans.
    let grant = grants.resolve(grant_id, !dry_run).map_err(map_path_err)?;
    let selected = selected_import(&grant.path)
        .map_err(|error| if dry_run { map_db_err(error) } else { restore_changed() })?;
    match selected {
        SelectedImport::History(raw) if restore_plan_id.is_none() && grant.restore.is_none() => {
            import_history(db, paths, &raw, dry_run, atlas_plan_id)
        }
        SelectedImport::Restore(package) if atlas_plan_id.is_none() => {
            let confirmed = if dry_run {
                None
            } else {
                Some(grant.restore.filter(|plan| Some(plan.id.as_str()) == restore_plan_id)
                    .ok_or_else(restore_changed)?)
            };
            import_backup_package(db, paths, grants, grant_id, &package, confirmed)
        }
        _ => Err(restore_changed()),
    }
}

#[tauri::command(async)]
pub fn import_backup_path(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    vault: State<'_, AppVault>,
    grants: State<'_, BackupImportGrants>,
    sync: State<'_, crate::device_sync::SyncService>,
    grant_id: String,
    dry_run: bool,
    atlas_plan_id: Option<String>,
    restore_plan_id: Option<String>,
) -> CommandResponse<FileImportReport> {
    let result = import_selected(
        &db, &paths, &grants, &grant_id, dry_run,
        atlas_plan_id.as_deref(), restore_plan_id.as_deref(),
    ).and_then(|result| {
        let FileImportReport::Restore { mut report, restore_plan_id } = result else {
            return Ok(result);
        };
        if report.ok && report.secret_refs_imported > 0 {
            report.warnings.push(
                "备份只包含 API Key 的引用，不包含密钥本身：同一设备且本机凭据记录仍在时可继续使用；换设备后必须重新填写 API Key。"
                    .into(),
            );
        }
        if report.ok && !dry_run {
            crate::app::startup::restore_authored_files(&paths, &db);
            match crate::ai::list_ai_configs_with_vault(db.inner(), vault.inner()) {
                Ok(configs) => {
                    let unavailable = configs.iter().filter(|config| !config.has_secret).count();
                    if unavailable > 0 {
                        report.warnings.push(format!(
                            "恢复后有 {unavailable} 个 AI 配置在本机没有可用 API Key，已取消默认状态，重新填写后才能评测。"
                        ));
                    }
                }
                Err(_) => {
                    // `import_backup` has already committed its validated
                    // snapshot. Never turn that into a false failed restore;
                    // instead disable AI until the user repairs the metadata.
                    db.with_conn(|conn| ielts_db::set_default_ai_config(conn, None))
                        .map_err(map_db_err)?;
                    report.warnings.push(
                        "恢复后的 AI 配置无法在本机验证，已取消默认状态；请在设置中检查并重新填写 API Key。"
                            .into(),
                    );
                }
            }
            crate::app::request_daily_rescan();
            sync.prune_soon();
        }
        Ok(FileImportReport::Restore { report, restore_plan_id })
    });
    match result {
        Ok(report) => CommandResponse::success(report),
        Err(error) => CommandResponse::failure(error),
    }
}

#[cfg(test)]
mod tests {
    include!("../../../developer/tests/rust/atlas_backup.rs");
    include!("../../../developer/tests/rust/restore_confirmation.rs");
    use super::{backup_entries, import_selected, restore_point, BackupImportGrants};
    use crate::app::state::test_support::{test_db, test_paths};
    use std::{fs, time::Duration};

    #[test]
    fn preview_and_rejection_leave_no_snapshot_and_restore_saves_the_preimage() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let db = test_db(dir.path());
        let package = db
            .with_conn(|conn| {
                ielts_db::upsert_setting(conn, "ui", "theme", &serde_json::json!("light"))?;
                let package = ielts_db::create_backup_package(conn, "t")?;
                ielts_db::upsert_setting(conn, "ui", "theme", &serde_json::json!("dark"))?;
                Ok(package)
            })
            .unwrap();
        let mut tampered = package.clone();
        tampered.manifest.checksum_sha256 = "tampered".into();
        let grants = BackupImportGrants::default();
        let file = dir.path().join("selection.json");
        ielts_db::write_backup_file(&tampered, &file).unwrap();
        let grant = grants.issue(&file).unwrap().grant_id;
        let (rejected, plan) = preview_restore(&db, &paths, &grants, &grant);
        assert!(!rejected.ok);
        assert!(plan.is_none());
        assert!(!paths.backups.exists());

        fs::write(&file, serde_json::to_vec(&package).unwrap()).unwrap();
        let (preview, plan) = preview_restore(&db, &paths, &grants, &grant);
        assert!(preview.ok && preview.dry_run);
        assert!(!paths.backups.exists());

        let restored = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap();
        assert!(restored.ok && !restored.dry_run);
        assert!(commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).is_err());
        let snapshots: Vec<_> = fs::read_dir(&paths.backups)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(snapshots.len(), 1, "{snapshots:?}");
        let name = snapshots[0].file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("pre-restore-"), "{name}");
        let snapshot =
            ielts_db::open_connection(&ielts_db::DbOpenOptions::read_only(&snapshots[0])).unwrap();
        let saved = ielts_db::get_setting(&snapshot, "ui", "theme")
            .unwrap()
            .unwrap();
        let live = db
            .with_conn(|conn| ielts_db::get_setting(conn, "ui", "theme"))
            .unwrap()
            .unwrap();
        assert_eq!(saved.value, serde_json::json!("dark"));
        assert_eq!(live.value, serde_json::json!("light"));
    }

    #[test]
    fn exports_and_snapshots_share_one_list_and_one_restore() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        paths.ensure_layout().unwrap();
        let db = test_db(dir.path());
        let theme = |value: &str| {
            db.with_conn(|conn| {
                ielts_db::upsert_setting(conn, "ui", "theme", &serde_json::json!(value))
            })
            .unwrap();
        };
        theme("light");
        crate::app::backup_safety::run_daily_snapshot(&db, &paths, chrono::Local::now()).unwrap();
        theme("sepia");
        let package = db
            .with_conn(|conn| ielts_db::create_backup_package(conn, "t"))
            .unwrap();
        ielts_db::write_backup_file(&package, &paths.backups.join("ielts-evo-backup-5.json"))
            .unwrap();
        theme("dark");
        fs::write(paths.backups.join("notes.txt"), b"not a restore point").unwrap();
        fs::write(paths.backups.join("pre-daily-7.db.tmp"), b"half written").unwrap();

        let grants = BackupImportGrants::default();
        let folder = paths.backups.canonicalize().unwrap();
        let entries = backup_entries(&folder, &grants).unwrap();
        assert_eq!(entries.len(), 2, "{entries:?}");
        for (source, value) in [("daily", "light"), ("export", "sepia")] {
            let entry = entries.iter().find(|entry| entry.source == source).unwrap();
            assert!(entry.created_at.is_some());
            let (report, plan) = preview_restore(&db, &paths, &grants, &entry.grant_id);
            assert!(report.ok && report.dry_run);
            let restored = commit_restore(&db, &paths, &grants, &entry.grant_id, plan.as_deref()).unwrap();
            assert!(restored.ok && !restored.dry_run);
            let live = db
                .with_conn(|conn| ielts_db::get_setting(conn, "ui", "theme"))
                .unwrap();
            assert_eq!(live.unwrap().value, serde_json::json!(value));
        }
        // What each restore replaced is itself a restore point.
        let sources: Vec<_> = backup_entries(&folder, &grants)
            .unwrap()
            .into_iter()
            .map(|e| e.source)
            .collect();
        assert_eq!(
            sources.iter().filter(|source| *source == "restore").count(),
            2
        );
    }

    #[test]
    fn a_damaged_snapshot_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pre-daily-1.db");
        fs::write(&file, b"not a database").unwrap();
        assert!(ielts_db::read_restore_point(&file).is_err());
        assert_eq!(restore_point("pre-weekly-1.db").unwrap().0, "daily");
        assert!(restore_point("ielts-evo-v2.db").is_none());
    }

    #[test]
    fn snapshot_failure_aborts_restore() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let db = test_db(dir.path());
        let package = db
            .with_conn(|conn| {
                let package = ielts_db::create_backup_package(conn, "t")?;
                ielts_db::upsert_setting(conn, "ui", "theme", &serde_json::json!("dark"))?;
                Ok(package)
            })
            .unwrap();
        let grants = BackupImportGrants::default();
        let file = dir.path().join("selection.json");
        ielts_db::write_backup_file(&package, &file).unwrap();
        let grant = grants.issue(&file).unwrap().grant_id;
        let (_, plan) = preview_restore(&db, &paths, &grants, &grant);
        fs::write(&paths.backups, b"blocks snapshot directory creation").unwrap();
        let error = commit_restore(&db, &paths, &grants, &grant, plan.as_deref()).unwrap_err();
        assert_eq!(error.code, "db.snapshot_failed");
        let live = db
            .with_conn(|conn| ielts_db::get_setting(conn, "ui", "theme"))
            .unwrap()
            .unwrap();
        assert_eq!(live.value, serde_json::json!("dark"));
    }

    #[test]
    fn backup_grants_expire_and_are_consumed() {
        let path = std::env::temp_dir().join(format!(
            "ielts-evo-backup-grant-{}.json",
            uuid::Uuid::new_v4()
        ));
        fs::write(&path, b"{}").unwrap();
        let grants = BackupImportGrants::default();

        let grant = grants
            .issue_with_ttl(&path, Duration::from_secs(60))
            .unwrap();
        assert_eq!(
            grants.resolve(&grant.grant_id, false).unwrap().path,
            path.canonicalize().unwrap()
        );
        assert!(grants.resolve(&grant.grant_id, true).is_ok());
        assert!(grants.resolve(&grant.grant_id, false).is_err());

        let expired = grants.issue_with_ttl(&path, Duration::ZERO).unwrap();
        assert!(grants.resolve(&expired.grant_id, false).is_err());
        assert!(grants.resolve("forged", false).is_err());
        let _ = fs::remove_file(path);
    }
}
