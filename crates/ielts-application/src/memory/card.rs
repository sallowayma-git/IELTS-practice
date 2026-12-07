//! Preference cards: the coach offers to remember a note, the learner decides.
//!
//! Confirming writes one `preference` memory (`user_explicit` when the learner
//! confirms by hand, `consolidated` when the host auto-saves it, so it decays
//! like any inferred memory) through
//! [`MemoryService::create_learner_memory`] (the one validator, the one promotion,
//! the one capacity rule) and records the decision in the coach message's payload.
//! Dismissing only records the decision. Neither adds a table: the card and its
//! decision live in the assistant message's own payload (`memoryCard`,
//! `memoryCardState`), which keeps the note, the card and the learner's answer in one
//! row that the backup and history deletion already cover.
//!
//! Confirming is idempotent per (message, note): the memory's identity is derived
//! from the pair, so a repeat (or a retry after a crash between the memory and the
//! decision) finds the memory that is already there and only records the decision.

use ielts_db::{memory_card_key_for_activity, MemoryCardSource, CARD_CONFIRMED, CARD_DISMISSED};
use ielts_domain::{is_safe_for_prompt, MemoryNamespace, MemoryScope, MemorySourceClass};
use sha2::{Digest, Sha256};

use crate::ApplicationError;

use super::{CreateLearnerMemoryCommand, MemoryService, MemoryStore};

/// Longest card text the learner may confirm, in characters: the length the coach
/// is held to for a note, so editing a card never needs more room than writing it.
pub const MEMORY_CARD_TEXT_CHARS: usize = 300;

pub trait MemoryCardStore {
    /// The card under a note of an assistant message, if there is one.
    fn card_source(
        &self,
        user_id: &str,
        message_id: &str,
        note_index: usize,
    ) -> Result<Option<MemoryCardSource>, ApplicationError>;

    /// The learner's active memory for this card key, if confirmed before.
    fn active_card_memory(&self, user_id: &str, canonical_key: &str) -> Result<Option<String>, ApplicationError>;

    /// The learner confirmed by hand a card that was auto-saved: make its memory theirs
    /// (`user_explicit`). A no-op for a memory that is not an auto-save.
    fn adopt_card_memory(&self, _memory_id: &str) -> Result<(), ApplicationError> {
        Ok(())
    }

    /// Write `memoryCardState` (`confirmed` | `dismissed`) into the message payload.
    fn record_card_state(&self, message_id: &str, state: &str) -> Result<(), ApplicationError>;

    /// Tag the card's memory with its note's question type, when the note names a skill.
    fn tag_card_subject(&self, _memory_id: &str, _message_id: &str, _note_index: usize) -> Result<(), ApplicationError> {
        Ok(())
    }
}

pub struct MemoryCardService<'a> {
    memory: &'a dyn MemoryStore,
    cards: &'a dyn MemoryCardStore,
}

impl<'a> MemoryCardService<'a> {
    pub fn new(memory: &'a dyn MemoryStore, cards: &'a dyn MemoryCardStore) -> Self {
        Self { memory, cards }
    }

    /// Remember the card as the learner wrote it (`user_explicit`). Returns the memory's id.
    pub fn confirm(&self, user_id: &str, message_id: &str, note_index: usize, text: &str) -> Result<String, ApplicationError> {
        self.confirm_as(user_id, message_id, note_index, text, MemorySourceClass::UserExplicit)
    }

    /// Remember the card on the learner's behalf, without a decision from them: an
    /// ordinary decaying memory (`consolidated`), not one of the learner's own.
    pub fn auto_save(&self, user_id: &str, message_id: &str, note_index: usize, text: &str) -> Result<String, ApplicationError> {
        self.confirm_as(user_id, message_id, note_index, text, MemorySourceClass::Consolidated)
    }

