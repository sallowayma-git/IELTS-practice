use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension};

use crate::DbResult;

/// For a coach_messages row named m. Resolve both sides of a turn through
/// the answer's references. User-visible messages and their FTS rows stay
/// intact. Never infer a citation from matching words or a thread's profile.
pub(crate) const REPLAY_ALLOWED: &str = "NOT EXISTS (
    SELECT 1 FROM coach_messages a
    WHERE a.thread_id=m.thread_id AND a.sequence=m.sequence+(m.role='user')
      AND a.role='assistant' AND EXISTS (
        SELECT 1 FROM memory_items forgotten
        WHERE forgotten.status='deleted' AND forgotten.id IN (
          SELECT c.value->>'$.id'
          FROM json_each(CASE WHEN json_valid(a.structured_payload) THEN a.structured_payload END, '$.citations') c
          WHERE c.type='object' AND c.value->>'$.kind'='memory'
          UNION ALL
          SELECT value FROM json_each(CASE WHEN json_valid(a.structured_payload) THEN a.structured_payload END, '$.memoryIdsUsed')
          UNION ALL
          SELECT i.value FROM coach_strategy_assignments_v0 s, json_each(s.memory_ids_used_json) i
          WHERE s.coach_message_id=a.id
        )
      )
)";

/// Plain dialogue loses the typed references visible in a profile or tool
/// result. Keep source message ids on the host for this request only, so an
/// intervening forget revokes a prepared send, including transport retries.
#[derive(Clone, Default)]
pub struct CoachReplay(Arc<Mutex<Tracked>>);

/// Keep the exact scope, key and value shown in any round. Two versions of
/// the same preference must both be checked if the learner edited it mid-run.
#[derive(Default)]
struct Tracked {
    messages: BTreeSet<String>,
    preferences: Vec<(String, String, serde_json::Value)>,
}

impl CoachReplay {
    fn lock(&self) -> std::sync::MutexGuard<'_, Tracked> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn track<'a>(&self, ids: impl IntoIterator<Item = &'a str>) {
        self.lock().messages.extend(ids.into_iter().map(str::to_owned));
    }

    pub fn track_preference(&self, scope: &str, key: &str, value: &serde_json::Value) {
        let mut tracked = self.lock();
        let entry = (scope.to_owned(), key.to_owned(), value.clone());
        if !tracked.preferences.contains(&entry) {
            tracked.preferences.push(entry);
        }
    }

    pub fn current(&self, conn: &Connection) -> DbResult<bool> {
        let tracked = self.lock();
        let messages_ok = tracked.messages.is_empty()
            || conn.query_row(
                &format!("SELECT count(*) FROM coach_messages m
                          WHERE m.id IN (SELECT value FROM json_each(?1)) AND {REPLAY_ALLOWED}"),
                [serde_json::to_string(&tracked.messages)?],
                |row| Ok(row.get::<_, usize>(0)? == tracked.messages.len()),
            )?;
        if !messages_ok {
            return Ok(false);
        }
        if tracked.preferences.is_empty() {
            return Ok(true);
        }
        let mut lookup = conn.prepare(
            "SELECT value_json FROM explicit_user_preferences
             WHERE user_id='local' AND scope=?1 AND preference_key=?2 AND status='active'",
        )?;
        for (scope, key, value) in &tracked.preferences {
            let raw = lookup.query_row([scope, key], |row| row.get::<_, String>(0)).optional()?;
            let current = raw.as_deref().map(serde_json::from_str::<serde_json::Value>).transpose()?;
            if current.as_ref() != Some(value) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
