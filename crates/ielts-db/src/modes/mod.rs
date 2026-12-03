//! Practice modes: suite / endless / memorize / timer (Phase 7).

pub mod endless;
pub mod memorize;
pub mod remote_suite;
pub mod suite;
pub mod suite_workflow;
pub mod suite_review;
pub mod timer;

pub use endless::*;
pub use memorize::*;
pub use suite::*;
pub use suite_workflow::*;
pub use suite_review::*;
pub use timer::*;
