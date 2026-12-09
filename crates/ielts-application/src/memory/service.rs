use std::collections::BTreeSet;

use ielts_domain::{
    is_user_note_key, validate_explicit_preference, ExplicitPreference,
    ExplicitPreferenceDelete, ExplicitPreferenceIssue, ExplicitPreferenceUpsert,
    MemoryCatalog, MemoryCatalogQuery, MemoryContextPreview,
    MemoryContextQuery, MemoryArchiveCommand, MemoryForgetCommand,
    MemoryMutationProposal, MemoryMutationProposalBatch, MemoryMutationReceipt, MemoryNamespace,
    MemoryProposalDisposition, MemoryProposalValidationReport, MemoryScope, MemorySourceClass,
    MemoryValidationSnapshot, MemoryWriteInput, MAX_USER_NOTE_PREFERENCES,
    MEMORY_PROPOSAL_SCHEMA_VERSION,
};

use crate::ApplicationError;

use super::{MemoryProposalOrigin, MemoryProposalValidator};

/// One memory the learner wrote or confirmed themselves (a coach preference
/// card, say). It enters through the same validator and promotion as every other
/// memory; only its origin differs.
#[derive(Debug, Clone)]
pub struct CreateLearnerMemoryCommand {
    pub user_id: String,
    pub namespace: MemoryNamespace,
    pub canonical_key: String,
    pub scope: MemoryScope,
    pub statement: String,
    /// `UserExplicit` when the learner confirmed it themselves, `Consolidated` when the host
    /// saved it for them: only the first is exempt from forgetting and eviction.
    pub source_class: MemorySourceClass,
    /// Observations the memory rests on (the learner's own message, for a coach card).
    pub evidence_observation_ids: Vec<String>,
    pub actor_id: String,
    pub reason: String,
}

/// What the validator made of one batch of cognitive mutations. The accepted
/// proposals are applied by the host inside its own transaction (the weekly
/// report's), not here: validating writes nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidatedMutations {
    /// Proposals the validator accepted, in the order the model sent them.
    pub accepted: Vec<MemoryMutationProposal>,
    /// Proposals the validator did not accept (invalid, duplicate, quarantined).
    pub rejected: usize,
}

pub trait MemoryStore {
    fn validation_snapshot(
        &self,
        user_id: &str,
        observation_ids: &[String],
    ) -> Result<MemoryValidationSnapshot, ApplicationError>;

    fn upsert_explicit_preference(
        &self,
        command: &ExplicitPreferenceUpsert,
    ) -> Result<ExplicitPreference, ApplicationError>;

    /// The learner's active explicit preferences (Notebook "你告诉我们的").
    fn list_explicit_preferences(&self, user_id: &str) -> Result<Vec<ExplicitPreference>, ApplicationError>;

    /// Erase one explicit preference on the learner's request.
    fn delete_explicit_preference(&self, command: &ExplicitPreferenceDelete) -> Result<bool, ApplicationError>;

    fn context_preview(
        &self,
        query: &MemoryContextQuery,
    ) -> Result<MemoryContextPreview, ApplicationError>;

    /// Product-host catalog read (M9/18.3): governable memory items for the
    /// console. Not a Context Pack; private/restricted rows never leave the db.
    fn load_catalog(&self, query: &MemoryCatalogQuery) -> Result<MemoryCatalog, ApplicationError>;

    fn archive_memory(&self, command: &MemoryArchiveCommand) -> Result<(), ApplicationError>;
    fn forget_memory(&self, command: &MemoryForgetCommand) -> Result<(), ApplicationError>;

    /// Write a validated learner-origin memory (`user_explicit`, or the host's `consolidated`
    /// auto-save of a card the learner has not yet confirmed) in one
    /// transaction (see `ielts_db::create_learner_memory`). Stores that only serve the
    /// model's proposals need not implement it.
    fn create_learner_memory(
        &self,
        _input: &MemoryWriteInput,
        _actor_id: &str,
        _reason: &str,
    ) -> Result<MemoryMutationReceipt, ApplicationError> {
        Err(ApplicationError::new("memory.unsupported", "this store cannot create learner memories", false))
    }
}

pub struct MemoryService<'a> {
    store: &'a dyn MemoryStore,
    validator: MemoryProposalValidator,
}

impl<'a> MemoryService<'a> {
    pub fn new(store: &'a dyn MemoryStore) -> Self {
        Self {
            store,
            validator: MemoryProposalValidator::default(),
        }
    }

