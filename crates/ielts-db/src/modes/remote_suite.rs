//! Account-scoped plans, immutable source snapshots and per-passage receipts for IELTS EVO suites.

use chrono::Utc;
use ielts_domain::dto::PracticeAssetV2;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

#[cfg(test)]
#[path = "../../../../developer/tests/rust/remote_reading_suite_store.rs"]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteSuiteProvider {
    Local,
    Jiufen,
}

impl RemoteSuiteProvider {
    fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Jiufen => "jiufen",
        }
    }

    fn from_str(value: &str) -> DbResult<Self> {
        match value {
            "local" => Ok(Self::Local),
            "jiufen" => Ok(Self::Jiufen),
            _ => Err(DbError::Validation("组卷题源不受支持".into())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuiteSelection {
    pub part: u8,
    pub provider: RemoteSuiteProvider,
    pub unit_id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuiteSnapshot {
    pub asset_id: String,
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<PracticeAssetV2>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuiteResult {
    pub receipt_id: Option<String>,
    pub correct_count: u32,
    pub total_count: u32,
    pub review: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuitePart {
    #[serde(flatten)]
    pub selection: RemoteSuiteSelection,
    pub submission_id: String,
    pub snapshot: Option<RemoteSuiteSnapshot>,
    pub answers: Value,
    pub duration_ms: u64,
    pub load_error: Option<String>,
    pub submitting: bool,
    pub result: Option<RemoteSuiteResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuiteSummary {
    pub id: String,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub status: String,
    pub correct_count: Option<u64>,
    pub total_count: Option<u64>,
    pub titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSuite {
    #[serde(flatten)]
    pub summary: RemoteSuiteSummary,
    pub parts: Vec<RemoteSuitePart>,
}

struct StoredPart {
    view: RemoteSuitePart,
    snapshot_id: Option<String>,
}

fn invalid(message: &str) -> DbError {
    DbError::Validation(message.into())
}

fn json<T: Serialize>(value: &T) -> DbResult<String> {
    serde_json::to_string(value).map_err(|e| DbError::Validation(e.to_string()))
}

fn decode<T: serde::de::DeserializeOwned>(value: &str) -> DbResult<T> {
    serde_json::from_str(value).map_err(|e| DbError::Validation(e.to_string()))
}

fn token(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 256
}

fn write_transaction(conn: &Connection) -> DbResult<Transaction<'_>> {
    Ok(Transaction::new_unchecked(
        conn,
        TransactionBehavior::Immediate,
    )?)
}

fn owned_header(conn: &Connection, owner: &str, id: &str) -> DbResult<(String, Option<String>)> {
    conn.query_row(
        "SELECT created_at, completed_at FROM remote_reading_suites WHERE id = ?1 AND owner = ?2",
        params![id, owner],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| invalid("找不到此账号的套题"))
}

fn read_part(row: &Row<'_>) -> DbResult<StoredPart> {
    let snapshot_id: Option<String> = row.get("snapshot_id")?;
    let snapshot = if snapshot_id.is_some() {
        Some(RemoteSuiteSnapshot {
            asset_id: row.get("asset_id")?,
            fingerprint: row.get("fingerprint")?,
            asset: row
                .get::<_, Option<String>>("asset_json")?
                .as_deref()
                .map(decode)
                .transpose()?,
            payload: decode(&row.get::<_, String>("payload_json")?)?,
        })
    } else {
        None
    };
    let result = if let Some(review) = row.get::<_, Option<String>>("review_json")? {
        Some(RemoteSuiteResult {
            receipt_id: row.get("receipt_id")?,
            correct_count: row.get("correct_count")?,
            total_count: row.get("total_count")?,
            review: decode(&review)?,
        })
    } else {
        None
    };
    Ok(StoredPart {
        view: RemoteSuitePart {
            selection: RemoteSuiteSelection {
                part: row.get("part")?,
                provider: RemoteSuiteProvider::from_str(&row.get::<_, String>("provider")?)?,
                unit_id: row.get("unit_id")?,
                title: row.get("title")?,
            },
            submission_id: row.get("submission_id")?,
            answers: decode(&row.get::<_, String>("answers_json")?)?,
            duration_ms: row.get("duration_ms")?,
            load_error: row.get("load_error")?,
            submitting: row.get("submitting")?,
            snapshot,
            result,
        },
        snapshot_id,
    })
}

const PART_SELECT: &str = "SELECT p.*, s.asset_id, s.fingerprint, s.asset_json, s.payload_json
     FROM remote_reading_suite_parts p
     LEFT JOIN remote_reading_suite_snapshots s ON s.id = p.snapshot_id";

fn all_parts(conn: &Connection, id: &str) -> DbResult<Vec<StoredPart>> {
    let mut statement = conn.prepare(&format!(
        "{PART_SELECT} WHERE p.suite_id = ?1 ORDER BY part"
    ))?;
    let mut query = statement.query([id])?;
    let mut parts = Vec::with_capacity(3);
    while let Some(row) = query.next()? {
        parts.push(read_part(row)?);
    }
    if parts.len() != 3 {
        return Err(invalid("套题应包含三篇阅读"));
    }
    Ok(parts)
}

fn part_for_submit(conn: &Connection, id: &str, part: u8) -> DbResult<RemoteSuitePart> {
    let mut statement = conn.prepare(&format!(
        "{PART_SELECT} WHERE p.suite_id = ?1 AND part = ?2"
    ))?;
    let mut query = statement.query(params![id, part])?;
    let row = query.next()?.ok_or_else(|| invalid("套题篇目无效"))?;
    Ok(read_part(row)?.view)
}

fn summary_status(completed_at: &Option<String>) -> String {
    if completed_at.is_some() {
        "completed"
    } else {
        "active"
    }
    .into()
}

pub fn get(conn: &Connection, owner: &str, id: &str) -> DbResult<RemoteSuite> {
    let (created_at, completed_at) = owned_header(conn, owner, id)?;
    let parts: Vec<_> = all_parts(conn, id)?
        .into_iter()
        .map(|part| part.view)
        .collect();
    let totals = completed_at.as_ref().map(|_| {
        parts
            .iter()
            .filter_map(|part| part.result.as_ref())
            .fold((0, 0), |totals, result| {
                (
                    totals.0 + u64::from(result.correct_count),
                    totals.1 + u64::from(result.total_count),
                )
            })
    });
    let summary = RemoteSuiteSummary {
        id: id.into(),
        created_at,
        status: summary_status(&completed_at),
        completed_at,
        correct_count: totals.map(|(correct, _)| correct),
        total_count: totals.map(|(_, total)| total),
        titles: parts
            .iter()
            .map(|part| part.selection.title.clone())
            .collect(),
    };
    Ok(RemoteSuite { summary, parts })
}

pub fn list(conn: &Connection, owner: &str) -> DbResult<Vec<RemoteSuiteSummary>> {
    let mut statement = conn.prepare(
        "SELECT s.id, s.created_at, s.completed_at,
                CASE WHEN s.completed_at IS NOT NULL THEN SUM(p.correct_count) END,
                CASE WHEN s.completed_at IS NOT NULL THEN SUM(p.total_count) END
         FROM remote_reading_suites s
         JOIN remote_reading_suite_parts p ON p.suite_id = s.id
         WHERE s.owner = ?1 GROUP BY s.id ORDER BY s.created_at DESC, s.id",
    )?;
    let mut titles = conn.prepare(
        "SELECT title FROM remote_reading_suite_parts WHERE suite_id = ?1 ORDER BY part",
    )?;
    let mut query = statement.query([owner])?;
    let mut summaries = Vec::new();
    while let Some(row) = query.next()? {
        let id: String = row.get(0)?;
        let completed_at = row.get(2)?;
        let part_titles = titles
            .query_map([&id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        summaries.push(RemoteSuiteSummary {
            id,
            created_at: row.get(1)?,
            status: summary_status(&completed_at),
            completed_at,
            correct_count: row.get(3)?,
            total_count: row.get(4)?,
            titles: part_titles,
        });
    }
    Ok(summaries)
}

pub(crate) fn completed_ids(conn: &Connection, owner: &str) -> DbResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM remote_reading_suites WHERE owner = ?1 AND completed_at IS NOT NULL ORDER BY id",
    )?;
    let ids = stmt.query_map([owner], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

pub(crate) fn clear_completed_in_transaction(tx: &Transaction<'_>, owner: &str) -> DbResult<u32> {
    let mut query = tx.prepare(
        "SELECT DISTINCT slot.snapshot_id FROM remote_reading_suite_parts slot
         JOIN remote_reading_suites suite ON suite.id = slot.suite_id
         WHERE suite.owner = ?1 AND suite.completed_at IS NOT NULL AND slot.snapshot_id IS NOT NULL",
    )?;
    let snapshots = query.query_map([owner], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    tx.execute(
        "DELETE FROM settings WHERE namespace = 'jiufen.online' AND key IN (
             SELECT 'suite-submit-v1-' || slot.submission_id FROM remote_reading_suite_parts slot
             JOIN remote_reading_suites suite ON suite.id = slot.suite_id
             WHERE suite.owner = ?1 AND suite.completed_at IS NOT NULL AND slot.provider = 'jiufen'
         )",
        [owner],
    )?;
    with_delete_gate(tx, || {
        let deleted = tx.execute(
            "DELETE FROM remote_reading_suites WHERE owner = ?1 AND completed_at IS NOT NULL",
            [owner],
        )?;
        let mut remove_snapshot = tx.prepare(
            "DELETE FROM remote_reading_suite_snapshots WHERE id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM remote_reading_suite_parts WHERE snapshot_id = ?1
             )",
        )?;
        for snapshot in snapshots {
            remove_snapshot.execute([snapshot])?;
        }
        Ok(deleted as u32)
    })
}

fn existing_request(
    conn: &Connection,
    owner: &str,
    request_id: &str,
) -> DbResult<Option<(String, Option<String>)>> {
    Ok(conn.query_row(
        "SELECT id, restarted_from FROM remote_reading_suites WHERE owner = ?1 AND request_id = ?2",
        params![owner, request_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?)
}

fn insert_suite(
    conn: &Connection,
    owner: &str,
    request_id: &str,
    restarted_from: Option<&str>,
    selections: &[RemoteSuiteSelection],
    snapshot_ids: &[Option<String>],
) -> DbResult<String> {
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO remote_reading_suites (id, owner, request_id, restarted_from, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, owner, request_id, restarted_from, Utc::now().to_rfc3339()],
    )?;
    for (selection, snapshot_id) in selections.iter().zip(snapshot_ids) {
        conn.execute(
            "INSERT INTO remote_reading_suite_parts
                (suite_id, part, provider, unit_id, title, submission_id, snapshot_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                selection.part,
                selection.provider.as_str(),
                selection.unit_id,
                selection.title,
                Uuid::new_v4().to_string(),
                snapshot_id
            ],
        )?;
    }
    Ok(id)
}

pub fn create(
    conn: &Connection,
    owner: &str,
    selections: &[RemoteSuiteSelection],
    request_id: &str,
) -> DbResult<RemoteSuite> {
    if !token(owner) || !token(request_id) || selections.len() != 3 {
        return Err(invalid("组卷参数无效"));
    }
    let mut selections = selections.to_vec();
    selections.sort_by_key(|part| part.part);
    if !selections.iter().zip(1..=3).all(|(row, part)| {
        row.part == part
            && token(&row.unit_id)
            && !row.title.trim().is_empty()
            && row.title.len() <= 4096
    }) || !selections
        .iter()
        .any(|row| row.provider == RemoteSuiteProvider::Jiufen)
        || selections.iter().enumerate().any(|(idx, row)| {
            selections[..idx]
                .iter()
                .any(|prior| prior.provider == row.provider && prior.unit_id == row.unit_id)
        })
    {
        return Err(invalid(
            "请选择 P1、P2、P3 各一篇不同阅读，并包含至少一篇九分学长题目",
        ));
    }
    let tx = write_transaction(conn)?;
    let suite = if let Some((id, restarted)) = existing_request(&tx, owner, request_id)? {
        let suite = get(&tx, owner, &id)?;
        if restarted.is_some()
            || !suite
                .parts
                .iter()
                .map(|part| &part.selection)
                .eq(selections.iter())
        {
            return Err(invalid("创建标识已用于另一份套题"));
        }
        suite
    } else {
        let id = insert_suite(
            &tx,
            owner,
            request_id,
            None,
            &selections,
            &[None, None, None],
        )?;
        get(&tx, owner, &id)?
    };
    tx.commit()?;
    Ok(suite)
}

pub fn restart(
    conn: &Connection,
    owner: &str,
    id: &str,
    request_id: &str,
) -> DbResult<RemoteSuite> {
    if !token(request_id) {
        return Err(invalid("重做标识不能为空"));
    }
    let tx = write_transaction(conn)?;
    owned_header(&tx, owner, id)?;
    let result_id = if let Some((old, restarted)) = existing_request(&tx, owner, request_id)? {
        if restarted.as_deref() != Some(id) {
            return Err(invalid("重做标识已用于另一份套题"));
        }
        old
    } else {
        let parts = all_parts(&tx, id)?;
        let (selections, snapshots): (Vec<_>, Vec<_>) = parts
            .into_iter()
            .map(|part| (part.view.selection, part.snapshot_id))
            .unzip();
        if snapshots.iter().any(Option::is_none) {
            return Err(invalid("三篇题面全部加载后才能重做套题"));
        }
        insert_suite(&tx, owner, request_id, Some(id), &selections, &snapshots)?
    };
    let suite = get(&tx, owner, &result_id)?;
    tx.commit()?;
    Ok(suite)
}

pub fn save_snapshot(
    conn: &Connection,
    owner: &str,
    id: &str,
    part: u8,
    snapshot: &RemoteSuiteSnapshot,
) -> DbResult<()> {
    if !token(&snapshot.asset_id) || !token(&snapshot.fingerprint) || !snapshot.payload.is_object()
    {
        return Err(invalid("题面版本无效"));
    }
    let tx = write_transaction(conn)?;
    owned_header(&tx, owner, id)?;
    let current = part_for_submit(&tx, id, part)?;
    if let Some(saved) = current.snapshot {
        if saved.asset_id != snapshot.asset_id || saved.fingerprint != snapshot.fingerprint {
            return Err(invalid("题面版本已锁定"));
        }
        return Ok(());
    }
    let prior_ready: bool = tx.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM remote_reading_suite_parts
                            WHERE suite_id = ?1 AND part < ?2 AND snapshot_id IS NULL)",
        params![id, part],
        |row| row.get(0),
    )?;
    if !prior_ready {
        return Err(invalid("请先加载前一篇题面"));
    }
    let snapshot_id = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO remote_reading_suite_snapshots (id, asset_id, fingerprint, asset_json, payload_json)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![snapshot_id, snapshot.asset_id, snapshot.fingerprint,
            snapshot.asset.as_ref().map(json).transpose()?, json(&snapshot.payload)?],
    )?;
    tx.execute(
        "UPDATE remote_reading_suite_parts SET snapshot_id = ?3, load_error = NULL WHERE suite_id = ?1 AND part = ?2",
        params![id, part, snapshot_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Progress polling must not read the article snapshots or decode drafts and reviews.
pub fn load_progress(conn: &Connection, owner: &str, id: &str) -> DbResult<(u8, bool)> {
    owned_header(conn, owner, id)?;
    Ok(conn.query_row(
        "SELECT COUNT(snapshot_id), COUNT(load_error) > 0
         FROM remote_reading_suite_parts WHERE suite_id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

pub fn reset_load_errors(conn: &Connection, owner: &str, id: &str) -> DbResult<()> {
    owned_header(conn, owner, id)?;
    conn.execute(
        "UPDATE remote_reading_suite_parts SET load_error = NULL
         WHERE suite_id = ?1 AND snapshot_id IS NULL AND load_error IS NOT NULL",
        [id],
    )?;
    Ok(())
}

pub fn record_load_error(
    conn: &Connection,
    owner: &str,
    id: &str,
    part: u8,
    message: &str,
) -> DbResult<()> {
    let message: String = message.trim().chars().take(500).collect();
    owned_header(conn, owner, id)?;
    conn.execute(
        "UPDATE remote_reading_suite_parts SET load_error = ?3 WHERE suite_id = ?1 AND part = ?2 AND snapshot_id IS NULL",
        params![id, part, message],
    )?;
    Ok(())
}

fn encode_draft_answers(answers: &Value) -> DbResult<String> {
    if !answers.is_object() {
        return Err(invalid("作答格式无效"));
    }
    json(answers)
}

fn draft_duration(duration_ms: u64) -> DbResult<i64> {
    i64::try_from(duration_ms).map_err(|_| invalid("练习时长无效"))
}

pub fn save_draft(
    conn: &Connection,
    owner: &str,
    id: &str,
    part: u8,
    answers: Option<&Value>,
    duration_ms: u64,
) -> DbResult<()> {
    let answers = answers.map(encode_draft_answers).transpose()?;
    let duration = draft_duration(duration_ms)?;
    owned_header(conn, owner, id)?;
    conn.execute(
        "UPDATE remote_reading_suite_parts SET answers_json = COALESCE(?3, answers_json), duration_ms = ?4
         WHERE suite_id = ?1 AND part = ?2 AND snapshot_id IS NOT NULL
           AND submitting = 0 AND review_json IS NULL AND duration_ms <= ?4",
        params![id, part, answers, duration],
    )?;
    Ok(())
}

pub fn begin_submit(
    conn: &Connection,
    owner: &str,
    id: &str,
    part: u8,
    answers: &Value,
    duration_ms: u64,
) -> DbResult<RemoteSuitePart> {
    let answers = encode_draft_answers(answers)?;
    let duration = draft_duration(duration_ms)?;
    let tx = write_transaction(conn)?;
    owned_header(&tx, owner, id)?;
    let current = part_for_submit(&tx, id, part)?;
    if current.snapshot.is_none() {
        return Err(invalid("请先加载题面"));
    }
    if current.submitting || current.result.is_some() {
        return Ok(current);
    }
    tx.execute(
        "UPDATE remote_reading_suite_parts SET answers_json = ?3, duration_ms = MAX(duration_ms, ?4), submitting = 1
         WHERE suite_id = ?1 AND part = ?2",
        params![id, part, answers, duration],
    )?;
    let frozen = part_for_submit(&tx, id, part)?;
    tx.commit()?;
    Ok(frozen)
}

/// Release a frozen passage only when the provider has established no submission was sent.
pub fn release_unposted(conn: &Connection, owner: &str, id: &str, part: u8) -> DbResult<()> {
    owned_header(conn, owner, id)?;
    conn.execute(
        "UPDATE remote_reading_suite_parts SET submitting = 0
         WHERE suite_id = ?1 AND part = ?2 AND submitting = 1 AND review_json IS NULL",
        params![id, part],
    )?;
    Ok(())
}

pub fn finish_submit(
    conn: &Connection,
    owner: &str,
    id: &str,
    part: u8,
    result: &RemoteSuiteResult,
) -> DbResult<()> {
    if result.total_count == 0
        || result.correct_count > result.total_count
        || !result.review.is_object()
        || result
            .receipt_id
            .as_deref()
            .is_some_and(|receipt| !token(receipt))
    {
        return Err(invalid("复盘回执格式无效"));
    }
    let tx = write_transaction(conn)?;
    owned_header(&tx, owner, id)?;
    let current = part_for_submit(&tx, id, part)?;
    if let Some(saved) = current.result {
        return if &saved == result {
            Ok(())
        } else {
            Err(invalid("该篇判分结果已锁定"))
        };
    }
    if !current.submitting
        || (current.selection.provider == RemoteSuiteProvider::Jiufen)
            != result.receipt_id.is_some()
    {
        return Err(invalid("该篇提交状态或回执题源不匹配"));
    }
    tx.execute(
        "UPDATE remote_reading_suite_parts
         SET submitting = 0, receipt_id = ?3, correct_count = ?4, total_count = ?5, review_json = ?6
         WHERE suite_id = ?1 AND part = ?2",
        params![
            id,
            part,
            result.receipt_id,
            result.correct_count,
            result.total_count,
            json(&result.review)?
        ],
    )?;
    tx.execute(
        "UPDATE remote_reading_suites SET completed_at = ?2
         WHERE id = ?1 AND completed_at IS NULL AND NOT EXISTS (
             SELECT 1 FROM remote_reading_suite_parts WHERE suite_id = ?1 AND review_json IS NULL)",
        params![id, Utc::now().to_rfc3339()],
    )?;
    tx.commit()?;
    Ok(())
}
