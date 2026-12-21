use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ielts_application::{
    AgentStore, AgentThreadStore, ApplicationError, CoachFeedbackStore, CognitiveReadStore,
    ConsolidationStore, CoachStore, DreamStore,
    EventSink, JournalStore, LearnerModelAdminStore, LearnerModelStore, LearningObservationStore,
    MemoryStore, PracticeLibrarySearch, WritingEvaluationStore,
};
use ielts_db::{
    AppendCoachMessageCommand, BeginAgentRunCommand, BeginAgentToolCallCommand, CoachMessage,
    EvaluationEvent, EvaluationProgress, EvaluationRunResult, FinishAgentRunCommand,
    FinishAgentToolCallCommand, PreparedEvaluation, ProviderError, RecordCoachFailureCommand,
    StartEvaluationCommand, WritingReviewFailure,
};
use ielts_domain::domain::EvaluationStage;
use ielts_domain::dto::{WritingDiagnosisV4, WritingFeedbackV4, WritingLexicalV1, WritingScoreV4};
use serde_json::Value;
use tauri::ipc::Channel;

use super::state::AppDb;

pub(crate) struct ApplicationStore<'a> {
    db: &'a AppDb,
    coach_context: Option<ielts_db::ResolvedCoachContext>,
    pub(crate) coach_replay: ielts_db::CoachReplay,
}

impl<'a> ApplicationStore<'a> {
    pub(crate) fn new(db: &'a AppDb) -> Self {
        Self::with_coach_context(db, None)
    }

    pub(crate) fn with_coach_context(
        db: &'a AppDb,
        context: Option<ielts_db::ResolvedCoachContext>,
    ) -> Self {
        Self { db, coach_context: context, coach_replay: Default::default() }
    }
}

impl WritingEvaluationStore for ApplicationStore<'_> {
    fn prepare(
        &self,
        command: &StartEvaluationCommand,
        provider_id: &str,
        model: &str,
    ) -> Result<PreparedEvaluation, ApplicationError> {
        self.db.with_conn(|conn| {
            let prepared = ielts_db::prepare_evaluation(conn, command, provider_id, model)?;
            // The worker and cancel command use different ApplicationStores.
            // Register under the same lock as the durable start, before events
            // expose the id. A replay must not steal the original worker's flag.
            if prepared.existing.is_none() {
                let mut flags = self.db.evaluation_cancellations.lock().unwrap_or_else(|e| e.into_inner());
                flags.retain(|_, flag| flag.strong_count() != 0);
                flags.insert(prepared.evaluation_id.clone(), Arc::downgrade(&prepared.cancelled));
            }
            Ok(prepared)
        }).map_err(writing_error)
    }

    fn list_events(
        &self,
        evaluation_id: &str,
        after_sequence: u32,
    ) -> Result<Vec<EvaluationEvent>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_events(conn, evaluation_id, after_sequence))
            .map_err(writing_error)
    }

    fn record_progress(
        &self,
        evaluation_id: &str,
        stage: EvaluationStage,
        progress: &EvaluationProgress,
    ) -> Result<Option<EvaluationEvent>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::record_evaluation_progress(conn, evaluation_id, stage, progress))
            .map_err(writing_error)
    }

    fn finish(
        &self,
        prepared: &PreparedEvaluation,
        score: Result<WritingScoreV4, ProviderError>,
        diagnosis: Option<WritingDiagnosisV4>,
        feedback: Option<WritingFeedbackV4>,
        review_error: Option<WritingReviewFailure>,
        lexical: Option<Result<WritingLexicalV1, ProviderError>>,
    ) -> Result<EvaluationRunResult, ApplicationError> {
        self.db
            .with_conn(|conn| {
                let result = ielts_db::finish_evaluation(
                    conn, prepared, score, diagnosis, feedback, review_error, lexical,
                );
                self.db.evaluation_cancellations.lock().unwrap_or_else(|e| e.into_inner())
                    .remove(&prepared.evaluation_id);
                result
            })
            .map_err(writing_error)
    }

    fn request_cancel(&self, evaluation_id: &str) -> Result<bool, ApplicationError> {
        self.db.with_conn(|conn| {
            let cancelled = ielts_db::request_cancel(conn, evaluation_id)?;
            if cancelled {
                let mut flags = self.db.evaluation_cancellations.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(flag) = flags.remove(evaluation_id).and_then(|flag| flag.upgrade()) {
                    flag.store(true, Ordering::Release);
                }
            }
            Ok(cancelled)
        }).map_err(writing_error)
    }

    fn can_continue(&self, prepared: &PreparedEvaluation) -> Result<bool, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::evaluation_can_continue(conn, prepared))
            .map_err(writing_error)
    }
}

