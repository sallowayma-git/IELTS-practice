//! Coach preference cards: the learner confirms or dismisses what the coach offers
//! to remember. The rules live in `ielts_application::MemoryCardService`; this file
//! is the IPC surface and the database adapter for the card reads.

use ielts_application::{ApplicationError, MemoryCardService, MemoryCardStore};
use ielts_db::MemoryCardSource;
use ielts_domain::{CommandResponse, ErrorEnvelope};
use serde::{Deserialize, Serialize};

static CARD_DECISIONS: std::sync::Mutex<()> = std::sync::Mutex::new(());
use tauri::State;

use crate::app::application_store::ApplicationStore;
use crate::app::state::AppDb;

const LOCAL_USER: &str = "local";

/// The memory a confirmed card became.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCardConfirmed {
    pub memory_id: String,
}

/// `memoryCard` reads and the `memoryCardState` write, against the app database.
struct CardStore<'a>(&'a AppDb);

impl MemoryCardStore for CardStore<'_> {
    fn card_source(
        &self,
        user_id: &str,
        message_id: &str,
        note_index: usize,
    ) -> Result<Option<MemoryCardSource>, ApplicationError> {
        self.0
            .with_conn(|conn| ielts_db::load_memory_card(conn, user_id, message_id, note_index))
            .map_err(card_error)
    }

    fn active_card_memory(&self, user_id: &str, canonical_key: &str) -> Result<Option<String>, ApplicationError> {
        self.0
            .with_conn(|conn| ielts_db::active_card_memory(conn, user_id, canonical_key))
            .map_err(card_error)
    }

    fn adopt_card_memory(&self, memory_id: &str) -> Result<(), ApplicationError> {
        self.0
            .with_conn(|conn| {
                ielts_db::adopt_card_memory(conn, memory_id, "coach_memory_card", "learner confirmed an auto-saved card")
            })
            .map(|_| ())
            .map_err(card_error)
    }

    fn record_card_state(&self, message_id: &str, state: &str) -> Result<(), ApplicationError> {
        self.0.with_conn(|conn| ielts_db::set_memory_card_state(conn, message_id, state)).map_err(card_error)
    }

    fn tag_card_subject(&self, memory_id: &str, message_id: &str, note_index: usize) -> Result<(), ApplicationError> {
        self.0
            .with_conn(|conn| ielts_db::memory_card::tag_card_memory_subject(conn, memory_id, message_id, note_index))
            .map_err(card_error)
    }
}

fn card_error(error: ielts_db::DbError) -> ApplicationError {
    ApplicationError::new("memory_card.persistence_failed", error.to_string(), true)
}

/// Remember a coach note as the learner wrote it: a `user_explicit` preference memory
/// for reading, written through the memory service. Idempotent per (messageId,
/// noteIndex): a repeat returns the same `memoryId`.
///
/// Errors: `memory_card.not_found`, `memory_card.invalid_text`, `memory_card.no_source`,
/// `memory_card.rejected`, `memory_card.persistence_failed` (retryable).
#[tauri::command]
pub fn coach_confirm_memory_card(
    db: State<'_, AppDb>,
    message_id: String,
    note_index: u32,
    text: String,
) -> CommandResponse<MemoryCardConfirmed> {
    respond(with_card_decisions(|| confirm(db.inner(), &message_id, note_index, &text)))
}

/// Decline a card: records `memoryCardState: "dismissed"` and nothing else.
///
/// Errors: `memory_card.not_found`, `memory_card.already_confirmed`,
/// `memory_card.persistence_failed` (retryable).
#[tauri::command]
pub fn coach_dismiss_memory_card(
    db: State<'_, AppDb>,
    message_id: String,
    note_index: u32,
) -> CommandResponse<()> {
    respond(with_card_decisions(|| dismiss(db.inner(), &message_id, note_index)))
}

const AUTO_SETTING: &str = "autoSaveCoachPreferences";
const NOTICE_HOURS: i64 = 72;

