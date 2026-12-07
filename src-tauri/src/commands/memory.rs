use ielts_application::MemoryService;
use ielts_domain::{
    Activity, CommandResponse, ErrorEnvelope, ExplicitPreference, ExplicitPreferenceDelete,
    ExplicitPreferenceUpsert,
    MemoryCatalogQuery, MemoryContextPreview, MemoryContextQuery,
    MemoryArchiveCommand, MemoryForgetCommand,
};
use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::app::application_store::ApplicationStore;
use crate::app::state::AppDb;
use crate::cognitive_runtime::{RuntimeManager, RuntimeStatus};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutExplicitPreferenceInput {
    pub preference_key: String,
    #[serde(default = "default_global_scope")]
    pub scope: String,
    pub value: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteExplicitPreferenceInput {
    pub preference_key: String,
    #[serde(default = "default_global_scope")]
    pub scope: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ForgetMemoryInput {
    pub memory_id: String,
    pub expected_version: u64,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemoryContextPreviewInput {
    pub activity: Activity,
    #[serde(default)]
    pub current_instruction: Option<String>,
    #[serde(default = "default_context_limit")]
    pub limit: u32,
}

#[tauri::command]
pub async fn cognitive_runtime_status(
    runtime: State<'_, RuntimeManager>,
) -> Result<CommandResponse<RuntimeStatus>, ErrorEnvelope> {
    Ok(CommandResponse::success(runtime.status().await))
}

#[tauri::command]
pub async fn cognitive_runtime_health(
    app: AppHandle,
    runtime: State<'_, RuntimeManager>,
) -> Result<CommandResponse<RuntimeStatus>, ErrorEnvelope> {
    if let Err(error) = runtime.start(&app).await {
        return Ok(runtime_failure(error));
    }
    Ok(match runtime.health().await {
        Ok(status) => CommandResponse::success(status),
        Err(error) => runtime_failure(error),
    })
}

#[tauri::command]
pub async fn cognitive_runtime_cancel(
    runtime: State<'_, RuntimeManager>,
) -> Result<CommandResponse<RuntimeStatus>, ErrorEnvelope> {
    Ok(match runtime.cancel().await {
        Ok(()) => CommandResponse::success(runtime.status().await),
        Err(error) => runtime_failure(error),
    })
}

#[cfg(feature = "developer-tools")]
#[tauri::command]
pub async fn cognitive_runtime_restart(
    app: AppHandle,
    runtime: State<'_, RuntimeManager>,
) -> Result<CommandResponse<RuntimeStatus>, ErrorEnvelope> {
    if let Err(error) = runtime.shutdown().await {
        return Ok(runtime_failure(error));
    }
    if let Err(error) = runtime.start(&app).await {
        return Ok(runtime_failure(error));
    }
    Ok(CommandResponse::success(runtime.status().await))
}

#[tauri::command]
pub fn memory_put_explicit_preference(
    db: State<'_, AppDb>,
    input: PutExplicitPreferenceInput,
) -> CommandResponse<ExplicitPreference> {
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).put_explicit_preference(
        &ExplicitPreferenceUpsert {
            user_id: "local".into(),
            preference_key: input.preference_key,
            scope: input.scope,
            value: input.value,
            source: "user".into(),
        },
    ))
}

/// The learner's own active preferences, for the Notebook "你告诉我们的" list.
#[tauri::command]
pub fn memory_list_explicit_preferences(
    db: State<'_, AppDb>,
) -> CommandResponse<Vec<ExplicitPreference>> {
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).list_explicit_preferences("local"))
}

/// Erase one preference the learner removed. Returns whether it existed.
#[tauri::command]
pub fn memory_delete_explicit_preference(
    db: State<'_, AppDb>,
    input: DeleteExplicitPreferenceInput,
) -> CommandResponse<bool> {
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).delete_explicit_preference(
        &ExplicitPreferenceDelete {
            user_id: "local".into(),
            preference_key: input.preference_key,
            scope: input.scope,
        },
    ))
}

#[tauri::command]
pub fn memory_context_preview(
    db: State<'_, AppDb>,
    input: MemoryContextPreviewInput,
) -> CommandResponse<MemoryContextPreview> {
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).context_preview(&MemoryContextQuery {
        user_id: "local".into(),
        activity: input.activity,
        current_instruction: input.current_instruction,
        limit: input.limit,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemoryCatalogInput {
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default = "default_catalog_limit")]
    pub limit: u32,
}

fn default_catalog_limit() -> u32 {
    100
}

/// M9/18.3 product-host catalog read: governable memory items with governance
/// metadata + bounded evidence ids for the console's evolution tabs. Private
/// and restricted rows never leave the store. This is what the console reads
/// instead of the compiler-scoped `memory_context_preview`.
#[tauri::command]
pub fn memory_catalog_list(
    db: State<'_, AppDb>,
    input: MemoryCatalogInput,
) -> CommandResponse<ielts_domain::MemoryCatalog> {
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).load_catalog(&MemoryCatalogQuery {
        user_id: "local".into(),
        include_archived: input.include_archived,
        limit: input.limit,
    }))
}

#[tauri::command]
pub fn memory_archive(
    db: State<'_, AppDb>,
    input: ForgetMemoryInput,
) -> CommandResponse<()> {
    if let Err(error) = require_local_memory(db.inner(), &input.memory_id) {
        return db_failure(error);
    }
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).archive_memory(&MemoryArchiveCommand {
        memory_id: input.memory_id,
        expected_version: input.expected_version,
        actor_type: "user".into(),
        actor_id: Some("local".into()),
        reason: input.reason,
    }))
}

#[tauri::command]
pub fn memory_forget(
    db: State<'_, AppDb>,
    input: ForgetMemoryInput,
) -> CommandResponse<()> {
    if let Err(error) = require_local_memory(db.inner(), &input.memory_id) {
        return db_failure(error);
    }
    let store = ApplicationStore::new(db.inner());
    respond(MemoryService::new(&store).forget_memory(&MemoryForgetCommand {
        memory_id: input.memory_id,
        expected_version: input.expected_version,
        actor_type: "user".into(),
        actor_id: Some("local".into()),
        reason: input.reason,
    }))
}

fn respond<T>(result: Result<T, ielts_application::ApplicationError>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(
            error.code,
            error.message,
            error.retryable,
        )),
    }
}

fn require_local_memory(db: &AppDb, memory_id: &str) -> ielts_db::DbResult<()> {
    require_local_object(
        db,
        "SELECT COUNT(*) FROM memory_items WHERE id=?1 AND user_id='local'",
        memory_id,
        "memory",
    )
}

fn require_local_object(
    db: &AppDb,
    sql: &str,
    id: &str,
    label: &str,
) -> ielts_db::DbResult<()> {
    let count: i64 = db.with_conn(|conn| conn.query_row(sql, [id], |row| row.get(0)).map_err(Into::into))?;
    if count == 1 {
        Ok(())
    } else {
        Err(ielts_db::DbError::Validation(format!("{label} is not owned by the local user")))
    }
}

fn db_failure<T>(error: ielts_db::DbError) -> CommandResponse<T> {
    CommandResponse::failure(ErrorEnvelope::new("memory.persistence_failed", error.to_string(), false))
}

fn runtime_failure<T>(error: crate::cognitive_runtime::RuntimeHostError) -> CommandResponse<T> {
    CommandResponse::failure(ErrorEnvelope::new("memory.runtime_failed", error.to_string(), true))
}

fn default_global_scope() -> String {
    "global".into()
}

fn default_context_limit() -> u32 {
    50
}