#[async_trait::async_trait]
impl PracticeLibrarySearch for ApplicationStore<'_> {
    async fn search_practice_library(
        &self,
        query: ielts_domain::SearchPracticeLibraryQuery,
    ) -> Result<ielts_domain::PracticeLibrarySearchResult, ApplicationError> {
        self.db.search_practice_library(query).await.map_err(enrichment_error)
    }

    async fn reading_similar_practice(
        &self,
        asset_id: &str,
        revision: &str,
    ) -> Result<ielts_domain::ReadingSimilarPracticeResult, ApplicationError> {
        self.db.with_conn(|conn| crate::commands::reading::similar_practice(conn, asset_id, Some(revision)))
            .map_err(enrichment_error)
    }
}

impl CoachStore for ApplicationStore<'_> {
    fn supports_evidence_tools(&self) -> bool { true }
    fn practice_library(&self) -> Option<&dyn PracticeLibrarySearch> {
        Some(self)
    }
    fn begin_evidence_round(&self,run:&str,round:u32,request:&Value,budget:u32)->Result<(),ApplicationError>{
        self.db.with_conn(|conn|ielts_db::begin_coach_evidence_round(conn,run,round,request,budget)).map_err(enrichment_error)
    }
    fn finish_evidence_round(&self,run:&str,round:u32,response:&Value,error:Option<&Value>)->Result<(),ApplicationError>{
        self.db.with_conn(|conn|ielts_db::finish_coach_evidence_round(conn,run,round,response,error)).map_err(enrichment_error)
    }
    fn begin_evidence_tool(&self,call:&BeginAgentToolCallCommand)->Result<(),ApplicationError>{
        self.db.with_conn(|conn|ielts_db::begin_agent_tool_call(conn,call)).map_err(enrichment_error)
    }
    fn finish_evidence_tool(&self,call:&FinishAgentToolCallCommand)->Result<(),ApplicationError>{
        self.db.with_conn(|conn|ielts_db::finish_agent_tool_call(conn,call)).map_err(enrichment_error)
    }
    fn begin_trace(&self, thread: &str, user: &str, request: &Value, provider: &str, model: &str, budget: u32) -> Result<String, ApplicationError> {
        self.db.with_conn(|conn| ielts_db::begin_coach_trace(conn, thread, user, request, provider, model, budget)).map_err(enrichment_error)
    }
    fn complete_trace(&self, run: &str, thread: &str, answer: &str, payload: Value, response: &Value) -> Result<CoachMessage, ApplicationError> {
        self.db.with_conn(|conn| ielts_db::complete_traced_coach(conn, run, thread, answer, payload, response)).map_err(enrichment_error)
    }
    fn fail_trace(&self, run: &str, error: &Value, response: Option<&Value>) -> Result<(), ApplicationError> {
        self.db.with_conn(|conn| ielts_db::fail_coach_trace(conn, run, error, response)).map_err(enrichment_error)
    }
    fn record_turn_memories(&self, run: &str, memory_ids: &[String]) -> Result<(), ApplicationError> {
        self.db.with_conn(|conn| ielts_db::record_turn_memories(conn, run, memory_ids)).map_err(enrichment_error)
    }
    fn resolve_context(
        &self,
        thread_id: &str,
        selector: Option<&Value>,
    ) -> Result<ielts_db::ResolvedCoachContext, ApplicationError> {
        if let Some(context) = &self.coach_context { return Ok(context.clone()); }
        self.db.with_conn(|conn| ielts_db::resolve_coach_context(conn, thread_id, selector))
            .map_err(enrichment_error)
    }

    fn find_completed_review(
        &self,
        thread_id: &str,
    ) -> Result<Option<ielts_db::CoachRunResult>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::find_completed_review(conn, thread_id))
            .map_err(enrichment_error)
    }

    fn append_message(
        &self,
        command: &AppendCoachMessageCommand,
    ) -> Result<CoachMessage, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::append_coach_message(conn, command))
            .map_err(enrichment_error)
    }

    fn load_history(
        &self,
        thread_id: &str,
        limit: u32,
    ) -> Result<Vec<CoachMessage>, ApplicationError> {
        self.db
            // Round-3 audit (7.8): the coach prompt needs the NEWEST turns.
            // `list_coach_messages(.., None, limit)` is an ASC cursor and would
            // return the oldest `limit` rows, dropping the question the user
            // just asked once a thread grows past it.
            .with_conn(|conn| {
                let messages = ielts_db::list_recent_coach_turns(conn, thread_id, limit)?;
                self.coach_replay.track(messages.iter().map(|message| message.id.as_str()));
                Ok(messages)
            })
            .map_err(enrichment_error)
    }

    fn complete_run(
        &self,
        thread_id: &str,
        content: &str,
        payload: Option<Value>,
    ) -> Result<CoachMessage, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::complete_coach_run(conn, thread_id, content, payload))
            .map_err(enrichment_error)
    }

    fn record_failure(&self, command: &RecordCoachFailureCommand) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::record_coach_failure(conn, command))
            .map(|_| ())
            .map_err(enrichment_error)
    }

    fn coach_name(&self) -> Result<Option<String>, ApplicationError> {
        self.db.with_conn(ielts_db::coach::companion::name).map(Some).map_err(enrichment_error)
    }

    fn prompt_override(&self, point_id: &str) -> Result<Option<String>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::active_prompt_override(conn, point_id))
            .map(|found| found.map(|(body, _, _)| body))
            .map_err(enrichment_error)
    }

    fn learner_profile(
        &self,
        thread_id: &str,
        activity: ielts_domain::Activity,
    ) -> Result<ielts_db::LearnerProfileSnapshot, ApplicationError> {
        self.db
            .with_conn(|conn| {
                // Weak skills need fresh projections only to freeze; a frozen
                // thread reuses its stored profile.
                if !ielts_db::coach_profile_is_frozen(conn, thread_id)? {
                    ielts_db::learner_projections_refresh(conn)?;
                }
                let profile = ielts_db::freeze_coach_learner_profile_for_activity(conn, thread_id, activity)?;
                profile.track_preferences(conn, &self.coach_replay)?;
                Ok(profile)
            })
            .map_err(enrichment_error)
    }

    fn question_type_memories(
        &self,
        thread_id: &str,
        activity: ielts_domain::Activity,
        question_ids: &[String],
    ) -> Result<Vec<ielts_db::ProfileStatement>, ApplicationError> {
        self.db
            .with_conn(|conn| {
                ielts_db::question_type_memories(conn, "local", thread_id, activity, question_ids, chrono::Utc::now())
            })
            .map_err(enrichment_error)
    }

    fn passage_vocabulary(
        &self,
        passage_text: &str,
        limit: usize,
    ) -> Result<Option<ielts_db::vocab::PassageVocabulary>, ApplicationError> {
        let now_ms = chrono::Utc::now().timestamp_millis();
        self.db
            .with_conn(|conn| ielts_db::vocab::passage_vocabulary_overlap(conn, passage_text, now_ms, limit))
            .map(Some)
            .map_err(enrichment_error)
    }

    fn remember_teaching_preference(
        &self,
        thread_id: &str,
        text: &str,
    ) -> Result<ielts_db::RememberedPreference, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::remember_teaching_preference(conn, thread_id, text))
            .map_err(enrichment_error)
    }
}

