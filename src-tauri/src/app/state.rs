use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use ielts_domain::ErrorEnvelope;
use serde::Serialize;

use ielts_db::{
    initialize_schema, is_corruption, open_connection, quick_check, schema_state, DbError,
    DbOpenOptions, DbResult, SchemaState, SecretVault,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub app_data: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
    pub imports: PathBuf,
    pub exports: PathBuf,
    pub diagnostics: PathBuf,
    pub db_dir: PathBuf,
    /// Payload copies of the learner's own papers, and their recordings in `audio/`.
    pub authored: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let app_data = default_app_data_dir();
        let logs = app_data.join("logs");
        let backups = app_data.join("backups");
        let imports = app_data.join("imports");
        let exports = app_data.join("exports");
        let diagnostics = app_data.join("diagnostics");
        let db_dir = app_data.join("db");
        let authored = app_data.join("authored");

        Self {
            app_data,
            logs,
            backups,
            imports,
            exports,
            diagnostics,
            db_dir,
            authored,
        }
    }

    pub fn ensure_layout(&self) -> std::io::Result<()> {
        for dir in [
            &self.app_data,
            &self.logs,
            &self.backups,
            &self.imports,
            &self.exports,
            &self.diagnostics,
            &self.db_dir,
            &self.authored.join("audio"),
        ] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn v2_db_path(&self) -> PathBuf {
        self.db_dir.join("ielts-evo-v2.db")
    }

    pub(crate) fn database_locator(&self) -> PathBuf {
        self.db_dir.join("active-database")
    }

    pub(crate) fn restored_database_path(&self, id: uuid::Uuid) -> PathBuf {
        self.db_dir.join(format!("restored-{id}.db"))
    }

    fn active_database(&self) -> DbResult<(PathBuf, bool)> {
        match fs::read_to_string(self.database_locator()) {
            Ok(value) => {
                let id = uuid::Uuid::parse_str(value.trim())
                    .map_err(|_| DbError::Validation("invalid active database location".into()))?;
                Ok((self.restored_database_path(id), false))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok((self.v2_db_path(), true))
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn vault_path(&self) -> PathBuf {
        self.app_data.join("secrets").join("vault.json")
    }
}

/// Result of the structural check made before the database is first written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrityStatus {
    Ok,
    /// The file is damaged. It was opened read-only: never migrated, never
    /// snapshotted (rotation would evict the good copies).
    Corrupt {
        detail: String,
    },
}

/// Process-local SQLite handle. Commands take short-lived locks.
pub struct AppDb {
    conn: Arc<Mutex<rusqlite::Connection>>,
    integrity: IntegrityStatus,
    pub(crate) evaluation_cancellations: Mutex<HashMap<String, Weak<AtomicBool>>>,
    pub(crate) subscriptions: crate::ai::subscription::SubscriptionRegistry,
    pub path: PathBuf,
}

impl AppDb {
    pub fn open(paths: &AppPaths) -> DbResult<Self> {
        paths.ensure_layout().map_err(ielts_db::DbError::Io)?;
        let (path, allow_create) = paths.active_database()?;
        let (mut conn, integrity) = open_checked(&path, allow_create)?;
        if integrity == IntegrityStatus::Ok {
            upgrade(&mut conn, paths)?;
        }
        let mut db = Self::with_connection(conn, path);
        db.integrity = integrity;
        Ok(db)
    }

    pub fn integrity(&self) -> &IntegrityStatus {
        &self.integrity
    }

    /// False for a damaged database: it is open read-only and every writer
    /// (startup recovery, seeding, the daily worker, snapshots) must stay away.
    pub fn writable(&self) -> bool {
        self.integrity == IntegrityStatus::Ok
    }

    /// `Err(db.corrupt_read_only)` for a damaged database; nothing may write.
    pub(crate) fn require_writable(&self) -> Result<(), ielts_domain::ErrorEnvelope> {
        let IntegrityStatus::Corrupt { detail } = &self.integrity else {
            return Ok(());
        };
        Err(ielts_domain::ErrorEnvelope {
            code: "db.corrupt_read_only".into(),
            message: format!(
                "nothing was changed: the database is damaged and read-only ({detail})"
            ),
            retryable: false,
            context: None,
            cause_id: None,
        })
    }

    /// Pre-destructive snapshot (`VACUUM INTO backups/pre-<op>-<ms>.db`). The
    /// caller must not run the destructive work when this fails.
    pub(crate) fn snapshot_before(&self, paths: &AppPaths, op: &str) -> Result<(), ErrorEnvelope> {
        let conn = self.lock_conn().map_err(snapshot_error)?;
        self.snapshot_before_locked(&conn, paths, op)
    }

    /// Take a snapshot while the caller retains the connection lock.
    pub(crate) fn snapshot_before_locked(
        &self,
        conn: &MutexGuard<'_, rusqlite::Connection>,
        paths: &AppPaths,
        op: &str,
    ) -> Result<(), ErrorEnvelope> {
        self.require_writable()?;
        ielts_db::snapshot_before(conn, &paths.backups, op)
            .map(|_| ())
            .map_err(snapshot_error)
    }

    /// The connection behind this handle, for the AI usage ledger: it writes
    /// under the same lock without borrowing this state.
    pub(crate) fn shared_connection(&self) -> Arc<Mutex<rusqlite::Connection>> {
        Arc::clone(&self.conn)
    }

    pub fn with_conn<T>(
        &self,
        f: impl FnOnce(&rusqlite::Connection) -> DbResult<T>,
    ) -> DbResult<T> {
        let guard = self.lock_conn()?;
        f(&guard)
    }

    pub(crate) fn lock_conn(&self) -> DbResult<MutexGuard<'_, rusqlite::Connection>> {
        self.conn
            .lock()
            .map_err(|_| DbError::Message("db lock poisoned".into()))
    }

    /// Build an immutable plan on a WAL reader. Only lease recovery, any
    /// required learner projection repair, and bounded writes use the shared
    /// connection. A foreground write invalidates uncommitted pages.
    pub(crate) async fn scan_closed_days(
        &self, now: &str, include_facts: bool,
    ) -> DbResult<Option<HashMap<String, String>>> {
        if !self.writable() { return Ok(None) }
        let revision = self.with_conn(|conn| ielts_db::DailyScanRevision::begin(conn, include_facts))?;
        let Some(mut revision) = revision else { return Ok(None) };
        let path = self.path.clone();
        let now = now.to_owned();
        let mut scan = tokio::task::spawn_blocking(move || {
            let reader = open_connection(&DbOpenOptions::read_only(path))?;
            let snapshot = reader.unchecked_transaction()?;
            let plan = ielts_db::prepare_daily_scan(&snapshot, &now, include_facts)?;
            snapshot.commit()?;
            Ok::<_, DbError>(plan)
        }).await.map_err(|_| DbError::Message("daily journal reader stopped".into()))??;
        let mut prepared = HashMap::new();
        loop {
            let batch = self.with_conn(|writer| scan.apply_batch(writer, &mut revision))?;
            let Some(batch) = batch else { return Ok(None) };
            prepared.extend(batch);
            if scan.pending() == 0 { return Ok(Some(prepared)) }
            tokio::task::yield_now().await;
        }
    }

    /// Exercise search reads installed payloads using an independent snapshot
    /// so it does not hold the shared practice connection.
    pub(crate) async fn search_practice_library(
        &self,
        query: ielts_domain::SearchPracticeLibraryQuery,
    ) -> DbResult<ielts_domain::PracticeLibrarySearchResult> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || {
            let conn = open_connection(&DbOpenOptions::read_only(path))?;
            let snapshot = conn.unchecked_transaction()?;
            let result = ielts_db::search_practice_library(&snapshot, &query)?;
            snapshot.commit()?;
            Ok(result)
        })
        .await
        .map_err(|_| ielts_db::DbError::Message("practice library search worker stopped".into()))?
    }

    #[cfg(test)]
    pub(crate) fn from_test_connection(conn: rusqlite::Connection, path: PathBuf) -> Self {
        Self::with_connection(conn, path)
    }

    fn with_connection(conn: rusqlite::Connection, path: PathBuf) -> Self {
        let conn = Arc::new(Mutex::new(conn));
        Self {
            subscriptions: crate::ai::subscription::SubscriptionRegistry::new(Arc::clone(&conn)),
            evaluation_cancellations: Mutex::default(),
            conn,
            integrity: IntegrityStatus::Ok,
            path,
        }
    }
}

