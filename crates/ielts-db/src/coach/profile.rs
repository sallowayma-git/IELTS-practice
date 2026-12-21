//! The learner profile a coach thread is tailored with.
//!
//! Selected once, on the thread's first coach run, and frozen on the thread row
//! (`coach_threads.learner_profile_json`). Every later turn replays the stored
//! bytes (answer reproducibility, prompt-prefix cache), except what the learner
//! withdrew: a permanently forgotten memory, a memory the learner archived
//! (`memory_mutations.actor_type='user'`) and a cleared explicit preference.
//! For a learner-edited note the slot stays frozen, but the wording follows the edit.
//! System archives (stale sweep, consolidation supersede, capacity) stay frozen. A
//! capacity eviction that a learner action triggered is written with actor 'user'
//! and reason 'capacity'; it is not a learner archive. A pattern orphaned by
//! consolidation (actor 'system') stays frozen even if its support was learner-archived.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use ielts_domain::Activity;

use crate::sqlite::{DbError, DbResult};

const PROFILE_USER_ID: &str = "local";

pub const PROFILE_MAX_DIMENSIONS: usize = 5;

/// Per-list caps, then one total cap over the serialized snapshot.
pub const PROFILE_MAX_PREFERENCES: usize = 5;
pub const PROFILE_MAX_MEMORIES: usize = 8;
pub const PROFILE_MAX_WEAK_SKILLS: usize = 3;
pub const PROFILE_TOKEN_BUDGET: u32 = 800;
/// A skill is only claimed weak below this mastery...
pub const WEAK_SKILL_MASTERY_CEILING: f64 = 0.6;
/// ...and only with evidence from at least this many distinct articles.
pub const WEAK_SKILL_MIN_DISTINCT_ASSETS: i64 = 2;

/// The practice scene a profile is selected for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoachScene {
    pub activity: Activity,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnerProfileSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferences: Vec<ProfileStatement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memories: Vec<ProfileStatement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weak_skills: Vec<WeakSkill>,
    /// Unconfirmed observations from recent days of teaching notes, ids
    /// `signal:<messageId>:<noteIndex>`. Absent from every profile frozen before
    /// this field existed, and from the bytes of any profile that has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_signals: Vec<ProfileStatement>,
    /// Host-measured behaviour facts, ids `dim:<key>`. Absent from every profile
    /// frozen before this field existed, and when there is too little evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<ProfileStatement>,
}

/// One preference, learned memory or recent signal. `id` is the memory id
/// (`mem-...`) for a memory item, `preference:<scope>:<key>` for an explicit
/// preference row, or `signal:<messageId>:<noteIndex>` for a recent signal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStatement {
    pub id: String,
    pub statement: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeakSkill {
    pub skill_key: String,
    pub label: String,
    /// Mastery mean rounded to two decimals.
    pub mastery: f64,
    pub distinct_articles: u32,
}

impl LearnerProfileSnapshot {
    /// Empty means no profile data message is needed.
    pub fn is_empty(&self) -> bool {
        self.preferences.is_empty()
            && self.memories.is_empty()
            && self.weak_skills.is_empty()
            && self.recent_signals.is_empty()
            && self.dimensions.is_empty()
    }

    /// Memory item ids present in the snapshot, in prompt order.
    pub fn memory_ids(&self) -> Vec<String> {
        self.preferences
            .iter()
            .chain(&self.memories)
            .map(|entry| entry.id.clone())
            .filter(|id| id.starts_with("mem-"))
            .collect()
    }

}

/// Select the validated profile for the bound practice activity.
pub fn select_learner_profile_for_scene(conn: &Connection, scene: &CoachScene) -> DbResult<LearnerProfileSnapshot> {
    crate::system_context::build_coach_system_context_for_activity(conn, PROFILE_USER_ID, scene.activity)
}