impl CoachFeedbackStore for ApplicationStore<'_> {
    fn record_coach_feedback(
        &self,
        command: &ielts_domain::RecordCoachFeedbackCommand,
    ) -> Result<ielts_domain::CoachFeedbackRecord, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::record_coach_feedback(conn, command))
            .map_err(coach_feedback_error)
    }

    fn record_reask_link(
        &self,
        command: &ielts_domain::RecordReaskLinkCommand,
    ) -> Result<ielts_domain::CoachReaskLinkRecord, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::record_reask_link(conn, command))
            .map_err(coach_feedback_error)
    }
}

impl AgentStore for ApplicationStore<'_> {
    fn begin_run(&self, run: &BeginAgentRunCommand) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::begin_agent_run(conn, run))
            .map_err(agent_error)
    }

    fn begin_tool_call(&self, call: &BeginAgentToolCallCommand) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::begin_agent_tool_call(conn, call))
            .map_err(agent_error)
    }

    fn finish_tool_call(&self, call: &FinishAgentToolCallCommand) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::finish_agent_tool_call(conn, call))
            .map_err(agent_error)
    }

    fn finish_run(&self, run: &FinishAgentRunCommand) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::finish_agent_run(conn, run))
            .map_err(agent_error)
    }
}

impl AgentThreadStore for ApplicationStore<'_> {
    fn create_thread(
        &self,
        command: &ielts_domain::CreateThreadCommand,
    ) -> Result<ielts_domain::AgentThread, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::create_thread(conn, command))
            .map_err(agent_thread_error)
    }

    fn append_message(
        &self,
        command: &ielts_domain::AppendMessageCommand,
    ) -> Result<ielts_domain::AgentMessageRecord, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::append_message(conn, command))
            .map_err(agent_thread_error)
    }

    fn list_threads(
        &self,
        user_id: &str,
        limit: u32,
    ) -> Result<Vec<ielts_domain::AgentThread>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_threads(conn, user_id, limit))
            .map_err(agent_thread_error)
    }

    fn archive_thread(&self, thread_id: &str) -> Result<bool, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::archive_thread(conn, thread_id))
            .map_err(agent_thread_error)
    }

    fn list_messages(
        &self,
        thread_id: &str,
        limit: u32,
    ) -> Result<Vec<ielts_domain::AgentMessageRecord>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_messages(conn, thread_id, limit))
            .map_err(agent_thread_error)
    }

    fn create_study_plan(
        &self,
        command: &ielts_domain::CreateStudyPlanCommand,
    ) -> Result<ielts_domain::StudyPlan, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::create_study_plan(conn, command))
            .map_err(agent_thread_error)
    }

    fn list_study_plan_items(
        &self,
        plan_id: &str,
    ) -> Result<Vec<ielts_domain::StudyPlanItem>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_study_plan_items(conn, plan_id))
            .map_err(agent_thread_error)
    }

    fn load_latest_plan(
        &self,
        user_id: &str,
    ) -> Result<Option<ielts_domain::StudyPlanSnapshot>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::load_latest_study_plan(conn, user_id))
            .map_err(agent_thread_error)
    }

    fn mark_plan_item_done(
        &self,
        command: &ielts_domain::MarkPlanItemDoneCommand,
    ) -> Result<bool, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::mark_plan_item_done(conn, command))
            .map_err(agent_thread_error)
    }

    fn record_action_approval(
        &self,
        command: &ielts_domain::RecordApprovalCommand,
    ) -> Result<ielts_domain::ActionApproval, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::record_action_approval(conn, command))
            .map_err(agent_thread_error)
    }

    fn list_pending_approvals(
        &self,
        limit: u32,
    ) -> Result<Vec<ielts_domain::ActionApproval>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_pending_approvals(conn, limit))
            .map_err(agent_thread_error)
    }

    fn decide_approval(
        &self,
        command: &ielts_domain::DecideApprovalCommand,
    ) -> Result<ielts_domain::ActionApproval, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::decide_approval(conn, command))
            .map_err(agent_thread_error)
    }
}

