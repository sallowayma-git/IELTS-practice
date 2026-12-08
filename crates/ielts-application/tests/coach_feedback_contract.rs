//! M6 coach closed-loop application contract tests.
//!
//! Verifies the CoachFeedbackService delegates to its store port and that the
//! contract remains read/write-strict across the Tauri-bound store.

use ielts_application::{ApplicationError, CoachFeedbackService, CoachFeedbackStore};
use ielts_domain::{
    CoachFeedbackKind, CoachFeedbackRecord, CoachReaskLinkRecord, RecordCoachFeedbackCommand,
    RecordReaskLinkCommand,
};
use std::sync::Mutex;

#[derive(Default)]
struct CapturingStore {
    feedback: Mutex<Vec<RecordCoachFeedbackCommand>>,
    reask: Mutex<Vec<RecordReaskLinkCommand>>,
}

impl CoachFeedbackStore for CapturingStore {
    fn record_coach_feedback(
        &self,
        command: &RecordCoachFeedbackCommand,
    ) -> Result<CoachFeedbackRecord, ApplicationError> {
        self.feedback.lock().unwrap().push(command.clone());
        Ok(CoachFeedbackRecord {
            id: "cfb-1".into(),
            user_id: command.user_id.clone(),
            coach_message_id: command.coach_message_id.clone(),
            feedback_kind: command.feedback_kind,
            payload: command.payload.clone(),
            created_at: "2026-08-16T00:00:00Z".into(),
        })
    }

    fn record_reask_link(
        &self,
        command: &RecordReaskLinkCommand,
    ) -> Result<CoachReaskLinkRecord, ApplicationError> {
        self.reask.lock().unwrap().push(command.clone());
        Ok(CoachReaskLinkRecord {
            parent_assistant_message_id: command.parent_assistant_message_id.clone(),
            new_user_message_id: command.new_user_message_id.clone(),
            feedback_kind: CoachFeedbackKind::ReaskSameQuestion,
            created_at: "2026-08-16T00:00:00Z".into(),
        })
    }
}

#[test]
fn service_delegates_feedback_and_preserves_kind() {
    let store = CapturingStore::default();
    let service = CoachFeedbackService::new(&store);
    let record = service
        .record_feedback(&RecordCoachFeedbackCommand {
            user_id: "local".into(),
            coach_message_id: "cmsg-1".into(),
            feedback_kind: CoachFeedbackKind::NeedExample,
            payload: None,
        })
        .unwrap();
    assert_eq!(record.feedback_kind, CoachFeedbackKind::NeedExample);
    assert_eq!(store.feedback.lock().unwrap().len(), 1);
}

#[test]
fn service_delegates_reask_link() {
    let store = CapturingStore::default();
    let service = CoachFeedbackService::new(&store);
    let record = service
        .record_reask_link(&RecordReaskLinkCommand {
            user_id: "local".into(),
            parent_assistant_message_id: "cmsg-parent".into(),
            new_user_message_id: "cmsg-user".into(),
        })
        .unwrap();
    assert_eq!(record.feedback_kind, CoachFeedbackKind::ReaskSameQuestion);
    assert_eq!(store.reask.lock().unwrap().len(), 1);
}
