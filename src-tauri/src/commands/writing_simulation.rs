use ielts_db::writing::simulation::{
    get_writing_simulation, list_writing_simulations, save_writing_simulation,
    start_writing_simulation, submit_writing_simulation, SaveWritingSimulation,
    StartWritingSimulation, SubmitWritingSimulation, WritingSimulationList,
    WritingSimulationResponse,
};
use ielts_db::{DbError, DbResult};
use ielts_domain::dto::CommandResponse;
use ielts_domain::ErrorEnvelope;
use tauri::State;

use crate::app::state::AppDb;

fn response<T>(result: DbResult<T>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => {
            let code = if matches!(&error, DbError::WritingSimulationRevisionConflict) {
                "writing.simulation_revision_conflict"
            } else {
                "writing.simulation_error"
            };
            CommandResponse::failure(ErrorEnvelope::new(code, error.to_string(), false))
        }
    }
}

#[tauri::command]
pub fn writing_simulation_start(
    db: State<'_, AppDb>,
    cmd: StartWritingSimulation,
) -> CommandResponse<WritingSimulationResponse> {
    response(db.with_conn(|conn| start_writing_simulation(conn, &cmd)))
}

#[tauri::command]
pub fn writing_simulation_get(
    db: State<'_, AppDb>,
    simulation_id: String,
) -> CommandResponse<WritingSimulationResponse> {
    response(db.with_conn(|conn| get_writing_simulation(conn, &simulation_id)))
}

#[tauri::command]
pub fn writing_simulation_list(
    db: State<'_, AppDb>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> CommandResponse<WritingSimulationList> {
    response(
        db.with_conn(|conn| {
            list_writing_simulations(conn, limit.unwrap_or(20), offset.unwrap_or(0))
        }),
    )
}

#[tauri::command]
pub fn writing_simulation_save(
    db: State<'_, AppDb>,
    cmd: SaveWritingSimulation,
) -> CommandResponse<WritingSimulationResponse> {
    response(db.with_conn(|conn| save_writing_simulation(conn, &cmd)))
}

#[tauri::command]
pub fn writing_simulation_submit(
    db: State<'_, AppDb>,
    cmd: SubmitWritingSimulation,
) -> CommandResponse<WritingSimulationResponse> {
    response(db.with_conn(|conn| submit_writing_simulation(conn, &cmd)))
}