impl LearningObservationStore for ApplicationStore<'_> {
    fn rebuild_learning_observations(
        &self,
    ) -> Result<ielts_db::LearningObservationsRebuildReport, ApplicationError> {
        self.db
            .with_conn(ielts_db::learning_observations_rebuild)
            .map_err(observation_error)
    }

    fn verify_learning_observations(
        &self,
    ) -> Result<ielts_db::LearningObservationsVerifyReport, ApplicationError> {
        self.db
            .with_conn(ielts_db::learning_observations_verify)
            .map_err(observation_error)
    }
}

impl CognitiveReadStore for ApplicationStore<'_> {
    fn observations_by_ids(
        &self,
        ids: &[String],
    ) -> Result<ielts_domain::ObservationBatch, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::observations_by_ids(conn, ids))
            .map_err(cognitive_read_error)
    }

    fn learning_events_by_ids(
        &self,
        ids: &[String],
    ) -> Result<ielts_domain::LearningEventEvidenceBatch, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::learning_events_by_ids(conn, ids))
            .map_err(cognitive_read_error)
    }
}

impl MemoryStore for ApplicationStore<'_> {
    fn validation_snapshot(
        &self,
        user_id: &str,
        observation_ids: &[String],
    ) -> Result<ielts_domain::MemoryValidationSnapshot, ApplicationError> {
        self.db
            .with_conn(|conn| {
                ielts_db::load_memory_validation_snapshot(conn, user_id, observation_ids)
            })
            .map_err(memory_error)
    }

    fn upsert_explicit_preference(
        &self,
        command: &ielts_domain::ExplicitPreferenceUpsert,
    ) -> Result<ielts_domain::ExplicitPreference, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::upsert_explicit_preference(conn, command))
            .map_err(memory_error)
    }

    fn list_explicit_preferences(
        &self,
        user_id: &str,
    ) -> Result<Vec<ielts_domain::ExplicitPreference>, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::list_explicit_preferences(conn, user_id))
            .map_err(memory_error)
    }

    fn delete_explicit_preference(
        &self,
        command: &ielts_domain::ExplicitPreferenceDelete,
    ) -> Result<bool, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::delete_explicit_preference(conn, command))
            .map_err(memory_error)
    }

    fn context_preview(
        &self,
        query: &ielts_domain::MemoryContextQuery,
    ) -> Result<ielts_domain::MemoryContextPreview, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::memory_context_preview(conn, query))
            .map_err(memory_error)
    }

    fn load_catalog(
        &self,
        query: &ielts_domain::MemoryCatalogQuery,
    ) -> Result<ielts_domain::MemoryCatalog, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::load_memory_catalog(conn, query))
            .map_err(memory_error)
    }

    fn archive_memory(
        &self,
        command: &ielts_domain::MemoryArchiveCommand,
    ) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::archive_memory(conn, command))
            .map_err(memory_error)
    }

    fn forget_memory(
        &self,
        command: &ielts_domain::MemoryForgetCommand,
    ) -> Result<(), ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::forget_memory(conn, command))
            .map_err(memory_error)
    }

    fn create_learner_memory(
        &self,
        input: &ielts_domain::MemoryWriteInput,
        actor_id: &str,
        reason: &str,
    ) -> Result<ielts_domain::MemoryMutationReceipt, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::create_learner_memory(conn, input, actor_id, reason))
            .map_err(memory_error)
    }
}

