//! IELTS EVO domain contracts for the Rust + Tauri rewrite.
//!
//! Canonical enums, DTOs, error envelope, view models.

/// The one product identity every teaching prompt starts with. Scene-specific
/// task rules append after it, so identity wording lives in exactly one place.
pub const TEACHER_IDENTITY: &str = "You are IELTS EVO, a local-first IELTS study coach.";

pub mod authored;
pub mod cognitive_read;
pub mod coach_feedback;
pub mod companion;
pub mod consolidation;
pub mod context;
pub mod domain;
pub mod dream;
pub mod dto;
pub mod embedding;
pub mod error;
mod daily_review;
pub use daily_review::*;
pub mod journal;
pub mod agent_thread;
pub mod learner;
pub mod learning_events;
pub mod learning_tools;
pub mod library_search;
pub mod memory;
pub mod preference;
pub mod prompt_profile;
pub mod reading_similarity;
pub mod spelling_match;
pub mod srs;
pub mod teaching_note;
pub mod text_guard;
pub mod view;
pub mod weekly_report;

pub use agent_thread::*;
pub use cognitive_read::*;
pub use coach_feedback::*;
pub use consolidation::*;
pub use context::*;
pub use domain::*;
pub use dream::*;
pub use dto::*;
pub use embedding::*;
pub use error::*;
pub use journal::*;
pub use learner::*;
pub use learning_events::*;
pub use learning_tools::*;
pub use library_search::*;
pub use memory::*;
pub use preference::*;
pub use prompt_profile::*;
pub use reading_similarity::*;
pub use teaching_note::*;
pub use text_guard::*;
pub use view::*;
pub use weekly_report::*;
