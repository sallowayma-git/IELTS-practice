//! Suite / endless / memorize / timer Tauri commands (Phase 7).

use ielts_domain::dto::CommandResponse;
use ielts_domain::ErrorEnvelope;
use tauri::State;

use crate::app::state::AppDb;
use ielts_db::{
    advance_endless, cancel_endless, cancel_suite, create_endless_session, create_memorize_session,
    create_suite_session, finish_memorize_session, get_endless_session, get_suite_session,
    save_endless_passage_draft, submit_endless_passage_with_revisions, submit_suite_passage_with_revisions,
    AdvanceEndlessCommand, CreateEndlessCommand, CreateMemorizeCommand, CreateSuiteCommand,
    EndlessSession, MemorizeSession, ReadingSuiteSession, SaveEndlessPassageDraftCommand,
    SaveEndlessPassageDraftResult, SaveSuitePassageDraftCommand, SaveSuitePassageDraftResult,
    SubmitEndlessCommand, SubmitEndlessResult, SubmitSuitePassageCommand, SubmitSuitePassageResult,
    TimerState,
};

fn map_err(err: ielts_db::DbError) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "modes.error".into(),
        message: err.to_string(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

#[tauri::command]
pub fn suite_prepare(db: State<'_, AppDb>, cmd: ielts_db::PrepareSuiteCommand) -> CommandResponse<ielts_db::PreparedSuite> {
    match db.with_conn(|conn| ielts_db::prepare_suite(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_start(db: State<'_, AppDb>, cmd: ielts_db::StartSuiteCommand) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::start_suite(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_save_progress(db: State<'_, AppDb>, cmd: ielts_db::SuiteProgressCommand) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::save_suite_progress(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_submit_all(db: State<'_, AppDb>, cmd: ielts_db::SubmitSuiteCommand) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::submit_suite_all(conn, &cmd)) {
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
pub fn suite_create(
    db: State<'_, AppDb>,
    cmd: CreateSuiteCommand,
) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| create_suite_session(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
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
pub fn suite_submit_passage(
    db: State<'_, AppDb>,
    cmd: SubmitSuitePassageCommand,
    revisions: Option<ielts_db::reading::attempt::Revisions>,
) -> CommandResponse<SubmitSuitePassageResult> {
    match db.with_conn(|conn| submit_suite_passage_with_revisions(conn, &cmd, revisions.as_ref())) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_save_passage_draft(
    db: State<'_, AppDb>,
    cmd: SaveSuitePassageDraftCommand,
) -> CommandResponse<SaveSuitePassageDraftResult> {
    match db.with_conn(|conn| ielts_db::save_suite_passage_draft(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn suite_cancel(
    db: State<'_, AppDb>,
    suite_id: String,
) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| cancel_suite(conn, &suite_id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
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
pub fn suite_get_review(db: State<'_, AppDb>, suite_id: String) -> CommandResponse<serde_json::Value> {
    match db.with_conn(|conn| ielts_db::get_suite_review(conn, &suite_id)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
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
pub fn suite_restart(db: State<'_, AppDb>, cmd: ielts_db::RestartSuiteCommand) -> CommandResponse<ReadingSuiteSession> {
    match db.with_conn(|conn| ielts_db::restart_suite(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}
#[tauri::command]
pub fn reading_suite_owner(db: State<'_, AppDb>, attempt_id: String) -> CommandResponse<Option<String>> {
    match db.with_conn(|conn| ielts_db::suite_for_attempt(conn, &attempt_id)) {
        Ok(v) => CommandResponse::success(v), Err(e) => CommandResponse::failure(map_err(e)),
    }
}