impl LearnerModelStore for ApplicationStore<'_> {
    fn learner_state_snapshot(
        &self,
        query: &ielts_domain::LearnerStateQuery,
    ) -> Result<ielts_domain::LearnerStateSnapshot, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::learner_state_snapshot(conn, query))
            .map_err(learner_error)
    }

    fn skill_review_needs_snapshot(
        &self,
        query: &ielts_domain::SkillReviewNeedsQuery,
    ) -> Result<ielts_domain::SkillReviewNeedsSnapshot, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::skill_review_needs_snapshot(conn, query))
            .map_err(learner_error)
    }
}

impl LearnerModelAdminStore for ApplicationStore<'_> {
    fn learner_model_rebuild(
        &self,
    ) -> Result<ielts_domain::LearnerRebuildReport, ApplicationError> {
        self.db
            .with_conn(ielts_db::learner_model_rebuild)
            .map_err(learner_error)
    }

    fn learner_model_verify(
        &self,
    ) -> Result<ielts_domain::LearnerVerifyReport, ApplicationError> {
        self.db
            .with_conn(ielts_db::learner_model_verify)
            .map_err(learner_error)
    }
}

impl JournalStore for ApplicationStore<'_> {
    fn ensure_journal(
        &self,
        query: &ielts_domain::DailyJournalQuery,
    ) -> Result<ielts_domain::DailyJournal, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::ensure_journal(conn, &query.user_id, &query.journal_date))
            .map_err(journal_error)
    }
}

