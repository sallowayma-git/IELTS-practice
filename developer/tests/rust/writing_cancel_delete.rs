use super::*;
use crate::app::state::test_support::test_db;
use ielts_application::{
    CompletionRequest, CompletionResponse, EvaluationBackend, LanguageModel, ModelError,
    WritingEvaluationService,
};
use ielts_domain::dto::{CloneWritingDraftCommand, SaveDraftCommand};
use ielts_domain::{Activity, AttemptMode, WritingTaskType};
use std::sync::atomic::AtomicUsize;
use tokio::sync::Semaphore;

struct Sink;

impl EventSink for Sink {
    fn emit(&self, _: EvaluationEvent) {}
}

#[derive(Clone)]
struct BlockedScores {
    started: Arc<Semaphore>,
    release: Arc<Semaphore>,
    requests: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl LanguageModel for BlockedScores {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, ModelError> {
        let call = self.requests.fetch_add(1, Ordering::Relaxed);
        assert!(call < 3, "unexpected model call after cancellation");
        let content = if request.messages[0].content.starts_with("You build vocabulary study cards") {
            r#"{"synonyms":[],"upgrades":[],"topics":[]}"#.into()
        } else {
            self.started.add_permits(1);
            self.release.acquire().await.unwrap().forget();
            let band = if call == 0 { 5 } else { 8 };
            serde_json::json!({"score":{"taskResponse":band,"coherence":6,"lexical":6,"grammar":6}}).to_string()
        };
        Ok(CompletionResponse {
            content,
            model: "fake".into(),
            latency_ms: 1,
            usage: None,
            provider_request_id: None,
        })
    }
}

#[tokio::test]
async fn cancelling_then_cloning_and_deleting_starts_no_new_model_work() {
    let root = tempfile::tempdir().unwrap();
    let db = test_db(root.path());
    let store = ApplicationStore::new(&db);
    let essay = "Public transport helps people reach work. ".repeat(40);
    db.with_conn(|conn| ielts_db::save_writing_draft(conn, &SaveDraftCommand {
        duration_ms: None,
        attempt_id: "original".into(),
        activity: Activity::Writing,
        mode: AttemptMode::Freeform,
        asset_id: None,
        content_text: Some(essay.clone()),
        prompt_snapshot: Some("Discuss transport.".into()),
        chart_facts: None,
        task_type: Some(WritingTaskType::Task2),
        idempotency_key: "save".into(),
    })).unwrap();
    let command = StartEvaluationCommand {
        attempt_id: "original".into(),
        idempotency_key: "evaluate".into(),
        task_type: Some("task2".into()),
        retry_of: None,
    };
    let prepared = store.prepare(&command, "mock", "fake").unwrap();
    let id = prepared.evaluation_id.clone();
    let flag = prepared.cancelled.clone();
    assert!(store.can_continue(&prepared).unwrap());
    let mut wrong = prepared.clone();
    wrong.handle.attempt_id = "another".into();
    assert!(!store.can_continue(&wrong).unwrap());
    let replay = store.prepare(&command, "mock", "fake").unwrap();
    assert!(!store.can_continue(&replay).unwrap());

    let model = BlockedScores {
        started: Arc::new(Semaphore::new(0)),
        release: Arc::new(Semaphore::new(0)),
        requests: Arc::default(),
    };
    let execution = WritingEvaluationService::execute(
        &store, prepared, EvaluationBackend::Language(model.clone()), None, &Sink,
    );
    let delete = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), model.started.acquire_many(2))
            .await.unwrap().unwrap().forget();
        assert!(ApplicationStore::new(&db).request_cancel(&id).unwrap());
        assert!(flag.load(Ordering::Acquire));
        let clone = db.with_conn(|conn| ielts_db::clone_writing_draft(conn, &CloneWritingDraftCommand {
            source_attempt_id: "original".into(),
            idempotency_key: "copy".into(),
        })).unwrap();
        assert!(db.with_conn(|conn| ielts_db::delete_attempt(conn, "original")).unwrap());
        assert!(db.with_conn(|conn| ielts_db::evaluation_cancel_requested(conn, &id)).unwrap());
        model.release.add_permits(2);
        clone.attempt_id
    };
    let (result, clone) = tokio::join!(execution, delete);
    // There is no row left for the late result, and the clone stays editable.
    assert!(result.is_err());
    assert_eq!(model.requests.load(Ordering::Relaxed), 3);
    assert_eq!(db.with_conn(|conn| ielts_db::get_writing_draft(conn, &clone)).unwrap().unwrap().content_text, essay);
    assert!(db.evaluation_cancellations.lock().unwrap().is_empty());
}
