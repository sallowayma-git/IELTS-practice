#[cfg(feature = "developer-tools")]
use ielts_application::LearnerModelAdminService;
use ielts_application::LearnerModelService;
use ielts_domain::{
    CommandResponse, ErrorEnvelope, LearnerStateQuery, LearnerStateSnapshot, SkillReviewNeedsQuery,
    SkillReviewNeedsSnapshot,
};
use tauri::State;

use crate::app::application_store::ApplicationStore;
use crate::app::state::AppDb;

#[tauri::command]
pub fn learner_model_get_state(
    db: State<'_, AppDb>,
    query: LearnerStateQuery,
) -> CommandResponse<LearnerStateSnapshot> {
    let store = ApplicationStore::new(db.inner());
    respond_application(LearnerModelService::new(&store).state_snapshot(&query))
}

#[tauri::command]
pub fn learner_model_get_review_needs(
    db: State<'_, AppDb>,
    query: SkillReviewNeedsQuery,
) -> CommandResponse<SkillReviewNeedsSnapshot> {
    let store = ApplicationStore::new(db.inner());
    respond_application(LearnerModelService::new(&store).review_needs(&query))
}

#[tauri::command]
#[cfg(feature = "developer-tools")]
pub fn learner_model_rebuild(
    db: State<'_, AppDb>,
) -> CommandResponse<ielts_domain::LearnerRebuildReport> {
    let store = ApplicationStore::new(db.inner());
    respond_application(LearnerModelAdminService::new(&store).rebuild())
}

#[tauri::command]
#[cfg(feature = "developer-tools")]
pub fn learner_model_verify(
    db: State<'_, AppDb>,
) -> CommandResponse<ielts_domain::LearnerVerifyReport> {
    let store = ApplicationStore::new(db.inner());
    respond_application(LearnerModelAdminService::new(&store).verify())
}

fn respond_application<T>(
    result: Result<T, ielts_application::ApplicationError>,
) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            error.code,
            error.message,
            error.retryable,
        )),
    }
}
