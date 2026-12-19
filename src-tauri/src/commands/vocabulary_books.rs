use crate::app::state::{AppDb, AppPaths};
use ielts_db::vocab::books;
use tauri::State;

#[tauri::command]
pub fn vocab_merge_wordlist(
    db: State<'_, AppDb>,
    list_id: String,
    entries: Vec<ielts_db::vocab::wordlist::Entry>,
    new_list_title: Option<String>,
) -> Result<ielts_db::vocab::wordlist::MergeCounts, String> {
    db.with_conn(|conn| {
        ielts_db::vocab::wordlist::merge_into(conn, &list_id, entries, new_list_title.as_deref())
    })
        .map_err(|error| error.to_string())
}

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
pub fn vocab_book_member_ids(
    db: State<'_, AppDb>,
    book_id: String,
    unit_id: Option<String>,
) -> Result<Vec<String>, String> {
    db.with_conn(|conn| books::list_member_ids(conn, &book_id, unit_id.as_deref()))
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
    db.with_conn(|conn| {
        ielts_db::vocab::core_lexicon::initialize_core_words(conn)?;
        books::initialize_reading_book(conn)
    })
    .map_err(|err| err.to_string())
}

/// Importing a progress file replaces the target list's state, so the pre-import
/// snapshot must succeed before anything is written.
#[tauri::command]
pub fn vocab_restore_progress(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    progress: serde_json::Value,
) -> Result<String, String> {
    let conn = db.lock_conn().map_err(|error| error.to_string())?;
    db.snapshot_before_locked(&conn, &paths, "vocab-progress-import")
        .map_err(|error| error.message)?;
    ielts_db::vocab::progress::restore_payload(&conn, progress)
        .map_err(|error| error.to_string())
}

/// Imported source details of every word in every list.
#[tauri::command]
pub fn vocab_list_metadata(
    db: State<'_, AppDb>,
) -> Result<Vec<ielts_db::vocab::list_metadata::ListMetadata>, String> {
    db.with_conn(ielts_db::vocab::list_metadata::list_all)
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
