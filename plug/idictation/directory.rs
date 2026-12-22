//! Small process-only cache. The containing session is replaced on disconnect,
//! verification failure or account change. Never store a paper, receipt or token.
use super::{service::{verify_source, Session}, transport};
use serde_json::Value;
use std::{collections::VecDeque, time::{Duration, Instant}};
use tauri::AppHandle;

const TTL: Duration = Duration::from_secs(60);
const CAPACITY: usize = 12;
const MAX_BYTES: usize = 512 * 1024;

struct Page {
    operation: &'static str,
    scope: Value,
    rows: Value,
    created: Instant,
}

#[derive(Default)]
pub(super) struct Directory {
    pages: VecDeque<Page>,
}

impl Directory {
    pub(super) fn get(&mut self, operation: &str, scope: &Value) -> Option<&Value> {
        self.pages.retain(|p| p.created.elapsed() < TTL);
        self.pages.iter().find(|p| p.operation == operation && p.scope == *scope).map(|p| &p.rows)
    }

    fn forget(&mut self, operation: &str, scope: &Value) {
        self.pages.retain(|p| p.operation != operation || p.scope != *scope);
    }

    pub(super) fn insert(&mut self, operation: &'static str, scope: Value, rows: Value) {
        self.forget(operation, &scope);
        if rows.to_string().len() > MAX_BYTES { return; }
        if self.pages.len() >= CAPACITY { self.pages.pop_front(); }
        self.pages.push_back(Page { operation, scope, rows, created: Instant::now() });
    }
}

// Validate the full catalog and rebuild its grants even on a cache hit. A new
// page observation has priority over a host copy from an earlier document.
pub(super) async fn load<T>(
    app: &AppHandle,
    session: &mut Session,
    operation: &'static str,
    scope: Value,
    apply: impl FnOnce(&mut Session, &Value) -> Result<T, String>,
) -> Result<T, String> {
    if !matches!(operation, "books" | "chapters" | "articleChapters" | "readingCatalog"
        | "listeningCatalog" | "listeningJijingCatalog" | "writingCatalog" | "readerCatalog"
        | "speakingPart1" | "speakingPart2" | "synonymBooks" | "synonymChapters")
    {
        return Err("此操作不能使用题源目录缓存".into());
    }
    verify_source(app, session).await.map_err(|e| format!("读取目录前核验账号失败 · {e}"))?;
    if let Some(rows) = session.directory.get(operation, &scope).cloned() {
        if !transport::has_directory(app, operation, &scope).await? {
            tracing::debug!(operation, "idictation directory hit");
            return apply(session, &rows);
        }
        session.directory.forget(operation, &scope);
    }
    let rows = transport::read(app, operation, scope.clone()).await?;
    verify_source(app, session).await.map_err(|e| format!("读取目录后核验账号失败 · {e}"))?;
    let result = apply(session, &rows).map_err(|error| {
        tracing::warn!(operation, "idictation catalog validation failed");
        error
    })?;
    session.directory.insert(operation, scope, rows);
    Ok(result)
}

#[cfg(test)]
#[path = "../../developer/tests/rust/idictation_directory.rs"]
mod tests;
