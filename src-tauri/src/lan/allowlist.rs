//! The only commands a tablet may run. Everything else is refused before it
//! reaches the desktop webview, which would allow it (forwarded calls carry
//! the main window's full permissions), so this list is the security boundary.
//!
//! Sorted, exact names. `plugin:*` and the `lan_*` commands never belong here.
//! A few commands are only safe with certain arguments; `permits` checks those
//! on the very `Value` that is forwarded, and denies anything it cannot read.

use serde_json::Value;

const ALLOWED: &[&str] = &[
    "annotation_delete",
    "annotation_list",
    "annotation_revalidate",
    "annotation_upsert",
    "background_job_status",
    "checklist",
    "coach_confirm_memory_card",
    "coach_dismiss_memory_card",
    "coach_ensure_thread",
    "coach_forget_preference",
    "coach_list_feedback",
    "coach_list_messages",
    "coach_notebook_preference_queue",
    "coach_record_feedback",
    "coach_record_reask_link",
    "coach_run",
    "companion_cancel",
    "companion_goal_undo",
    "companion_profile_get",
    "companion_schedule_undo",
    "companion_send",
    "companion_thread_delete",
    "companion_thread_get",
    "companion_thread_pin",
    "companion_thread_rename",
    "companion_threads_list",
    "day_mood_set",
    "day_moods",
    "dictionary_lookup",
    "dream_run_daily",
    "endless_advance",
    "endless_cancel",
    "endless_create",
    "endless_get",
    "endless_list_active",
    "endless_save_passage_draft",
    "endless_submit",
    "get_history_detail",
    "history_activity_days",
    "history_question_statistics",
    "history_writing_statistics",
    "jiufen_asset_payload",
    "jiufen_draft_assets",
    "jiufen_is_connected",
    "jiufen_library",
    "jiufen_listening_audio",
    "jiufen_open_unit",
    "jiufen_restore",
    "jiufen_review",
    "jiufen_study_material",
    "jiufen_submit",
    "journal_get_daily",
    "learner_model_get_review_needs",
    "learner_model_get_state",
    "learning_compare_attempts",
    "learning_events_get_evidence_by_ids",
    "learning_observations_get_by_ids",
    "list_history",
    "list_history_attempts",
    "list_settings",
    "listening_get_asset_payload",
    "listening_get_open_draft",
    "listening_list_assets",
    "listening_save_draft",
    "listening_submit_attempt",
    "memorize_create",
    "memorize_finish",
    "memory_catalog_list",
    "memory_delete_explicit_preference",
    "memory_forget",
    "memory_list_explicit_preferences",
    "memory_put_explicit_preference",
    "memory_record_feedback",
    "mistake_book_delete_reason",
    "mistake_book_get",
    "mistake_book_save_entry",
    "mistake_book_save_reason",
    "online_suite_create",
    "online_suite_get",
    "online_suite_list",
    "online_suite_restart",
    "online_suite_retry",
    "online_suite_save",
    "online_suite_submit",
    "practice_library_progress",
    "practice_library_update_flags",
    "reading_get_asset_payload",
    "reading_get_open_draft",
    "reading_get_pdf_data_url",
    "reading_get_similar_practice",
    "reading_list_assets",
    "reading_patch_answer",
    "reading_pick_practice_asset",
    "reading_save_draft",
    "reading_search_library",
    "reading_submit_attempt",
    "reading_suite_owner",
    "review_queue",
    "review_rate",
    "sentence_analysis_lookup",
    "soul_delete_revision",
    "soul_get",
    "soul_restore",
    "soul_undo",
    "soul_update",
    "suite_cancel",
    "suite_compare",
    "suite_create",
    "suite_get",
    "suite_get_ai_review",
    "suite_get_review",
    "suite_list_active",
    "suite_prepare",
    "suite_restart",
    "suite_run_ai_review",
    "suite_save_passage_draft",
    "suite_save_progress",
    "suite_start",
    "suite_submit_all",
    "suite_submit_passage",
    "timer_read",
    "upsert_setting",
    "vocab_answer_history",
    "vocab_book_member_ids",
    "vocab_book_units",
    "vocab_book_words",
    "vocab_books",
    "vocab_delete",
    "vocab_dictation_dismiss_mistakes",
    "vocab_dictation_known_ids",
    "vocab_dictation_mistake_facets",
    "vocab_dictation_mistakes",
    "vocab_dictation_set_known",
    "vocab_dictation_stats",
    "vocab_dictation_word_audio",
    "vocab_generate_story",
    "vocab_initialize_core",
    "vocab_list",
    "vocab_list_metadata",
    "vocab_merge_wordlist",
    "vocab_record_answer",
    "vocab_record_dictation_answer",
    "vocab_record_listening_spelling",
    "vocab_remove_list_items",
    "vocab_upsert",
    "vocab_wordbook_answer_summary",
    "weekly_report_current",
    "weekly_report_list",
    "writing_cancel_evaluation",
    "writing_clone_draft",
    "writing_feedback_entries_list",
    "writing_feedback_entry_delete",
    "writing_feedback_entry_save",
    "writing_generate_lexical",
    "writing_get_draft",
    "writing_get_evaluation",
    "writing_list_evaluation_events",
    "writing_save_draft",
    "writing_simulation_get",
    "writing_simulation_list",
    "writing_simulation_save",
    "writing_simulation_start",
    "writing_simulation_submit",
    "writing_start_evaluation",
    "writing_submit_attempt",
    "writing_topic_delete",
    "writing_topic_get",
    "writing_topic_import",
    "writing_topic_list",
    "writing_topic_statistics",
    "writing_topic_upsert",
];

