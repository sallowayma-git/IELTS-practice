use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;

use ielts_db::{migrate_with_snapshot, open_connection, DbOpenOptions, DbResult, SecretVault};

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

        Self {
            app_data,
            logs,
            backups,
            imports,
            exports,
            diagnostics,
            db_dir,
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
        ] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn v2_db_path(&self) -> PathBuf {
        self.db_dir.join("ielts-practice-v2.db")
    }

    pub fn vault_path(&self) -> PathBuf {
        self.app_data.join("secrets").join("vault.json")
    }
}

/// Process-local SQLite handle. Commands take short-lived locks.
pub struct AppDb {
    conn: Arc<Mutex<rusqlite::Connection>>,
    pub(crate) subscriptions: crate::ai::subscription::SubscriptionRegistry,
    pub path: PathBuf,
}

impl AppDb {
    pub fn open(paths: &AppPaths) -> DbResult<Self> {
        paths.ensure_layout().map_err(ielts_db::DbError::Io)?;
        let path = paths.v2_db_path();
        let mut conn = open_connection(&DbOpenOptions::create(&path))?;
        // A pending migration rewrites the user's file, so it is preceded by a
        // snapshot; if the snapshot cannot be written the migration never runs.
        migrate_with_snapshot(&mut conn, &paths.backups)?;
        Ok(Self::with_connection(conn, path))
    }

    /// Pre-destructive snapshot (`VACUUM INTO backups/pre-<op>-<ms>.db`). The
    /// caller must not run the destructive work when this fails.
    pub(crate) fn snapshot_before(&self, paths: &AppPaths, op: &str) -> Result<(), ielts_domain::ErrorEnvelope> {
        self.with_conn(|conn| ielts_db::snapshot_before(conn, &paths.backups, op))
            .map(|_| ())
            .map_err(|error| ielts_domain::ErrorEnvelope {
                code: "db.snapshot_failed".into(),
                message: format!("nothing was changed: the safety snapshot failed ({error})"),
                retryable: true,
                context: None,
                cause_id: None,
            })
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
        let guard = self
            .conn
            .lock()
            .map_err(|_| ielts_db::DbError::Message("db lock poisoned".into()))?;
        f(&guard)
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
            conn,
            path,
        }
    }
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

pub struct AppVault(pub SecretVault);

impl AppVault {
    pub fn open(paths: &AppPaths) -> DbResult<Self> {
        Ok(Self(SecretVault::open(paths.vault_path())?))
    }
}

fn default_app_data_dir() -> PathBuf {
    if let Some(base) = std::env::var_os("APPDATA") {
        return PathBuf::from(base).join("IELTS Practice");
    }
    if let Some(base) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(base).join("ielts-practice");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("IELTS Practice");
    }
    std::env::temp_dir().join("ielts-practice")
}
