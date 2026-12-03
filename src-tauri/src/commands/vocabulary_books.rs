use crate::app::state::AppDb;
use ielts_db::vocab::books;
use tauri::State;

#[tauri::command]
pub fn vocab_books(db: State<'_, AppDb>) -> Result<Vec<books::Book>, String> {
    db.with_conn(books::list_books).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn vocab_book_units(db: State<'_, AppDb>, book_id: String) -> Result<Vec<books::Unit>, String> {
    db.with_conn(|conn| books::list_units(conn, &book_id))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn vocab_book_words(
    db: State<'_, AppDb>,
    book_id: String,
    unit_id: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<ielts_db::VocabularyItem>, String> {
    db.with_conn(|conn| {
        books::list_words(
            conn,
            &book_id,
            unit_id.as_deref(),
            limit.unwrap_or(100),
            offset.unwrap_or(0),
        )
    })
    .map_err(|e| e.to_string())
}

/// Seed the bundled lexicon once, preserving any existing personal rows.
#[tauri::command]
pub fn vocab_initialize_core(db: State<'_, AppDb>) -> Result<(), String> {
    db.with_conn(ielts_db::vocab::core_lexicon::initialize_core_words)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn vocab_restore_progress(
    db: State<'_, AppDb>,
    progress: serde_json::Value,
) -> Result<String, String> {
    use ielts_db::vocab::progress::{self, Progress};
    if let Some(lists) = progress.get("lists") {
        let lists: Vec<Progress> =
            serde_json::from_value(lists.clone()).map_err(|error| error.to_string())?;
        let active_list = progress
            .get("activeListId")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "missing active vocabulary list".to_owned())?;
        return db
            .with_conn(|conn| progress::restore_bundle(conn, lists, active_list))
            .map_err(|error| error.to_string());
    }
    let data = serde_json::from_value(progress).map_err(|error| error.to_string())?;
    db.with_conn(|conn| progress::restore(conn, data))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn vocab_record_listening_spelling(
    db: State<'_, AppDb>,
    attempt_id: String,
    entries: Vec<ielts_db::vocab::listening_spelling::ListeningSpellingCandidate>,
) -> Result<u32, String> {
    db.with_conn(|conn| {
        ielts_db::vocab::listening_spelling::record_listening_spelling(conn, &attempt_id, &entries)
    })
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn vocab_remove_list_items(
    db: State<'_, AppDb>,
    list_id: String,
    item_id: Option<String>,
) -> Result<usize, String> {
    db.with_conn(|conn| {
        ielts_db::vocab::list_membership::remove_items(conn, &list_id, item_id.as_deref())
    })
    .map_err(|error| error.to_string())
}
