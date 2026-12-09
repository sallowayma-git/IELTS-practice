//! M6 coach closed-loop application use cases.
//!
//! Records canonical coach feedback and re-ask links through a persistence
//! port. The Tauri adapter supplies the store and maps the IPC response.
//!
//! M6-07 uses repeated interaction facts as evidence for memory candidates.

use ielts_domain::{
    CoachFeedbackRecord, CoachReaskLinkRecord, RecordCoachFeedbackCommand, RecordReaskLinkCommand,
};

use crate::ApplicationError;

/// Persistence port for the M6 coach closed loop.
pub trait CoachFeedbackStore {
    fn record_coach_feedback(
        &self,
        command: &RecordCoachFeedbackCommand,
    ) -> Result<CoachFeedbackRecord, ApplicationError>;

    fn record_reask_link(
        &self,
        command: &RecordReaskLinkCommand,
    ) -> Result<CoachReaskLinkRecord, ApplicationError>;
}

pub struct CoachFeedbackService<'a> {
    store: &'a dyn CoachFeedbackStore,
}

impl<'a> CoachFeedbackService<'a> {
    pub fn new(store: &'a dyn CoachFeedbackStore) -> Self {
        Self { store }
    }

    /// M6-05: record canonical coach feedback. Idempotent on
    /// (coach_message_id, feedback_kind).
    pub fn record_feedback(
        &self,
        command: &RecordCoachFeedbackCommand,
    ) -> Result<CoachFeedbackRecord, ApplicationError> {
        self.store.record_coach_feedback(command)
    }

    /// M6-06: record a re-ask linkage between a prior assistant message and a
    /// new user message.
    pub fn record_reask_link(
        &self,
        command: &RecordReaskLinkCommand,
    ) -> Result<CoachReaskLinkRecord, ApplicationError> {
        self.store.record_reask_link(command)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use ielts_domain::CoachFeedbackKind;

    use super::*;

    #[derive(Default)]
    struct FakeStore {
        feedback: Mutex<Vec<CoachFeedbackRecord>>,
        reask: Mutex<Vec<CoachReaskLinkRecord>>,
    }

    impl CoachFeedbackStore for FakeStore {
        fn record_coach_feedback(
            &self,
            command: &RecordCoachFeedbackCommand,
        ) -> Result<CoachFeedbackRecord, ApplicationError> {
            let record = CoachFeedbackRecord {
                id: format!("cfb-{}", self.feedback.lock().unwrap().len()),
                user_id: command.user_id.clone(),
                coach_message_id: command.coach_message_id.clone(),
                feedback_kind: command.feedback_kind,
                payload: command.payload.clone(),
                created_at: "2026-08-16T00:00:00Z".into(),
            };
            self.feedback.lock().unwrap().push(record.clone());
            Ok(record)
        }

        fn record_reask_link(
            &self,
            command: &RecordReaskLinkCommand,
        ) -> Result<CoachReaskLinkRecord, ApplicationError> {
            let record = CoachReaskLinkRecord {
                parent_assistant_message_id: command.parent_assistant_message_id.clone(),
                new_user_message_id: command.new_user_message_id.clone(),
                feedback_kind: CoachFeedbackKind::ReaskSameQuestion,
                created_at: "2026-08-16T00:00:00Z".into(),
            };
            self.reask.lock().unwrap().push(record.clone());
            Ok(record)
        }
    }

    #[test]
    fn delegates_feedback_to_store() {
        let store = FakeStore::default();
        let service = CoachFeedbackService::new(&store);
        let record = service
            .record_feedback(&RecordCoachFeedbackCommand {
                user_id: "local".into(),
                coach_message_id: "cmsg-1".into(),
                feedback_kind: CoachFeedbackKind::ThumbsUp,
                payload: None,
            })
            .unwrap();
        assert_eq!(record.feedback_kind, CoachFeedbackKind::ThumbsUp);
        assert_eq!(store.feedback.lock().unwrap().len(), 1);
    }

    #[test]
    fn delegates_reask_link_to_store() {
        let store = FakeStore::default();
        let service = CoachFeedbackService::new(&store);
        let record = service
            .record_reask_link(&RecordReaskLinkCommand {
                user_id: "local".into(),
                parent_assistant_message_id: "cmsg-parent".into(),
                new_user_message_id: "cmsg-user".into(),
            })
            .unwrap();
        assert_eq!(record.feedback_kind, CoachFeedbackKind::ReaskSameQuestion);
    }
}
