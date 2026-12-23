use super::{
    append_coach_message_in_transaction, ensure_coach_thread, get_thread, message_from_row,
    record_coach_message_event, AppendCoachMessageCommand, CoachMessage, CoachReplay,
    EnsureCoachThreadCommand, REPLAY_ALLOWED,
};
use crate::checklist::Edited;
use crate::recall::{RecallQuery, RANK, SNIPPET};
use crate::{
    safety::with_delete_gate,
    settings::{get_setting, upsert_setting},
    DbError, DbResult,
};
use ielts_domain::{Activity, ErrorEnvelope};
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::sync::LazyLock;

const NAMESPACE: &str = "companion";
/// What the frozen global memories may cost in every request.
pub const MEMORY_TOKEN_BUDGET: u32 = 800;
const MAX_CORRECTIONS: i64 = 5;

pub use ielts_domain::companion::*;

pub fn official_explanation(payload: &Value, question_id: &str) -> Option<String> {
    super::context::find_explanation(&payload["reviewExplanations"], question_id)
        .map(|text| text.chars().take(1300).collect())
}

pub(crate) fn plain_text(raw: &str) -> String {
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
    SELECT t.id, t.kind, t.created_at, COALESCE(t.last_message_at,t.created_at), t.pinned,
        (SELECT COUNT(*) FROM coach_messages m WHERE m.thread_id=t.id AND m.role IN ('user','assistant') AND m.status!='streaming'),
        (SELECT content FROM coach_messages m WHERE m.thread_id=t.id AND m.role IN ('user','assistant') AND m.status!='streaming'
         AND length(trim(content))>0 ORDER BY sequence DESC LIMIT 1),
        t.title,
        a.id, COALESCE(a.asset_id, t.asset_id), COALESCE(a.activity,p.activity),
        COALESCE(a.title_snapshot,p.title)
    FROM coach_threads t
    LEFT JOIN attempts a ON a.id=t.attempt_id
    LEFT JOIN practice_assets p ON p.id=COALESCE(a.asset_id,t.asset_id)";

fn summary_from_row(row: &Row<'_>) -> rusqlite::Result<ThreadSummary> {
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
    let title = row
        .get::<_, Option<String>>(7)?
        .or(practice_title)
        .unwrap_or_else(|| "新对话".into());
    Ok(ThreadSummary {
        id: row.get(0)?,
        title,
        kind: if is_companion {
            "companion"
        } else {
            "practice"
        },
        pinned: row.get(4)?,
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

fn sort_key(thread: &ThreadSummary) -> (bool, &str, &str) {
    (thread.pinned, &thread.last_message_at, &thread.id)
}

pub fn list_threads(conn: &Connection, request: ThreadQuery) -> DbResult<ThreadPage> {
    let cursor = request
        .cursor
        .map(|raw| serde_json::from_str::<(bool, String, String)>(&raw))
        .transpose()
        .map_err(|_| DbError::Validation("无效的会话分页游标".into()))?;
    let filter = request.filter.map_or("all", ThreadFilter::as_str);
    let limit = request.limit.unwrap_or(40).clamp(1, 100);
    let (pin, date, id) = cursor.map_or((None, String::new(), String::new()), |(pin, date, id)| {
        (Some(pin), date, id)
    });
    let query = RecallQuery::parse(request.query.as_deref().unwrap_or(""));
    let mut items = match query {
        Some(query) => search_threads(conn, &query, filter, pin, &date, &id, limit + 1)?,
        None => {
            let mut stmt = conn.prepare(&format!(
                "{SUMMARY_SQL} {PAGE_WHERE}
                ORDER BY t.pinned DESC,t.last_message_at DESC,t.id DESC LIMIT ?5"
            ))?;
            let rows =
                stmt.query_map(params![filter, pin, date, id, limit + 1], summary_from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        }
    };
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

const PAGE_WHERE: &str = "WHERE t.last_message_at IS NOT NULL
    AND (?1='all' OR (?1='companion' AND t.kind='companion') OR (?1='practice' AND t.kind!='companion'))
    AND (?2 IS NULL OR (t.pinned,t.last_message_at,t.id)<(?2,?3,?4))";

fn search_threads(
    conn: &Connection,
    query: &RecallQuery,
    filter: &str,
    pin: Option<bool>,
    date: &str,
    id: &str,
    limit: usize,
) -> DbResult<Vec<ThreadSummary>> {
    let matches = query.matches_sql();
    // Parameter names keep recall matching and the cursor independent.
    let page = PAGE_WHERE
        .replace("?1", "?5")
        .replace("?2", "?6")
        .replace("?3", "?7")
        .replace("?4", "?8");
    let (columns, from) = SUMMARY_SQL.split_once("FROM coach_threads").unwrap();
    let mut statement = conn.prepare(&format!(
        "WITH hits AS MATERIALIZED ({matches}),
         ranked AS (SELECT COALESCE(thread_id,ref_id) AS tid,{SNIPPET} AS excerpt,
            row_number() OVER (PARTITION BY COALESCE(thread_id,ref_id) ORDER BY {RANK},occurred_at DESC,ref_id DESC) AS choice
            FROM hits)
         {columns}, ranked.excerpt FROM coach_threads{from}
         JOIN ranked ON ranked.tid=t.id AND ranked.choice=1
         {page} ORDER BY t.pinned DESC,t.last_message_at DESC,t.id DESC LIMIT ?9"))?;
    let rows = statement.query_map(
        params![
            query.phrase,
            query.short_terms,
            "[\"thread\",\"message\"]",
            query.first,
            filter,
            pin,
            date,
            id,
            limit
        ],
        |row| {
            let mut thread = summary_from_row(row)?;
            thread.match_snippet = Some(plain_text(&row.get::<_, String>(12)?));
            Ok(thread)
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn update_thread(
    conn: &Connection,
    id: &str,
    title: Option<String>,
    pinned: Option<bool>,
) -> DbResult<ThreadSummary> {
    let title = title.map(|title| title.trim().to_owned());
    if title
        .as_ref()
        .is_some_and(|title| title.is_empty() || title.chars().count() > 80)
    {
        return Err(DbError::Validation("标题须为 1–80 个字符".into()));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE coach_threads SET title=COALESCE(?2,title),
        title_source=CASE WHEN ?2 IS NULL THEN title_source ELSE 'user' END,
        pinned=COALESCE(?3,pinned) WHERE id=?1",
        params![id, title, pinned],
    )?;
    let result = thread_summary(&tx, id)?;
    tx.commit()?;
    Ok(result)
}

pub fn delete_thread(conn: &Connection, id: &str) -> DbResult<bool> {
    with_delete_gate(conn, || {
        Ok(conn.execute("DELETE FROM coach_threads WHERE id=?1", [id])? > 0)
    })
}

pub fn name(conn: &Connection) -> DbResult<String> {
    Ok(get_setting(conn, NAMESPACE, "name")?
        .and_then(|entry| entry.value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "Nina".into()))
}

pub fn set_name(conn: &Connection, name: &str) -> DbResult<()> {
    if name.contains(['\r', '\n']) {
        return Err(DbError::Validation("教练名称不能包含换行".into()));
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 16 {
        return Err(DbError::Validation("教练名称须为 1–16 个字符".into()));
    }
    upsert_setting(conn, NAMESPACE, "name", &json!(name))?;
    Ok(())
}

/// The edits a message stored, each with what the learner's undo did to it.
fn schedule_edits(payload: &Value) -> Option<Vec<ScheduleEdit>> {
    let mut edits: Vec<ScheduleEdit> = serde_json::from_value(payload["scheduleEdits"].clone()).ok()?;
    for (edit, outcome) in edits.iter_mut().zip(payload["scheduleUndo"].as_array().into_iter().flatten()) {
        edit.undo = outcome.as_str().map(str::to_owned);
    }
    Some(edits)
}

fn read_payload(conn: &Connection, id: &str) -> DbResult<Value> {
    let raw: Option<String> =
        conn.query_row("SELECT structured_payload FROM coach_messages WHERE id=?1", [id], |row| row.get(0))?;
    Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_else(|| json!({})))
}

/// Change the schedule and write it down on the answer being streamed, in one
/// step: whatever becomes of the answer, its card can still take it back.
/// Returns every edit the answer has made so far.
pub fn edit_schedule(conn: &Connection, id: &str, request: &Value) -> DbResult<Edited> {
    let tx = conn.unchecked_transaction()?;
    let mut payload = read_payload(&tx, id)?;
    let mut edits = schedule_edits(&payload).unwrap_or_default();
    let done = crate::checklist::edit_schedule(&tx, request, edits.len(), &chrono::Utc::now())?;
    edits.extend(done.edits);
    payload["scheduleEdits"] = json!(edits);
    let written = tx.execute(
        "UPDATE coach_messages SET structured_payload=?2 WHERE id=?1 AND role='assistant' AND status='streaming'",
        params![id, payload.to_string()],
    )?;
    if written != 1 {
        return Err(DbError::Validation("这条回复已经结束".into()));
    }
    tx.commit()?;
    Ok(Edited { edits, reply: done.reply })
}

/// Take back what the answer `id` changed on the schedule. Done once: a second
/// call changes nothing and returns the same outcome.
pub fn undo_schedule(conn: &Connection, id: &str) -> DbResult<Vec<ScheduleEdit>> {
    let tx = conn.unchecked_transaction()?;
    finished_companion_answer(&tx, id)?;
    let mut payload = read_payload(&tx, id)?;
    let mut edits = schedule_edits(&payload).ok_or_else(|| DbError::Validation("这条回复没有日程改动".into()))?;
    if payload["scheduleUndo"].is_null() {
        let outcomes = crate::checklist::undo_edits(&tx, &edits, &chrono::Utc::now())?;
        payload["scheduleUndo"] = json!(outcomes);
        tx.execute("UPDATE coach_messages SET structured_payload=?2 WHERE id=?1", params![id, payload.to_string()])?;
        edits = schedule_edits(&payload).unwrap_or_default();
    }
    tx.commit()?;
    Ok(edits)
}

/// Only a finished answer in a companion thread can be undone.
fn finished_companion_answer(conn: &Connection, id: &str) -> DbResult<()> {
    let thread_id: String = conn.query_row(
        "SELECT thread_id FROM coach_messages WHERE id=?1 AND role='assistant' AND status<>'streaming'",
        [id],
        |row| row.get(0),
    )?;
    if get_thread(conn, &thread_id)?.kind != "companion" {
        return Err(DbError::Validation("companion.read_only_thread".into()));
    }
    Ok(())
}

const GOAL_FIELDS: [(&str, &str); 2] = [("targetBand", "soul.targetBand"), ("examDate", "soul.examDate")];
pub const GOAL_CONFLICT: &str = "你之后又改过考试目标，没有覆盖，请到设置里直接修改。";
pub const GOAL_EXPIRED: &str = "原考试日期已过，无法恢复，请到设置里修改。";

/// Read the stored values, including dates no longer visible in the active profile.
/// Per-field timestamps also detect a change away from and back to the same value.
struct GoalState {
    values: Value,
    versions: Value,
}

fn goal_state(conn: &Connection) -> DbResult<GoalState> {
    let mut state = GoalState { values: json!({}), versions: json!({}) };
    let mut query = conn.prepare(
        "SELECT value_json,updated_at FROM explicit_user_preferences
         WHERE user_id='local' AND scope='global' AND status='active' AND preference_key=?1",
    )?;
    for (name, key) in GOAL_FIELDS {
        let row = query.query_row([key], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).optional()?;
        if let Some((value, version)) = row {
            state.values[name] = serde_json::from_str(&value)?;
            state.versions[name] = json!(version);
        }
    }
    Ok(state)
}

fn check_goal(state: &GoalState, payload: &Value, requested: &Value) -> DbResult<()> {
    let after = &payload["goalEdit"]["after"];
    let versions = &payload["goalVersions"];
    for (name, _) in GOAL_FIELDS {
        if after.get(name).is_none() && requested.get(name).is_none() {
            continue;
        }
        let changed = versions.is_object() && state.versions[name] != versions[name];
        if changed || after.get(name).is_some_and(|value| !crate::soul::values_equal(value, &state.values[name])) {
            return Err(DbError::Validation(GOAL_CONFLICT.into()));
        }
    }
    Ok(())
}

/// Keep the first before and last after of each field on the streaming answer.
/// A retry must not revive an undone edit or overwrite an intervening manual edit.
pub fn edit_goal(conn: &Connection, id: &str, target_band: Option<f64>, exam_date: Option<&str>) -> DbResult<Option<GoalEdit>> {
    let mut requested = json!({});
    if let Some(band) = target_band {
        requested["targetBand"] = json!(band);
    }
    if let Some(date) = exam_date {
        requested["examDate"] = json!(date);
    }
    let tx = conn.unchecked_transaction()?;
    let mut payload = read_payload(&tx, id)?;
    let mut edit = match payload.get("goalEdit") {
        Some(previous) => serde_json::from_value::<GoalEdit>(previous.clone())?,
        None => GoalEdit { before: json!({}), after: json!({}), undo: None },
    };
    if edit.undo.is_some() {
        return Err(DbError::Validation("学生已撤销本轮目标修改，请勿再次写入。".into()));
    }
    let state = goal_state(&tx)?;
    check_goal(&state, &payload, &requested)?;
    let mut fields = Map::new();
    let mut changed = false;
    for (name, key) in GOAL_FIELDS {
        let Some(value) = requested.get(name) else { continue };
        fields.insert(key.to_owned(), value.clone());
        if crate::soul::values_equal(value, &state.values[name]) {
            continue;
        }
        changed = true;
        if edit.before.get(name).is_none() {
            edit.before[name] = state.values[name].clone();
        }
        edit.after[name] = value.clone();
    }
    crate::soul::soul_write_in_transaction(
        &tx, "local", &Value::Object(fields), "model", "Nina 按学生所说更新考试目标",
    )?;
    if !changed {
        return Ok(None);
    }
    let written = goal_state(&tx)?;
    for (name, _) in GOAL_FIELDS {
        if requested.get(name).is_some() {
            payload["goalVersions"][name] = written.versions[name].clone();
        }
    }
    payload["goalEdit"] = json!(edit);
    let updated = tx.execute(
        "UPDATE coach_messages SET structured_payload=?2 WHERE id=?1 AND role='assistant' AND status='streaming'",
        params![id, payload.to_string()],
    )?;
    if updated != 1 {
        return Err(DbError::Validation("这条回复已经结束".into()));
    }
    tx.commit()?;
    Ok(Some(edit))
}

/// Undo once, checking every affected field before restoring any of them.
pub fn undo_goal(conn: &Connection, id: &str) -> DbResult<GoalEdit> {
    let tx = conn.unchecked_transaction()?;
    finished_companion_answer(&tx, id)?;
    let mut payload = read_payload(&tx, id)?;
    let mut edit: GoalEdit = serde_json::from_value(payload["goalEdit"].clone())
        .map_err(|_| DbError::Validation("这条回复没有目标改动".into()))?;
    if edit.undo.is_some() {
        return Ok(edit);
    }
    check_goal(&goal_state(&tx)?, &payload, &Value::Null)?;
    let mut fields = Map::new();
    for (name, key) in GOAL_FIELDS {
        if let Some(before) = edit.before.get(name) {
            if edit.after.get(name).is_none() {
                return Err(DbError::Validation("目标改动记录不完整".into()));
            }
            fields.insert(key.to_owned(), before.clone());
        }
    }
    crate::soul::soul_write_in_transaction(
        &tx, "local", &Value::Object(fields), "undo", "撤销 Nina 的考试目标修改",
    ).map_err(|error| match error {
        DbError::Validation(message) if message == "invalid Soul field: soul.examDate" =>
            DbError::Validation(GOAL_EXPIRED.into()),
        other => other,
    })?;
    edit.undo = Some("undone".into());
    payload["goalEdit"] = json!(edit);
    tx.execute(
        "UPDATE coach_messages SET structured_payload=?2 WHERE id=?1",
        params![id, payload.to_string()],
    )?;
    tx.commit()?;
    Ok(edit)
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
    let citations: Vec<_> = payload["citations"]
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
        reference_labels: payload["references"].as_array().map(|items| {
            items
                .iter()
                .filter_map(|item| item["label"].as_str().map(str::to_owned))
                .collect()
        }),
        id: message.id,
        thread_id: message.thread_id,
        client_request_id: if message.role == "assistant" {
            payload["clientRequestIds"].as_array().and_then(|ids| ids.last())
                .and_then(Value::as_str).map(str::to_owned)
        } else {
            None
        },
        role: message.role,
        content: message.content,
        status: message.status,
        sequence: message.sequence,
        created_at: message.created_at,
        tool_trail: serde_json::from_value(payload["toolTrail"].clone()).ok(),
        citations: (!citations.is_empty()).then_some(citations),
        memory_card,
        task_ids: serde_json::from_value(payload["taskIds"].clone()).ok(),
        schedule_edits: schedule_edits(&payload),
        goal_edit: serde_json::from_value(payload["goalEdit"].clone()).ok(),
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
    read_detail(conn, id, before, limit, false)
}

fn read_detail(
    conn: &Connection,
    id: &str,
    before: Option<u32>,
    limit: Option<usize>,
    completed_only: bool,
) -> DbResult<ThreadDetail> {
    let thread = thread_summary(conn, id)?;
    let limit = limit.unwrap_or(40).clamp(1, 100);
    let mut stmt = conn.prepare(&format!(
        "SELECT m.id, m.thread_id, m.role, m.content, m.structured_payload, m.status, m.created_at, m.sequence,
                (SELECT f.feedback_kind FROM coach_feedback f WHERE f.coach_message_id=m.id AND f.user_id='local'
                 AND f.feedback_kind IN ('thumbs_up','thumbs_down')
                 ORDER BY f.created_at, f.id LIMIT 1)
         FROM coach_messages m WHERE m.thread_id=?1 AND m.sequence < ?2 AND m.role IN ('user','assistant') AND m.status!='streaming'
           AND (NOT ?4 OR (m.status='completed' AND {REPLAY_ALLOWED}))
           AND (NOT ?5 OR m.role='assistant' OR EXISTS (
               SELECT 1 FROM coach_messages a WHERE a.thread_id=m.thread_id
                 AND a.sequence=m.sequence+1 AND a.role='assistant' AND a.status='completed'
           ))
         ORDER BY m.sequence DESC LIMIT ?3",
    ))?;
    let rows = stmt.query_map(
        params![id, before.map_or(i64::MAX, i64::from), limit + 1, completed_only,
            completed_only && thread.kind == "companion"],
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
    pub assistant_id: String,
    pub is_new: bool,
    request_ids: Vec<String>,
}

pub struct TurnRequest<'a> {
    pub references: &'a [ielts_domain::companion::CompanionReference],
    pub client_request_id: &'a str,
    pub run_id: &'a str,
    pub soul_version: &'a str,
}

pub fn start_turn(
    conn: &Connection,
    id: Option<&str>,
    content: &str,
    retry_user: Option<&str>,
) -> DbResult<Turn> {
    start_request(conn, id, content, retry_user, None)
}

pub fn start_request(
    conn: &Connection,
    id: Option<&str>,
    content: &str,
    retry_user: Option<&str>,
    request: Option<TurnRequest<'_>>,
) -> DbResult<Turn> {
    let tx = conn.unchecked_transaction()?;
    let is_new = id.is_none();
    let id = match id {
        Some(id) => id.to_owned(),
        None if retry_user.is_none() => {
            let id = ensure_coach_thread(
                &tx,
                &EnsureCoachThreadCommand {
                    thread_id: None,
                    attempt_id: None,
                    asset_id: None,
                    kind: "companion".into(),
                },
            )?
            .id;
            let title = thread_title(content);
            let profile = frozen_profile(&tx)?;
            tx.execute("UPDATE coach_threads SET title=?2,title_source='auto',learner_profile_json=?3 WHERE id=?1",
                params![id,title,profile.to_string()])?;
            id
        }
        None => return Err(DbError::Validation("重试须指定原会话".into())),
    };
    if get_thread(&tx, &id)?.kind != "companion" {
        return Err(DbError::Validation("companion.read_only_thread".into()));
    }
    let (user, assistant, mut request_ids) = match retry_user {
        Some(retry_id) => retry_turn(&tx, &id, retry_id)?,
        None => new_turn(
            &tx,
            &id,
            content,
            request.as_ref().map_or(&[], |r| r.references),
        )?,
    };
    let mut metadata = json!({"userMessageId":user.id});
    if let Some(request) = request {
        request_ids.push(request.client_request_id.into());
        metadata["runId"] = json!(request.run_id);
        metadata["soulVersion"] = json!(request.soul_version);
    }
    metadata["clientRequestIds"] = json!(request_ids);
    // A retry goes on from what the failed attempt already did, unless that was taken back.
    let earlier = read_payload(&tx, &assistant.id)?;
    if earlier["scheduleUndo"].is_null() && earlier["scheduleEdits"].is_array() {
        metadata["scheduleEdits"] = earlier["scheduleEdits"].clone();
    }
    if earlier["goalEdit"].is_object() {
        metadata["goalEdit"] = earlier["goalEdit"].clone();
    }
    metadata["goalVersions"] = match earlier.get("goalVersions") {
        Some(versions) => versions.clone(),
        None => goal_state(&tx)?.versions,
    };
    tx.execute(
        "UPDATE coach_messages SET status='streaming',content='',structured_payload=?2 WHERE id=?1",
        params![assistant.id, metadata.to_string()],
    )?;
    let thread = thread_summary(&tx, &id)?;
    tx.commit()?;
    Ok(Turn {
        thread,
        user,
        assistant_id: assistant.id,
        is_new,
        request_ids,
    })
}

const TITLE_CJK_CHARS: usize = 24;
const TITLE_LATIN_CHARS: usize = 40;

/// First line of the question, whitespace collapsed, cut at 24 CJK or about 40
/// Latin characters (back to a word boundary) with "…" when cut.
fn thread_title(content: &str) -> String {
    let line = content.lines().next().unwrap_or_default();
    let text = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let limit = if text.chars().any(is_cjk) { TITLE_CJK_CHARS } else { TITLE_LATIN_CHARS };
    let Some((end, _)) = text.char_indices().nth(limit) else {
        return if text.is_empty() { "新对话".into() } else { text };
    };
    let mut head = &text[..end];
    // Latin text cut inside a word drops the stub, unless it is the only word.
    if limit == TITLE_LATIN_CHARS && !text[end..].starts_with(' ') {
        head = head.rsplit_once(' ').map_or(head, |(words, _)| words);
    }
    format!("{}…", head.trim_end())
}

fn is_cjk(ch: char) -> bool {
    matches!(ch, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}')
}

fn frozen_profile(conn: &Connection) -> DbResult<Value> {
    Ok(json!({
        "soul_snapshot": crate::soul::soul_snapshot(conn, "local")?["profile"],
        "global_memories": crate::system_context::companion_global_memories(conn)?,
    }))
}

pub fn load_frozen_profile(conn: &Connection, id: &str) -> DbResult<Value> {
    // Keep the frozen text and order, but recheck which of its references
    // still qualify as active global memories before sending them to a model.
    let unexpired = crate::memory::unexpired_sql("?2");
    let raw: String = conn.query_row(
        &format!("SELECT json_set(
            learner_profile_json, '$.global_memories',
            (SELECT json_group_array(json(entry.value) ORDER BY entry.key)
             FROM json_each(learner_profile_json, '$.global_memories') AS entry
             JOIN memory_items AS memory ON memory.id=json_extract(entry.value, '$.id')
             WHERE memory.user_id='local' AND memory.scope='global'
               AND memory.status='active' AND {unexpired})
         ) FROM coach_threads WHERE id=?1"),
        params![id, chrono::Utc::now().to_rfc3339()],
        |row| row.get(0),
    )?;
    let mut profile: Value = serde_json::from_str(&raw).map_err(|error| DbError::Message(error.to_string()))?;
    cap_memories(&mut profile);
    Ok(profile)
}

/// What the learner wrote to replace a memory of this thread's frozen profile,
/// newest first. A correction links to its original through the feedback row
/// (`payload.preferenceKey`). The archived original is already dropped from the
/// profile on read, so a memory still listed in the frozen bytes with a
/// correction on record was corrected after the freeze.
///
/// The notes go to the model, so the host tracks them: deleting or rewording
/// one before the send revokes a prepared request.
pub fn corrections_since_freeze(conn: &Connection, thread_id: &str, replay: &CoachReplay) -> DbResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT p.preference_key, json_extract(p.value_json,'$') FROM memory_feedback f
         JOIN explicit_user_preferences p ON p.user_id=f.user_id AND p.status='active' AND p.scope='global'
          AND p.preference_key=CASE WHEN json_valid(f.payload_json) THEN f.payload_json->>'$.preferenceKey' END
         WHERE f.user_id='local' AND f.feedback_kind='inaccurate' AND json_type(p.value_json)='text'
           AND f.memory_id IN (
             SELECT e.value->>'$.id' FROM coach_threads t, json_each(t.learner_profile_json,'$.global_memories') e
              WHERE t.id=?1)
         ORDER BY f.created_at DESC, f.rowid DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![thread_id, MAX_CORRECTIONS], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    let notes = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, text) in &notes {
        replay.track_preference("global", key, &json!(text));
    }
    Ok(notes.into_iter().map(|(_, text)| text).collect())
}

/// Memories are stored best first, so the cut drops the lowest ranked.
fn cap_memories(profile: &mut Value) {
    let Some(memories) = profile["global_memories"].as_array_mut() else { return };
    let mut spent = 0;
    memories.retain(|memory| {
        let tokens = ielts_domain::estimate_tokens(&memory.to_string());
        let fits = spent + tokens <= MEMORY_TOKEN_BUDGET;
        spent += if fits { tokens } else { 0 };
        fits
    });
}

fn new_turn(
    conn: &rusqlite::Transaction<'_>,
    id: &str,
    content: &str,
    references: &[ielts_domain::companion::CompanionReference],
) -> DbResult<(CoachMessage, CoachMessage, Vec<String>)> {
    let mut payload = json!({"promptKind":"freeform"});
    if !references.is_empty() {
        payload["references"] = json!(references);
    }
    let user = append_coach_message_in_transaction(
        conn,
        &AppendCoachMessageCommand {
            thread_id: id.into(),
            role: "user".into(),
            content: content.into(),
            structured_payload: Some(payload),
            status: "completed".into(),
        },
    )?;
    let assistant = append_coach_message_in_transaction(
        conn,
        &AppendCoachMessageCommand {
            thread_id: id.into(),
            role: "assistant".into(),
            content: String::new(),
            structured_payload: None,
            status: "streaming".into(),
        },
    )?;
    Ok((user, assistant, Vec::new()))
}

const MESSAGE_COLUMNS: &str =
    "id,thread_id,role,content,structured_payload,status,created_at,sequence";

fn retry_turn(
    conn: &Connection,
    id: &str,
    retry_id: &str,
) -> DbResult<(CoachMessage, CoachMessage, Vec<String>)> {
    let user = conn.query_row(
        &format!("SELECT {MESSAGE_COLUMNS} FROM coach_messages WHERE id=?1 AND thread_id=?2 AND role='user'"),
        params![retry_id, id], |row| message_from_row(row, 0),
    )?;
    let last = conn.query_row(
        &format!("SELECT {MESSAGE_COLUMNS} FROM coach_messages WHERE thread_id=?1 ORDER BY sequence DESC LIMIT 1"),
        [id], |row| message_from_row(row, 0),
    )?;
    if last.role != "assistant"
        || !matches!(last.status.as_str(), "failed" | "cancelled")
        || last.sequence != user.sequence + 1
    {
        return Err(DbError::Validation("只能重试会话最后一轮".into()));
    }
    let ids = last
        .structured_payload
        .as_ref()
        .and_then(|payload| payload.get("clientRequestIds"))
        .and_then(|ids| serde_json::from_value::<Vec<String>>(ids.clone()).ok())
        .unwrap_or_default();
    Ok((user, last, ids))
}

const REQUEST_PREDICATE: &str = "role='assistant' AND EXISTS(
    SELECT 1 FROM json_each(structured_payload,'$.clientRequestIds') WHERE value=?1)";

pub fn request_thread(conn: &Connection, request_id: &str) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            &format!("SELECT thread_id FROM coach_messages WHERE {REQUEST_PREDICATE}"),
            [request_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Call while holding the owning thread's gate, so a streaming row here is
/// abandoned work and cannot still belong to a running tool loop.
pub fn replay_request(conn: &Connection, thread_id: &str, request_id: &str) -> DbResult<Option<SendResult>> {
    let assistant = conn
        .query_row(
            &format!("SELECT {MESSAGE_COLUMNS} FROM coach_messages WHERE {REQUEST_PREDICATE} AND thread_id=?2"),
            params![request_id, thread_id],
            |row| message_from_row(row, 0),
        )
        .optional()?;
    let Some(assistant) = assistant else {
        return Ok(None);
    };
    let assistant = if assistant.status == "streaming" {
        recover_interrupted_rows(conn, Some(&assistant.id))?;
        conn.query_row(
            &format!("SELECT {MESSAGE_COLUMNS} FROM coach_messages WHERE id=?1"),
            [&assistant.id],
            |row| message_from_row(row, 0),
        )?
    } else {
        assistant
    };
    let user = conn.query_row(
        &format!("SELECT {MESSAGE_COLUMNS} FROM coach_messages WHERE thread_id=?1 AND sequence=?2 AND role='user'"),
        params![assistant.thread_id, assistant.sequence - 1], |row| message_from_row(row, 0),
    )?;
    Ok(Some(send_result(conn, user, assistant)?))
}

pub fn finish_turn(
    conn: &Connection,
    turn: Turn,
    content: &str,
    status: &str,
    mut payload: Value,
) -> DbResult<SendResult> {
    let tx = conn.unchecked_transaction()?;
    payload["userMessageId"] = json!(turn.user.id);
    payload["clientRequestIds"] = json!(turn.request_ids);
    let live = read_payload(&tx, &turn.assistant_id)?;
    if live["scheduleEdits"].is_array() {
        payload["scheduleEdits"] = live["scheduleEdits"].clone();
    }
    if live["goalEdit"].is_object() {
        payload["goalEdit"] = live["goalEdit"].clone();
    }
    if status != "completed" || live["goalEdit"].is_object() {
        payload["goalVersions"] = live["goalVersions"].clone();
    }
    let assistant = tx.query_row(
        &format!(
            "UPDATE coach_messages SET content=?2,status=?3,structured_payload=?4
         WHERE id=?1 AND status='streaming' RETURNING {MESSAGE_COLUMNS}"
        ),
        params![
            turn.assistant_id,
            content.trim(),
            status,
            payload.to_string()
        ],
        |row| message_from_row(row, 0),
    )?;
    if status == "completed" {
        record_coach_message_event(&tx, &get_thread(&tx, &assistant.thread_id)?, &assistant)?;
    }
    let result = send_result(&tx, turn.user, assistant)?;
    tx.commit()?;
    Ok(result)
}

fn send_result(
    conn: &Connection,
    user: CoachMessage,
    assistant: CoachMessage,
) -> DbResult<SendResult> {
    Ok(SendResult {
        thread: thread_summary(conn, &user.thread_id)?,
        user_message: message_view(user, None),
        assistant_message: message_view(assistant, None),
    })
}

pub fn recover_interrupted(conn: &Connection) -> DbResult<usize> {
    recover_interrupted_rows(conn, None)
}

fn recover_interrupted_rows(conn: &Connection, assistant: Option<&str>) -> DbResult<usize> {
    let error = ErrorEnvelope::new("companion.interrupted", "上次回复中断，可以重试。", true);
    Ok(conn.execute(
        "UPDATE coach_messages SET status='failed',
        structured_payload=json_set(coalesce(structured_payload,'{}'),'$.error',json(?1))
        WHERE role='assistant' AND status='streaming' AND (?2 IS NULL OR id=?2)
          AND thread_id IN (SELECT id FROM coach_threads WHERE kind='companion')",
        params![json!(error).to_string(), assistant],
    )?)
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

pub fn list_recent_practice(
    conn: &Connection,
    activity: Option<Activity>,
    limit: usize,
) -> DbResult<Vec<RecentAttempt>> {
    let activity_key =
        serde_json::to_value(activity).map_err(|error| DbError::Message(error.to_string()))?;
    let estimate = crate::history::writing_estimate_sql();
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id, h.asset_id, COALESCE(h.title_snapshot, p.title), h.correct_count, h.question_count,
                h.score_value, h.score_scale, h.activity, {estimate}
         FROM attempts h LEFT JOIN practice_assets p ON p.id=h.asset_id
         WHERE (?1 IS NULL OR h.activity=?1) AND h.status='completed' AND h.mode<>'memorize'
           AND (length(h.asset_id)>0 OR h.activity='writing')
         ORDER BY julianday(ielts_attempt_time(COALESCE(h.submitted_at,h.completed_at))) DESC, h.id DESC LIMIT ?2",
    ))?;
    let rows = stmt.query_map(params![activity_key.as_str(), limit.clamp(1, 12)], |row| {
        let activity = parse_activity(row.get::<_, String>(7)?)?;
        let estimated: bool = row.get(8)?;
        let label = row
            .get::<_, Option<String>>(2)?
            .unwrap_or_else(|| activity_name(activity).into());
        let id = row.get(0)?;
        let reference = match row.get::<_, Option<String>>(1)?.filter(|asset| !asset.is_empty()) {
            Some(asset) => attempt_reference(id, label, activity, asset),
            None => Reference {
                kind: "writing".into(), id, label: Some(label), activity: Some(activity), asset_id: None,
            },
        };
        Ok(RecentAttempt {
            reference,
            correct_count: row.get(3)?,
            question_count: row.get(4)?,
            score: if estimated { None } else { row.get(5)? },
            score_scale: if estimated { None } else { row.get(6)? },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn parse_activity(raw: String) -> rusqlite::Result<Activity> {
    serde_json::from_value(json!(raw)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

pub fn attempt_ref(conn: &Connection, id: &str) -> DbResult<Option<Reference>> {
    Ok(conn
        .query_row(
            "SELECT a.activity,a.asset_id,COALESCE(a.title_snapshot,p.title,a.id) FROM attempts a
         LEFT JOIN practice_assets p ON p.id=a.asset_id WHERE a.id=?1 AND length(a.asset_id)>0",
            [id],
            |row| {
                Ok(attempt_reference(
                    id.into(),
                    row.get(2)?,
                    parse_activity(row.get(0)?)?,
                    row.get(1)?,
                ))
            },
        )
        .optional()?)
}

const GENERIC_THREAD_TITLE: &str = "练习对话";

/// The title the model may see. It is the thread's first user line, so it
/// follows that message's replay rule: a withdrawn citation in the first answer
/// turns it generic, and the host tracks the row so a later forget revokes a
/// prepared send. The learner's own thread list keeps the stored title. The
/// attempt or asset title is catalog metadata, not learner text, so it backs
/// the stored title exactly as the recall view does (`recall_sources`).
pub fn model_thread_title(conn: &Connection, thread_id: &str, replay: &CoachReplay) -> DbResult<String> {
    let first = conn
        .query_row(
            &format!(
                "SELECT m.id, t.title, coalesce(a.title_snapshot,p.title),
                        CASE WHEN m.id IS NULL THEN 0 ELSE {REPLAY_ALLOWED} END
                 FROM coach_threads t
                 LEFT JOIN attempts a ON a.id=t.attempt_id
                 LEFT JOIN practice_assets p ON p.id=coalesce(a.asset_id,t.asset_id)
                 LEFT JOIN coach_messages m ON m.id=(
                     SELECT f.id FROM coach_messages f
                      WHERE f.thread_id=t.id AND f.role='user' ORDER BY f.sequence LIMIT 1)
                 WHERE t.id=?1"
            ),
            [thread_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((id, title, catalog, allowed)) = first else { return Ok(GENERIC_THREAD_TITLE.into()) };
    if let (Some(id), Some(title)) = (id, title.filter(|_| allowed)) {
        replay.track([id.as_str()]);
        return Ok(title);
    }
    Ok(catalog.unwrap_or_else(|| GENERIC_THREAD_TITLE.into()))
}

pub fn recent_thread_index(
    conn: &Connection,
    current: &str,
    limit: usize,
    replay: &CoachReplay,
) -> DbResult<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM coach_threads
        WHERE id!=?1 AND last_message_at IS NOT NULL ORDER BY last_message_at DESC,id DESC LIMIT ?2",
    )?;
    let ids = stmt
        .query_map(rusqlite::params![current, limit.clamp(1, 12) as i64], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.into_iter()
        .map(|id| Ok(json!({"title": model_thread_title(conn, &id, replay)?, "id": id})))
        .collect()
}

pub fn prompt_history(
    conn: &Connection,
    thread_id: &str,
    before: u32,
    replay: &CoachReplay,
) -> DbResult<(Vec<CompletedTurn>, usize)> {
    // The user row is already completed while the reply is still streaming.
    // Bound the window only after matching successful pairs in this thread.
    let mut stmt = conn.prepare(&format!(
        "SELECT u.content,m.content,count(*) OVER (),m.id FROM coach_messages m
         JOIN coach_messages u ON u.thread_id=m.thread_id AND u.sequence=m.sequence-1
         WHERE m.thread_id=?1 AND m.sequence<?2 AND m.role='assistant' AND m.status='completed'
           AND u.role='user' AND u.status='completed' AND {REPLAY_ALLOWED}
         ORDER BY m.sequence DESC LIMIT ?3",
    ))?;
    let mut rows = stmt.query(params![thread_id, before, HISTORY_TURNS])?;
    let mut turns = Vec::new();
    let mut count = 0;
    while let Some(row) = rows.next()? {
        count = row.get(2)?;
        let id: String = row.get(3)?;
        replay.track([id.as_str()]);
        turns.push(CompletedTurn { question: row.get(0)?, answer: row.get(1)? });
    }
    turns.reverse();
    Ok((turns, count))
}

/// The learner's previous question when it never got a completed answer
/// (cancelled, failed or abandoned), so a rephrase is not read in a vacuum.
/// It is model-bound history like any replayed turn: a withdrawn citation
/// drops it, and the host tracks it so a later forget revokes a prepared send.
pub fn interrupted_question(
    conn: &Connection,
    thread_id: &str,
    before: u32,
    replay: &CoachReplay,
) -> DbResult<Option<String>> {
    // Pick the last user row first; only then test it. Filtering before the
    // LIMIT would fall back to an older question the learner has moved past.
    let previous = conn
        .query_row(
            &format!(
                "SELECT m.id, m.content, {REPLAY_ALLOWED}, EXISTS(
                    SELECT 1 FROM coach_messages a WHERE a.thread_id=m.thread_id
                      AND a.sequence=m.sequence+1 AND a.role='assistant' AND a.status='completed')
                 FROM coach_messages m WHERE m.thread_id=?1 AND m.role='user' AND m.sequence<?2
                 ORDER BY m.sequence DESC LIMIT 1"
            ),
            params![thread_id, before],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?, row.get::<_, bool>(3)?)),
        )
        .optional()?;
    let Some((id, question, allowed, answered)) = previous else { return Ok(None) };
    if answered || !allowed {
        return Ok(None);
    }
    replay.track([id.as_str()]);
    Ok(Some(question))
}

pub fn conversation_for_tool(
    conn: &Connection,
    id: &str,
    around: Option<u32>,
    limit: usize,
) -> DbResult<ThreadDetail> {
    let limit = limit.clamp(1, 12);
    let before = around.map(|sequence| {
        sequence
            .saturating_add((limit / 2) as u32)
            .saturating_add(1)
    });
    read_detail(conn, id, before, Some(limit), true)
}

pub fn profile_hints(conn: &Connection) -> DbResult<(bool, bool)> {
    Ok(conn.query_row("SELECT EXISTS(
        SELECT 1 FROM attempts a JOIN attempt_answers q ON q.attempt_id=a.id
        WHERE a.activity='reading' AND a.status='completed' AND a.mode!='memorize' AND q.is_correct=0
          AND julianday(ielts_attempt_time(COALESCE(a.completed_at,a.submitted_at)))>=julianday('now','-30 days')
    ), EXISTS(
        SELECT 1 FROM writing_evaluations WHERE result_json IS NOT NULL
         AND json_type(result_json,'$.feedback')='object'
    ) OR EXISTS(SELECT 1 FROM writing_feedback_entries)", [],
        |row| Ok((row.get(0)?,row.get(1)?)))?)
}

/// Nothing done yet: no finished practice (word memorising is not), no target band, no exam date.
pub fn is_fresh_learner(conn: &Connection) -> DbResult<bool> {
    Ok(conn.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM attempts WHERE status='completed' AND mode<>'memorize'
                AND activity IN ('reading','listening','writing'))
            AND NOT EXISTS(SELECT 1 FROM explicit_user_preferences
                WHERE user_id='local' AND scope='global' AND status='active'
                  AND preference_key IN ('soul.targetBand','soul.examDate')
                  AND value_json NOT IN ('null','\"\"'))",
        [],
        |row| row.get(0),
    )?)
}

#[cfg(test)]
include!("../../../../developer/tests/rust/companion_store_contract.rs");
