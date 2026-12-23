//! Versioned composition and whole-paper workflow. Asset/question identities
//! remain unchanged; display numbers and elapsed time belong to this session.
use std::collections::{BTreeMap, HashSet};

use ielts_domain::domain::{SuiteFlowMode, SuiteStatus};
use ielts_domain::dto::PracticeAssetV2Payload;
use ielts_domain::Activity;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::suite::*;
use super::timer::{TimerMode, TimerState};
use crate::listening::assets::load_listening_payload;
use crate::listening::attempt::{get_open_listening_draft_for_scope, match_control};
use crate::listening::question_kinds::load_kinds;
use crate::reading::assets::{
    get_practice_asset, load_answer_key, load_controls, load_practice_asset_payload,
};
use crate::reading::attempt::{get_open_reading_draft_for_scope, is_jiufen_asset, Revisions};
use crate::reading::scoring::{normalize_question_id, question_weight};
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
    prepare_suite_with_progress(conn, cmd, None, &[])
}

/// The library may also know that a verified copy of a local paper was done online.
pub fn prepare_suite_with_progress(
    conn: &Connection,
    cmd: &PrepareSuiteCommand,
    owner: Option<&str>,
    completed_copies: &[String],
) -> DbResult<PreparedSuite> {
    let scope = match cmd.frequency_scope.as_str() {
        "high" => FrequencyScope::High,
        "high_medium" => FrequencyScope::HighMedium,
        "all" => FrequencyScope::All,
        _ => return Err(DbError::Validation("不支持的频率范围".into())),
    };
    if !matches!(cmd.source_scope.as_str(), "all" | "builtin" | "imported") {
        return Err(DbError::Validation("不支持的本地题源".into()));
    }
    let mut repeated_categories = Vec::new();
    let sequence = if cmd.sequence.is_empty() {
        // Random composition draws from the local reading library only.
        let mut assets = list_answerable_reading_assets(conn)?;
        assets.retain(|asset| {
            let Ok(source) = get_practice_asset(conn, &asset.id) else {
                return false;
            };
            source
                .metadata
                .as_ref()
                .and_then(|meta| meta.get("remoteProvider"))
                .is_none()
                && source_in_scope(&source.source_kind, &cmd.source_scope)
                && matches!(asset.category.as_deref(), Some("P1" | "P2" | "P3"))
        });
        let mut completed = crate::practice_library::done_assets(conn, Activity::Reading, owner)?;
        completed.extend(completed_copies.iter().cloned());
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
        let (_, sequence) = validate_suite_sequence(conn, &cmd.sequence)?;
        for entry in &sequence {
            let asset = get_practice_asset(conn, &entry.asset_id)?;
            // A custom paper must be labelled exactly: no blank, no "P1 / P2".
            if asset.category != entry.category {
                return Err(DbError::Validation(format!(
                    "{} 的分类不是 {}",
                    asset.title,
                    entry.category.as_deref().unwrap_or_default()
                )));
            }
            let tier = frequency_tier(
                asset.frequency.as_deref(),
                asset.difficulty.as_deref(),
                &asset.title,
                &asset.id,
            );
            if !source_in_scope(&asset.source_kind, &cmd.source_scope) || !tier_in_scope(scope, tier) {
                return Err(DbError::Validation(
                    "所选题目已不在当前可用范围，请重新选择".into(),
                ));
            }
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

fn source_in_scope(kind: &ielts_domain::domain::AssetSourceKind, scope: &str) -> bool {
    scope == "all" || serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(|k| k == scope)) == Some(true)
}

/// The paper behind a suite part, whichever subject it is.
pub(super) fn load_suite_payload(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    if get_practice_asset(conn, asset_id)?.activity == Activity::Listening {
        load_listening_payload(conn, asset_id)
    } else {
        load_practice_asset_payload(conn, asset_id)
    }
}

fn passage_manifest(
    conn: &Connection,
    entry: &SuiteAssetSeed,
    offset: &mut u32,
) -> DbResult<SuitePassageProgress> {
    let loaded = load_suite_payload(conn, &entry.asset_id)?;
    let listening = loaded.asset.activity == Activity::Listening;
    let key = load_answer_key(&loaded.payload);
    // Weights follow the subject's local scorer, so numbering matches the score.
    let controls: serde_json::Map<String, Value> = if listening {
        load_kinds(&loaded.payload)
            .into_iter()
            .filter_map(|(id, kind)| {
                let control = match_control(kind.as_str()?)?;
                Some((id, Value::from(control)))
            })
            .collect()
    } else {
        load_controls(&loaded.payload)
    };
    let mut order: Vec<String> = loaded.payload["questionOrder"]
        .as_array()
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(|id| if listening { normalize_question_id(id) } else { id.to_string() })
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
    let unique = order.iter().collect::<HashSet<_>>().len() == order.len();
    // A source-graded paper ships without its key: one mark per listed question.
    let source_graded = key.is_empty() && is_jiufen_asset(&loaded.asset);
    let complete = if source_graded {
        !order.is_empty()
    } else {
        !key.is_empty() && order.len() == key.len() && order.iter().all(|id| key.contains_key(id))
    };
    if !unique || !complete {
        return Err(DbError::Validation(format!(
            "题号和答案不完整：{}",
            entry.asset_id
        )));
    }
    let start = *offset;
    let display_map = suite_display_map(order, &key, &controls, offset);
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

/// Number both new papers and saved snapshots by scored positions. A checkbox
/// group can have just one source label but take several consecutive marks.
pub fn suite_display_map(
    order: impl IntoIterator<Item = String>,
    key: &serde_json::Map<String, Value>,
    controls: &serde_json::Map<String, Value>,
    offset: &mut u32,
) -> BTreeMap<String, String> {
    let mut display_map = BTreeMap::new();
    for id in order {
        let normalized = normalize_question_id(&id);
        let weight = key.get(&normalized).map_or(1, |answer| {
            question_weight(answer, controls.get(&normalized).and_then(Value::as_str)) as u32
        });
        let first = *offset + 1;
        *offset += weight;
        let label = if weight == 1 { first.to_string() } else { format!("{first}–{offset}") };
        display_map.insert(id, label);
    }
    display_map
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
    // An empty sequence would be picked at random, which nobody has previewed.
    if cmd.create.sequence.is_empty() {
        return Err(DbError::Validation("请先确认整套题目".into()));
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
        session.timer.limit_seconds = Some(if session.subject() == Activity::Listening {
            LISTENING_SIMULATION_SECONDS
        } else {
            READING_SIMULATION_SECONDS
        });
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
    save_suite_progress_at(conn, cmd, None)
}

pub fn save_suite_progress_at(
    conn: &Connection,
    cmd: &SuiteProgressCommand,
    expected_updated_at: Option<&str>,
) -> DbResult<ReadingSuiteSession> {
    let tx = conn.unchecked_transaction()?;
    let mut session = load_suite_at(&tx, &cmd.suite_id, expected_updated_at)?;
    if session.status != SuiteStatus::Active {
        return Ok(session);
    }
    let index = session
        .sequence
        .iter()
        .position(|p| p.asset_id == cmd.asset_id)
        .ok_or_else(|| DbError::Validation("题目不属于套题".into()))?;
    let frozen = session.answers_frozen(&cmd.asset_id);
    if !frozen && session.sequence[index].status != PassageStatus::Submitted {
        checkpoint(&mut session, Some(&cmd.timer_snapshot), index)?;
    }
    if let Some(previous) = session.workflow.as_ref().filter(|_| !frozen).map(|w| w.passages[index].position.clone()) {
        let position = passage_position(&session, &previous, &cmd.position)?;
        if let Some(workflow) = session.workflow.as_mut() {
            workflow.passages[index].position = position;
        }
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
        session = submit_suite_part_from_draft(
            &tx,
            &cmd.suite_id,
            entry.index as usize,
            &format!("{}:p{}", cmd.idempotency_key, entry.index),
            None,
        )?;
    }
    tx.commit()?;
    Ok(session)
}

/// Check local resources before a mixed simulation makes any irreversible request.
/// Booking rechecks them in its transaction, without holding a lock over the network.
pub fn preflight_local_suite_part(
    conn: &Connection,
    session: &ReadingSuiteSession,
    index: usize,
) -> DbResult<()> {
    let part = suite_submission_from_draft(conn, session, index, "preflight")?;
    let fingerprint = part.asset_fingerprint.as_deref();
    if session.subject() == Activity::Listening {
        crate::listening::attempt::load_listening_for_scoring(conn, &part.asset_id, part.asset_revision, fingerprint)?;
    } else {
        crate::reading::attempt::load_reading_for_scoring(conn, &part.asset_id, part.asset_revision, fingerprint)?;
    }
    Ok(())
}

/// Grade one part on this machine from its saved suite draft.
///
/// For a suite that mixes in source-graded papers. In simulation the caller
/// books every part in one transaction of its own, so no score shows before the
/// whole paper is in; `submit_suite_passage` still refuses a lone part.
/// `revisions` are the session's first answers, which no draft keeps.
pub fn submit_suite_part_from_draft(
    conn: &Connection,
    suite_id: &str,
    index: usize,
    idempotency_key: &str,
    revisions: Option<&Revisions>,
) -> DbResult<ReadingSuiteSession> {
    if conn.is_autocommit() {
        let tx = conn.unchecked_transaction()?;
        let session = submit_suite_part_from_draft(&tx, suite_id, index, idempotency_key, revisions)?;
        tx.commit()?;
        return Ok(session);
    }
    let session = load_suite(conn, suite_id)?;
    let cmd = suite_submission_from_draft(conn, &session, index, idempotency_key)?;
    let result = submit_suite_passage_in_transaction(
        conn, &cmd, session.workflow.is_some() && session.flow_mode == SuiteFlowMode::Simulation, revisions,
    )?;
    Ok(result.suite_session)
}

/// Both local and source grading use the same answers, flags, time and final
/// text-edit accounting. An unopened passage contributes an empty answer map.
pub fn suite_submission_from_draft(
    conn: &Connection,
    session: &ReadingSuiteSession,
    index: usize,
    idempotency_key: &str,
) -> DbResult<SubmitSuitePassageCommand> {
    let suite_id = session.session_id.as_str();
    let Some(entry) = session.sequence.get(index) else {
        return Err(DbError::Validation("题目不属于套题".into()));
    };
    let draft = if session.subject() == Activity::Listening {
        get_open_listening_draft_for_scope(conn, &entry.asset_id, Some(suite_id))?
    } else {
        get_open_reading_draft_for_scope(conn, &entry.asset_id, Some(suite_id))?
    };
    if draft.as_ref().is_some_and(|d| d.id != suite_attempt_id(session.subject(), suite_id, index)) {
        return Err(DbError::Conflict("套题草稿与当前作答不匹配".into()));
    }
    let (asset_fingerprint, duration_ms) = match &session.workflow {
        Some(workflow) => {
            let passage = workflow.passages.get(index)
                .ok_or_else(|| DbError::Validation("缺少套题题面记录".into()))?;
            (Some(passage.fingerprint.clone()), passage.duration_ms)
        }
        None => {
            // Early local sets only saved the overall clock. Require a real
            // checkpoint for this part before grading, even for a blank answer.
            let saved = draft.as_ref().ok_or_else(|| DbError::Conflict("请先保存本篇作答".into()))?;
            let fingerprint = conn.query_row(
                "SELECT submitted_asset_fingerprint FROM attempts WHERE id = ?1",
                [&saved.id], |row| row.get::<_, Option<String>>(0),
            )?;
            (fingerprint, passage_time_since_last_submission(conn, session)?)
        }
    };
    let question_timeline = draft
        .as_ref()
        .map(|draft| crate::attempts::timeline::for_submission(conn, draft))
        .transpose()?
        .unwrap_or_default();
    let mut answers = serde_json::Map::new();
    let mut marked_questions = Vec::new();
    for answer in draft.into_iter().flat_map(|d| d.answers) {
        if answer.marked {
            marked_questions.push(answer.question_id.clone());
        }
        answers.insert(answer.question_id, answer.answer);
    }
    Ok(SubmitSuitePassageCommand {
        suite_id: suite_id.into(),
        asset_id: entry.asset_id.clone(),
        asset_revision: None,
        asset_fingerprint,
        answers: Value::Object(answers),
        marked_questions,
        question_timeline,
        duration_ms: Some(duration_ms),
        title_snapshot: Some(entry.title.clone()),
        timer_snapshot: None,
        idempotency_key: idempotency_key.into(),
    })
}

// Before per-passage clocks, each attempt could contain the cumulative time.
// The previous receipt holds the actual paused clock, including milliseconds.
fn passage_time_since_last_submission(
    conn: &Connection,
    session: &ReadingSuiteSession,
) -> DbResult<u64> {
    let elapsed = |timer: &TimerState| {
        timer.elapsed_ms(timer.paused_at_ms.unwrap_or_else(|| chrono::Utc::now().timestamp_millis()))
    };
    let previous: Option<String> = conn.query_row(
        "SELECT (SELECT json_extract(response_json, '$.suiteV1.timer')
                 FROM mode_idempotency WHERE scope = 'suite.submit' AND entity_id = ?1
                 ORDER BY created_at DESC LIMIT 1)",
        [&session.session_id], |row| row.get(0),
    )?;
    let baseline = previous.as_deref()
        .and_then(|json| serde_json::from_str::<TimerState>(json).ok())
        .filter(|timer| !timer.running)
        .map(|timer| elapsed(&timer))
        .unwrap_or_else(|| session.sequence.iter()
            .filter_map(|entry| entry.score_info.as_ref()?.get("duration")?.as_u64())
            .max().unwrap_or(0).saturating_mul(1000));
    Ok(elapsed(&session.timer).saturating_sub(baseline))
}

pub fn list_active_suites(conn: &Connection) -> DbResult<Vec<ReadingSuiteSession>> {
    let mut stmt = conn
        .prepare("SELECT id FROM reading_suites WHERE status='active' ORDER BY updated_at DESC")?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.iter().map(|id| load_suite(conn, id)).collect()
}
