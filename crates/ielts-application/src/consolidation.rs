//! M8 memory lifecycle application service (§23.16/§23.17): user feedback on a
//! memory. Feedback archives, never deletes.

use ielts_domain::{MemoryFeedbackKind, MemoryFeedbackRecord};

use crate::ApplicationError;

/// Persistence port for the memory lifecycle.
pub trait ConsolidationStore {
    fn record_memory_feedback(
        &self,
        memory_id: &str,
        kind: MemoryFeedbackKind,
        user_id: &str,
        payload: &serde_json::Value,
        now: &str,
    ) -> Result<MemoryFeedbackRecord, ApplicationError>;
}

pub struct ConsolidationService<'a> {
    store: &'a dyn ConsolidationStore,
}

impl<'a> ConsolidationService<'a> {
    pub fn new(store: &'a dyn ConsolidationStore) -> Self {
        Self { store }
    }

    /// M8-09: record user feedback against a stable memory_id.
    pub fn record_memory_feedback(
        &self,
        memory_id: &str,
        kind: MemoryFeedbackKind,
        user_id: &str,
        payload: &serde_json::Value,
        now: &str,
    ) -> Result<MemoryFeedbackRecord, ApplicationError> {
        self.store
            .record_memory_feedback(memory_id, kind, user_id, payload, now)
    }
}
