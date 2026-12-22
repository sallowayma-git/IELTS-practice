//! SQLite v2 persistence for the IELTS EVO rewrite.
//!
//! Product hot path: history, settings, writing, reading, modes, enrichment, attempts.

pub mod agent;
pub mod agent_thread;
pub mod annotations;
pub mod attempts;
pub mod authoring;
mod charts;
pub mod background_jobs;
pub mod backup;
pub mod checklist;
pub mod day_mood;
pub mod coach;
pub mod recall;
pub mod coach_feedback;
pub mod coach_signal_digest;
pub mod cognitive_read;
pub mod consolidation;
pub mod cross_module;
pub mod dictionary;
pub mod dream;
pub mod history;
pub mod practice_library;
pub mod practice_sets;
pub mod device_sync;
pub mod prompt_profiles;
pub mod mistake_book;
pub mod journal;
pub mod learning_events;
pub mod learning_observations;
pub mod learning_tools;
pub mod library_search;
pub mod reading_browse_search;
pub mod listening;
pub mod local_day;
pub mod memory;
pub mod memory_card;
pub mod memory_forgetting;
pub mod memory_provenance;
pub mod learner;
pub mod learner_dimensions;
mod practice_facts;
pub mod llm_usage;
pub mod migrate;
pub mod modes;
pub mod question_type;
pub mod transient_assets;
pub mod reading;
pub mod reading_similarity;
pub mod recent_signals;
pub mod review_queue;
pub mod review_schedule;
pub mod safety;
pub mod secrets;
pub mod settings;
pub mod soul;
pub mod sqlite;
pub mod system_context;
pub mod vocab;
pub mod weekly_pack;
pub mod weekly_report;
pub mod writing;

pub use agent::*;
pub use agent_thread::*;
pub use annotations::*;
pub use attempts::{count_attempts, ensure_asset_stub, persist_completed_attempt, upsert_attempt};
pub use background_jobs::*;
pub use backup::*;
pub use coach::*;
pub use coach_feedback::*;
pub use cognitive_read::*;
pub use consolidation::*;
pub use cross_module::*;
pub use dictionary::*;
pub use dream::*;
pub use history::*;
pub use journal::*;
pub use learning_events::*;
pub use learning_observations::*;
pub use learning_tools::*;
pub use library_search::search_practice_library;
pub use reading_similarity::{build_reading_similarity_index, reading_similar_practice, ReadingSimilarityIndex};
pub use listening::assets::{
    list_listening_assets, load_listening_payload,
    load_listening_payload_for_view, load_listening_sections, load_sections, resolve_listening_audio,
    seed_builtin_listening_pack, validate_exam_source, ListeningExamMeta, ListeningExamSourceV1,
    ListeningQuestionGroup, ListeningResourceAsset, ListeningResourceManifestV1,
    MAX_LISTENING_AUDIO_BYTES,
};
pub use listening::attempt::{
    get_open_listening_draft, save_listening_draft, submit_listening_attempt,
    ListeningDraftCommand, ListeningQuestionProgress, ListeningSubmitCommand, ListeningSubmitResult,
};
pub use memory::*;
pub use prompt_profiles::*;
pub use memory_card::{
    active_card_memory, adopt_card_memory, load_memory_card, memory_card_key, memory_card_key_for_activity, set_memory_card_state, MemoryCardSource, CARD_CONFIRMED,
    CARD_DISMISSED,
};
pub use memory_forgetting::{
    sweep_forgotten_memories, ForgetReport, IMPROVED_FORGET_DAYS, STALE_DAYS,
};
pub use memory_provenance::{memory_coach_sources, CoachMessageSource};
pub use learner::*;
pub use llm_usage::*;
pub use migrate::*;
pub use modes::*;
pub use question_type::{question_type_memories, question_type_of, question_types_for_thread, subject_key_for, QUESTION_TYPE_MEMORY_MAX};
pub use reading::*;
pub use safety::*;
pub use secrets::*;
pub use settings::*;
pub use sqlite::*;
pub use coach_signal_digest::{
    coach_signal_digest, digest_notes, payload_notes, read_coach_notes, CoachNote, NoteContent, NoteKind, NoteRange,
    SignalDigestEntry, SignalWindows, COACH_SIGNAL_WINDOWS, RECENT_SIGNAL_DURABLE_DAYS, RECENT_SIGNAL_RECENT_DAYS,
    SIGNAL_SOURCES_MAX, SIGNAL_TEXT_CHARS,
};
pub use recent_signals::{recent_signals, RECENT_SIGNAL_MAX};
pub use system_context::{build_coach_system_context, build_coach_system_context_at, coach_profile_message, COACH_PROFILE_LABEL};
pub use vocab::*;
pub use weekly_pack::*;
pub use weekly_report::{
    build_blocks, build_weekly_report, has_usable_body, list_weekly_reports, list_weekly_reports_page,
    previous_weekly_digest, project_weekly_facts, put_weekly_report, validate_narrative,
    NarrativeOutcome, SkillContext, WeekFacts, week_facts, weekly_memory_changes,
};
pub use writing::*;