fn snapshot_error(error: DbError) -> ErrorEnvelope {
    let too_large = ielts_db::safety::snapshot::is_restore_limit(&error);
    ErrorEnvelope {
        code: if too_large { "backup.too_large" } else { "db.snapshot_failed" }.into(),
        message: format!("nothing was changed: the safety snapshot failed ({error})"),
        retryable: !too_large,
        context: None,
        cause_id: None,
    }
}

/// Silently bring a shipped database up to this build. The untouched original
/// is kept as `pre-migrate-*.db`; without that copy nothing is migrated.
fn upgrade(conn: &mut rusqlite::Connection, paths: &AppPaths) -> DbResult<()> {
    if let SchemaState::Upgradable(from) = schema_state(conn)? {
        let snapshot = ielts_db::snapshot_before(conn, &paths.backups, "migrate")?;
        tracing::info!(from, to = ielts_db::latest_version(), snapshot = %snapshot.display(), "upgrading database");
    }
    initialize_schema(conn)?;
    Ok(())
}

/// Open the database and check it before anything writes to it. A damaged
/// file (including one SQLite refuses to open for writing) is reopened
/// read-only so the app can still start and the user can recover the data.
fn open_checked(
    path: &std::path::Path,
    allow_create: bool,
) -> DbResult<(rusqlite::Connection, IntegrityStatus)> {
    let exists = path.try_exists()?;
    if exists {
        let reader = open_connection(&DbOpenOptions::read_only(path))?;
        if let Some(detail) = quick_check(&reader)? {
            return report_corrupt(reader, detail);
        }
        schema_state(&reader)?;
    }

    let mut options = DbOpenOptions::create(path);
    options.create = allow_create && !exists;
    match open_connection(&options) {
        Ok(conn) => Ok((conn, IntegrityStatus::Ok)),
        Err(error) if exists && is_corruption(&error) => {
            let reader = open_connection(&DbOpenOptions::read_only(path))?;
            report_corrupt(reader, error.to_string())
        }
        Err(error) => Err(error),
    }
}

