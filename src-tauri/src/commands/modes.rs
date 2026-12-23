//! Suite / endless / memorize / timer Tauri commands (Phase 7).

use ielts_domain::dto::CommandResponse;
use ielts_domain::ErrorEnvelope;
use tauri::State;

use super::suite;
use crate::app::state::AppDb;
use crate::jiufen::{practice, service::Account};
use ielts_db::{
    advance_endless, cancel_endless, create_endless_session, create_memorize_session,
    finish_memorize_session, get_endless_session, get_suite_session,
    save_endless_passage_draft, submit_endless_passage_with_revisions,
    AdvanceEndlessCommand, CreateEndlessCommand, CreateMemorizeCommand,
    EndlessSession, MemorizeSession, ReadingSuiteSession, SaveEndlessPassageDraftCommand,
    SaveEndlessPassageDraftResult, SaveSuitePassageDraftCommand, SaveSuitePassageDraftResult,
    SubmitEndlessCommand, SubmitEndlessResult,
    TimerState,
};

fn map_err(err: ielts_db::DbError) -> ErrorEnvelope {
    err.into_envelope("modes.error")
}

#[tauri::command]
pub async fn suite_prepare(
    db: State<'_, AppDb>,
    account: State<'_, Account>,
    cmd: ielts_db::PrepareSuiteCommand,
    source: Option<practice::suite::PrepareCommand>,
    completed_copies: Option<Vec<String>>,
) -> Result<CommandResponse<ielts_db::PreparedSuite>, String> {
    if let Some(source) = source {
        return practice::suite::prepare(&account, &db, source, cmd).await.map(CommandResponse::success);
    }
    let owner = if cmd.sequence.is_empty() { practice::library_owner_scope(&account, &db).ok() } else { None };
    let copies = completed_copies.as_deref().unwrap_or_default();
    Ok(match db.with_conn(|conn| ielts_db::prepare_suite_with_progress(conn, &cmd, owner.as_deref(), copies)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    })
}

#[tauri::command]
pub async fn suite_submit(
    db: State<'_, AppDb>,
    account: State<'_, Account>,
    suite_id: String,
    asset_id: Option<String>,
    expected_updated_at: String,
    revisions: Option<ielts_db::reading::attempt::Revisions>,
) -> Result<suite::SuiteSubmission, String> {
    suite::submit_suite(
        &account, &db, &suite_id, asset_id.as_deref(), revisions.as_ref(), &expected_updated_at,
    ).await
}