impl DreamStore for ApplicationStore<'_> {
    fn insert_dream_run(
        &self,
        query: &ielts_domain::DailyDreamQuery,
        input_hash: Option<&str>,
    ) -> Result<ielts_domain::DreamRun, ApplicationError> {
        self.db
            .with_conn(|conn| {
                ielts_db::insert_dream_run(conn, &query.user_id, &query.journal_id, input_hash)
            })
            .map_err(dream_error)
    }

    fn start_dream_run(
        &self,
        run_id: &str,
        now: &str,
    ) -> Result<ielts_domain::DreamRun, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::start_dream_run(conn, run_id, now))
            .map_err(dream_error)
    }

    fn finish_dream_run(
        &self,
        run_id: &str,
        output_hash: &str,
        now: &str,
    ) -> Result<ielts_domain::DreamRun, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::finish_dream_run(conn, run_id, output_hash, now))
            .map_err(dream_error)
    }

    fn fail_dream_run(
        &self,
        run_id: &str,
        error: &serde_json::Value,
        now: &str,
    ) -> Result<ielts_domain::DreamRun, ApplicationError> {
        self.db
            .with_conn(|conn| ielts_db::fail_dream_run(conn, run_id, error, now))
            .map_err(dream_error)
    }
}

impl ConsolidationStore for ApplicationStore<'_> {
    fn record_memory_feedback(
        &self,
        memory_id: &str,
        kind: ielts_domain::MemoryFeedbackKind,
        user_id: &str,
        payload: &serde_json::Value,
        now: &str,
    ) -> Result<ielts_domain::MemoryFeedbackRecord, ApplicationError> {
        self.db
            .with_conn(|conn| {
                ielts_db::record_memory_feedback(conn, memory_id, kind, user_id, payload, now)
            })
            .map_err(dream_error)
    }
}

pub(crate) struct ChannelEventSink {
    channel: Channel<EvaluationEvent>,
    closed: AtomicBool,
}

impl ChannelEventSink {
    pub(crate) fn new(channel: Channel<EvaluationEvent>) -> Self {
        Self {
            channel,
            closed: AtomicBool::new(false),
        }
    }
}

impl EventSink for ChannelEventSink {
    fn emit(&self, event: EvaluationEvent) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        if let Err(error) = self.channel.send(event) {
            self.closed.store(true, Ordering::Relaxed);
            tracing::debug!(error = %error, "writing evaluation channel closed");
        }
    }
}

fn writing_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("writing.error", error.to_string(), false)
}

fn enrichment_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("enrichment.error", error.to_string(), false)
}

fn coach_feedback_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("coach.feedback_failed", error.to_string(), false)
}

fn agent_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("agent.persistence_failed", error.to_string(), false)
}

fn agent_thread_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("agent_thread.persistence_failed", error.to_string(), false)
}

fn observation_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new(
        "learning.observation_projection_failed",
        error.to_string(),
        false,
    )
}