const LISTABLE_NAMESPACES: &[&str] = &[
    "app",
    "frontend-preferences",
    "vocabulary-list-content",
    "vocabulary-list-order",
    "vocabulary-spelling",
];
/// Per-device appearance and the update check belong to the desktop.
const DESKTOP_PREFERENCES: &[&str] = &["ui-appearance", "otaAutoCheck"];
const READING_COACH_KEY: &str = "practice.readingCoach.enabled";

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn may_list_settings(args: &Value) -> bool {
    text(args, "namespace").is_some_and(|namespace| LISTABLE_NAMESPACES.contains(&namespace))
}

fn may_upsert_setting(args: &Value) -> bool {
    let Some(cmd) = args.get("cmd") else { return false };
    match (text(cmd, "namespace"), text(cmd, "key")) {
        (Some("frontend-preferences"), Some(key)) => !DESKTOP_PREFERENCES.contains(&key),
        (Some("app"), Some(key)) => key == READING_COACH_KEY,
        // Word edits; the host command checks their shape.
        (Some("vocabulary-list-content"), Some(_)) => true,
        _ => false,
    }
}

/// `enable` switches automatic saving of coach preferences: desktop only.
fn may_edit_preference_queue(args: &Value) -> bool {
    let kind = args.get("action").and_then(|action| text(action, "kind"));
    matches!(kind, Some("list" | "seen" | "undo"))
}

/// A missing `itemId` clears the whole list; the snake_case spelling is refused outright.
fn may_remove_list_items(args: &Value) -> bool {
    args.get("item_id").is_none() && text(args, "itemId").is_some_and(|id| !id.is_empty())
}

pub(crate) fn permits(cmd: &str, args: &Value) -> bool {
    if cmd.starts_with("plugin:") || ALLOWED.binary_search(&cmd).is_err() {
        return false;
    }
    match cmd {
        "list_settings" => may_list_settings(args),
        "upsert_setting" => may_upsert_setting(args),
        "coach_notebook_preference_queue" => may_edit_preference_queue(args),
        "vocab_remove_list_items" => may_remove_list_items(args),
        _ => true,
    }
}

#[cfg(test)]
pub(crate) fn listed() -> &'static [&'static str] {
    ALLOWED
}
