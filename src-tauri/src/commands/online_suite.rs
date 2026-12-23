//! Compatibility store for issued online reading suites. Only missing snapshots and outstanding
//! receipts may be fetched. The shared reader handles navigation, timing and drafts.

use crate::app::state::AppDb;
use crate::jiufen::{practice, service::Account};
use ielts_db::modes::remote_suite::{
    self as store, RemoteSuite, RemoteSuitePart, RemoteSuiteProvider, RemoteSuiteResult,
    RemoteSuiteSelection, RemoteSuiteSnapshot, RemoteSuiteSummary,
};
use ielts_db::{DbError, DbResult};
use ielts_domain::dto::PracticeAssetV2Payload;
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

fn suite_wire(suite: RemoteSuite, revision: String) -> Value {
    let first_missing = suite.parts.iter().find(|slot| slot.snapshot.is_none()).map(|slot| slot.selection.part);
    let mut offset = 0;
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
            let order = snapshot.payload["questionOrder"].as_array().into_iter().flatten()
                .filter_map(Value::as_str).map(str::to_owned);
            wire["displayMap"] = json!(ielts_db::suite_display_map(
                order, &ielts_db::load_answer_key(&snapshot.payload),
                &ielts_db::load_controls(&snapshot.payload), &mut offset,
            ));
            ielts_db::strip_answer_attributes(&mut snapshot.payload);
            if let Some(fields) = snapshot.payload.as_object_mut() {
                if wire["review"].is_null() {
                    fields.remove("studyMaterial");
                }
                fields.remove("answerKey");
                fields.remove("reviewExplanations");
            }
            wire["fingerprint"] = Value::String(snapshot.fingerprint);
            wire["payload"] = snapshot.payload;
        }
        wire
    }).collect();
    let mut summary = summary_wire(suite.summary);
    summary["updatedAt"] = Value::String(revision);
    summary["slots"] = Value::Array(slots);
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

fn read_suite(
    db: &AppDb,
    owner: &str,
    id: &str,
    work: &OnlineSuiteWork,
    finished: Option<RunningJob>,
) -> Result<(RemoteSuite, String), String> {
    db_result(db.with_conn(|conn| {
        // Allow edits again only under the same database lock as the reply.
        drop(finished);
        let mut suite = store::get(conn, owner, id)?;
        // The host can stop after freezing a draft, before the provider writes
        // its request. Local scoring never has an outstanding remote request.
        if !work.running(id, Job::Submit) {
            for slot in suite.parts.iter_mut().filter(|part| part.submitting && part.result.is_none()) {
                let Some(snapshot) = &slot.snapshot else { continue };
                if slot.selection.provider == RemoteSuiteProvider::Local
                    || practice::suite_unposted(conn, &slot.submission_id, &snapshot.asset_id)?
                {
                    store::release_unposted(conn, owner, id, slot.selection.part)?;
                    slot.submitting = false;
                }
            }
        }
        Ok((suite, store::revision(conn, owner, id)?))
    }))
}

#[tauri::command]
pub(crate) async fn online_suite_get(
    app: AppHandle,
    suite_id: String,
    fill_missing: Option<bool>,
) -> Result<Value, String> {
    let db = app.state::<AppDb>();
    let owner = practice::library_owner_scope(&app.state::<Account>(), &db)?;
    let work = app.state::<OnlineSuiteWork>();
    let (suite, revision) = read_suite(&db, &owner, &suite_id, &work, None)?;
    // Opening a review or a saved part never requires the live catalog.
    if fill_missing.unwrap_or(false) && suite.parts.iter().any(|p| p.snapshot.is_none()) {
        if let Some(job) = work.claim(&suite_id, Job::Load) {
            let missing = suite.parts.into_iter().filter(|p| p.snapshot.is_none())
                .map(|p| p.selection).collect();
            load_passages(app.clone(), owner.clone(), suite_id.clone(), missing, job).await;
            let (loaded, version) = read_suite(&db, &owner, &suite_id, &work, None)?;
            return Ok(suite_wire(loaded, version));
        }
    }
    Ok(suite_wire(suite, revision))
}

#[tauri::command]
pub(crate) async fn online_suite_list(app: AppHandle) -> Result<Vec<Value>, String> {
    let db = app.state::<AppDb>();
    let Ok(owner) = practice::library_owner_scope(&app.state::<Account>(), &db) else {
        return Ok(vec![]);
    };
    let suites = db_result(db.with_conn(|conn| store::list(conn, &owner)))?;
    Ok(suites.into_iter().map(summary_wire).collect())
}

#[tauri::command]
pub(crate) async fn online_suite_save(
    app: AppHandle,
    suite_id: String,
    part: String,
    answers: Value,
    duration_ms: u64,
    expected_updated_at: String,
) -> Result<String, ielts_domain::ErrorEnvelope> {
    let error = |message| ielts_domain::ErrorEnvelope::new("modes.error", message, false);
    let part = part_number(&part).map_err(error)?;
    let db = app.state::<AppDb>();
    let owner = practice::library_owner_scope(&app.state::<Account>(), &db).map_err(error)?;
    let work = app.state::<OnlineSuiteWork>();
    db.with_conn(|conn| {
        if work.running(&suite_id, Job::Submit) {
            return Err(DbError::Conflict("套题正在交卷".into()));
        }
        let tx = conn.unchecked_transaction()?;
        store::require_revision(&tx, &owner, &suite_id, &expected_updated_at)?;
        store::save_draft(&tx, &owner, &suite_id, part, &answers, duration_ms)?;
        let version = store::revision(&tx, &owner, &suite_id)?;
        tx.commit()?;
        Ok(version)
    }).map_err(|e| e.into_envelope("modes.error"))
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
    expected_updated_at: String,
) -> Result<Value, String> {
    let part = part.as_deref().map(part_number).transpose()?;
    let db = app.state::<AppDb>();
    let account = app.state::<Account>();
    let owner = practice::library_owner_scope(&account, &db)?;
    let work = app.state::<OnlineSuiteWork>();
    let job = work.claim(&suite_id, Job::Submit)
        .ok_or("这套题正在交卷，请稍候")?;
    let suite = db_result(db.with_conn(|conn| {
        store::require_revision(conn, &owner, &suite_id, &expected_updated_at)?;
        store::get(conn, &owner, &suite_id)
    }))?;
    let pending: Vec<_> = suite
        .parts
        .into_iter()
        .filter(|slot| part.is_none_or(|part| slot.selection.part == part) && slot.result.is_none())
        .collect();
    if pending.iter().any(|slot| slot.snapshot.is_none()) {
        return Err("请等所选题面加载完成后交卷".into());
    }
    let mut failed = Value::Null;
    for slot in pending {
        let part_number = slot.selection.part;
        let frozen = db_result(db.with_conn(|conn| {
            store::begin_submit(conn, &owner, &suite_id, part_number)
        }))?;
        if frozen.result.is_some() {
            continue;
        }
        let result = match submit_passage(&db, &account, frozen).await {
            Ok(result) => result,
            Err(error) => {
                failed = json!({"category": format!("P{part_number}"), "message": error.message()});
                break;
            }
        };
        db_result(db.with_conn(|conn| {
            store::finish_submit(conn, &owner, &suite_id, part_number, &result)
        }))?;
    }
    let (suite, revision) = read_suite(&db, &owner, &suite_id, &work, Some(job))?;
    Ok(json!({"suite": suite_wire(suite, revision), "failed": failed}))
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/online_suite_commands.rs"]
mod tests;