fn cognitive_read_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("learning.cognitive_read_failed", error.to_string(), false)
}

fn memory_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("memory.persistence_failed", error.to_string(), false)
}

fn learner_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("learning.learner_model_failed", error.to_string(), false)
}

fn journal_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("journal.build_failed", error.to_string(), false)
}

fn dream_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("dream.run_failed", error.to_string(), false)
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/writing_cancel_delete.rs"]
mod writing_cancel_delete;

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_application::CoachStore;

    fn marker_finished_at(db: &AppDb) -> Option<String> {
        db.with_conn(|conn| {
            conn.query_row(
                "SELECT finished_at FROM learning_projection_runs WHERE projector_key='learning_observation_v1'",
                [],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other.into()),
            })
        })
        .unwrap()
    }

    #[test]
    fn a_frozen_coach_note_follows_edits_and_is_rechecked_before_send() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(dir.path());
        let thread = db.with_conn(|conn| ielts_db::ensure_coach_thread(conn, &ielts_db::EnsureCoachThreadCommand {
            thread_id: None, attempt_id: None, asset_id: None, kind: "chat".into(),
        })).unwrap();
        let write = |text: &str| db.with_conn(|conn| ielts_db::upsert_explicit_preference(conn,
            &ielts_domain::ExplicitPreferenceUpsert {
                user_id: "local".into(), preference_key: "user_note.x".into(), scope: "activity:reading".into(),
                source: "user".into(), value: Value::String(text.into()),
            })).unwrap();
        let first = ApplicationStore::new(&db);
        write("Old wording");
        let activity = ielts_domain::Activity::Reading;
        let original = first.learner_profile(&thread.id, activity).unwrap();
        assert_eq!(original.preferences[0].statement, "Old wording");
        assert!(db.with_conn(|conn| first.coach_replay.current(conn)).unwrap());
        write("New wording");
        assert!(!db.with_conn(|conn| first.coach_replay.current(conn)).unwrap());

        let next = ApplicationStore::new(&db);
        let edited = next.learner_profile(&thread.id, activity).unwrap();
        assert_eq!(edited.preferences[0].statement, "New wording");
        db.with_conn(|conn| {
            assert!(next.coach_replay.current(conn)?);
            ielts_db::delete_explicit_preference(conn, &ielts_domain::ExplicitPreferenceDelete {
                user_id: "local".into(), preference_key: "user_note.x".into(), scope: "activity:reading".into(),
            })?;
            assert!(!next.coach_replay.current(conn)?);
            Ok(())
        }).unwrap();
        assert!(ApplicationStore::new(&db).learner_profile(&thread.id, activity).unwrap().preferences.is_empty());
    }

    #[test]
    fn a_frozen_thread_does_not_refresh_projections_on_later_turns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("frozen.db");
        let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(&path)).unwrap();
        ielts_db::migrate(&mut conn).unwrap();
        let db = AppDb::from_test_connection(conn, path);
        let thread = db
            .with_conn(|conn| {
                ielts_db::ensure_coach_thread(
                    conn,
                    &ielts_db::EnsureCoachThreadCommand {
                        thread_id: None,
                        attempt_id: None,
                        asset_id: None,
                        kind: "chat".into(),
                    },
                )
            })
            .unwrap();
        let store = ApplicationStore::new(&db);
        assert_eq!(marker_finished_at(&db), None);

        store.learner_profile(&thread.id, ielts_domain::Activity::Reading).unwrap();
        let after_freeze = marker_finished_at(&db);
        assert!(after_freeze.is_some(), "the first turn refreshes before freezing");

        // A ledger change would make any refresh rebuild and move the marker.
        db.with_conn(|conn| {
            conn.execute("UPDATE learning_ledger_epoch SET epoch = epoch + 1", [])?;
            Ok(())
        })
        .unwrap();
        store.learner_profile(&thread.id, ielts_domain::Activity::Reading).unwrap();
        assert_eq!(marker_finished_at(&db), after_freeze);
    }
}
