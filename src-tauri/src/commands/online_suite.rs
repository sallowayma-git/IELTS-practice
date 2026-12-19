//! IELTS EVO reading suites assembled from individual local and Jiufen passages.

use crate::app::state::AppDb;
use crate::jiufen::{practice, service::Account};
use ielts_db::modes::remote_suite::{
    self as store, RemoteSuite, RemoteSuitePart, RemoteSuiteProvider, RemoteSuiteResult,
    RemoteSuiteSelection, RemoteSuiteSnapshot, RemoteSuiteSummary,
};
use ielts_db::{DbError, DbResult};
use ielts_domain::dto::PracticeAssetV2Payload;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

#[derive(Clone, Default)]
pub(crate) struct OnlineSuiteWork(Arc<Mutex<HashSet<(String, Job)>>>);

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Job {
    Load,
    Submit,
}

struct RunningJob {
    queue: OnlineSuiteWork,
    key: (String, Job),
}

impl Drop for RunningJob {
    fn drop(&mut self) {
        if let Ok(mut running) = self.queue.0.lock() {
            running.remove(&self.key);
        }
    }
}

impl OnlineSuiteWork {
    fn running(&self, id: &str, job: Job) -> bool {
        self.0.lock().is_ok_and(|queue| queue.contains(&(id.to_owned(), job)))
    }