    /// The weekly dream's gate: validate the batch with the same validator as every
    /// cognitive proposal and hand back the proposals it accepted. Nothing is written
    /// here; the caller applies them in the same transaction as its report, so a
    /// failure leaves memory unchanged.
    pub fn validate_cognitive_mutations(
        &self,
        user_id: &str,
        batch: &MemoryMutationProposalBatch,
        source_class: MemorySourceClass,
    ) -> Result<ValidatedMutations, ApplicationError> {
        let evidence_ids = batch
            .proposals
            .iter()
            .flat_map(|proposal| proposal.evidence_observation_ids().iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let snapshot = self.store.validation_snapshot(user_id, &evidence_ids)?;
        let validation = self.validator.validate(
            batch,
            MemoryProposalOrigin::CognitiveRuntime { source_class },
            &snapshot,
        );
        if !validation.batch_issues.is_empty() {
            return Ok(ValidatedMutations { accepted: Vec::new(), rejected: batch.proposals.len() });
        }
        let mut outcome = ValidatedMutations::default();
        for decision in &validation.decisions {
            let Some(proposal) = batch.proposals.get(decision.proposal_index) else { continue };
            match decision.disposition {
                MemoryProposalDisposition::Pending => outcome.accepted.push(proposal.clone()),
                MemoryProposalDisposition::Noop => {}
                _ => outcome.rejected += 1,
            }
        }
        Ok(outcome)
    }

    /// Create a memory for what the learner wrote or confirmed (`user_explicit`), or that
    /// the host saved for them (`consolidated`). The same validator as every proposal
    /// (the trusted origin may claim either),
    /// then one transaction writes the memory with its evidence and audit row. A
    /// learner memory is never evicted by capacity governance and can only be created,
    /// never used to change another memory.
    pub fn create_learner_memory(
        &self,
        command: &CreateLearnerMemoryCommand,
    ) -> Result<MemoryMutationReceipt, ApplicationError> {
        let batch = MemoryMutationProposalBatch {
            schema_version: MEMORY_PROPOSAL_SCHEMA_VERSION,
            proposals: vec![MemoryMutationProposal::Add {
                namespace: command.namespace,
                canonical_key: command.canonical_key.clone(),
                scope: command.scope,
                statement: command.statement.clone(),
                evidence_observation_ids: command.evidence_observation_ids.clone(),
                horizon: None,
            }],
        };
        let snapshot = self.store.validation_snapshot(&command.user_id, &command.evidence_observation_ids)?;
        let source_class = command.source_class;
        let validation =
            self.validator.validate(&batch, MemoryProposalOrigin::RustTrusted { source_class }, &snapshot);
        let accepted = validation.batch_issues.is_empty()
            && matches!(validation.decisions.as_slice(), [decision] if decision.disposition == MemoryProposalDisposition::Pending);
        if !accepted {
            return Err(refusal(&validation));
        }
        let input = MemoryWriteInput {
            user_id: command.user_id.clone(),
            source_class,
            batch,
            validation,
            snapshot,
        };
        self.store.create_learner_memory(&input, &command.actor_id, &command.reason)
    }

    /// Validate a learner-authored preference before it reaches the store, so a
    /// refused write comes back with a stable code and a message the learner
    /// can read. The store validates again; this is the friendly gate.
    pub fn put_explicit_preference(
        &self,
        command: &ExplicitPreferenceUpsert,
    ) -> Result<ExplicitPreference, ApplicationError> {
        let command = validate_explicit_preference(command).map_err(preference_error)?;
        if is_user_note_key(&command.preference_key) {
            let existing = self.store.list_explicit_preferences(&command.user_id)?;
            let notes = existing.iter().filter(|pref| is_user_note_key(&pref.preference_key));
            let replaces = existing.iter().any(|pref| {
                pref.preference_key == command.preference_key && pref.scope == command.scope
            });
            if !replaces && notes.count() >= MAX_USER_NOTE_PREFERENCES {
                return Err(preference_error(ExplicitPreferenceIssue::TooMany));
            }
        }
        self.store.upsert_explicit_preference(&command)
    }

    pub fn list_explicit_preferences(&self, user_id: &str) -> Result<Vec<ExplicitPreference>, ApplicationError> {
        self.store.list_explicit_preferences(user_id)
    }

    pub fn delete_explicit_preference(
        &self,
        command: &ExplicitPreferenceDelete,
    ) -> Result<bool, ApplicationError> {
        self.store.delete_explicit_preference(command)
    }

    pub fn context_preview(
        &self,
        query: &MemoryContextQuery,
    ) -> Result<MemoryContextPreview, ApplicationError> {
        self.store.context_preview(query)
    }

    /// M9/18.3 product-host catalog read for the console.
    pub fn load_catalog(&self, query: &MemoryCatalogQuery) -> Result<MemoryCatalog, ApplicationError> {
        self.store.load_catalog(query)
    }

    pub fn archive_memory(&self, command: &MemoryArchiveCommand) -> Result<(), ApplicationError> {
        self.store.archive_memory(command)
    }

    pub fn forget_memory(&self, command: &MemoryForgetCommand) -> Result<(), ApplicationError> {
        self.store.forget_memory(command)
    }
}

/// Why the validator did not accept a learner's memory, in its own words.
fn refusal(report: &MemoryProposalValidationReport) -> ApplicationError {
    let decision = report.decisions.first();
    let issue = report
        .batch_issues
        .first()
        .or_else(|| decision.and_then(|decision| decision.issues.first()));
    let code = decision.map_or("rejected", |decision| decision.disposition.as_str());
    let message = issue.map_or_else(|| format!("memory was not created ({code})"), |issue| issue.message.clone());
    ApplicationError::new(format!("memory.{code}"), message, false)
}

fn preference_error(issue: ExplicitPreferenceIssue) -> ApplicationError {
    ApplicationError::new(issue.code(), issue.message(), false)
}
