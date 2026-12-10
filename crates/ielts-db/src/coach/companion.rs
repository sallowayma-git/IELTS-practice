use super::{
    append_coach_message_in_transaction, ensure_coach_thread, message_from_row,
    AppendCoachMessageCommand, CoachMessage, EnsureCoachThreadCommand,
};
use crate::{
    safety::with_delete_gate,
    settings::{get_setting, upsert_setting},
    DbError, DbResult,
};
use ielts_domain::{Activity, ErrorEnvelope};
use regex::Regex;
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::LazyLock;

const NAMESPACE: &str = "companion";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
    pub kind: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSource {
    activity: Activity,
    label: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    reference: Option<Reference>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummary {
    pub id: String,
    pub title: String,
    pub kind: &'static str,
    pub pinned: bool,
    pub preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_snippet: Option<String>,
    pub message_count: u32,
    pub last_message_at: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<ThreadSource>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadSettings {
    title: Option<String>,
    pinned: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStep {
    pub call_id: String,
    pub tool: &'static str,
    pub label: &'static str,
    pub summary: String,
    pub ok: bool,
}

#[derive(Clone, Serialize)]
pub struct MemoryCard {
    pub id: String,
    pub text: String,
    pub state: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMessage {
    pub id: String,
    pub thread_id: String,
    pub role: String,
    pub content: String,
    pub status: String,
    pub sequence: u32,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_trail: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<Reference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_card: Option<MemoryCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorEnvelope>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ThreadQuery {
    query: Option<String>,
    filter: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadPage {
    pub items: Vec<ThreadSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadDetail {
    pub thread: ThreadSummary,
    pub messages: Vec<ConversationMessage>,
    pub has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub thread: ThreadSummary,
    pub user_message: ConversationMessage,
    pub assistant_message: ConversationMessage,
}

fn plain_text(raw: &str) -> String {
    static LINKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!?\[([^\]\n]*)\]\([^\)\n]*\)").unwrap());
    LINKS
        .replace_all(raw, "$1")
        .replace(['*', '`', '#', '>'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn activity_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Reading => "阅读",
        Activity::Listening => "听力",
        Activity::Writing => "写作",
        Activity::Vocabulary => "词汇",
    }
}

fn attempt_reference(id: String, label: String, activity: Activity, asset_id: String) -> Reference {
    Reference {
        kind: "attempt".into(),
        id,
        label: Some(label),
        activity: Some(activity),
        asset_id: Some(asset_id),
    }
}

const SUMMARY_SQL: &str = "
    SELECT t.id, t.kind, t.created_at, t.updated_at, meta.value_json,
        (SELECT COUNT(*) FROM coach_messages m WHERE m.thread_id=t.id AND m.role IN ('user','assistant')),
        (SELECT content FROM coach_messages m WHERE m.thread_id=t.id AND m.role IN ('user','assistant')
         AND length(trim(content))>0 ORDER BY sequence DESC LIMIT 1),
        (SELECT content FROM coach_messages m WHERE m.thread_id=t.id AND m.role='user'
         ORDER BY sequence LIMIT 1),
        a.id, COALESCE(a.asset_id, t.asset_id), COALESCE(a.activity,p.activity),
        COALESCE(a.title_snapshot,p.title)
    FROM coach_threads t
    LEFT JOIN settings meta ON meta.namespace='companion' AND meta.key='thread:' || t.id
    LEFT JOIN attempts a ON a.id=t.attempt_id
    LEFT JOIN practice_assets p ON p.id=COALESCE(a.asset_id,t.asset_id)";

fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<ThreadSummary> {
    let settings = row
        .get::<_, Option<String>>(4)?
        .and_then(|raw| serde_json::from_str::<ThreadSettings>(&raw).ok())
        .unwrap_or_default();
    let is_companion = row.get::<_, String>(1)? == "companion";
    let activity = row
        .get::<_, Option<String>>(10)?
        .and_then(|raw| serde_json::from_value::<Activity>(json!(raw)).ok());
    let attempt_id = row.get::<_, Option<String>>(8)?;
    let asset_id = row.get::<_, Option<String>>(9)?;
    let practice_title = row.get::<_, Option<String>>(11)?;
    let source = activity.filter(|_| !is_companion).map(|activity| {
        let label = practice_title.as_ref().map_or_else(
            || activity_name(activity).to_owned(),
            |title| format!("{} · {title}", activity_name(activity)),
        );
        let reference = attempt_id
            .zip(asset_id.filter(|id| !id.is_empty()))
            .map(|(id, asset)| attempt_reference(id, label.clone(), activity, asset));
        ThreadSource {
            activity,
            label,
            reference,
        }
    });
    let first_question = plain_text(&row.get::<_, Option<String>>(7)?.unwrap_or_default());
    let title = settings.title.unwrap_or_else(|| {
        if first_question.is_empty() {
            practice_title.unwrap_or_else(|| "新对话".into())
        } else {
            clip(&first_question, 32)
        }
    });
    Ok(ThreadSummary {
        id: row.get(0)?,
        title,
        kind: if is_companion {
            "companion"
        } else {
            "practice"
        },
        pinned: settings.pinned,
        preview: clip(
            &plain_text(&row.get::<_, Option<String>>(6)?.unwrap_or_default()),
            120,
        ),
        match_snippet: None,
        message_count: row.get(5)?,
        last_message_at: row.get(3)?,
        created_at: row.get(2)?,
        source,
    })
}

pub fn thread_summary(conn: &Connection, id: &str) -> DbResult<ThreadSummary> {
    Ok(conn.query_row(
        &format!("{SUMMARY_SQL} WHERE t.id=?1"),
        [id],
        summary_from_row,
    )?)
}

fn find_snippet(
    conn: &Connection,
    thread: &ThreadSummary,
    query: &str,
) -> DbResult<Option<String>> {
    if thread.title.to_lowercase().contains(query) {
        return Ok(Some(clip(&plain_text(&thread.title), 120)));
    }
    let mut stmt = conn.prepare(
        "SELECT content FROM coach_messages WHERE thread_id=?1 AND role IN ('user','assistant')
         ORDER BY sequence DESC",
    )?;
    let rows = stmt.query_map([&thread.id], |row| row.get::<_, String>(0))?;
    for row in rows {
        let text = plain_text(&row?);
        let lower = text.to_lowercase();
        if let Some(index) = lower.find(query) {
            let start = lower[..index].chars().count().saturating_sub(32);
            return Ok(Some(text.chars().skip(start).take(120).collect()));
        }
    }
    Ok(None)
}

fn sort_key(thread: &ThreadSummary) -> (bool, &str, &str) {
    (thread.pinned, &thread.last_message_at, &thread.id)
}

pub fn list_threads(conn: &Connection, request: ThreadQuery) -> DbResult<ThreadPage> {
    let cursor = request
        .cursor
        .map(|raw| serde_json::from_str::<(bool, String, String)>(&raw))
        .transpose()
        .map_err(|_| DbError::Validation("无效的会话分页游标".into()))?;
    let query = request.query.unwrap_or_default().trim().to_lowercase();
    let limit = request.limit.unwrap_or(40).clamp(1, 100);
    let mut stmt = conn.prepare(&format!(
        "{SUMMARY_SQL}
         WHERE (t.kind='companion' OR EXISTS(SELECT 1 FROM coach_messages m WHERE m.thread_id=t.id AND m.role IN ('user','assistant')))
            AND (?1='all' OR (?1='companion' AND t.kind='companion') OR (?1='practice' AND t.kind!='companion'))
         ORDER BY COALESCE(json_extract(meta.value_json,'$.pinned'),0) DESC, t.updated_at DESC, t.id DESC"
    ))?;
    let rows = stmt.query_map(
        [request.filter.as_deref().unwrap_or("all")],
        summary_from_row,
    )?;
    let mut items = Vec::new();
    for row in rows {
        let mut thread = row?;
        if cursor
            .as_ref()
            .is_some_and(|(pin, date, id)| sort_key(&thread) >= (*pin, date.as_str(), id.as_str()))
        {
            continue;
        }
        if !query.is_empty() {
            thread.match_snippet = find_snippet(conn, &thread, &query)?;
            if thread.match_snippet.is_none() {
                continue;
            }
        }
        items.push(thread);
        if items.len() > limit {
            break;
        }
    }
    let next_cursor = if items.len() > limit {
        items.pop();
        items
            .last()
            .map(|thread| json!(sort_key(thread)).to_string())
    } else {
        None
    };
    Ok(ThreadPage { items, next_cursor })
}

fn thread_setting_key(thread_id: &str) -> String {
    format!("thread:{thread_id}")
}

pub fn update_thread(
    conn: &Connection,
    id: &str,
    title: Option<String>,
    pinned: Option<bool>,
) -> DbResult<ThreadSummary> {
    let tx = conn.unchecked_transaction()?;
    let current = thread_summary(&tx, id)?;
    let title = title.unwrap_or(current.title).trim().to_owned();
    if title.is_empty() || title.chars().count() > 80 {
        return Err(DbError::Validation("标题须为 1–80 个字符".into()));
    }
    upsert_setting(
        &tx,
        NAMESPACE,
        &thread_setting_key(id),
        &json!({
            "title": title,
            "pinned": pinned.unwrap_or(current.pinned),
        }),
    )?;
    let result = thread_summary(&tx, id)?;
    tx.commit()?;
    Ok(result)
}

pub fn delete_thread(conn: &Connection, id: &str) -> DbResult<bool> {
    let tx = conn.unchecked_transaction()?;
    let deleted = with_delete_gate(&tx, || {
        Ok(tx.execute("DELETE FROM coach_threads WHERE id=?1", [id])? > 0)
    })?;
    tx.execute(
        "DELETE FROM settings WHERE namespace=?1 AND key=?2",
        params![NAMESPACE, thread_setting_key(id)],
    )?;
    tx.commit()?;
    Ok(deleted)
}

pub fn name(conn: &Connection) -> DbResult<String> {
    Ok(get_setting(conn, NAMESPACE, "name")?
        .and_then(|entry| entry.value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "Nina".into()))
}

pub fn set_name(conn: &Connection, name: &str) -> DbResult<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 16 {
        return Err(DbError::Validation("教练名称须为 1–16 个字符".into()));
    }
    upsert_setting(conn, NAMESPACE, "name", &json!(name))?;
    Ok(())
}

fn message_view(message: CoachMessage, feedback: Option<String>) -> ConversationMessage {
    let payload = message.structured_payload.unwrap_or(Value::Null);
    let memory_card = (payload["memoryCard"]["noteIndex"].as_u64() == Some(0))
        .then(|| payload["memoryCard"]["text"].as_str())
        .flatten()
        .map(|text| MemoryCard {
            id: format!("{}:0", message.id),
            text: text.into(),
            state: payload["memoryCardState"]
                .as_str()
                .unwrap_or("pending")
                .into(),
        });
    let citations = payload["citations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| serde_json::from_value::<Reference>(value.clone()).ok())
        .filter(|reference| {
            reference.kind != "attempt"
                || (reference.activity.is_some()
                    && reference.asset_id.as_ref().is_some_and(|id| !id.is_empty()))
        })
        .collect();
    ConversationMessage {
        id: message.id,
        thread_id: message.thread_id,
        role: message.role,
        content: message.content,
        status: message.status,
        sequence: message.sequence,
        created_at: message.created_at,
        tool_trail: payload.get("toolTrail").cloned(),
        citations,
        memory_card,
        feedback,
        error: serde_json::from_value(payload["error"].clone()).ok(),
    }
}

pub fn get_detail(
    conn: &Connection,
    id: &str,
    before: Option<u32>,
    limit: Option<usize>,
) -> DbResult<ThreadDetail> {
    let thread = thread_summary(conn, id)?;
    let limit = limit.unwrap_or(40).clamp(1, 100);
    let mut stmt = conn.prepare(
        "SELECT m.id, m.thread_id, m.role, m.content, m.structured_payload, m.status, m.created_at, m.sequence,
                (SELECT f.feedback_kind FROM coach_feedback f WHERE f.coach_message_id=m.id AND f.user_id='local'
                 AND f.feedback_kind IN ('thumbs_up','thumbs_down')
                 ORDER BY f.created_at, f.id LIMIT 1)
         FROM coach_messages m WHERE m.thread_id=?1 AND m.sequence < ?2 AND m.role IN ('user','assistant')
         ORDER BY m.sequence DESC LIMIT ?3",
    )?;
    let rows = stmt.query_map(
        params![id, before.map_or(i64::MAX, i64::from), limit + 1],
        |row| Ok(message_view(message_from_row(row, 0)?, row.get(8)?)),
    )?;
    let mut messages = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let has_more = messages.len() > limit;
    messages.truncate(limit);
    messages.reverse();
    Ok(ThreadDetail {
        thread,
        messages,
        has_more,
    })
}

pub struct Turn {
    pub thread: ThreadSummary,
    pub user: CoachMessage,
    replaced_answer: Option<String>,
}

pub fn start_turn(
    conn: &Connection,
    id: Option<&str>,
    content: &str,
    retry_user: Option<&str>,
) -> DbResult<Turn> {
    let tx = conn.unchecked_transaction()?;
    let id = match id {
        Some(id) => id.to_owned(),
        None if retry_user.is_none() => {
            ensure_coach_thread(
                &tx,
                &EnsureCoachThreadCommand {
                    thread_id: None,
                    attempt_id: None,
                    asset_id: None,
                    kind: "companion".into(),
                },
            )?
            .id
        }
        None => return Err(DbError::Validation("重试须指定原会话".into())),
    };
    if thread_summary(&tx, &id)?.kind != "companion" {
        return Err(DbError::Validation("练习对话只读".into()));
    }
    let (user, replaced_answer) = match retry_user {
        Some(retry_id) => retry_turn(&tx, &id, retry_id)?,
        None => (
            append_coach_message_in_transaction(
                &tx,
                &AppendCoachMessageCommand {
                    thread_id: id.clone(),
                    role: "user".into(),
                    content: content.into(),
                    structured_payload: Some(json!({ "promptKind": "freeform" })),
                    status: "completed".into(),
                },
            )?,
            None,
        ),
    };
    let thread = thread_summary(&tx, &id)?;
    tx.commit()?;
    Ok(Turn {
        thread,
        user,
        replaced_answer,
    })
}

fn retry_turn(
    conn: &Connection,
    id: &str,
    retry_id: &str,
) -> DbResult<(CoachMessage, Option<String>)> {
    let user = conn.query_row(
        "SELECT id, thread_id, role, content, structured_payload, status, created_at, sequence
         FROM coach_messages WHERE id=?1 AND thread_id=?2 AND role='user'",
        params![retry_id, id],
        |row| message_from_row(row, 0),
    )?;
    let last = conn.query_row(
        "SELECT id, role, status, sequence FROM coach_messages WHERE thread_id=?1 ORDER BY sequence DESC LIMIT 1",
        [id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, u32>(3)?)),
    )?;
    if last.0 == user.id {
        return Ok((user, None));
    }
    if last.1 == "assistant"
        && matches!(last.2.as_str(), "failed" | "cancelled")
        && last.3 == user.sequence + 1
    {
        return Ok((user, Some(last.0)));
    }
    Err(DbError::Validation("只能重试会话最后一轮".into()))
}

pub fn finish_turn(
    conn: &Connection,
    turn: Turn,
    content: &str,
    status: &str,
    mut payload: Value,
) -> DbResult<SendResult> {
    let tx = conn.unchecked_transaction()?;
    if let Some(id) = turn.replaced_answer {
        with_delete_gate(&tx, || {
            tx.execute("DELETE FROM coach_messages WHERE id=?1", [id])?;
            Ok(())
        })?;
    }
    payload["userMessageId"] = json!(turn.user.id);
    let assistant = append_coach_message_in_transaction(
        &tx,
        &AppendCoachMessageCommand {
            thread_id: turn.thread.id.clone(),
            role: "assistant".into(),
            content: content.into(),
            status: status.into(),
            structured_payload: Some(payload),
        },
    )?;
    let result = SendResult {
        thread: thread_summary(&tx, &turn.thread.id)?,
        user_message: message_view(turn.user, None),
        assistant_message: message_view(assistant, None),
    };
    tx.commit()?;
    Ok(result)
}

pub fn card_payload(text: &str) -> Value {
    json!({
        "teachingNotes": [{"kind": "preference", "text": text}],
        "memoryCard": { "noteIndex": 0, "text": text }
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentAttempt {
    pub reference: Reference,
    correct_count: Option<f64>,
    question_count: Option<u32>,
    score: Option<f64>,
    score_scale: Option<String>,
}

pub fn recent_attempts(conn: &Connection, activity: Activity) -> DbResult<Vec<RecentAttempt>> {
    let activity_key =
        serde_json::to_value(activity).map_err(|error| DbError::Message(error.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT a.id, a.asset_id, COALESCE(a.title_snapshot, p.title), a.correct_count, a.question_count,
                a.score_value, a.score_scale
         FROM attempts a LEFT JOIN practice_assets p ON p.id=a.asset_id
         WHERE a.activity=?1 AND a.asset_id IS NOT NULL AND a.asset_id!=''
           AND (a.completed_at IS NOT NULL OR a.submitted_at IS NOT NULL)
         ORDER BY COALESCE(a.completed_at,a.submitted_at) DESC, a.id DESC LIMIT 3",
    )?;
    let rows = stmt.query_map([activity_key.as_str()], |row| {
        let label = row
            .get::<_, Option<String>>(2)?
            .unwrap_or_else(|| activity_name(activity).into());
        Ok(RecentAttempt {
            reference: attempt_reference(row.get(0)?, label, activity, row.get(1)?),
            correct_count: row.get(3)?,
            question_count: row.get(4)?,
            score: row.get(5)?,
            score_scale: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_store_contract.rs");
