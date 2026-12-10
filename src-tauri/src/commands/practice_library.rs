use ielts_db::practice_library::{self, LibraryFlags, LibraryProgress, UpdateLibraryFlags};
use ielts_domain::{dto::CommandResponse, Activity, ErrorEnvelope};
use tauri::{AppHandle, Manager, State};

use crate::app::state::AppDb;
use crate::jiufen::{practice, service::Account};

fn response<T>(result: ielts_db::DbResult<T>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(ErrorEnvelope {
            code: "practice_library.progress".into(),
            message: error.to_string(),
            retryable: true,
            context: None,
            cause_id: None,
        }),
    }
}

#[tauri::command]
pub fn practice_library_progress(
    app: AppHandle,
    activity: Activity,
) -> CommandResponse<Vec<LibraryProgress>> {
    let db = app.state::<AppDb>();
    let owner = practice::library_owner_scopes(&app.state::<Account>(), &db).ok();
    response(db.with_conn(|conn| {
        practice_library::get_progress(
            conn,
            activity,
            owner.as_ref().map(|item| item.0.as_str()),
            owner.as_ref().map(|item| item.1.as_str()),
        )
    }))
}

#[tauri::command]
pub fn practice_library_update_flags(
    db: State<'_, AppDb>,
    cmd: UpdateLibraryFlags,
) -> CommandResponse<LibraryFlags> {
    response(db.with_conn(|conn| practice_library::update_flags(conn, cmd)))
}
