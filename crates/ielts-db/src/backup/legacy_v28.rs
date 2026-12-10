//! Read the last backup layout that carried `writing_prompts`.

use super::{
    build_backup_package, create_backup_package, restore_snapshot, validate_columns,
    validate_payload,
};
use crate::migrate::initialize_schema;
use crate::sqlite::{DbError, DbResult};
use ielts_domain::dto::BackupPackage;
use ielts_domain::{WRITING_TASK1_SCORING, WRITING_TASK2_SCORING};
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

// This table exists only in the in-memory import staging database. Its old
// constraints verify prompt rows before projecting them into current profiles.
const SOURCE_PROMPTS: &str = "
    CREATE TABLE writing_prompts (
        id TEXT PRIMARY KEY NOT NULL,
        task_type TEXT NOT NULL CHECK (task_type IN ('task1', 'task2')),
        version TEXT NOT NULL,
        body TEXT NOT NULL,
        is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE UNIQUE INDEX legacy_one_active_per_task ON writing_prompts(task_type) WHERE is_active = 1;
";

pub(super) fn from_sqlite(conn: &Connection, app_version: &str) -> DbResult<BackupPackage> {
    upgrade(&build_backup_package(conn, app_version, FORMAT, TABLES)?)
}

pub(super) fn upgrade(package: &BackupPackage) -> DbResult<BackupPackage> {
    let version = package.manifest.database_schema_version;
    if !matches!(version, 1 | 2) {
        return Err(DbError::Validation(format!(
            "unsupported backup database schema {version} for format {FORMAT}; expected 1 or 2"
        )));
    }
    validate_payload(package, TABLES)?;

    // The common tables have the same column layout as the single current
    // baseline, aside from optional chart columns in historical exports.
    let mut staging = Connection::open_in_memory()?;
    staging.execute_batch("PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY;")?;
    initialize_schema(&mut staging)?;
    staging.execute_batch(SOURCE_PROMPTS)?;
    validate_columns(&staging, package, Some(version))?;
    let tx = staging.transaction()?;
    restore_snapshot(&tx, package, TABLES)?;
    // Merge both active tasks into one profile. For an inactive-only bank,
    // an empty active profile keeps the next save from reusing an archive.
    tx.execute_batch(
        "INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at)
         SELECT 'legacy-writing:active',
                CASE WHEN MAX(is_active) = 1 THEN 'Legacy writing prompts' END,
                1,
                COALESCE(MIN(created_at) FILTER (WHERE is_active = 1), MIN(created_at)),
                COALESCE(MAX(updated_at) FILTER (WHERE is_active = 1), MAX(updated_at))
         FROM writing_prompts HAVING COUNT(*) > 0;

         INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at)
         SELECT 'legacy-writing:prompt:' || id,
                substr((CASE task_type WHEN 'task1' THEN 'Task 1: ' ELSE 'Task 2: ' END) || version, 1, 40),
                0, created_at, updated_at
         FROM writing_prompts WHERE is_active = 0;",
    )?;
    tx.execute(
        "INSERT INTO prompt_profile_items (profile_id, point_id, body, updated_at)
         SELECT CASE is_active WHEN 1 THEN 'legacy-writing:active' ELSE 'legacy-writing:prompt:' || id END,
                CASE task_type WHEN 'task1' THEN ?1 ELSE ?2 END,
                body, updated_at
         FROM writing_prompts",
        [WRITING_TASK1_SCORING, WRITING_TASK2_SCORING],
    )?;
    tx.commit()?;

    create_backup_package(&staging, &package.manifest.app_version)
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/legacy_backup_v28.rs"]
mod tests;
