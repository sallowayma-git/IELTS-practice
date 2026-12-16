//! Unified history Tauri commands (Phase 4).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ielts_domain::domain::Activity;
use ielts_domain::dto::{
    ClearHistoryCommand, CommandResponse, DeleteHistoryAttemptsCommand, ExportHistoryCommand,
    ExportHistoryResult, HistoryDetailResponse, IssuedClearHistoryToken, ListHistoryPage, ListHistoryQuery,
    WritingHistoryStatistics, WritingHistoryStatisticsQuery,
};
use ielts_domain::ErrorEnvelope;
use ielts_db::history::{clearable_scope, ClearScope};
use ielts_db::mistake_book::{
    self, DeleteMistakeReason, MistakeBook, MistakeReason, SaveMistakeEntry, SaveMistakeReason,
};
use tauri::{AppHandle, Manager, State};

use crate::app::state::{AppDb, AppPaths};
use crate::jiufen::{practice, service::Account};

const CLEAR_TOKEN_TTL: Duration = Duration::from_secs(120);

fn refuse(code: &str, message: impl Into<String>) -> ErrorEnvelope {
    ErrorEnvelope {
        code: code.into(),
        message: message.into(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

struct ClearTokenRecord {
    activity: Option<Activity>,
    online_owner: Option<String>,
    scope: ClearScope,
    expires_at: Instant,
}

/// Short-lived, single-use grants for `clear_history`. Issued only by
/// `history_issue_clear_token`, which the UI calls after the typed confirmation.
#[derive(Default)]
pub struct ClearHistoryTokens {
    tokens: Mutex<HashMap<String, ClearTokenRecord>>,
}

impl ClearHistoryTokens {
    fn issue(
        &self,
        activity: Option<Activity>,
        online_owner: Option<String>,
        scope: ClearScope,
    ) -> Result<(String, Instant), String> {
        self.issue_with_ttl(activity, online_owner, scope, CLEAR_TOKEN_TTL)
    }

    fn issue_with_ttl(
        &self,
        activity: Option<Activity>,
        online_owner: Option<String>,
        scope: ClearScope,
        ttl: Duration,
    ) -> Result<(String, Instant), String> {
        let token = uuid::Uuid::new_v4().to_string();
        let expires_at = Instant::now() + ttl;
        let mut tokens = self
            .tokens
            .lock()
            .map_err(|_| "clear token store is unavailable".to_string())?;
        let now = Instant::now();
        tokens.retain(|_, record| record.expires_at > now);
        tokens.insert(token.clone(), ClearTokenRecord { activity, online_owner, scope, expires_at });
        Ok((token, expires_at))
    }

    /// Consume the token. It is removed whether or not it matches, so a token is
    /// good for one attempt at one scope.
    fn consume(&self, token: &str, activity: Option<Activity>, online_owner: Option<&str>) -> Result<ClearScope, String> {
        let mut tokens = self
            .tokens
            .lock()
            .map_err(|_| "clear token store is unavailable".to_string())?;
        let record = tokens
            .remove(token)
            .ok_or("clear confirmation is missing or already used")?;
        if record.expires_at <= Instant::now() {
            return Err("clear confirmation has expired; confirm again".into());
        }
        if record.activity != activity || record.online_owner.as_deref() != online_owner {
            return Err("clear confirmation was issued for a different scope".into());
        }
        Ok(record.scope)
    }
}

pub(super) async fn online_history_owner(app: &AppHandle, db: &AppDb, activity: Option<Activity>) -> Option<String> {
    if !matches!(activity, None | Some(Activity::Reading)) {
        return None;
    }
    practice::suite_owner_scope(&app.state::<Account>(), db).await.ok()
}

/// Step two of clearing history: the UI has taken the typed confirmation and asks
/// for a token that `clear_history` will accept once.
#[tauri::command]
pub async fn history_issue_clear_token(
    app: AppHandle,
    cmd: ClearHistoryCommand,
    expected_version: Option<String>,
) -> CommandResponse<IssuedClearHistoryToken> {
    let db = app.state::<AppDb>();
    let owner = online_history_owner(&app, &db, cmd.activity).await;
    let scope = match db.with_conn(|conn| clearable_scope(conn, cmd.activity, owner.as_deref())) {
        Ok(scope) => scope,
        Err(error) => return CommandResponse::failure(map_db_err(error)),
    };
    if expected_version.is_some_and(|v| v != scope.version()) {
        return CommandResponse::failure(changed_scope());
    }
    match app.state::<ClearHistoryTokens>().issue(cmd.activity, owner, scope) {
        Ok((token, expires_at)) => {
            let ttl = expires_at.saturating_duration_since(Instant::now());
            CommandResponse::success(IssuedClearHistoryToken {
                token,
                expires_at: (chrono::Utc::now()
                    + chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::seconds(120)))
                .to_rfc3339(),
                clearable_count: scope.count,
            })
        }
        Err(message) => CommandResponse::failure(ErrorEnvelope {
            retryable: true,
            ..refuse("history.clear_token", message)
        }),
    }
}

fn map_db_err(err: ielts_db::DbError) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "db.error".into(),
        message: err.to_string(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

#[tauri::command]
pub fn list_history(
    db: State<'_, AppDb>,
    query: ListHistoryQuery,
) -> CommandResponse<ListHistoryPage> {
    match db.with_conn(|conn| ielts_db::list_history_records(conn, &query)) {
        Ok(page) => CommandResponse::success(page),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub fn history_activity_days(
    db: State<'_, AppDb>,
    start_day: Option<String>,
    end_day: Option<String>,
) -> CommandResponse<Vec<ielts_db::HistoryActivityDay>> {
    match db.with_conn(|conn| ielts_db::history_activity_days(conn, start_day.as_deref(), end_day.as_deref())) {
        Ok(days) => CommandResponse::success(days),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub fn list_history_attempts(db: State<'_, AppDb>, query: ListHistoryQuery) -> CommandResponse<ListHistoryPage> {
    match db.with_conn(|conn| ielts_db::list_history(conn, &query)) {
        Ok(page) => CommandResponse::success(page), Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub fn get_history_detail(
    db: State<'_, AppDb>,
    attempt_id: String,
) -> CommandResponse<HistoryDetailResponse> {
    match db.with_conn(|conn| ielts_db::get_history_detail(conn, &attempt_id)) {
        Ok(detail) => CommandResponse::success(detail),
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[tauri::command]
pub async fn history_writing_statistics(
    app: AppHandle,
    query: WritingHistoryStatisticsQuery,
) -> CommandResponse<WritingHistoryStatistics> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppDb>().with_conn(|conn| ielts_db::writing_history_statistics(conn, &query))
    }).await;
    match result {
        Ok(Ok(statistics)) => CommandResponse::success(statistics),
        Ok(Err(error)) => CommandResponse::failure(map_db_err(error)),
        Err(error) => CommandResponse::failure(refuse("history_statistics_failed", error.to_string())),
    }
}

#[tauri::command]
pub async fn history_question_statistics(
    app: AppHandle,
    widget: Option<ielts_db::history::WidgetQuery>,
) -> CommandResponse<serde_json::Value> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppDb>().with_conn(|conn| match widget {
            Some(query) => ielts_db::history::widget_metrics(conn, query),
            None => ielts_db::history::history_question_statistics(conn).map(|rows| serde_json::json!(rows)),
        })
    }).await;
    match result {
        Ok(Ok(data)) => CommandResponse::success(data),
        Ok(Err(error)) => CommandResponse::failure(map_db_err(error)),
        Err(error) => CommandResponse::failure(refuse("history_statistics_failed", error.to_string())),
    }
}

#[tauri::command]
pub async fn mistake_book_get(app: AppHandle, listening_fills: Option<bool>) -> CommandResponse<MistakeBook> {
    let db = app.state::<AppDb>();
    if listening_fills == Some(true) {
        return mistake_response(db.with_conn(mistake_book::get_listening_fills));
    }
    let owner = online_history_owner(&app, &db, None).await;
    mistake_response(db.with_conn(|conn| mistake_book::get(conn, owner.as_deref())))
}

#[tauri::command]
pub fn mistake_book_save_reason(
    db: State<'_, AppDb>,
    cmd: SaveMistakeReason,
) -> CommandResponse<MistakeReason> {
    mistake_response(db.with_conn(|conn| mistake_book::save_reason(conn, cmd)))
}

#[tauri::command]
pub fn mistake_book_delete_reason(
    db: State<'_, AppDb>,
    cmd: DeleteMistakeReason,
) -> CommandResponse<bool> {
    mistake_response(db.with_conn(|conn| mistake_book::delete_reason(conn, cmd)))
}

#[tauri::command]
pub async fn mistake_book_save_entry(app: AppHandle, cmd: SaveMistakeEntry) -> CommandResponse<bool> {
    let db = app.state::<AppDb>();
    let owner = online_history_owner(&app, &db, None).await;
    mistake_response(db.with_conn(|conn| mistake_book::save_entry(conn, owner.as_deref(), cmd)))
}

fn mistake_response<T>(result: ielts_db::DbResult<T>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_db_err(error)),
    }
}

/// Validate a bulk delete before anything is touched. A snapshot is taken only
/// when rows will actually go, so a rejected or empty request never evicts a
/// restore point.
fn prepare_bulk_delete(db: &AppDb, paths: &AppPaths, ids: &[String]) -> Result<(), ErrorEnvelope> {
    let deletable = db
        .with_conn(|conn| ielts_db::count_deletable_history_attempts(conn, ids))
        .map_err(map_db_err)?;
    if deletable == 0 {
        return Ok(());
    }
    db.snapshot_before(paths, "bulk-delete")
}

#[tauri::command]
pub fn delete_history_attempts(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    cmd: DeleteHistoryAttemptsCommand,
) -> CommandResponse<u32> {
    if let Err(error) = prepare_bulk_delete(&db, &paths, &cmd.attempt_ids) {
        return CommandResponse::failure(error);
    }
    match db.with_conn(|conn| ielts_db::delete_history_attempts(conn, &cmd.attempt_ids)) {
        Ok(deleted) => {
            crate::app::request_daily_rescan();
            CommandResponse::success(deleted)
        }
        Err(error) => CommandResponse::failure(map_db_err(error)),
    }
}

#[tauri::command]
pub async fn clear_history(
    app: AppHandle,
    cmd: ClearHistoryCommand,
) -> CommandResponse<u32> {
    let db = app.state::<AppDb>();
    let owner = online_history_owner(&app, &db, cmd.activity).await;
    let scope = match app.state::<ClearHistoryTokens>().consume(&cmd.token, cmd.activity, owner.as_deref()) {
        Ok(scope) => scope,
        Err(message) => return CommandResponse::failure(refuse("history.clear_token", message)),
    };
    match clear_confirmed(&db, &app.state::<AppPaths>(), cmd.activity, owner.as_deref(), scope) {
        Ok(0) => CommandResponse::success(0),
        Ok(deleted) => {
            crate::app::request_daily_rescan();
            CommandResponse::success(deleted)
        }
        Err(error) => CommandResponse::failure(error),
    }
}

fn changed_scope() -> ErrorEnvelope {
    refuse("history.scope_changed", "The selected records changed. Confirm again.")
}

fn clear_confirmed(
    db: &AppDb,
    paths: &AppPaths,
    activity: Option<Activity>,
    owner: Option<&str>,
    expected: ClearScope,
) -> Result<u32, ErrorEnvelope> {
    // The sync worker uses this writer too. Keep one lock from validation
    // through the verified backup and the deletion transaction.
    let conn = db.lock_conn().map_err(map_db_err)?;
    if clearable_scope(&conn, activity, owner).map_err(map_db_err)? != expected {
        return Err(changed_scope());
    }
    if expected.count == 0 {
        return Ok(0);
    }
    db.snapshot_before_locked(&conn, paths, "clear-history")?;
    ielts_db::clear_history_with_online(&conn, activity, owner).map_err(map_db_err)
}

#[tauri::command]
pub fn export_history(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    cmd: ExportHistoryCommand,
) -> CommandResponse<ExportHistoryResult> {
    match db.with_conn(|conn| ielts_db::export_history(conn, cmd.format, cmd.query.as_ref())) {
        Ok(mut result) => {
            // Optionally persist export under app exports dir for file dialogs later.
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
            let ext = match result.format {
                ielts_domain::dto::HistoryExportFormat::Csv => "csv",
                ielts_domain::dto::HistoryExportFormat::Markdown => "md",
                ielts_domain::dto::HistoryExportFormat::Json => "json",
            };
            let path = paths.exports.join(format!("history-{stamp}.{ext}"));
            if let Err(err) = std::fs::write(&path, result.body.as_bytes()) {
                tracing::warn!(error = %err, "failed to write history export file");
            } else {
                tracing::info!(path = %path.display(), "history export written");
            }
            // body still returned for UI download/copy
            let _ = &mut result;
            CommandResponse::success(result)
        }
        Err(e) => CommandResponse::failure(map_db_err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_token_is_single_use_and_scoped() {
        let tokens = ClearHistoryTokens::default();
        let (token, _) = tokens.issue(Some(Activity::Reading), None, ClearScope::default()).unwrap();
        assert!(tokens.consume(&token, None, None).is_err(), "wrong scope is refused");
        // The failed attempt burned the token.
        assert!(tokens.consume(&token, Some(Activity::Reading), None).is_err());

        let (token, _) = tokens.issue(None, Some("owner".into()), ClearScope::default()).unwrap();
        assert!(tokens.consume(&token, None, Some("other")).is_err());

        let (token, _) = tokens.issue(None, Some("owner".into()), ClearScope::default()).unwrap();
        assert!(tokens.consume(&token, None, Some("owner")).is_ok());
        assert!(tokens.consume(&token, None, Some("owner")).is_err(), "a token is used once");
    }

    #[test]
    fn a_rejected_bulk_delete_takes_no_snapshot() {
        use crate::app::state::test_support::{test_db, test_paths};
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let db = test_db(dir.path());
        // Unknown ids are harmless replays: nothing to delete, so no restore point.
        assert!(prepare_bulk_delete(&db, &paths, &["missing".into()]).is_ok());
        assert!(!paths.backups.exists(), "nothing deletable, so no restore point");
        // Over the cap: refused before any snapshot.
        let too_many: Vec<String> = (0..201).map(|index| format!("x{index}")).collect();
        assert!(prepare_bulk_delete(&db, &paths, &too_many).is_err());
        assert!(!paths.backups.exists(), "a rejected call must not evict restore points");
    }

    #[test]
    fn a_clear_token_expires_and_unknown_tokens_are_refused() {
        let tokens = ClearHistoryTokens::default();
        let (expired, _) = tokens.issue_with_ttl(None, None, ClearScope::default(), Duration::ZERO).unwrap();
        assert!(tokens.consume(&expired, None, None).is_err());
        assert!(tokens.consume("forged", None, None).is_err());
    }
}