    fn confirm_as(
        &self,
        user_id: &str,
        message_id: &str,
        note_index: usize,
        text: &str,
        source_class: MemorySourceClass,
    ) -> Result<String, ApplicationError> {
        let text = card_text(text)?;
        let card = self.card(user_id, message_id, note_index)?;
        let key = memory_card_key_for_activity(message_id, note_index, card.activity);
        let memory_id = match self.cards.active_card_memory(user_id, &key)? {
            Some(existing) => {
                // A hand confirmation of an auto-saved card is the learner's own word now;
                // an automatic save of an existing memory changes nothing.
                if source_class == MemorySourceClass::UserExplicit {
                    self.cards.adopt_card_memory(&existing)?;
                }
                existing
            }
            None => self.create(user_id, message_id, note_index, &key, &text, card, source_class)?,
        };
        // The subject is a label, not the decision: a failure here never fails the confirm.
        if let Err(error) = self.cards.tag_card_subject(&memory_id, message_id, note_index) {
            tracing::warn!(code = %error.code, "memory card subject tagging failed");
        }
        self.cards.record_card_state(message_id, CARD_CONFIRMED)?;
        Ok(memory_id)
    }

    /// Decline the card. A confirmed card is a memory now: it is governed in the
    /// memory center, not taken back here.
    pub fn dismiss(&self, user_id: &str, message_id: &str, note_index: usize) -> Result<(), ApplicationError> {
        let card = self.card(user_id, message_id, note_index)?;
        if card.state.as_deref() == Some(CARD_CONFIRMED) {
            return Err(ApplicationError::new(
                "memory_card.already_confirmed",
                "这条偏好已经记住了。要改动它，请到记忆中心操作。",
                false,
            ));
        }
        self.cards.record_card_state(message_id, CARD_DISMISSED)
    }

    fn card(&self, user_id: &str, message_id: &str, note_index: usize) -> Result<MemoryCardSource, ApplicationError> {
        self.cards.card_source(user_id, message_id, note_index)?.ok_or_else(|| {
            ApplicationError::new("memory_card.not_found", "找不到这张偏好卡片，它可能已被删除。", false)
        })
    }

    fn create(
        &self,
        user_id: &str,
        message_id: &str,
        note_index: usize,
        key: &str,
        text: &str,
        card: MemoryCardSource,
        source_class: MemorySourceClass,
    ) -> Result<String, ApplicationError> {
        let evidence = card.evidence_observation_id.ok_or_else(|| {
            ApplicationError::new(
                "memory_card.no_source",
                "找不到这张卡片对应的提问记录，暂时不能保存。",
                false,
            )
        })?;
        let created = MemoryService::new(self.memory)
            .create_learner_memory(&CreateLearnerMemoryCommand {
                // The text is part of the key: after a refusal, the learner may edit it and try again.
                request_id: format!("coach-card:{message_id}:{note_index}:{}", text_hash(text)),
                user_id: user_id.to_owned(),
                namespace: MemoryNamespace::Preference,
                canonical_key: key.to_owned(),
                scope: MemoryScope::Activity { key: card.activity },
                statement: text.to_owned(),
                source_class,
                evidence_observation_ids: vec![evidence],
                actor_id: "coach_memory_card".into(),
                reason: "learner confirmed a coach preference card".into(),
            })
            .map_err(card_error)?;
        created.memory_id.ok_or_else(|| {
            ApplicationError::new("memory_card.rejected", "这条偏好没有保存成功，请稍后再试。", true)
        })
    }
}

/// The text the learner confirmed: trimmed, non-empty, bounded, and fit for a prompt.
fn card_text(text: &str) -> Result<String, ApplicationError> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let refuse = |message: &str| Err(ApplicationError::new("memory_card.invalid_text", message, false));
    if text.is_empty() {
        return refuse("请先写下要记住的偏好。");
    }
    if text.chars().count() > MEMORY_CARD_TEXT_CHARS {
        return refuse("这条偏好太长了，请控制在 300 个字以内。");
    }
    if !is_safe_for_prompt(&text) {
        return refuse("这句话里有不能交给教练的内容（像指令、密钥或健康、性格类判断），不能保存。请换一种说法。");
    }
    Ok(text)
}

fn text_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())[..6].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A refusal of the validator becomes the card's own code; anything else is passed through.
fn card_error(error: ApplicationError) -> ApplicationError {
    match error.code.as_str() {
        "memory.rejected" | "memory.quarantined" | "memory.duplicate" => ApplicationError::new(
            "memory_card.rejected",
            format!("这条偏好不能保存：{}", error.message),
            false,
        ),
        _ => error,
    }
}
