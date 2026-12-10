//! Read the last backup layout that carried `writing_prompts`.

use super::{create_backup_package, restore_snapshot, validate_columns, validate_payload};
use crate::migrate::{migrate, migrate_through};
use crate::sqlite::{DbError, DbResult};
use ielts_domain::dto::BackupPackage;
use rusqlite::Connection;

pub(super) const FORMAT: u32 = 28;
pub(super) const WRITING_PROMPT_MAX_CHARS: usize = 256 * 1024;

// This is the format-28 allowlist, independent of the current schema.
const TABLES: &[&str] = &[
    "practice_assets",
    "writing_topics",
    "writing_prompts",
    "reading_suites",
    "attempts",
    "attempt_answers",
    "attempt_annotations",
    "writing_evaluations",
    "writing_drafts",
    "attempt_idempotency",
    "evaluation_events",
    "reading_suite_items",
    "remote_reading_suites",
    "remote_reading_suite_snapshots",
    "remote_reading_suite_parts",
    "endless_sessions",
    "reading_timer_states",
    "mode_idempotency",
    "coach_threads",
    "coach_messages",
    "coach_feedback",
    "coach_reask_links",
    "coach_strategy_assignments_v0",
    "agent_runs",
    "agent_tool_calls",
    "agent_context_snapshots",
    "learning_events",
    "explicit_user_preferences",
    "memory_items",
    "memory_evidence",
    "daily_journals",
    "dream_runs",
    "memory_mutations",
    "background_jobs",
    "weekly_digests",
    "soul_revisions",
    "memory_relations",
    "memory_feedback",
    "agent_threads",
    "agent_messages",
    "agent_checkpoints",
    "study_plans",
    "study_plan_items",
    "agent_action_approvals",
    "vocabulary_items",
    "vocabulary_review_state",
    "vocabulary_list_metadata",
    "vocabulary_review_receipts",
    "vocabulary_books",
    "vocabulary_book_units",
    "vocabulary_book_entries",
    "dictionary_entries",
    "settings",
];

pub(super) fn upgrade(package: &BackupPackage) -> DbResult<BackupPackage> {
    let version = package.manifest.database_schema_version;
    if !matches!(version, 1 | 2) {
        return Err(DbError::Validation(format!(
            "unsupported backup database schema {version} for format {FORMAT}; expected 1 or 2"
        )));
    }
    validate_payload(package, TABLES)?;

    // Check the original SQLite constraints before migration. The staging
    // database is in memory, so conversion never modifies the live database.
    let mut staging = Connection::open_in_memory()?;
    staging.execute_batch("PRAGMA foreign_keys = ON;")?;
    migrate_through(&mut staging, i64::from(version))?;
    validate_columns(&staging, package, version == 2)?;
    let tx = staging.transaction()?;
    restore_snapshot(&tx, package, TABLES)?;
    tx.commit()?;

    migrate(&mut staging)?;
    create_backup_package(&staging, &package.manifest.app_version)
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/legacy_backup_v28.rs"]
mod tests;