/// Replays the frozen copy minus what the learner has since withdrawn: a
/// memory that is deleted or that the learner archived, and an explicit
/// preference that no longer exists. System archives do not count: they stay in
/// the frozen bytes. The check is on read, so a withdrawal takes effect on the
/// next turn and no other thread's frozen bytes are touched. The profile is
/// never re-selected. A notebook edit replaces just the wording in its old slot.
fn read_frozen_profile(conn: &Connection, raw: &str) -> DbResult<LearnerProfileSnapshot> {
    let mut profile: LearnerProfileSnapshot = serde_json::from_str(raw)?;
    let ids = profile.preferences.iter().chain(&profile.memories).map(|entry| entry.id.clone()).collect();
    let mut gone = crate::memory::redaction::withdrawn_coach_references(conn, &ids)?;
    let mut edited = false;
    for entry in &mut profile.preferences {
        let Some((scope, key)) = preference_parts(&entry.id) else { continue };
        let raw: Option<String> = conn.query_row(
            "SELECT value_json FROM explicit_user_preferences
              WHERE user_id=?1 AND preference_key=?2 AND scope=?3 AND status='active'",
            params![PROFILE_USER_ID, key, scope],
            |row| row.get(0),
        ).optional()?;
        let Some(raw) = raw else {
            gone.insert(entry.id.clone());
            continue;
        };
        if !ielts_domain::is_user_note_key(key) {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(&raw)?;
        let Some(text) = value.as_str().and_then(|s| crate::system_context::accept(s.to_owned())) else {
            gone.insert(entry.id.clone());
            continue;
        };
        edited |= text != entry.statement;
        entry.statement = text;
    }
    profile.preferences.retain(|entry| !gone.contains(&entry.id));
    profile.memories.retain(|entry| !gone.contains(&entry.id));
    if edited {
        profile = crate::system_context::fit(profile, PROFILE_TOKEN_BUDGET);
    }
    Ok(profile)
}

fn preference_parts(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("preference:")?.rsplit_once(':')
}

impl LearnerProfileSnapshot {
    /// Track every explicit preference row the model is shown, so a later
    /// delete or edit revokes a prepared send. The profile holds rendered text
    /// (`value` or `key: value`), so the tracked value is the stored one whose
    /// rendering is exactly that statement. A row that has drifted from its
    /// frozen wording shows stale text that no stored value stands behind.
    pub fn track_preferences(&self, conn: &Connection, replay: &super::CoachReplay) -> DbResult<()> {
        for entry in &self.preferences {
            let Some((scope, key)) = preference_parts(&entry.id) else { continue };
            let raw: Option<String> = conn.query_row(
                "SELECT value_json FROM explicit_user_preferences
                  WHERE user_id=?1 AND preference_key=?2 AND scope=?3 AND status='active'",
                params![PROFILE_USER_ID, key, scope],
                |row| row.get(0),
            ).optional()?;
            let Some(value) = raw.map(|raw| serde_json::from_str::<serde_json::Value>(&raw)).transpose()? else {
                continue;
            };
            let rendered = match &value {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            if entry.statement == rendered.trim() || entry.statement == format!("{key}: {rendered}").trim() {
                replay.track_preference(scope, key, &value);
            }
        }
        Ok(())
    }
}

/// Unfreezes every coach thread whose profile carries `memory_id`, so the next
/// turn selects a fresh one (with the learner's correction in it). Other threads
/// keep their frozen bytes. This is a learner correction, so it overrides the
/// frozen rule; re-freezing counts one more recall for each memory the thread
/// carries.
pub fn unfreeze_threads_citing_memory(conn: &Connection, memory_id: &str) -> DbResult<usize> {
    conn.execute(
        "UPDATE coach_threads SET learner_profile_json=NULL
          WHERE kind!='companion' AND learner_profile_json IS NOT NULL
            AND instr(learner_profile_json, '\"id\":\"' || ?1 || '\"') > 0",
        [memory_id],
    )
    .map_err(Into::into)
}

/// The thread's frozen profile, selected and stored on first use. The first
/// freeze also counts one recall for every memory item it carries, in the same
/// transaction. An empty profile is frozen too, so it stays empty.
pub fn freeze_coach_learner_profile_for_activity(
    conn: &Connection,
    thread_id: &str,
    activity: Activity,
) -> DbResult<LearnerProfileSnapshot> {
    let tx = conn.unchecked_transaction()?;
    let stored: Option<Option<String>> = tx
        .query_row(
            "SELECT learner_profile_json FROM coach_threads WHERE id=?1",
            [thread_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(stored) = stored else {
        return Err(DbError::Message(format!("coach thread not found: {thread_id}")));
    };
    if let Some(raw) = stored {
        return read_frozen_profile(&tx, &raw);
    }
    let snapshot = select_learner_profile_for_scene(&tx, &CoachScene { activity })?;
    tx.execute(
        "UPDATE coach_threads SET learner_profile_json=?1 WHERE id=?2 AND learner_profile_json IS NULL",
        params![serde_json::to_string(&snapshot)?, thread_id],
    )?;
    let now = chrono::Utc::now().to_rfc3339();
    for id in snapshot.memory_ids() {
        tx.execute(
            "UPDATE memory_items SET recall_count=recall_count+1,last_recalled_at=?1 WHERE id=?2",
            params![now, id],
        )?;
    }
    tx.commit()?;
    Ok(snapshot)
}

/// Whether the thread already holds its frozen learner profile. A frozen
/// thread never needs fresh projections again.
pub fn coach_profile_is_frozen(conn: &Connection, thread_id: &str) -> DbResult<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM coach_threads WHERE id=?1 AND learner_profile_json IS NOT NULL)",
        [thread_id],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

/// Memory ids of a thread's frozen profile (empty before the first freeze).
pub fn frozen_profile_memory_ids(conn: &Connection, thread_id: &str) -> DbResult<Vec<String>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT learner_profile_json FROM coach_threads WHERE id=?1",
            [thread_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    match raw {
        Some(raw) => Ok(read_frozen_profile(conn, &raw)?.memory_ids()),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::migrate;
    use crate::sqlite::{open_connection, DbOpenOptions};

    fn frozen_db(profile: &str) -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("p.db"))).unwrap();
        migrate(&mut conn).unwrap();
        conn.execute(
            "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,created_by,content_hash,created_at,updated_at,version)
             VALUES ('mem-a','local','strategy','activity:reading','k','l','c','active','consolidated','t','h','2026-01-01','2026-01-01',1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO explicit_user_preferences (user_id,preference_key,scope,value_json,status,source,created_at,updated_at)
             VALUES ('local','user_note.x','global','\"brief\"','active','user','2026-01-01','2026-01-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO coach_threads (id,status,learner_profile_json,created_at,updated_at) VALUES ('t1','active',?1,'2026-01-01','2026-01-01')",
            [profile],
        )
        .unwrap();
        (dir, conn)
    }

    const FROZEN: &str = r#"{"preferences":[{"id":"preference:global:user_note.x","statement":"brief"}],"memories":[{"id":"mem-a","statement":"c"}]}"#;

    fn archive_by(conn: &Connection, actor: &str) {
        conn.execute("UPDATE memory_items SET status='archived'", []).unwrap();
        conn.execute(
            "INSERT INTO memory_mutations (id,memory_id,operation,actor_type,reason,created_at)
             VALUES ('mmut-1','mem-a','archive',?1,'r','2026-02-01')",
            [actor],
        )
        .unwrap();
    }

    #[test]
    fn a_learner_archive_drops_the_memory_and_a_system_archive_does_not() {
        let (_dir, conn) = frozen_db(FROZEN);
        archive_by(&conn, "system");
        assert_eq!(read_frozen_profile(&conn, FROZEN).unwrap().memories.len(), 1);
        conn.execute("UPDATE memory_mutations SET actor_type='user'", []).unwrap();
        assert!(read_frozen_profile(&conn, FROZEN).unwrap().memories.is_empty());
    }

    #[test]
    fn a_cleared_preference_is_dropped_on_read() {
        let (_dir, conn) = frozen_db(FROZEN);
        conn.execute("UPDATE explicit_user_preferences SET status='deleted'", []).unwrap();
        let after = read_frozen_profile(&conn, FROZEN).unwrap();
        assert!(after.preferences.is_empty());
        assert_eq!(after.memories.len(), 1);
    }

    #[test]
    fn unfreezing_touches_only_threads_that_cite_the_memory() {
        let (_dir, conn) = frozen_db(FROZEN);
        conn.execute(
            "INSERT INTO coach_threads (id,status,learner_profile_json,created_at,updated_at) VALUES ('t2','active','{}','2026-01-01','2026-01-01')",
            [],
        )
        .unwrap();
        assert_eq!(unfreeze_threads_citing_memory(&conn, "mem-a").unwrap(), 1);
        assert!(!coach_profile_is_frozen(&conn, "t1").unwrap());
        assert!(coach_profile_is_frozen(&conn, "t2").unwrap());
    }

    fn statement(id: &str, text: &str) -> ProfileStatement {
        ProfileStatement { id: id.into(), statement: text.into() }
    }

    #[test]
    fn memory_ids_name_only_memory_items() {
        let snapshot = LearnerProfileSnapshot {
            preferences: vec![statement("preference:global:tone", "tone: brief"), statement("mem-p", "x")],
            memories: vec![statement("mem-a", "y")],
            weak_skills: vec![],
            recent_signals: vec![statement("signal:m:0", "z")],
            ..Default::default()
        };
        assert_eq!(snapshot.memory_ids(), vec!["mem-p", "mem-a"]);
        assert!(LearnerProfileSnapshot::default().is_empty());
    }

    #[test]
    fn profile_json_without_soul_still_deserializes() {
        let old = r#"{"preferences":[{"id":"preference:global:tone","statement":"tone: brief"}],"memories":[],"weakSkills":[],"teachingNotes":["legacy"]}"#;
        let snapshot: LearnerProfileSnapshot = serde_json::from_str(old).unwrap();
        assert!(snapshot.recent_signals.is_empty());
        assert_eq!(snapshot.preferences.len(), 1);
        assert!(serde_json::from_str::<LearnerProfileSnapshot>("{}").unwrap().is_empty());
    }

    #[test]
    fn every_sent_preference_is_tracked_and_an_unsent_one_is_not() {
        let (_dir, conn) = frozen_db(FROZEN);
        for (key, value) in [("coach.teaching.pace", "\"slow\""), ("coach.tone", "\"brief\""), ("coach.other", "\"x\"")] {
            conn.execute(
                "INSERT INTO explicit_user_preferences (user_id,preference_key,scope,value_json,status,source,created_at,updated_at)
                 VALUES ('local',?1,'global',?2,'active','user','2026-01-01','2026-01-01')",
                params![key, value],
            ).unwrap();
        }
        let snapshot = LearnerProfileSnapshot {
            preferences: vec![
                statement("preference:global:user_note.x", "brief"),
                statement("preference:global:coach.teaching.pace", "slow"),
                statement("preference:global:coach.tone", "coach.tone: brief"),
            ],
            ..Default::default()
        };
        let tracked = |delete: &str| {
            conn.execute("UPDATE explicit_user_preferences SET status='active'", []).unwrap();
            let replay = crate::coach::CoachReplay::default();
            snapshot.track_preferences(&conn, &replay).unwrap();
            assert!(replay.current(&conn).unwrap());
            conn.execute("UPDATE explicit_user_preferences SET status='deleted' WHERE preference_key=?1", [delete]).unwrap();
            replay.current(&conn).unwrap()
        };
        assert!(!tracked("coach.teaching.pace"));
        assert!(!tracked("coach.tone"));
        assert!(!tracked("user_note.x"));
        assert!(tracked("coach.other"), "a preference outside the profile does not revoke the send");
    }

    #[test]
    fn empty_snapshot_serializes_to_an_empty_object() {
        assert_eq!(serde_json::to_string(&LearnerProfileSnapshot::default()).unwrap(), "{}");
    }
}

pub fn select_learner_profile(conn: &Connection) -> DbResult<LearnerProfileSnapshot> {
    select_learner_profile_for_scene(conn, &CoachScene { activity: Activity::Reading })
}

pub fn freeze_coach_learner_profile(conn: &Connection, thread_id: &str) -> DbResult<LearnerProfileSnapshot> {
    freeze_coach_learner_profile_for_activity(conn, thread_id, Activity::Reading)
}
