//! Vertical application use cases shared by the desktop adapters.
//!
//! This crate deliberately depends on the existing persistence contracts while
//! the migration is in progress. It never depends on Tauri, HTTP, Keyring, or
//! raw SQLite connections.

pub mod agent;
pub mod agent_thread;
pub mod coach;
pub mod coach_strategies;
mod coach_stream;
pub mod coach_feedback;
pub mod cognitive_read;
pub mod consolidation;
pub mod dream;
pub mod error;
pub mod journal;
pub mod learning_observations;
pub mod learner;
pub mod memory;
pub mod ports;
pub mod teaching_notes;
pub mod writing_anchor;
pub mod writing_evaluation;
mod writing_lexical;
mod writing_review;
mod writing_task1_bank;
mod writing_topic_bank;

pub use agent::*;
pub use agent_thread::{AgentThreadService, AgentThreadStore};
pub use coach::{parse_companion_answer, CoachService};
pub use coach_stream::AnswerStream;
pub use coach_feedback::{CoachFeedbackService, CoachFeedbackStore};
pub use cognitive_read::{CognitiveReadService, CognitiveReadStore};
pub use consolidation::{ConsolidationService, ConsolidationStore};
pub use dream::{DreamService, DreamStore, WeeklyEvidence, WEEKLY_MAX_MUTATIONS};
pub use error::ApplicationError;
pub use journal::{JournalService, JournalStore};
pub use learning_observations::{LearningObservationService, LearningObservationStore};
pub use learner::{
    LearnerModelAdminService, LearnerModelAdminStore, LearnerModelService, LearnerModelStore,
};
pub use memory::*;
pub use ports::*;
pub use writing_evaluation::{strip_fence, EvaluationBackend, StartEvaluationOutcome, WritingEvaluationService};