fn report_corrupt(
    reader: rusqlite::Connection,
    detail: String,
) -> DbResult<(rusqlite::Connection, IntegrityStatus)> {
    tracing::error!(%detail, "database failed its integrity check; running read-only");
    Ok((reader, IntegrityStatus::Corrupt { detail }))
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::{AppDb, AppPaths};
    use std::path::Path;

    /// Every app path under `root`, so a test can see exactly what a command wrote.
    pub(crate) fn test_paths(root: &Path) -> AppPaths {
        AppPaths {
            app_data: root.into(),
            logs: root.join("logs"),
            backups: root.join("backups"),
            imports: root.join("imports"),
            exports: root.join("exports"),
            diagnostics: root.join("diagnostics"),
            db_dir: root.join("db"),
            authored: root.join("authored"),
        }
    }

    /// A migrated database file under `root`, wrapped as the app wraps it.
    pub(crate) fn test_db(root: &Path) -> AppDb {
        let path = root.join("v2.db");
        let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(&path)).unwrap();
        ielts_db::migrate(&mut conn).unwrap();
        AppDb::from_test_connection(conn, path)
    }
}

#[cfg(test)]
mod integrity_tests {
    use super::*;

    #[test]
    fn a_new_database_passes_and_a_damaged_one_opens_read_only() {
        let root = tempfile::tempdir().unwrap();
        let paths = super::test_support::test_paths(root.path());
        let db = AppDb::open(&paths).unwrap();
        assert_eq!(db.integrity(), &IntegrityStatus::Ok);
        assert!(db.writable());
        db.snapshot_before(&paths, "unit").unwrap();
        drop(db);

        let damaged = tempfile::tempdir().unwrap();
        let paths = super::test_support::test_paths(damaged.path());
        paths.ensure_layout().unwrap();
        std::fs::write(paths.v2_db_path(), vec![0x42u8; 8192]).unwrap();
        let db = AppDb::open(&paths).unwrap();
        assert!(matches!(db.integrity(), IntegrityStatus::Corrupt { .. }));
        assert!(!db.writable());
        let error = db.snapshot_before(&paths, "unit").unwrap_err();
        assert_eq!(error.code, "db.corrupt_read_only");
        assert_eq!(std::fs::read_dir(&paths.backups).unwrap().count(), 0);
    }
}

pub struct AppVault(pub SecretVault);

impl AppVault {
    pub fn open(paths: &AppPaths) -> DbResult<Self> {
        Ok(Self(SecretVault::open(paths.vault_path())?))
    }
}

fn default_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    if let Some(base) = std::env::var_os("APPDATA") {
        return PathBuf::from(base).join("IELTS EVO");
    }
    let name = if cfg!(target_os = "linux") {
        "ielts-evo"
    } else {
        "IELTS EVO"
    };
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(name)
}
