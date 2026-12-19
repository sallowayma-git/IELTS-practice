//! Workspace replies may quote files. Keep the active dialogue out of synced
//! agent_messages. Never carry raw tool results or grants forward.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ielts_domain::companion::{CompletedTurn, HISTORY_TURNS};
use ielts_domain::ErrorEnvelope;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct WorkspaceConversations(Mutex<VecDeque<Entry>>);

struct Entry {
    id: Uuid,
    root: PathBuf,
    dialogue: Arc<AsyncMutex<Dialogue>>,
}

#[derive(Default)]
pub(super) struct Dialogue(VecDeque<CompletedTurn>);

impl WorkspaceConversations {
    pub(super) fn open(&self, id: Uuid, root: &Path) -> Result<Arc<AsyncMutex<Dialogue>>, ErrorEnvelope> {
        let mut entries = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(index) = entries.iter().position(|item| item.id == id) {
            if entries[index].root != root {
                return Err(ErrorEnvelope::new("agent.workspace_changed", "工作区已更改，请新建对话", false));
            }
            let entry = entries.remove(index).expect("indexed workspace conversation");
            let dialogue = entry.dialogue.clone();
            entries.push_back(entry);
            return Ok(dialogue);
        }
        // A busy thread may have a queued follow-up. Never evict it.
        if entries.len() >= 8 {
            let idle = entries.iter().position(|item| Arc::strong_count(&item.dialogue) == 1)
                .ok_or_else(|| ErrorEnvelope::new("agent.busy", "请等待工作区任务完成", true))?;
            entries.remove(idle);
        }
        let dialogue = Arc::new(AsyncMutex::new(Dialogue::default()));
        entries.push_back(Entry { id, root: root.to_owned(), dialogue: dialogue.clone() });
        Ok(dialogue)
    }
}

impl Dialogue {
    pub(super) fn history(&self) -> Vec<CompletedTurn> {
        self.0.iter().cloned().collect()
    }

    pub(super) fn remember(&mut self, question: &str, answer: &str) {
        if self.0.len() == HISTORY_TURNS { self.0.pop_front(); }
        self.0.push_back(CompletedTurn { question: bounded(question), answer: bounded(answer) });
    }
}

fn bounded(text: &str) -> String {
    const MAX: usize = 32 * 1024;
    if text.len() <= MAX { return text.to_owned(); }
    let head = &text[..text.floor_char_boundary(MAX / 2)];
    let tail = &text[text.ceil_char_boundary(text.len() - MAX / 2)..];
    format!("{head}[…节选…]{tail}")
}

#[cfg(test)]
include!("../../../../developer/tests/rust/workspace_conversation.rs");