#[tauri::command]
pub fn suite_start(db: State<'_, AppDb>, cmd: ielts_db::StartSuiteCommand) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::start_suite(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_save_progress(
    db: State<'_, AppDb>,
    cmd: ielts_db::SuiteProgressCommand,
    expected_updated_at: Option<String>,
) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::save_suite_progress_at(conn, &cmd, expected_updated_at.as_deref())) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_list_active(db: State<'_, AppDb>) -> CommandResponse<Vec<ReadingSuiteSession>> {
    match db.with_conn(ielts_db::list_active_suites) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_get(db: State<'_, AppDb>, suite_id: String) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| get_suite_session(conn, &suite_id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_save_passage_draft(
    db: State<'_, AppDb>,
    cmd: SaveSuitePassageDraftCommand,
    expected_updated_at: Option<String>,
) -> CommandResponse<SaveSuitePassageDraftResult> {
    match db.with_conn(|conn| ielts_db::save_suite_passage_draft_at(conn, &cmd, expected_updated_at.as_deref())) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub async fn suite_cancel(
    account: State<'_, Account>,
    db: State<'_, AppDb>,
    suite_id: String,
    force: Option<bool>,
    expected_updated_at: Option<String>,
    expected_sent_asset_ids: Option<Vec<String>>,
) -> Result<CommandResponse<ReadingSuiteSession>, ErrorEnvelope> {
    Ok(match suite::cancel(
        &account, &db, &suite_id, force.unwrap_or(false),
        expected_updated_at.as_deref(), expected_sent_asset_ids.as_deref(),
    ).await {
        Ok(v) => CommandResponse::success(v),
        Err(error) => CommandResponse::failure(error),
    })
}

#[tauri::command]
pub fn endless_create(
    db: State<'_, AppDb>,
    cmd: CreateEndlessCommand,
) -> CommandResponse<EndlessSession> {
    match db.with_conn(|conn| create_endless_session(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn endless_get(db: State<'_, AppDb>, session_id: String) -> CommandResponse<EndlessSession> {
    match db.with_conn(|conn| get_endless_session(conn, &session_id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn endless_list_active(db: State<'_, AppDb>) -> CommandResponse<Vec<ielts_db::ActiveEndlessSession>> {
    match db.with_conn(ielts_db::list_active_endless_sessions) {
        Ok(sessions) => CommandResponse::success(sessions),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn endless_save_passage_draft(
    db: State<'_, AppDb>,
    cmd: SaveEndlessPassageDraftCommand,
) -> CommandResponse<SaveEndlessPassageDraftResult> {
    match db.with_conn(|conn| save_endless_passage_draft(conn, &cmd)) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn endless_cancel(db: State<'_, AppDb>, session_id: String) -> CommandResponse<EndlessSession> {
    match db.with_conn(|conn| cancel_endless(conn, &session_id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn endless_advance(
    db: State<'_, AppDb>,
    cmd: AdvanceEndlessCommand,
) -> CommandResponse<EndlessSession> {
    match db.with_conn(|conn| advance_endless(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn endless_submit(
    db: State<'_, AppDb>,
    cmd: SubmitEndlessCommand,
    revisions: Option<ielts_db::reading::attempt::Revisions>,
) -> CommandResponse<SubmitEndlessResult> {
    match db.with_conn(|conn| submit_endless_passage_with_revisions(conn, &cmd, revisions.as_ref())) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn memorize_create(
    db: State<'_, AppDb>,
    cmd: CreateMemorizeCommand,
) -> CommandResponse<MemorizeSession> {
    match db.with_conn(|conn| create_memorize_session(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn memorize_finish(
    db: State<'_, AppDb>,
    attempt_id: String,
) -> CommandResponse<ielts_domain::dto::AttemptRecord> {
    match db.with_conn(|conn| finish_memorize_session(conn, &attempt_id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerReading {
    elapsed_seconds: u64,
    should_auto_submit: bool,
}

#[tauri::command]
pub fn timer_read(timer: TimerState, now_ms: i64) -> CommandResponse<TimerReading> {
    let elapsed_seconds = timer.elapsed_seconds(now_ms);
    CommandResponse::success(TimerReading {
        elapsed_seconds,
        should_auto_submit: timer.countdown_expired(elapsed_seconds),
    })
}

#[tauri::command]
pub async fn suite_get_review(
    db: State<'_, AppDb>,
    account: State<'_, Account>,
    suite_id: String,
) -> Result<CommandResponse<serde_json::Value>, ErrorEnvelope> {
    suite::review(&account, &db, &suite_id).await
        .map(CommandResponse::success)
        .map_err(map_err)
}

#[tauri::command]
pub fn suite_compare(db: State<'_, AppDb>, suite_id: String) -> CommandResponse<serde_json::Value> {
    match db.with_conn(|conn| ielts_db::compare_suites(conn, &suite_id)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_get_ai_review(db: State<'_, AppDb>, suite_id: String) -> CommandResponse<serde_json::Value> {
    match db.with_conn(|conn| ielts_db::suite_ai_review(conn, &suite_id)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub async fn suite_restart(
    db: State<'_, AppDb>,
    account: State<'_, Account>,
    cmd: ielts_db::RestartSuiteCommand,
) -> Result<CommandResponse<ReadingSuiteSession>, String> {
    match db.with_conn(|conn| ielts_db::restarted_suite(conn, &cmd)) {
        Ok(Some(prior)) => return Ok(CommandResponse::success(prior)),
        Err(e) => return Ok(CommandResponse::failure(map_err(e))),
        Ok(None) => {}
    }
    practice::suite::verify_restart(&account, &db, &cmd.suite_id).await?;
    Ok(match db.with_conn(|conn| ielts_db::restart_suite(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    })
}
#[tauri::command]
pub fn reading_suite_owner(db: State<'_, AppDb>, attempt_id: String) -> CommandResponse<Option<String>> {
    match db.with_conn(|conn| ielts_db::suite_for_attempt(conn, &attempt_id)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}
