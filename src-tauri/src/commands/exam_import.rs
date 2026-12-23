//! PDF import: recognise the pages with the learner's AI, save editable drafts.
//! Page text and pictures are never logged.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ielts_application::exam_import::{
    recognise, validate, ImportInput, ImportProgress, ImportStage,
};
use ielts_application::ApplicationError;
use ielts_domain::authored::AuthoredPaper;
use ielts_domain::ErrorEnvelope;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::State;
use tokio::sync::Notify;

use crate::ai::{is_provider_missing, load_runtime};
use crate::app::state::{AppDb, AppVault};

static RUNNING: Mutex<BTreeMap<String, Arc<Notify>>> = Mutex::new(BTreeMap::new());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    exam_ids: Vec<String>,
}

/// A running import's place in `RUNNING`, freed on every way out.
struct Running {
    id: String,
    cancel: Arc<Notify>,
}

impl Running {
    fn register(id: &str) -> Result<Self, ErrorEnvelope> {
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        if running.contains_key(id) {
            return Err(ErrorEnvelope::new("import.invalid_input", "import already running", false));
        }
        let cancel = Arc::new(Notify::new());
        running.insert(id.to_string(), Arc::clone(&cancel));
        Ok(Self { id: id.to_string(), cancel })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.id);
    }
}

#[tauri::command]
pub async fn exam_import_run(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    input: ImportInput,
    on_event: Channel<ImportProgress>,
) -> Result<ImportResult, ErrorEnvelope> {
    validate(&input).map_err(ApplicationError::into_envelope)?;
    let running = Running::register(&input.import_id)?;
    let report = |stage: ImportStage, done: u32, total: u32| {
        let _ = on_event.send(ImportProgress { stage, done, total });
    };
    let pages = input.pages.len() as u32;
    report(ImportStage::Reading, pages, pages);
    let runtime = load_runtime(&db, &vault).map_err(|error| {
        let code = if is_provider_missing(&error) { "import.no_ai" } else { "ai.configuration" };
        ErrorEnvelope::new(code, error.to_string(), false)
    })?;
    let mut progress = |done: u32, total: u32| report(ImportStage::Recognising, done, total);
    // Dropping the recognition future aborts the request in flight.
    let papers = tokio::select! {
        biased;
        _ = running.cancel.notified() => {
            return Err(ErrorEnvelope::new("import.cancelled", "import cancelled", false));
        }
        result = recognise(&runtime, &input, &mut progress) => {
            result.map_err(ApplicationError::into_envelope)?
        }
    };
    report(ImportStage::Saving, 0, papers.len() as u32);
    let exam_ids = save(&db, &papers)?;
    report(ImportStage::Saving, papers.len() as u32, papers.len() as u32);
    Ok(ImportResult { exam_ids })
}

/// All drafts or none.
fn save(db: &AppDb, papers: &[AuthoredPaper]) -> Result<Vec<String>, ErrorEnvelope> {
    db.with_conn(|conn| {
        let transaction = conn.unchecked_transaction()?;
        let ids = papers
            .iter()
            .map(|paper| ielts_db::authoring::create(&transaction, paper))
            .collect::<Result<Vec<_>, _>>()?;
        transaction.commit()?;
        Ok(ids)
    })
    .map_err(|error| ErrorEnvelope::new("import.save_failed", error.to_string(), false))
}

#[tauri::command]
pub fn exam_import_cancel(import_id: String) -> Result<(), ErrorEnvelope> {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(cancel) = running.get(&import_id) {
        cancel.notify_one();
    }
    Ok(())
}