fn with_card_decisions<T>(f: impl FnOnce() -> Result<T, ApplicationError>) -> Result<T, ApplicationError> {
    let _guard = CARD_DECISIONS.lock().map_err(|_| {
        ApplicationError::new("memory_card.persistence_failed", "无法读取偏好队列", true)
    })?;
    f()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookPreferenceCard {
    message_id: String,
    note_index: u32,
    text: String,
    activity: String,
    due_at: Option<String>,
    auto_eligible: bool,
    saved_version: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookPreferenceQueue {
    enabled: bool,
    cards: Vec<NotebookPreferenceCard>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NotebookPreferenceAction {
    List,
    Enable { enabled: bool },
    Seen { message_id: String, note_index: u32 },
    Undo { message_id: String, note_index: u32 },
}

fn auto_enabled(conn: &rusqlite::Connection) -> ielts_db::DbResult<bool> {
    Ok(ielts_db::settings::get_setting(conn, "ui", AUTO_SETTING)?
        .and_then(|entry| entry.value.as_bool()).unwrap_or(true))
}

fn due_at(payload: &serde_json::Value) -> Option<chrono::DateTime<chrono::Utc>> {
    let seen = chrono::DateTime::parse_from_rfc3339(payload["memoryCardSeenAt"].as_str()?).ok()?;
    seen.with_timezone(&chrono::Utc).checked_add_signed(chrono::Duration::hours(NOTICE_HOURS))
}

fn queue(
    conn: &rusqlite::Connection, target: Option<&str>, only_due: Option<chrono::DateTime<chrono::Utc>>,
) -> ielts_db::DbResult<NotebookPreferenceQueue> {
    let enabled = auto_enabled(conn)?;
    let mut query = conn.prepare(
        "SELECT m.id,m.thread_id,m.structured_payload,
            (SELECT u.content FROM coach_messages u WHERE u.thread_id=m.thread_id
             AND u.id=json_extract(CASE WHEN json_valid(m.structured_payload)
                  THEN m.structured_payload ELSE '{}' END,'$.userMessageId') AND u.role='user')
         FROM coach_messages m
         WHERE m.role='assistant' AND m.status='completed' AND (?1 IS NULL OR m.id=?1)
         AND json_type(CASE WHEN json_valid(m.structured_payload) THEN m.structured_payload ELSE '{}' END,
                       '$.memoryCard')='object'
         ORDER BY m.created_at DESC,m.id",
    )?;
    let mut rows = query.query([target])?;
    let mut cards = Vec::new();
    while let Some(row) = rows.next()? {
        let payload: serde_json::Value = serde_json::from_str(&row.get::<_, String>(2)?)?;
        let state = payload["memoryCardState"].as_str();
        let auto_saved = payload["memoryCardAutoSaved"].as_bool() == Some(true);
        if state.is_some() && !(state == Some("confirmed") && auto_saved && only_due.is_none()) {
            continue;
        }
        let Some(index) = payload["memoryCard"]["noteIndex"].as_u64().and_then(|i| u32::try_from(i).ok()) else { continue };
        let Some(text) = payload["memoryCard"]["text"].as_str().filter(|text| !text.trim().is_empty()) else { continue };
        let message_id: String = row.get(0)?;
        let activity = ielts_db::coach_thread_activity(conn, &row.get::<_, String>(1)?)?;
        let user_text: Option<String> = row.get(3)?;
        let note = &payload["teachingNotes"][index as usize];
        let eligible = note["kind"] == "preference" && note["remember"] == true
            && user_text.as_deref().is_some_and(|words| explicitly_scoped(words, text, &activity))
            && !has_competing_preference(conn, &activity)?;
        let due = if enabled && eligible { due_at(&payload) } else { None };
        if only_due.is_some_and(|now| due.is_none_or(|due| due > now)) { continue; }
        let saved_version = if state == Some("confirmed") {
            let activity_kind = serde_json::from_value(serde_json::json!(activity))?;
            let key = ielts_db::memory_card_key_for_activity(&message_id, index as usize, activity_kind);
            let mut statement = conn.prepare("SELECT version FROM memory_items WHERE user_id='local' AND canonical_key=?1 AND source_class IN ('user_explicit','consolidated') AND status='active'")?;
            let mut matches = statement.query([key])?;
            match matches.next()? {
                Some(row) => Some(row.get(0)?),
                None => continue,
            }
        } else { None };
        cards.push(NotebookPreferenceCard {
            message_id, note_index: index, text: text.to_owned(), activity, auto_eligible: eligible,
            due_at: due.map(|date| date.to_rfc3339()), saved_version,
        });
    }
    Ok(NotebookPreferenceQueue { enabled, cards })
}

// Automatic saves are deliberately literal: a model paraphrase or an ambiguous
// scope goes through the manual card. The user must name only the current scope.
fn explicitly_scoped(words: &str, text: &str, activity: &str) -> bool {
    let words = words.to_lowercase();
    let aliases = [("reading", "阅读"), ("writing", "写作"), ("listening", "听力"), ("speaking", "口语")];
    let scopes: Vec<_> = aliases.iter().filter(|(en, zh)| words.contains(en) || words.contains(zh)).collect();
    let lasting = ["记住", "以后", "从现在起", "remember", "from now on", "always"];
    let ambiguous = ["不要记", "别记", "不用记", "don't remember", "do not remember",
        "仅这", "只这", "这次", "这道", "this time", "this question", "所有科目", "各科", "all subjects", "across"];
    scopes.len() == 1 && scopes[0].0 == activity
        && lasting.iter().any(|marker| words.contains(marker))
        && !ambiguous.iter().any(|marker| words.contains(marker))
        && words.contains(text.trim().to_lowercase().as_str())
}

fn has_competing_preference(conn: &rusqlite::Connection, activity: &str) -> ielts_db::DbResult<bool> {
    let scope = format!("activity:{activity}");
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM memory_items WHERE user_id='local' AND status='active'
                       AND namespace='preference' AND source_class IN ('user_explicit','consolidated') AND scope IN ('global',?1))
          OR EXISTS(SELECT 1 FROM explicit_user_preferences WHERE user_id='local' AND status='active'
                    AND scope IN ('global',?1) AND (preference_key LIKE 'coach.teaching.%' OR preference_key GLOB 'user_note.*'))",
        [scope], |row| row.get(0),
    ).map_err(Into::into)
}

fn edit_queue(db: &AppDb, action: NotebookPreferenceAction) -> Result<NotebookPreferenceQueue, ApplicationError> {
    use NotebookPreferenceAction::*;
    match action {
        List => {}
        Enable { enabled } => db.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            ielts_db::settings::upsert_setting(&tx, "ui", AUTO_SETTING, &serde_json::json!(enabled))?;
            if !enabled {
                tx.execute("UPDATE coach_messages SET structured_payload=json_remove(structured_payload,'$.memoryCardSeenAt')
                    WHERE json_type(CASE WHEN json_valid(structured_payload) THEN structured_payload ELSE '{}' END,'$.memoryCardSeenAt') IS NOT NULL", [])?;
            }
            tx.commit()?;
            Ok(())
        }).map_err(card_error)?,
        Seen { message_id, note_index } => db.with_conn(|conn| {
            let snapshot = queue(conn, Some(&message_id), None)?;
            if snapshot.enabled && snapshot.cards.iter().any(|card| card.note_index == note_index
                && card.saved_version.is_none() && card.auto_eligible && card.due_at.is_none()) {
                conn.execute("UPDATE coach_messages SET structured_payload=json_set(structured_payload,'$.memoryCardSeenAt',?2)
                              WHERE id=?1", rusqlite::params![message_id, chrono::Utc::now().to_rfc3339()])?;
            }
            Ok(())
        }).map_err(card_error)?,
        Undo { message_id, note_index } => {
            let card = db.with_conn(|conn| queue(conn, Some(&message_id), None)).map_err(card_error)?
                .cards.into_iter().find(|card| card.note_index == note_index && card.saved_version.is_some())
                .ok_or_else(|| ApplicationError::new("memory_card.not_found", "找不到已自动保存的偏好", false))?;
            let activity = serde_json::from_value(serde_json::json!(card.activity))
                .map_err(|error| ApplicationError::new("memory_card.persistence_failed", error.to_string(), false))?;
            let key = ielts_db::memory_card_key_for_activity(&message_id, note_index as usize, activity);
            db.with_conn(|conn| {
                let memory_id = ielts_db::active_card_memory(conn, LOCAL_USER, &key)?
                    .ok_or_else(|| ielts_db::DbError::Validation("偏好已删除".into()))?;
                ielts_db::forget_memory(conn, &ielts_domain::MemoryForgetCommand {
                    memory_id, expected_version: card.saved_version.unwrap_or_default(),
                    actor_type: "user".into(), actor_id: Some(LOCAL_USER.into()), reason: "undo automatic coach preference".into(),
                })?;
                ielts_db::set_memory_card_state(conn, &message_id, ielts_db::CARD_DISMISSED)
            }).map_err(card_error)?;
        }
    }
    db.with_conn(|conn| queue(conn, None, None)).map_err(card_error)
}

#[tauri::command]
pub fn coach_notebook_preference_queue(
    db: State<'_, AppDb>, action: NotebookPreferenceAction,
) -> CommandResponse<NotebookPreferenceQueue> {
    respond(with_card_decisions(|| edit_queue(db.inner(), action)))
}

pub(crate) fn save_due_notebook_preferences(db: &AppDb, now: chrono::DateTime<chrono::Utc>) {
    let result = with_card_decisions(|| {
        if !db.with_conn(auto_enabled).map_err(card_error)? { return Ok(()); }
        let due = db.with_conn(|conn| queue(conn, None, Some(now))).map_err(card_error)?;
        for card in due.cards.into_iter().rev() {
            let pending = db.with_conn(|conn| queue(conn, Some(&card.message_id), Some(now))).map_err(card_error)?;
            if pending.cards.is_empty() { continue; }
            let mark = |saved| db.with_conn(|conn| {
                conn.execute("UPDATE coach_messages SET structured_payload=json_set(structured_payload,'$.memoryCardAutoSaved',json(?2))
                    WHERE id=?1", rusqlite::params![card.message_id, if saved { "true" } else { "false" }])?;
                Ok(())
            }).map_err(card_error);
            mark(true)?;
            if let Err(error) = auto_save(db, &card.message_id, card.note_index, &card.text) {
                mark(false)?;
                tracing::warn!(code = %error.code, "automatic coach preference could not be saved");
            }
        }
        Ok(())
    });
    if let Err(error) = result {
        tracing::warn!(code = %error.code, "automatic coach preference queue failed");
    }
}

fn confirm(db: &AppDb, message_id: &str, note_index: u32, text: &str) -> Result<MemoryCardConfirmed, ApplicationError> {
    let (memory, cards) = (ApplicationStore::new(db), CardStore(db));
    MemoryCardService::new(&memory, &cards)
        .confirm(LOCAL_USER, message_id, note_index as usize, text)
        .map(|memory_id| MemoryCardConfirmed { memory_id })
}

fn auto_save(db: &AppDb, message_id: &str, note_index: u32, text: &str) -> Result<MemoryCardConfirmed, ApplicationError> {
    let (memory, cards) = (ApplicationStore::new(db), CardStore(db));
    MemoryCardService::new(&memory, &cards)
        .auto_save(LOCAL_USER, message_id, note_index as usize, text)
        .map(|memory_id| MemoryCardConfirmed { memory_id })
}

fn dismiss(db: &AppDb, message_id: &str, note_index: u32) -> Result<(), ApplicationError> {
    let (memory, cards) = (ApplicationStore::new(db), CardStore(db));
    MemoryCardService::new(&memory, &cards).dismiss(LOCAL_USER, message_id, note_index as usize)
}

fn respond<T>(result: Result<T, ApplicationError>) -> CommandResponse<T> {
    match result {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new(error.code, error.message, error.retryable)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ielts_db::{
        append_coach_message, ensure_coach_thread, import_asset_payload_file, migrate, open_connection,
        submit_reading_attempt, AppendCoachMessageCommand, DbOpenOptions, EnsureCoachThreadCommand,
    };
    use serde_json::{json, Value};

    fn say(db: &AppDb, role: &str, payload: Value) -> String {
        db.with_conn(|conn| {
            let message = append_coach_message(
                conn,
                &AppendCoachMessageCommand {
                    thread_id: "t1".into(),
                    role: role.into(),
                    content: "text".into(),
                    structured_payload: Some(payload),
                    status: "completed".into(),
                },
            )?;
            conn.execute("UPDATE coach_messages SET created_at = '2026-10-05T10:05:00Z' WHERE id = ?1", [&message.id])?;
            Ok(message.id)
        })
        .unwrap()
    }

    /// A real database with one coach turn: the learner's message, then an answer with a note and a card.
    fn fixture() -> (tempfile::TempDir, AppDb, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("card.db");
        let mut conn = open_connection(&DbOpenOptions::create(&path)).unwrap();
        migrate(&mut conn).unwrap();
        let asset = dir.path().join("P1.json");
        let payload = json!({
            "examId": "P1", "meta": {"title": "Passage P1", "category": "P1"},
            "questionCount": 2, "questionOrder": ["q1", "q2"],
            "answerKey": {"q1": "TRUE", "q2": "FALSE"},
            "passage": {"blocks": [{"html": "<p>Never leaves the host.</p>"}]},
            "questionGroups": [{"kind": "tfng", "questionIds": ["q1", "q2"]}]
        });
        std::fs::write(&asset, serde_json::to_vec(&payload).unwrap()).unwrap();
        import_asset_payload_file(&conn, &asset).unwrap();
        submit_reading_attempt(
            &conn,
            &serde_json::from_value(json!({"attemptId": "a1", "assetId": "P1", "answers": {"q1": "FALSE", "q2": "FALSE"}, "idempotencyKey": "a1"}))
                .unwrap(),
        )
        .unwrap();
        ensure_coach_thread(
            &conn,
            &EnsureCoachThreadCommand {
                thread_id: Some("t1".into()),
                attempt_id: Some("a1".into()),
                asset_id: Some("P1".into()),
                kind: "chat".into(),
            },
        )
        .unwrap();
        let db = AppDb::from_test_connection(conn, path);
        say(&db, "user", json!({"promptKind": "freeform"}));
        let answer = say(
            &db,
            "assistant",
            json!({
                "answer": "x",
                "teachingNotes": [{"kind": "preference", "text": "判断题上需要先给例子再讲证据"}],
                "memoryCard": {"noteIndex": 0, "text": "判断题上先给例子再讲证据"},
            }),
        );
        (dir, db, answer)
    }

    #[test]
    fn notebook_autosaves_only_after_visibility_and_allows_undo() {
        let (_dir, db, answer) = fixture();
        db.with_conn(|conn| {
            conn.execute("UPDATE coach_messages SET content='以后阅读先给例子' WHERE role='user'", [])?;
            conn.execute(
                "UPDATE coach_messages SET structured_payload=json_set(structured_payload,
                 '$.userMessageId',(SELECT id FROM coach_messages WHERE role='user'),
                 '$.memoryCard.text','先给例子','$.teachingNotes[0].remember',json('true'))
                 WHERE id=?1", [&answer],
            )?;
            Ok(())
        }).unwrap();
        let state_at_open = edit_queue(&db, NotebookPreferenceAction::List).unwrap();
        assert!(state_at_open.enabled);
        assert!(state_at_open.cards[0].due_at.is_none());
        assert!(state_at_open.cards[0].auto_eligible);
        let disabled = edit_queue(&db, NotebookPreferenceAction::Enable { enabled: false }).unwrap();
        assert!(!disabled.enabled);
        let unchanged = edit_queue(&db, NotebookPreferenceAction::Seen { message_id: answer.clone(), note_index: 0 }).unwrap();
        assert!(unchanged.cards[0].due_at.is_none());
        edit_queue(&db, NotebookPreferenceAction::Enable { enabled: true }).unwrap();
        save_due_notebook_preferences(&db, chrono::Utc::now() + chrono::Duration::days(10));
        assert!(state(&db, &answer).is_none(), "unseen cards cannot autosave");
        let seen = edit_queue(&db, NotebookPreferenceAction::Seen { message_id: answer.clone(), note_index: 0 }).unwrap();
        let due = chrono::DateTime::parse_from_rfc3339(seen.cards[0].due_at.as_deref().unwrap())
            .unwrap().with_timezone(&chrono::Utc);
        let seen_again = edit_queue(&db, NotebookPreferenceAction::Seen { message_id: answer.clone(), note_index: 0 }).unwrap();
        assert_eq!(seen_again.cards[0].due_at, seen.cards[0].due_at);
        save_due_notebook_preferences(&db, due - chrono::Duration::milliseconds(1));
        assert!(state(&db, &answer).is_none());
        save_due_notebook_preferences(&db, due);
        assert_eq!(state(&db, &answer).as_deref(), Some("confirmed"));
        let saved: String = db
            .with_conn(|conn| {
                conn.query_row("SELECT source_class FROM memory_items WHERE canonical_key LIKE 'preference.%'", [], |row| row.get(0))
                    .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(saved, "consolidated", "an automatic save is not the learner's own word");
        let listed = edit_queue(&db, NotebookPreferenceAction::List).unwrap();
        assert!(listed.cards[0].saved_version.is_some(), "the notebook still shows the card as saved");
        let undo = edit_queue(&db, NotebookPreferenceAction::Undo { message_id: answer.clone(), note_index: 0 }).unwrap();
        assert!(undo.cards.is_empty());
        save_due_notebook_preferences(&db, due + chrono::Duration::days(10));
        assert_eq!(state(&db, &answer).as_deref(), Some("dismissed"));
        let key = ielts_db::memory_card_key(&answer, 0);
        assert!(db.with_conn(|conn| ielts_db::active_card_memory(conn, LOCAL_USER, &key)).unwrap().is_none());
    }

    #[test]
    fn an_auto_saved_preference_counts_as_a_competing_preference_for_its_scope_only() {
        let (_dir, db, answer) = fixture();
        let competing = |activity: &str| db.with_conn(|conn| has_competing_preference(conn, activity)).unwrap();
        assert!(!competing("reading"));
        auto_save(&db, &answer, 0, "判断题上先给例子再讲证据").unwrap();
        assert!(competing("reading"), "a consolidated preference competes like a confirmed one");
        assert!(!competing("writing"));
    }

    fn state(db: &AppDb, message: &str) -> Option<String> {
        db.with_conn(|conn| {
            conn.query_row(
                "SELECT json_extract(structured_payload, '$.memoryCardState') FROM coach_messages WHERE id = ?1",
                [message],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
        .unwrap()
    }

    #[test]
    fn confirm_returns_the_memory_id_once_and_records_the_decision() {
        let (_dir, db, answer) = fixture();
        let first = confirm(&db, &answer, 0, "判断题上，先给例子再讲证据").unwrap();
        let again = confirm(&db, &answer, 0, "判断题上，先给例子再讲证据").unwrap();
        assert_eq!(first, again);
        assert!(first.memory_id.starts_with("mem-"), "{first:?}");
        assert_eq!(state(&db, &answer).as_deref(), Some("confirmed"));
        let (source, scope, namespace): (String, String, String) = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT source_class, scope, namespace FROM memory_items WHERE id = ?1",
                    [&first.memory_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!((source.as_str(), scope.as_str(), namespace.as_str()), ("user_explicit", "activity:reading", "preference"));
        assert_eq!(serde_json::to_value(&first).unwrap(), json!({"memoryId": first.memory_id}));
    }

    include!("../../../developer/tests/rust/companion_memory_card_contract.rs");

    #[test]
    fn dismiss_records_only_the_decision_and_cannot_undo_a_confirmed_card() {
        let (_dir, db, answer) = fixture();
        dismiss(&db, &answer, 0).unwrap();
        assert_eq!(state(&db, &answer).as_deref(), Some("dismissed"));
        let memories: i64 = db.with_conn(|conn| conn.query_row("SELECT COUNT(*) FROM memory_items", [], |row| row.get(0)).map_err(Into::into)).unwrap();
        assert_eq!(memories, 0);

        confirm(&db, &answer, 0, "先给例子").unwrap();
        assert_eq!(dismiss(&db, &answer, 0).unwrap_err().code, "memory_card.already_confirmed");
    }

    #[test]
    fn refusals_carry_their_codes_through_the_envelope() {
        let (_dir, db, answer) = fixture();
        let envelope = |result: Result<MemoryCardConfirmed, ApplicationError>| {
            let response = respond(result);
            assert!(!response.ok);
            response.error.expect("a failure carries its error").code
        };
        assert_eq!(envelope(confirm(&db, &answer, 0, "  ")), "memory_card.invalid_text");
        assert_eq!(envelope(confirm(&db, &answer, 3, "先给例子")), "memory_card.not_found");
        assert_eq!(envelope(confirm(&db, "no-such-message", 0, "先给例子")), "memory_card.not_found");
        assert_eq!(state(&db, &answer), None);
    }
}
