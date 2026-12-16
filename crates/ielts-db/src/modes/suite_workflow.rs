//! Versioned composition and whole-paper workflow. Asset/question identities
//! remain unchanged; display numbers and elapsed time belong to this session.
use std::collections::{BTreeMap, HashSet};

use ielts_domain::domain::{SuiteFlowMode, SuiteStatus};
use ielts_domain::Activity;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::suite::*;
use super::timer::{TimerMode, TimerState};
use crate::reading::assets::{
    get_practice_asset, load_answer_key, load_controls, load_practice_asset_payload,
};
use crate::reading::attempt::{get_open_reading_draft_for_scope, ReadingQuestionProgress};
use crate::reading::scoring::question_weight;
use crate::sqlite::{DbError, DbResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuiteWorkflow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_suite_id: Option<String>,
    pub version: u32,
    pub selection_mode: String,
    pub source_scope: String,
    pub elapsed_ms: u64,
    pub passages: Vec<SuitePassageProgress>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SuitePassageProgress {
    pub asset_id: String,
    pub fingerprint: String,
    pub title: String,
    pub category: String,
    pub source_kind: String,
    pub question_count: u32,
    pub display_map: BTreeMap<String, String>,
    pub duration_ms: u64,
    #[serde(default)]
    pub answered_count: u32,
    #[serde(default)]
    pub position: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareSuiteCommand {
    #[serde(default = "all")]
    pub frequency_scope: String,
    #[serde(default = "all")]
    pub source_scope: String,
    #[serde(default)]
    pub seed: Option<String>,
    #[serde(default)]
    pub sequence: Vec<SuiteAssetSeed>,
}
fn all() -> String {
    "all".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedSuite {
    pub sequence: Vec<SuiteAssetSeed>,
    pub passages: Vec<SuitePassageProgress>,
    pub repeated_categories: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartSuiteCommand {
    #[serde(flatten)]
    pub create: CreateSuiteCommand,
    pub selection_mode: String,
    #[serde(default = "all")]
    pub source_scope: String,
    pub fingerprints: BTreeMap<String, String>,
}

pub fn prepare_suite(conn: &Connection, cmd: &PrepareSuiteCommand) -> DbResult<PreparedSuite> {
    let scope = match cmd.frequency_scope.as_str() {
        "high" => FrequencyScope::High,
        "high_medium" => FrequencyScope::HighMedium,
        "all" => FrequencyScope::All,
        _ => return Err(DbError::Validation("不支持的频率范围".into())),
    };
    if !matches!(cmd.source_scope.as_str(), "all" | "builtin" | "imported") {
        return Err(DbError::Validation("不支持的本地题源".into()));
    }
    let mut assets = list_answerable_reading_assets(conn)?;
    assets.retain(|asset| {
        let Ok(source) = get_practice_asset(conn, &asset.id) else {
            return false;
        };
        let kind = serde_json::to_value(source.source_kind).unwrap_or(Value::Null);
        source
            .metadata
            .as_ref()
            .and_then(|meta| meta.get("remoteProvider"))
            .is_none()
            && (cmd.source_scope == "all" || kind.as_str() == Some(&cmd.source_scope))
            && matches!(asset.category.as_deref(), Some("P1" | "P2" | "P3"))
    });
    let mut repeated_categories = Vec::new();
    let sequence = if cmd.sequence.is_empty() {
        let mut query = conn.prepare("SELECT DISTINCT asset_id FROM attempts WHERE activity='reading' AND mode!='memorize' AND status='completed' AND asset_id IS NOT NULL")?;
        let mut completed: HashSet<String> = query
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        completed.extend(crate::practice_library::manually_done_asset_ids(conn, Activity::Reading)?);
        let mut preferred = Vec::new();
        for category in ["P1", "P2", "P3"] {
            let pool: Vec<_> = assets
                .iter()
                .filter(|asset| {
                    asset.category.as_deref() == Some(category) && frequency_matches(scope, asset)
                })
                .cloned()
                .collect();
            if pool.is_empty() {
                return Err(DbError::Validation(format!(
                    "当前题源和频率范围缺少可用的 {category}"
                )));
            }
            let fresh: Vec<_> = pool
                .iter()
                .filter(|asset| !completed.contains(&asset.id))
                .cloned()
                .collect();
            if fresh.is_empty() {
                repeated_categories.push(category.to_string());
                preferred.extend(pool);
            } else {
                preferred.extend(fresh);
            }
        }
        let seed = cmd
            .seed
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        pick_suite_sequence(&preferred, scope, Some(&seed))?
    } else {
        let sequence = validate_suite_sequence(conn, &cmd.sequence)?;
        if sequence.iter().any(|entry| {
            !assets
                .iter()
                .any(|asset| asset.id == entry.asset_id && frequency_matches(scope, asset))
        }) {
            return Err(DbError::Validation(
                "所选题目已不在当前可用范围，请重新选择".into(),
            ));
        }
        sequence
    };
    let mut offset = 0;
    let passages = sequence
        .iter()
        .map(|entry| passage_manifest(conn, entry, &mut offset))
        .collect::<DbResult<_>>()?;
    Ok(PreparedSuite {
        sequence,
        passages,
        repeated_categories,
    })
}

fn passage_manifest(
    conn: &Connection,
    entry: &SuiteAssetSeed,
    offset: &mut u32,
) -> DbResult<SuitePassageProgress> {
    let loaded = load_practice_asset_payload(conn, &entry.asset_id)?;
    let key = load_answer_key(&loaded.payload);
    let controls = load_controls(&loaded.payload);
    let mut order: Vec<String> = loaded.payload["questionOrder"]
        .as_array()
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    if order.is_empty() {
        order = key.keys().cloned().collect();
        order.sort_by_key(|id| {
            id.trim_start_matches('q')
                .parse::<u32>()
                .unwrap_or(u32::MAX)
        });
    }
    if order.len() != key.len()
        || order.iter().collect::<HashSet<_>>().len() != key.len()
        || order.iter().any(|id| !key.contains_key(id))
    {
        return Err(DbError::Validation(format!(
            "题号和答案不完整：{}",
            entry.asset_id
        )));
    }
    let start = *offset;
    let mut display_map = BTreeMap::new();
    for id in order {
        let weight = question_weight(&key[&id], controls.get(&id).and_then(Value::as_str)) as u32;
        let first = *offset + 1;
        *offset += weight;
        display_map.insert(
            id,
            if weight == 1 {
                first.to_string()
            } else {
                format!("{first}–{offset}")
            },
        );
    }
    Ok(SuitePassageProgress {
        asset_id: entry.asset_id.clone(),
        fingerprint: loaded.asset.fingerprint,
        title: loaded.asset.title,
        category: entry.category.clone().unwrap_or_default(),
        source_kind: serde_json::to_value(loaded.asset.source_kind)
            .unwrap_or_default()
            .as_str()
            .unwrap_or("imported")
            .into(),
        question_count: *offset - start,
        display_map,
        duration_ms: 0,
        answered_count: 0,
        position: Value::Null,
    })
}

pub fn start_suite(conn: &Connection, cmd: &StartSuiteCommand) -> DbResult<ReadingSuiteSession> {
    let tx = conn.unchecked_transaction()?;
    let session = start_suite_in_transaction(&tx, cmd)?;
    tx.commit()?;
    Ok(session)
}

pub(crate) fn start_suite_in_transaction(
    conn: &Connection,
    cmd: &StartSuiteCommand,
) -> DbResult<ReadingSuiteSession> {
    if !matches!(cmd.selection_mode.as_str(), "random" | "custom")
        || !matches!(
            cmd.create.flow_mode.as_deref(),
            Some("simulation" | "classic" | "stationary")
        )
    {
        return Err(DbError::Validation("请选择组卷方式和练习模式".into()));
    }
    let tx = conn;
    // A stable creation key is also the recovery receipt after a lost response.
    let key = cmd
        .create
        .idempotency_key
        .as_deref()
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| DbError::Validation("创建标识不能为空".into()))?;
    let replay: Option<String> = tx.query_row("SELECT entity_id FROM mode_idempotency WHERE scope='suite.create' AND idempotency_key=?1", [key], |r| r.get(0)).optional()?;
    if let Some(id) = replay {
        return load_suite(&tx, &id);
    }
    if cmd.create.sequence.len() != 3 {
        return Err(DbError::Validation("请先确认三篇题目".into()));
    }
    let prepared = prepare_suite(
        &tx,
        &PrepareSuiteCommand {
            frequency_scope: cmd.create.frequency_scope.clone().unwrap_or_else(all),
            source_scope: cmd.source_scope.clone(),
            seed: None,
            sequence: cmd.create.sequence.clone(),
        },
    )?;
    if prepared
        .passages
        .iter()
        .any(|p| cmd.fingerprints.get(&p.asset_id) != Some(&p.fingerprint))
    {
        return Err(DbError::Validation(
            "题目版本已变化，请重新确认组卷预览".into(),
        ));
    }
    let mut session = create_suite_in_transaction(tx, &cmd.create)?;
    session.workflow = Some(SuiteWorkflow {
        parent_suite_id: None,
        version: 2,
        selection_mode: cmd.selection_mode.clone(),
        source_scope: cmd.source_scope.clone(),
        elapsed_ms: 0,
        passages: prepared.passages,
    });
    session.timer = TimerState::new_suite(chrono::Utc::now().timestamp_millis());
    if session.flow_mode == SuiteFlowMode::Simulation {
        session.timer.mode = TimerMode::Countdown;
        session.timer.limit_seconds = Some(3600);
    }
    persist_suite(&tx, &session)?;
    Ok(session)
}

use rusqlite::OptionalExtension;

/// Charge only the delta since the last durable checkpoint to the passage being
/// left. It is never correct to add the suite's accumulated time three times.
pub(crate) fn checkpoint(
    session: &mut ReadingSuiteSession,
    snapshot: Option<&TimerState>,
    passage_index: usize,
) -> DbResult<()> {
    let Some(workflow) = session.workflow.as_mut() else {
        session.timer = session.timer.merge_snapshot(snapshot);
        return Ok(());
    };
    if session.flow_mode == SuiteFlowMode::Stationary
        && passage_index as u32 != session.current_index
    {
        return Err(DbError::Validation("请先完成当前篇".into()));
    }
    if let Some(snapshot) = snapshot {
        if snapshot.mode != session.timer.mode
            || snapshot.limit_seconds != session.timer.limit_seconds
        {
            return Err(DbError::Validation("练习中的计时策略不能改变".into()));
        }
        let timer = session.timer.merge_snapshot(Some(snapshot));
        let elapsed = timer.elapsed_ms(chrono::Utc::now().timestamp_millis());
        let delta = elapsed.saturating_sub(workflow.elapsed_ms);
        workflow.passages[passage_index].duration_ms += delta;
        workflow.elapsed_ms += delta;
        session.timer = timer;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SuiteProgressCommand {
    pub suite_id: String,
    pub asset_id: String,
    pub timer_snapshot: TimerState,
    #[serde(default)]
    pub next_index: Option<u32>,
    #[serde(default)]
    pub position: Value,
}

pub fn save_suite_progress(
    conn: &Connection,
    cmd: &SuiteProgressCommand,
) -> DbResult<ReadingSuiteSession> {
    let tx = conn.unchecked_transaction()?;
    let mut session = load_suite(&tx, &cmd.suite_id)?;
    if session.status != SuiteStatus::Active {
        return Ok(session);
    }
    let index = session
        .sequence
        .iter()
        .position(|p| p.asset_id == cmd.asset_id)
        .ok_or_else(|| DbError::Validation("题目不属于套题".into()))?;
    if session.sequence[index].status != PassageStatus::Submitted {
        checkpoint(&mut session, Some(&cmd.timer_snapshot), index)?;
    }
    if let Some(workflow) = session.workflow.as_mut() {
        workflow.passages[index].position = cmd.position.clone();
    }
    if let Some(next) = cmd.next_index {
        if next as usize >= session.sequence.len()
            || (session.flow_mode == SuiteFlowMode::Stationary && next != session.current_index)
        {
            return Err(DbError::Validation("当前模式不能跳到该篇".into()));
        }
        session.current_index = next;
    }
    session.updated_at = chrono::Utc::now().to_rfc3339();
    persist_suite_row(&tx, &session)?;
    tx.commit()?;
    Ok(session)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitSuiteCommand {
    pub suite_id: String,
    pub idempotency_key: String,
}

pub fn submit_suite_all(
    conn: &Connection,
    cmd: &SubmitSuiteCommand,
) -> DbResult<ReadingSuiteSession> {
    if cmd.idempotency_key.trim().is_empty() {
        return Err(DbError::Validation("提交标识不能为空".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let mut session = load_suite(&tx, &cmd.suite_id)?;
    if session.status == SuiteStatus::Completed {
        return Ok(session);
    }
    if session.workflow.is_none()
        || session.flow_mode != SuiteFlowMode::Simulation
        || session.status != SuiteStatus::Active
    {
        return Err(DbError::Validation(
            "只有进行中的模拟套题可以整套交卷".into(),
        ));
    }
    for entry in session.sequence.clone() {
        let manifest = &session.workflow.as_ref().unwrap().passages[entry.index as usize];
        let draft = get_open_reading_draft_for_scope(&tx, &entry.asset_id, Some(&cmd.suite_id))?;
        let answers = draft
            .as_ref()
            .map(|d| {
                d.answers
                    .iter()
                    .map(|a| (a.question_id.clone(), a.answer.clone()))
                    .collect::<serde_json::Map<_, _>>()
            })
            .unwrap_or_default();
        let marked_questions = draft
            .as_ref()
            .map(|d| {
                d.answers
                    .iter()
                    .filter(|a| a.marked)
                    .map(|a| a.question_id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let question_timeline = draft
            .as_ref()
            .map(|d| {
                d.answers
                    .iter()
                    .map(|a| ReadingQuestionProgress {
                        question_id: a.question_id.clone(),
                        change_count: a.change_count,
                        visit_count: a.visit_count,
                        elapsed_ms: a.elapsed_ms,
                        answered_at: a.answered_at.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let result = submit_suite_passage_in_transaction(
            &tx,
            &SubmitSuitePassageCommand {
                suite_id: cmd.suite_id.clone(),
                asset_id: entry.asset_id,
                asset_revision: None,
                asset_fingerprint: Some(manifest.fingerprint.clone()),
                answers: Value::Object(answers),
                marked_questions,
                question_timeline,
                duration_ms: Some(manifest.duration_ms),
                title_snapshot: Some(entry.title),
                timer_snapshot: None,
                idempotency_key: format!("{}:p{}", cmd.idempotency_key, entry.index),
            },
            true,
            None,
        )?;
        session = result.suite_session;
    }
    tx.commit()?;
    Ok(session)
}

pub fn list_active_suites(conn: &Connection) -> DbResult<Vec<ReadingSuiteSession>> {
    let mut stmt = conn
        .prepare("SELECT id FROM reading_suites WHERE status='active' ORDER BY updated_at DESC")?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.iter().map(|id| load_suite(conn, id)).collect()
}
