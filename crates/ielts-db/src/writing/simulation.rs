//! A continuous writing simulation deadline shared by two ordinary writing attempts.

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, WritingTaskType};
use ielts_domain::dto::{AttemptRecord, WritingTopicDto};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::attempts::upsert_attempt;
use crate::sqlite::{DbError, DbResult};

use super::evaluation::LATEST_EVALUATION_ORDER;
use super::topics::{extract_text_from_json, get_writing_topic, validate_inline_chart_image};

const SESSION_COLUMNS: &str =
    "id, task1_attempt_id, task2_attempt_id, task1_topic_id, task2_topic_id,
     task1_revision, task2_revision, started_at, deadline_at, submitted_at, submitted_by";
const MAX_DRAFT_BYTES: usize = 128 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartWritingSimulation {
    pub request_id: String,
    pub task1_topic_id: String,
    pub task2_topic_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingSimulationDraftChange {
    pub expected_revision: u64,
    pub content_text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveWritingSimulation {
    pub simulation_id: String,
    pub task_type: WritingTaskType,
    #[serde(flatten)]
    pub draft: WritingSimulationDraftChange,
}

#[derive(Debug, Deserialize)]
pub struct FinalWritingSimulationDrafts {
    pub task1: WritingSimulationDraftChange,
    pub task2: WritingSimulationDraftChange,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitWritingSimulation {
    pub simulation_id: String,
    pub final_drafts: Option<FinalWritingSimulationDrafts>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingSimulationResponse {
    pub id: String,
    pub started_at: String,
    pub deadline_at: String,
    pub server_now: String,
    pub submitted_at: Option<String>,
    pub submitted_by: Option<String>,
    pub task1: Option<WritingSimulationTask>,
    pub task2: Option<WritingSimulationTask>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingSimulationTask {
    pub attempt_id: String,
    pub task_type: WritingTaskType,
    pub topic_id: String,
    pub title: String,
    pub status: String,
    pub evaluation_id: Option<String>,
    pub word_count: u32,
    pub revision: u64,
    #[serde(flatten)]
    pub content: Option<WritingSimulationContent>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingSimulationContent {
    pub prompt_text: String,
    pub chart_facts: Option<String>,
    /// Autosave leaves the immutable image out of its response. Detail
    /// responses include explicit null for tasks that have no chart image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_image: Option<Option<String>>,
    pub content_text: String,
}

#[derive(Debug, Serialize)]
pub struct WritingSimulationList {
    pub items: Vec<WritingSimulationResponse>,
    pub total: u32,
}

#[derive(Clone, Copy)]
enum Payload {
    Summary,
    Draft,
    Detail,
}

struct Session {
    id: String,
    task1_attempt_id: Option<String>,
    task2_attempt_id: Option<String>,
    task1_topic_id: String,
    task2_topic_id: String,
    task1_revision: u64,
    task2_revision: u64,
    started_at: String,
    deadline_at: String,
    submitted_at: Option<String>,
    submitted_by: Option<String>,
}

impl Session {
    fn slot(&self, task: WritingTaskType) -> (Option<&str>, &str, u64) {
        match task {
            WritingTaskType::Task1 => (
                self.task1_attempt_id.as_deref(),
                &self.task1_topic_id,
                self.task1_revision,
            ),
            WritingTaskType::Task2 => (
                self.task2_attempt_id.as_deref(),
                &self.task2_topic_id,
                self.task2_revision,
            ),
        }
    }
}

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        task1_attempt_id: row.get(1)?,
        task2_attempt_id: row.get(2)?,
        task1_topic_id: row.get(3)?,
        task2_topic_id: row.get(4)?,
        task1_revision: row.get(5)?,
        task2_revision: row.get(6)?,
        started_at: row.get(7)?,
        deadline_at: row.get(8)?,
        submitted_at: row.get(9)?,
        submitted_by: row.get(10)?,
    })
}

fn load_session(conn: &Connection, id: &str) -> DbResult<Session> {
    conn.query_row(
        &format!("SELECT {SESSION_COLUMNS} FROM writing_simulations WHERE id=?1"),
        [id],
        session_from_row,
    )
    .optional()?
    .ok_or_else(|| DbError::Validation("这套写作模拟已不存在。".into()))
}

fn timestamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn transact<T>(
    conn: &Connection,
    clock: impl FnOnce() -> DateTime<Utc>,
    action: impl FnOnce(&Connection, DateTime<Utc>) -> DbResult<T>,
) -> DbResult<T> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    // Read the deadline clock after taking the write lock, including time
    // spent waiting for other autosaves or for a database maintenance task.
    let result = action(&tx, clock())?;
    tx.commit()?;
    Ok(result)
}

pub fn start_writing_simulation(
    conn: &Connection,
    cmd: &StartWritingSimulation,
) -> DbResult<WritingSimulationResponse> {
    start_at(conn, cmd, Utc::now)
}

fn start_at(
    conn: &Connection,
    cmd: &StartWritingSimulation,
    clock: impl FnOnce() -> DateTime<Utc>,
) -> DbResult<WritingSimulationResponse> {
    if cmd.request_id.trim().is_empty() || cmd.request_id.len() > 128 {
        return Err(DbError::Validation("模拟开考请求 ID 无效。".into()));
    }
    transact(conn, clock, |tx, now| {
        let now_text = timestamp(now);
        if let Some(mut existing) = tx
            .query_row(
                &format!(
                    "SELECT {SESSION_COLUMNS} FROM writing_simulations WHERE start_request_id=?1"
                ),
                [&cmd.request_id],
                session_from_row,
            )
            .optional()?
        {
            if existing.task1_topic_id != cmd.task1_topic_id
                || existing.task2_topic_id != cmd.task2_topic_id
            {
                return Err(DbError::Validation("同一次开考请求不能换题。".into()));
            }
            close_if_due(tx, &mut existing, &now_text)?;
            return present(tx, existing, &now_text, Payload::Detail);
        }
        let task1 = load_topic(tx, &cmd.task1_topic_id, WritingTaskType::Task1)?;
        let task2 = load_topic(tx, &cmd.task2_topic_id, WritingTaskType::Task2)?;
        let id = Uuid::new_v4().to_string();
        let task1_attempt = format!("{id}-task1");
        let task2_attempt = format!("{id}-task2");
        create_slot(tx, &task1_attempt, &task1, &now_text)?;
        create_slot(tx, &task2_attempt, &task2, &now_text)?;
        tx.execute(
            "INSERT INTO writing_simulations
             (id,start_request_id,task1_attempt_id,task2_attempt_id,task1_topic_id,task2_topic_id,
              task1_topic_category,task2_topic_category,started_at,deadline_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                id,
                cmd.request_id,
                task1_attempt,
                task2_attempt,
                task1.id,
                task2.id,
                task1.category,
                task2.category,
                now_text,
                timestamp(now + Duration::hours(1))
            ],
        )?;
        present(tx, load_session(tx, &id)?, &now_text, Payload::Detail)
    })
}

fn load_topic(conn: &Connection, id: &str, task: WritingTaskType) -> DbResult<WritingTopicDto> {
    get_writing_topic(conn, id)?
        .filter(|topic| topic.task_type == task)
        .ok_or_else(|| DbError::Validation("请选择仍在题库中且题型对应的两道写作题。".into()))
}

fn create_slot(conn: &Connection, id: &str, topic: &WritingTopicDto, now: &str) -> DbResult<()> {
    let document: serde_json::Value = serde_json::from_str(&topic.title_json)
        .map_err(|_| DbError::Validation("写作题面无法读取。".into()))?;
    // Within a paragraph, ProseMirror marks are adjacent spans. Between
    // top-level blocks keep the spacing the candidate saw at the start.
    let prompt = document
        .get("content")
        .and_then(serde_json::Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .map(extract_text_from_json)
                .map(|block| block.trim().to_owned())
                .filter(|block| !block.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| extract_text_from_json(&document));
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err(DbError::Validation("写作题面为空。".into()));
    }
    let title: String = prompt
        .lines()
        .next()
        .unwrap_or(prompt)
        .chars()
        .take(80)
        .collect();
    upsert_attempt(
        conn,
        &AttemptRecord {
            schema_version: AttemptRecord::SCHEMA_VERSION,
            id: id.into(),
            activity: Activity::Writing,
            asset_id: Some(topic.id.clone()),
            mode: AttemptMode::Bank,
            suite_id: None,
            status: AttemptStatus::Active,
            started_at: now.into(),
            submitted_at: None,
            completed_at: None,
            duration_ms: 0,
            score_value: None,
            score_scale: None,
            correct_count: None,
            question_count: None,
            title_snapshot: Some(title),
            prompt_snapshot: None,
            content_text: None,
            task_type: Some(topic.task_type),
            answers: Vec::new(),
            annotations: Vec::new(),
        },
    )?;
    if topic.task_type == WritingTaskType::Task1 {
        let image = topic
            .image_path
            .as_deref()
            .filter(|value| validate_inline_chart_image(value).is_ok());
        conn.execute(
            "UPDATE attempts SET chart_facts_snapshot=?1,chart_image_snapshot=?2 WHERE id=?3",
            params![topic.chart_facts, image.map(|v| crate::charts::store(conn,v)).transpose()?, id],
        )?;
    }
    conn.execute(
        "INSERT INTO writing_drafts (attempt_id,content_text,prompt_snapshot,word_count,updated_at)
         VALUES (?1,'',?2,0,?3)",
        params![id, prompt, now],
    )?;
    Ok(())
}

pub fn get_writing_simulation(conn: &Connection, id: &str) -> DbResult<WritingSimulationResponse> {
    observe(conn, id, Utc::now, Payload::Detail, |_, _, _| Ok(()))
}

pub fn save_writing_simulation(
    conn: &Connection,
    cmd: &SaveWritingSimulation,
) -> DbResult<WritingSimulationResponse> {
    save_at(conn, cmd, Utc::now)
}

fn save_at(
    conn: &Connection,
    cmd: &SaveWritingSimulation,
    clock: impl FnOnce() -> DateTime<Utc>,
) -> DbResult<WritingSimulationResponse> {
    observe(
        conn,
        &cmd.simulation_id,
        clock,
        Payload::Draft,
        |tx, session, now| {
            if session.submitted_at.is_none() {
                save_slot(tx, session, cmd.task_type, &cmd.draft, now)?;
            }
            Ok(())
        },
    )
}

pub fn submit_writing_simulation(
    conn: &Connection,
    cmd: &SubmitWritingSimulation,
) -> DbResult<WritingSimulationResponse> {
    submit_at(conn, cmd, Utc::now)
}

fn submit_at(
    conn: &Connection,
    cmd: &SubmitWritingSimulation,
    clock: impl FnOnce() -> DateTime<Utc>,
) -> DbResult<WritingSimulationResponse> {
    observe(
        conn,
        &cmd.simulation_id,
        clock,
        Payload::Detail,
        |tx, session, now| {
            if session.submitted_at.is_some() {
                return Ok(());
            }
            if let Some(drafts) = &cmd.final_drafts {
                save_slot(tx, session, WritingTaskType::Task1, &drafts.task1, now)?;
                save_slot(tx, session, WritingTaskType::Task2, &drafts.task2, now)?;
            }
            freeze(tx, session, now, "manual", now)
        },
    )
}

fn observe(
    conn: &Connection,
    id: &str,
    clock: impl FnOnce() -> DateTime<Utc>,
    payload: Payload,
    action: impl FnOnce(&Connection, &mut Session, &str) -> DbResult<()>,
) -> DbResult<WritingSimulationResponse> {
    transact(conn, clock, |tx, now| {
        let now = timestamp(now);
        let mut session = load_session(tx, id)?;
        close_if_due(tx, &mut session, &now)?;
        action(tx, &mut session, &now)?;
        present(tx, session, &now, payload)
    })
}

fn save_slot(
    conn: &Connection,
    session: &mut Session,
    task: WritingTaskType,
    draft: &WritingSimulationDraftChange,
    now: &str,
) -> DbResult<()> {
    let (attempt_id, _, revision) = session.slot(task);
    let id = attempt_id.ok_or_else(|| DbError::Validation("该任务已不存在。".into()))?;
    if draft.content_text.len() > MAX_DRAFT_BYTES {
        return Err(DbError::Validation("写作草稿过长，请缩短后保存。".into()));
    }
    let persisted: String = conn.query_row(
        "SELECT content_text FROM writing_drafts WHERE attempt_id=?1",
        [id],
        |row| row.get(0),
    )?;
    if persisted == draft.content_text {
        return Ok(()); // Replay of a save whose response was lost.
    }
    if revision != draft.expected_revision {
        return Err(DbError::WritingSimulationRevisionConflict);
    }
    let count = draft.content_text.split_whitespace().count() as u32;
    conn.execute(
        "UPDATE writing_drafts SET content_text=?1,word_count=?2,updated_at=?3 WHERE attempt_id=?4",
        params![draft.content_text, count, now, id],
    )?;
    conn.execute(
        "UPDATE attempts SET content_text=NULL,prompt_snapshot=NULL,updated_at=?1 WHERE id=?2",
        params![now, id],
    )?;
    let revision = match task {
        WritingTaskType::Task1 => &mut session.task1_revision,
        WritingTaskType::Task2 => &mut session.task2_revision,
    };
    *revision += 1;
    conn.execute(
        "UPDATE writing_simulations SET task1_revision=?1,task2_revision=?2 WHERE id=?3",
        params![session.task1_revision, session.task2_revision, session.id],
    )?;
    Ok(())
}

fn close_if_due(conn: &Connection, session: &mut Session, now: &str) -> DbResult<()> {
    if session.submitted_at.is_none() && now >= session.deadline_at.as_str() {
        let deadline = session.deadline_at.clone();
        freeze(conn, session, &deadline, "timeout", now)?;
    }
    Ok(())
}

fn freeze(
    conn: &Connection,
    session: &mut Session,
    ended_at: &str,
    cause: &str,
    now: &str,
) -> DbResult<()> {
    let [Some(task1), Some(task2)] = [
        session.task1_attempt_id.as_deref(),
        session.task2_attempt_id.as_deref(),
    ] else {
        return Err(DbError::Validation("进行中的写作模拟缺少一个任务。".into()));
    };
    for attempt_id in [task1, task2] {
        let draft: String = conn.query_row(
            "SELECT content_text FROM writing_drafts WHERE attempt_id=?1",
            [attempt_id],
            |row| row.get(0),
        )?;
        let changed = conn.execute(
            "UPDATE attempts SET status='submitted', submitted_at=?1, content_text=?2, updated_at=?3,
             prompt_snapshot=(SELECT prompt_snapshot FROM writing_drafts WHERE attempt_id=?4)
             WHERE id=?4 AND status IN ('active','draft') AND submitted_at IS NULL",
            params![ended_at, draft, now, attempt_id],
        )?;
        if changed != 1 {
            return Err(DbError::Validation(
                "该模拟的任务状态已变化，请重新读取。".into(),
            ));
        }
    }
    conn.execute(
        "UPDATE writing_simulations SET submitted_at=?1,submitted_by=?2 WHERE id=?3",
        params![ended_at, cause, session.id],
    )?;
    session.submitted_at = Some(ended_at.into());
    session.submitted_by = Some(cause.into());
    Ok(())
}

pub fn list_writing_simulations(
    conn: &Connection,
    limit: u32,
    offset: u32,
) -> DbResult<WritingSimulationList> {
    list_at(conn, limit, offset, Utc::now)
}

fn list_at(
    conn: &Connection,
    limit: u32,
    offset: u32,
    clock: impl FnOnce() -> DateTime<Utc>,
) -> DbResult<WritingSimulationList> {
    transact(conn, clock, |tx, now| {
        let now = timestamp(now);
        let mut expired = tx.prepare(&format!(
            "SELECT {SESSION_COLUMNS} FROM writing_simulations WHERE submitted_at IS NULL AND deadline_at<=?1"
        ))?.query_map([&now], session_from_row)?.collect::<Result<Vec<_>, _>>()?;
        for session in &mut expired {
            close_if_due(tx, session, &now)?;
        }
        let total = tx.query_row("SELECT COUNT(*) FROM writing_simulations", [], |row| {
            row.get(0)
        })?;
        let mut statement = tx.prepare(&format!(
            "SELECT {SESSION_COLUMNS} FROM writing_simulations
             ORDER BY (submitted_at IS NOT NULL),started_at DESC,id DESC LIMIT ?1 OFFSET ?2"
        ))?;
        let items = statement
            .query_map(params![limit.clamp(1, 100), offset], session_from_row)?
            .map(|session| present(tx, session?, &now, Payload::Summary))
            .collect::<DbResult<Vec<_>>>()?;
        Ok(WritingSimulationList { items, total })
    })
}

fn present(
    conn: &Connection,
    session: Session,
    now: &str,
    payload: Payload,
) -> DbResult<WritingSimulationResponse> {
    let task1 = load_slot(conn, &session, WritingTaskType::Task1, payload)?;
    let task2 = load_slot(conn, &session, WritingTaskType::Task2, payload)?;
    Ok(WritingSimulationResponse {
        id: session.id,
        started_at: session.started_at,
        deadline_at: session.deadline_at,
        server_now: now.into(),
        submitted_at: session.submitted_at,
        submitted_by: session.submitted_by,
        task1,
        task2,
    })
}

fn load_slot(
    conn: &Connection,
    session: &Session,
    task_type: WritingTaskType,
    payload: Payload,
) -> DbResult<Option<WritingSimulationTask>> {
    let (id, topic, revision) = session.slot(task_type);
    let Some(id) = id else { return Ok(None) };
    let include_content = !matches!(payload, Payload::Summary);
    let include_chart = matches!(payload, Payload::Detail);
    let mut task = conn.query_row(
        &format!(
            "SELECT COALESCE(a.title_snapshot,''),a.status,d.word_count,
                (SELECT e.id FROM writing_evaluations e WHERE e.attempt_id=a.id ORDER BY {LATEST_EVALUATION_ORDER} LIMIT 1),
                CASE WHEN ?2 THEN COALESCE(d.prompt_snapshot,'') END,
                CASE WHEN ?2 THEN a.chart_facts_snapshot END,
                CASE WHEN ?3 THEN a.chart_image_snapshot END,
                CASE WHEN ?2 THEN d.content_text END
             FROM attempts a JOIN writing_drafts d ON d.attempt_id=a.id WHERE a.id=?1"
        ),
        params![id, include_content, include_chart],
        |row| {
            let status: String = row.get(1)?;
            let word_count = row.get(2)?;
            let content = if include_content {
                Some(WritingSimulationContent {
                    prompt_text: row.get(4)?,
                    chart_facts: row.get(5)?,
                    chart_image: include_chart.then(|| row.get(6)).transpose()?,
                    content_text: row.get(7)?,
                })
            } else {
                None
            };
            Ok(WritingSimulationTask {
                attempt_id: id.into(),
                task_type,
                topic_id: topic.into(),
                title: row.get(0)?,
                status: if status == "submitted" && word_count == 0 { "unanswered".into() } else { status },
                evaluation_id: row.get(3)?,
                word_count,
                revision,
                content,
            })
        },
    )?;
    if let Some(content) = &mut task.content {
        if let Some(Some(image)) = &mut content.chart_image {
            *image = crate::charts::expand(conn, std::mem::take(image))?;
        }
    }
    Ok(Some(task))
}

/// The ordinary single-essay write and submit entry points must leave these
/// drafts to their common clock and atomic two-task submission.
pub(super) fn reject_ordinary_write(conn: &Connection, attempt_id: &str) -> DbResult<()> {
    let owned: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM writing_simulations WHERE task1_attempt_id=?1 OR task2_attempt_id=?1)",
        [attempt_id],
        |row| row.get(0),
    )?;
    if owned {
        return Err(DbError::Validation("请回到写作模拟继续编辑或交卷。".into()));
    }
    Ok(())
}

/// Single-essay scoring may normally start directly from an open draft. A
/// simulation can use that scorer only after both inputs were frozen.
pub(super) fn evaluation_topic_category(
    conn: &Connection,
    attempt_id: &str,
) -> DbResult<Option<String>> {
    let session: Option<(Option<String>, String)> = conn.query_row(
        "SELECT submitted_at,CASE WHEN task1_attempt_id=?1 THEN task1_topic_category ELSE task2_topic_category END
         FROM writing_simulations WHERE task1_attempt_id=?1 OR task2_attempt_id=?1",
        [attempt_id],
        |row| Ok((row.get(0)?,row.get(1)?)),
    ).optional()?;
    match session {
        Some((Some(_), category)) => Ok(Some(category)),
        Some((None, _)) => Err(DbError::Validation("请先完成两篇写作模拟交卷。".into())),
        None => Ok(None),
    }
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/writing_simulation.rs"]
mod tests;
