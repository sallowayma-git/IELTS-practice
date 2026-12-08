//! DreamService integration tests for fail-closed weekly runs.

use std::sync::Mutex;

use ielts_domain::{DailyDreamQuery, DreamRun, DreamRunStatus};

use ielts_application::{ApplicationError, DreamService, DreamStore};

// ---- DreamStore fake ----

#[derive(Default)]
struct FakeDreamStore {
    runs: Mutex<Vec<DreamRun>>,
}

impl FakeDreamStore {
    fn update(&self, run_id: &str, change: impl FnOnce(&mut DreamRun)) -> DreamRun {
        let mut runs = self.runs.lock().unwrap();
        let run = runs.iter_mut().find(|r| r.id == run_id).unwrap();
        change(run);
        run.clone()
    }
}

impl DreamStore for FakeDreamStore {
    fn insert_dream_run(
        &self,
        query: &DailyDreamQuery,
        input_hash: Option<&str>,
    ) -> Result<DreamRun, ApplicationError> {
        let run = DreamRun {
            id: format!("drmrun-{}", self.runs.lock().unwrap().len()),
            user_id: query.user_id.clone(),
            journal_id: query.journal_id.clone(),
            status: DreamRunStatus::Queued,
            input_hash: input_hash.map(str::to_owned),
            output_hash: None,
            started_at: None,
            finished_at: None,
            error: None,
            attempts: 0,
            created_at: "2026-08-16T00:00:00Z".into(),
            updated_at: "2026-08-16T00:00:00Z".into(),
        };
        self.runs.lock().unwrap().push(run.clone());
        Ok(run)
    }

    fn start_dream_run(&self, run_id: &str, _now: &str) -> Result<DreamRun, ApplicationError> {
        Ok(self.update(run_id, |run| run.status = DreamRunStatus::Running))
    }

    fn finish_dream_run(
        &self,
        run_id: &str,
        output_hash: &str,
        _now: &str,
    ) -> Result<DreamRun, ApplicationError> {
        Ok(self.update(run_id, |run| {
            run.status = DreamRunStatus::Completed;
            run.output_hash = Some(output_hash.into());
        }))
    }

    fn fail_dream_run(
        &self,
        run_id: &str,
        error: &serde_json::Value,
        _now: &str,
    ) -> Result<DreamRun, ApplicationError> {
        Ok(self.update(run_id, |run| {
            run.status = DreamRunStatus::Failed;
            run.error = Some(error.clone());
        }))
    }
}

// ---- Tests ----

#[test]
fn weekly_run_failure_is_recorded() {
    let dream_store = FakeDreamStore::default();
    let dream_service = DreamService::new(&dream_store);

    let run = dream_service
        .insert_dream_run(
            &DailyDreamQuery { user_id: "local".into(), journal_id: "djnl-1".into() },
            Some("weekly:2026-W33"),
        )
        .unwrap();
    dream_service.start_dream_run(&run.id, "now").unwrap();
    let failed = dream_service
        .fail_run(&run.id, &serde_json::json!({"error": "llm timeout"}), "now")
        .unwrap();
    assert_eq!(failed.status, DreamRunStatus::Failed);
    assert!(failed.error.is_some());
}
