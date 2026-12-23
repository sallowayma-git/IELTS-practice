use std::path::PathBuf;

use ielts_domain::{CommandErrorKind, ErrorEnvelope};
use rusqlite::{Connection, OpenFlags};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("migration error: {0}")]
    Migration(String),
    #[error("import error: {0}")]
    Import(String),
    #[error("新版包含正在作答的阅读题。请先处理下方练习，再安装阅读题库更新。")]
    ReadingPackBlocked(Vec<crate::reading::ReadingPackBlocker>),
    #[error("题库题目或图表已更新，请重新选择题目后提交。")]
    WritingTopicChanged,
    #[error("这条笔记或修订已更新或删除，请重新读取后再试。")]
    WritingFeedbackConflict,
    #[error("草稿已由另一份更新保存，请重读再编辑。")]
    WritingSimulationRevisionConflict,
    #[error("invalid dictation answer: {0}")]
    InvalidDictationAnswer(&'static str),
    #[error("invalid dictation answer: request ID already used")]
    DictationRequestConflict,
    #[error("validation error: {0}")]
    Validation(String),
    // Keep the legacy text for consumers that display raw errors.
    #[error("validation error: {0}")]
    Conflict(String),
    #[error("{0}")]
    Message(String),
}

pub type DbResult<T> = Result<T, DbError>;

impl DbError {
    pub fn command_kind(&self) -> CommandErrorKind {
        use rusqlite::ErrorCode::{DatabaseBusy, DatabaseLocked};
        use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
        match self {
            Self::Validation(_) | Self::InvalidDictationAnswer(_) => CommandErrorKind::InvalidInput,
            Self::Conflict(_) | Self::DictationRequestConflict
            | Self::ReadingPackBlocked(_) | Self::WritingTopicChanged
            | Self::WritingFeedbackConflict | Self::WritingSimulationRevisionConflict => {
                CommandErrorKind::Conflict
            }
            Self::Sqlite(error) if matches!(error.sqlite_error_code(), Some(DatabaseBusy | DatabaseLocked)) => {
                CommandErrorKind::Temporary
            }
            Self::Io(error) if matches!(error.kind(), Interrupted | TimedOut | WouldBlock) => {
                CommandErrorKind::Temporary
            }
            _ => CommandErrorKind::Other,
        }
    }

    pub fn into_envelope(self, code: &str) -> ErrorEnvelope {
        ErrorEnvelope::classified(code, self.to_string(), self.command_kind())
    }
}

/// Report an unrecognized text value read from a SQLite column instead of
/// silently coercing it to a default domain variant.
pub(crate) fn invalid_column_value(index: usize, value: &str, field: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        index,
        rusqlite::types::Type::Text,
        format!("invalid {field}: {value}").into(),
    )
}

#[derive(Debug, Clone)]
pub struct DbOpenOptions {
    pub path: PathBuf,
    pub create: bool,
    pub read_only: bool,
    pub busy_timeout_ms: u32,
    pub enable_wal: bool,
}

impl DbOpenOptions {
    pub fn create(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            create: true,
            read_only: false,
            busy_timeout_ms: 5_000,
            enable_wal: true,
        }
    }

    pub fn read_only(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            create: false,
            read_only: true,
            busy_timeout_ms: 5_000,
            enable_wal: false,
        }
    }
}

pub fn open_connection(opts: &DbOpenOptions) -> DbResult<Connection> {
    if let Some(parent) = opts.path.parent() {
        if opts.create {
            std::fs::create_dir_all(parent)?;
        }
    }

    let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
    if opts.read_only {
        flags |= OpenFlags::SQLITE_OPEN_READ_ONLY;
    } else {
        flags |= OpenFlags::SQLITE_OPEN_READ_WRITE;
        if opts.create {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
    }

    let conn = Connection::open_with_flags(&opts.path, flags)?;
    crate::attempts::time::register(&conn)?;
    conn.busy_timeout(std::time::Duration::from_millis(
        opts.busy_timeout_ms as u64,
    ))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    // Performance hints only. cache_size reads the schema, so on a damaged
    // file it fails; opening must still succeed so the integrity check can
    // fall back to read-only.
    let _ = conn.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA cache_size = -32000;");
    if !opts.read_only {
        conn.execute_batch("PRAGMA secure_delete = FAST;")?;
    }
    if opts.enable_wal && !opts.read_only {
        // Writes are rare and small; a committed attempt must survive power
        // loss, which WAL + NORMAL does not guarantee.
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;")?;
    }
    Ok(conn)
}

pub fn checkpoint_wal(conn: &Connection) -> DbResult<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/command_errors.rs"]
mod command_error_tests;