    fn claim(&self, id: &str, job: Job) -> Option<RunningJob> {
        let key = (id.to_owned(), job);
        if !self.0.lock().ok()?.insert(key.clone()) {
            return None;
        }
        Some(RunningJob {
            queue: self.clone(),
            key,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnlineSelection {
    provider: String,
    asset_id: String,
    part: String,
    #[serde(default)]
    title: String,
}

fn part_number(part: &str) -> Result<u8, String> {
    match part {
        "P1" => Ok(1),
        "P2" => Ok(2),
        "P3" => Ok(3),
        _ => Err("请选择 P1、P2 或 P3".into()),
    }
}

fn db_result<T>(result: DbResult<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

fn summary_wire(summary: RemoteSuiteSummary) -> Value {
    json!({
        "id":summary.id, "status":summary.status, "titles":summary.titles,
        "createdAt":summary.created_at, "completedAt":summary.completed_at,
        "correct":summary.correct_count, "total":summary.total_count
    })
}

fn suite_wire(suite: RemoteSuite, loading: bool) -> Value {
    let first_missing = suite.parts.iter().find(|slot| slot.snapshot.is_none()).map(|slot| slot.selection.part);
    let slots: Vec<_> = suite.parts.into_iter().map(|slot| {
        let status = if slot.result.is_some() {
            "completed"
        } else if slot.submitting {
            "submitting"
        } else if slot.snapshot.is_some() {
            "ready"
        } else if first_missing != Some(slot.selection.part) {
            "waiting"
        } else if slot.load_error.is_some() {
            "failed"
        } else if loading {
            "loading"
        } else {
            "interrupted"
        };
        let mut wire = json!({
            "part":format!("P{}", slot.selection.part), "provider":slot.selection.provider, "assetId":slot.selection.unit_id,
            "status":status, "title":slot.selection.title, "durationMs":slot.duration_ms, "error":slot.load_error,
            "correct":slot.result.as_ref().map(|result| result.correct_count),
            "total":slot.result.as_ref().map(|result| result.total_count),
            "receiptId":slot.result.as_ref().and_then(|result| result.receipt_id.as_deref())
        });
        wire["answers"] = slot.answers;
        wire["review"] = slot.result.map_or(Value::Null, |result| result.review);
        if let Some(mut snapshot) = slot.snapshot {
            ielts_db::strip_answer_attributes(&mut snapshot.payload);
            if let Some(fields) = snapshot.payload.as_object_mut() {
                fields.remove("answerKey");
                fields.remove("reviewExplanations");
            }
            wire["payload"] = snapshot.payload;
        }
        wire
    }).collect();
    let mut summary = summary_wire(suite.summary);
    summary["slots"] = json!(slots);
    summary
}

fn local_passage(db: &AppDb, asset_id: &str, part: u8) -> Result<PracticeAssetV2Payload, String> {
    db_result(db.with_conn(|conn| {
        let loaded = ielts_db::load_practice_asset_payload(conn, asset_id)?;
        let part_name = format!("P{part}");
        let remote = loaded
            .asset
            .metadata
            .as_ref()
            .is_some_and(|meta| meta.get("remoteProvider").is_some());
        if remote
            || loaded.asset.pdf_only
            || loaded.asset.category.as_deref() != Some(part_name.as_str())
            || loaded.payload["idictation"]["subject"] == "reading"
            || ielts_db::load_answer_key(&loaded.payload).is_empty()
        {
            return Err(DbError::Validation(format!(
                "{asset_id} 不是可用于组卷的本地 {part_name} 题目"
            )));
        }
        Ok(loaded)
    }))
}

fn freeze(loaded: PracticeAssetV2Payload) -> RemoteSuiteSnapshot {
    RemoteSuiteSnapshot {
        asset_id: loaded.asset.id.clone(),
        fingerprint: loaded.asset.fingerprint.clone(),
        asset: Some(loaded.asset),
        payload: loaded.payload,
    }
}

async fn load_passages(
    app: AppHandle,
    owner: String,
    suite_id: String,
    selections: Vec<RemoteSuiteSelection>,
    _job: RunningJob,
) {
    let db = app.state::<AppDb>();
    let account = app.state::<Account>();
    for selection in selections {
        let loaded = if selection.provider == RemoteSuiteProvider::Local {
            local_passage(&db, &selection.unit_id, selection.part)
        } else {
            practice::fetch_suite_reading_unit(
                &account,
                &db,
                &owner,
                &selection.unit_id,
                selection.part,
            )
            .await
        };
        let result = loaded.and_then(|loaded| {
            db_result(db.with_conn(|conn| {
                store::save_snapshot(conn, &owner, &suite_id, selection.part, &freeze(loaded))
            }))
        });
        if let Err(error) = result {
            let _ = db.with_conn(|conn| {
                store::record_load_error(conn, &owner, &suite_id, selection.part, &error)
            });
            return;
        }
    }
}

fn start_loading(app: &AppHandle, owner: String, mut suite: RemoteSuite) -> Result<Value, String> {
    let suite_id = suite.summary.id.clone();
    let mut selections = Vec::new();
    for part in suite.parts.iter_mut().filter(|part| part.snapshot.is_none()) {
        part.load_error = None;
        selections.push(part.selection.clone());
    }
    if selections.is_empty() {
        return Ok(suite_wire(suite, false));
    }
    if let Some(job) = app.state::<OnlineSuiteWork>().claim(&suite_id, Job::Load) {
        db_result(app.state::<AppDb>().with_conn(|conn| store::reset_load_errors(conn, &owner, &suite_id)))?;
        tauri::async_runtime::spawn(load_passages(app.clone(), owner, suite_id, selections, job));
    }
    Ok(suite_wire(suite, true))
}

#[tauri::command]
pub(crate) async fn online_suite_create(
    app: AppHandle,
    selections: Vec<OnlineSelection>,
    idempotency_key: Option<String>,
) -> Result<Value, String> {
    let db = app.state::<AppDb>();
    let owner = practice::suite_owner_scope(&app.state::<Account>(), &db).await?;
    if selections.len() != 3 || !selections.iter().any(|slot| slot.provider == "jiufen") {
        return Err("请选择 P1、P2、P3，至少包含一篇九分学长阅读".into());
    }
    let mut selected = Vec::with_capacity(3);
    for slot in selections {
        let part = part_number(&slot.part)?;
        let (provider, title) = match slot.provider.as_str() {
            "local" => (
                RemoteSuiteProvider::Local,
                local_passage(&db, &slot.asset_id, part)?.asset.title,
            ),
            "jiufen" => (RemoteSuiteProvider::Jiufen, slot.title),
            _ => return Err("不支持该组卷题源".into()),
        };
        selected.push(RemoteSuiteSelection {
            provider,
            unit_id: slot.asset_id,
            part,
            title,
        });
    }
    let request = idempotency_key.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let suite = db_result(db.with_conn(|conn| store::create(conn, &owner, &selected, &request)))?;
    start_loading(&app, owner, suite)
}

#[tauri::command]
pub(crate) async fn online_suite_get(
    app: AppHandle,
    suite_id: String,
    progress_only: Option<bool>,
) -> Result<Value, String> {
    let db = app.state::<AppDb>();
    let owner = practice::suite_owner_scope(&app.state::<Account>(), &db).await?;
    let work = app.state::<OnlineSuiteWork>();
    // Sample the worker first. If it just finished, the following DB read will
    // see the terminal state, or the client will perform one more progress poll.
    let loading = work.running(&suite_id, Job::Load);
    if progress_only.unwrap_or(false) {
        let (ready, failed) = db_result(db.with_conn(|conn| store::load_progress(conn, &owner, &suite_id)))?;
        return Ok(json!({"readyCount":ready, "loading":loading && !failed && ready < 3}));
    }
    let suite = db_result(db.with_conn(|conn| {
        let mut suite = store::get(conn, &owner, &suite_id)?;
        if !work.running(&suite_id, Job::Submit) {
            // A previous process may have stopped between saving Jiufen's
            // rejection and releasing the host-side draft.
            for slot in suite.parts.iter_mut().filter(|part| part.submitting && part.result.is_none()) {
                let Some(snapshot) = &slot.snapshot else { continue };
                if slot.selection.provider == RemoteSuiteProvider::Jiufen
                    && practice::suite_rejected(conn, &slot.submission_id, &snapshot.asset_id)?
                {
                    store::release_unposted(conn, &owner, &suite_id, slot.selection.part)?;
                    slot.submitting = false;
                }
            }
        }
        Ok(suite)
    }))?;
    Ok(suite_wire(suite, loading))
}

#[tauri::command]
pub(crate) async fn online_suite_list(app: AppHandle) -> Result<Vec<Value>, String> {
    let db = app.state::<AppDb>();
    let Ok(owner) = practice::suite_owner_scope(&app.state::<Account>(), &db).await else {
        return Ok(vec![]);
    };
    let suites = db_result(db.with_conn(|conn| store::list(conn, &owner)))?;
    Ok(suites.into_iter().map(summary_wire).collect())
}

#[tauri::command]
pub(crate) async fn online_suite_retry(app: AppHandle, suite_id: String) -> Result<Value, String> {
    let db = app.state::<AppDb>();
    let owner = practice::suite_owner_scope(&app.state::<Account>(), &db).await?;
    let suite = db_result(db.with_conn(|conn| store::get(conn, &owner, &suite_id)))?;
    start_loading(&app, owner, suite)
}

#[tauri::command]
pub(crate) async fn online_suite_save(
    app: AppHandle,
    suite_id: String,
    part: String,
    answers: Option<Value>,
    duration_ms: Option<u64>,
) -> Result<(), String> {
    let part = part_number(&part)?;
    let db = app.state::<AppDb>();
    let owner = practice::suite_owner_scope(&app.state::<Account>(), &db).await?;
    db_result(db.with_conn(|conn| {
        store::save_draft(
            conn,
            &owner,
            &suite_id,
            part,
            answers.as_ref(),
            duration_ms.unwrap_or_default(),
        )
    }))
}

fn score_field(result: &Value, key: &str) -> Result<u32, String> {
    let number = result["score"][key].as_f64().ok_or("回执缺少有效分数")?;
    if number.fract() != 0.0 || !(0.0..=u32::MAX as f64).contains(&number) {
        return Err("回执分数不是有效的整题计数".into());
    }
    Ok(number as u32)
}

fn score_local(payload: &Value, answers: &Map<String, Value>) -> Value {
    let key = ielts_db::load_answer_key(payload);
    let controls = ielts_db::load_controls(payload);
    let kinds = ielts_db::load_kinds(payload);
    let answers = answers
        .iter()
        .map(|(id, answer)| (ielts_db::normalize_question_id(id), answer.clone()))
        .collect();
    let (score, comparisons) = ielts_db::score_attempt(&key, &answers, &controls, &kinds);
    json!({"score":score, "comparisons":comparisons, "review":{
        "answerKey":key, "reviewExplanations":payload["reviewExplanations"]
    }})
}

async fn submit_passage(
    db: &AppDb,
    account: &Account,
    slot: RemoteSuitePart,
) -> Result<RemoteSuiteResult, practice::SubmitFailure> {
    let snapshot = slot.snapshot.ok_or("题面还未加载完成")?;
    let answers = slot
        .answers
        .as_object()
        .cloned()
        .ok_or("答题记录格式无效")?;
    let result = if slot.selection.provider == RemoteSuiteProvider::Local {
        score_local(&snapshot.payload, &answers)
    } else {
        let loaded = PracticeAssetV2Payload {
            asset: snapshot.asset.ok_or("题面缺少来源信息")?,
            payload: snapshot.payload,
        };
        practice::submit_suite_reading_passage(
            account,
            db,
            &loaded,
            &slot.submission_id,
            answers,
            vec![],
            Some(slot.duration_ms),
        )
        .await?
    };
    Ok(RemoteSuiteResult {
        receipt_id: result["receiptId"].as_str().map(str::to_owned),
        correct_count: score_field(&result, "correct")?,
        total_count: score_field(&result, "total")?,
        review: json!({
            "answerKey":result["review"]["answerKey"],
            "reviewExplanations":result["review"]["reviewExplanations"],
            "studyMaterial":result["studyMaterial"],
            "analysesComplete":result["analysesComplete"],
            "rows":result["comparisons"]
        }),
    })
}

#[tauri::command]
pub(crate) async fn online_suite_submit(
    app: AppHandle,
    suite_id: String,
    part: Option<String>,
    answers: Option<Value>,
    duration_ms: Option<u64>,
) -> Result<Value, String> {
    let part = part.as_deref().map(part_number).transpose()?;
    let db = app.state::<AppDb>();
    let account = app.state::<Account>();
    let owner = practice::suite_owner_scope(&account, &db).await?;
    let _job = app
        .state::<OnlineSuiteWork>()
        .claim(&suite_id, Job::Submit)
        .ok_or("这套题正在交卷，请稍候")?;
    let suite = db_result(db.with_conn(|conn| store::get(conn, &owner, &suite_id)))?;
    let pending: Vec<_> = suite
        .parts
        .into_iter()
        .filter(|slot| part.is_none_or(|part| slot.selection.part == part) && slot.result.is_none())
        .collect();
    if pending.iter().any(|slot| slot.snapshot.is_none()) {
        return Err("请等所选题面加载完成后交卷".into());
    }
    for slot in pending {
        let part_number = slot.selection.part;
        let blank = json!({});
        let draft = if slot.answers.is_object() {
            &slot.answers
        } else {
            &blank
        };
        let sent = if part.is_some() {
            answers.as_ref().unwrap_or(draft)
        } else {
            draft
        };
        let time = if part.is_some() {
            duration_ms.unwrap_or(slot.duration_ms)
        } else {
            slot.duration_ms
        };
        let frozen = db_result(db.with_conn(|conn| {
            store::begin_submit(conn, &owner, &suite_id, part_number, sent, time)
        }))?;
        let result = match submit_passage(&db, &account, frozen).await {
            Err(error @ (practice::SubmitFailure::RejectedBeforeWrite | practice::SubmitFailure::ChangedSource)) => {
                db_result(db.with_conn(|conn| store::release_unposted(conn, &owner, &suite_id, part_number)))?;
                return Err(error.message());
            }
            result => result.map_err(practice::SubmitFailure::message)?,
        };
        db_result(db.with_conn(|conn| {
            store::finish_submit(conn, &owner, &suite_id, part_number, &result)
        }))?;
    }
    let loading = app.state::<OnlineSuiteWork>().running(&suite_id, Job::Load);
    let suite = db_result(db.with_conn(|conn| store::get(conn, &owner, &suite_id)))?;
    Ok(suite_wire(suite, loading))
}

#[tauri::command]
pub(crate) async fn online_suite_restart(
    app: AppHandle,
    suite_id: String,
    idempotency_key: Option<String>,
) -> Result<Value, String> {
    let db = app.state::<AppDb>();
    let owner = practice::suite_owner_scope(&app.state::<Account>(), &db).await?;
    let request = idempotency_key.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let suite = db_result(db.with_conn(|conn| store::restart(conn, &owner, &suite_id, &request)))?;
    Ok(suite_wire(suite, false))
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/online_suite_commands.rs"]
mod tests;
