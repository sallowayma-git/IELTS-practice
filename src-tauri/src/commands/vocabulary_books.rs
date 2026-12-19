use crate::app::state::{AppDb, AppPaths};
use ielts_db::vocab::books;
use ielts_domain::ErrorEnvelope;
use tauri::State;

fn map_err(error: ielts_db::DbError) -> ErrorEnvelope {
    error.into_envelope("vocab.error")
}

#[tauri::command]
pub fn vocab_merge_wordlist(
    db: State<'_, AppDb>,
    list_id: String,
    entries: Vec<ielts_db::vocab::wordlist::Entry>,
    new_list_title: Option<String>,
) -> Result<ielts_db::vocab::wordlist::MergeCounts, ErrorEnvelope> {
    db.with_conn(|conn| {
        ielts_db::vocab::wordlist::merge_into(conn, &list_id, entries, new_list_title.as_deref())
    })
    .map_err(map_err)
}

#[tauri::command]
pub fn vocab_books(db: State<'_, AppDb>) -> Result<Vec<books::Book>, ErrorEnvelope> {
    db.with_conn(books::list_books).map_err(map_err)
}

#[tauri::command]
pub fn vocab_book_units(db: State<'_, AppDb>, book_id: String) -> Result<Vec<books::Unit>, ErrorEnvelope> {
    db.with_conn(|conn| books::list_units(conn, &book_id))
        .map_err(map_err)
}

#[tauri::command]
pub fn vocab_book_member_ids(
    db: State<'_, AppDb>,
    book_id: String,
    unit_id: Option<String>,
) -> Result<Vec<String>, ErrorEnvelope> {
    db.with_conn(|conn| books::list_member_ids(conn, &book_id, unit_id.as_deref()))
        .map_err(map_err)
}

#[tauri::command]
pub fn vocab_book_words(
    db: State<'_, AppDb>,
    book_id: String,
    unit_id: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<Vec<ielts_db::VocabularyItem>, ErrorEnvelope> {
    db.with_conn(|conn| {
        books::list_words(
            conn,
            &book_id,
            unit_id.as_deref(),
            limit.unwrap_or(100),
            offset.unwrap_or(0),
        )
    })
    .map_err(map_err)
}

/// Seed the bundled lexicon once, preserving any existing personal rows.
#[tauri::command]
pub fn vocab_initialize_core(db: State<'_, AppDb>) -> Result<(), ErrorEnvelope> {
    db.with_conn(|conn| {
        ielts_db::vocab::core_lexicon::initialize_core_words(conn)?;
        books::initialize_reading_book(conn)
    })
    .map_err(map_err)
}

/// Importing a progress file replaces the target list's state, so the pre-import
/// snapshot must succeed before anything is written.
#[tauri::command]
pub fn vocab_restore_progress(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    progress: serde_json::Value,
) -> Result<String, ErrorEnvelope> {
    let conn = db.lock_conn().map_err(map_err)?;
    db.snapshot_before_locked(&conn, &paths, "vocab-progress-import")?;
    ielts_db::vocab::progress::restore_payload(&conn, progress)
        .map_err(map_err)
}

/// Imported source details of every word in every list.
#[tauri::command]
pub fn vocab_list_metadata(
    db: State<'_, AppDb>,
) -> Result<Vec<ielts_db::vocab::list_metadata::ListMetadata>, ErrorEnvelope> {
    db.with_conn(ielts_db::vocab::list_metadata::list_all)
        .map_err(map_err)
}

#[tauri::command]
pub fn vocab_record_listening_spelling(
    db: State<'_, AppDb>,
    attempt_id: String,
    entries: Vec<ielts_db::vocab::listening_spelling::ListeningSpellingCandidate>,
) -> Result<u32, ErrorEnvelope> {
    db.with_conn(|conn| {
        ielts_db::vocab::listening_spelling::record_listening_spelling(conn, &attempt_id, &entries)
    })
    .map_err(map_err)
}

#[tauri::command]
pub fn vocab_remove_list_items(
    db: State<'_, AppDb>,
    list_id: String,
    item_id: Option<String>,
) -> Result<usize, ErrorEnvelope> {
    db.with_conn(|conn| {
        ielts_db::vocab::list_membership::remove_items(conn, &list_id, item_id.as_deref())
    })
    .map_err(map_err)
}
