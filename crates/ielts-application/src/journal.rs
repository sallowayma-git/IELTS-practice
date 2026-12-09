//! M7-03 Daily Journal application use cases.
//!
//! Thin persistence-backed service that builds the deterministic `JournalFacts`
//! (§23.14), inserts versioned journal rows, and supersedes prior versions on
//! same-day rerun (M7-05). The service owns the use-case boundary; the Tauri
//! adapter only supplies the persistence port and maps the result to an IPC
//! envelope. The LLM never changes numeric facts (M7-04).

use ielts_domain::{DailyJournal, DailyJournalQuery};

use crate::ApplicationError;

/// Persistence port for the M7 Daily Journal projection.
pub trait JournalStore {
    /// The day's current journal: build fresh facts, reuse the latest version
    /// when its `source_hash` matches, otherwise insert a new version. One
    /// atomic store operation, so no write can land between the build and the
    /// publication.
    fn ensure_journal(&self, query: &DailyJournalQuery) -> Result<DailyJournal, ApplicationError>;
}

pub struct JournalService<'a> {
    store: &'a dyn JournalStore,
}

impl<'a> JournalService<'a> {
    pub fn new(store: &'a dyn JournalStore) -> Self {
        Self { store }
    }

    /// The day's current journal: build fresh facts, reuse the latest version
    /// when its `source_hash` matches, otherwise insert a new version. The one
    /// path every reader (command, worker, weekly anchor) goes through, so a
    /// stored journal can never outlive the practice it summarises.
    pub fn ensure_journal(&self, query: &DailyJournalQuery) -> Result<DailyJournal, ApplicationError> {
        self.store.ensure_journal(query)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use ielts_domain::{DailyJournal, DailyJournalStatus, DailyJournalQuery, JournalFacts};

    use super::*;

    #[derive(Default)]
    struct FakeStore {
        facts: Mutex<Option<JournalFacts>>,
        journals: Mutex<Vec<DailyJournal>>,
    }

    impl JournalStore for FakeStore {
        fn ensure_journal(&self, query: &DailyJournalQuery) -> Result<DailyJournal, ApplicationError> {
            let facts = self.facts.lock().unwrap().clone().unwrap();
            let mut journals = self.journals.lock().unwrap();
            if let Some(latest) = journals.last() {
                if latest.source_hash == facts.source_hash {
                    return Ok(latest.clone());
                }
            }
            let version = journals.len() as u32 + 1;
            let journal = DailyJournal {
                id: format!("djnl-fake-{version}"),
                user_id: query.user_id.clone(),
                journal_date: query.journal_date.clone(),
                version,
                status: DailyJournalStatus::Published,
                source_hash: facts.source_hash.clone(),
                facts,
                rendered_markdown: None,
                superseded_by: None,
                created_at: "2026-08-16T00:00:00Z".into(),
                updated_at: "2026-08-16T00:00:00Z".into(),
            };
            journals.push(journal.clone());
            Ok(journal)
        }
    }

    fn facts_with_hash(hash: &str) -> JournalFacts {
        JournalFacts {
            journal_date: "2026-08-16".into(),
            attempts_count: 0,
            writing_eval_summary: Default::default(),
            skill_deltas: Vec::new(),
            memory_changes: Default::default(),
            coach_feedback_count: 0,
            coach_reask_count: 0,
            time_spent_ms: 0,
            source_hash: hash.into(),
            today_observation_ids: Vec::new(),
            memory_events: Vec::new(),
            daily_review: None,
        }
    }

    #[test]
    fn ensure_journal_reuses_a_fresh_version_and_replaces_a_stale_one() {
        let store = FakeStore::default();
        let service = JournalService::new(&store);
        let query = DailyJournalQuery {
            user_id: "local".into(),
            journal_date: "2026-08-16".into(),
        };
        *store.facts.lock().unwrap() = Some(facts_with_hash("before-practice"));
        let first = service.ensure_journal(&query).unwrap();
        assert_eq!(service.ensure_journal(&query).unwrap().id, first.id);

        // New practice changes the facts: the stored journal is stale and a
        // read must not return it.
        *store.facts.lock().unwrap() = Some(facts_with_hash("after-practice"));
        let second = service.ensure_journal(&query).unwrap();
        assert_ne!(second.id, first.id);
        assert_eq!(second.version, 2);
        assert_eq!(second.source_hash, "after-practice");
    }
}
