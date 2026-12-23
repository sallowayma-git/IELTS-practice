//! Authenticated Academic reading, with local history and review in IELTS EVO.
use super::{
    exam::{self, Exam, Subject},
    service::{verify, Account, Session},
    transport,
};
use crate::app::state::{AppDb, AppPaths};
use ielts_db::{
    reading::{self, ReadingDraftCommand, ReadingSubmitCommand},
    settings, DbError,
};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tauri::{AppHandle, Manager, State};

const PREFIX: &str = "idictation-reading-";
const PENDING: &str = "idictation.reading.pending";

#[path = "reading_submission.rs"]
mod submission;

#[tauri::command]
pub fn idictation_reading_state(
    account: State<'_, Account>,
    db: State<'_, AppDb>,
    asset_id: String,
    attempt_id: Option<String>,
) -> Result<Value, String> {
    let mut state = db.with_conn(|conn| submission::state(conn, &asset_id, attempt_id.as_deref()))
        .map_err(|error| error.to_string())?;
    // A busy or disconnected account must not delay inspecting a saved draft.
    let preview = account.0.try_lock().ok().and_then(|session| {
        session.owner.as_ref()?;
        session.reading.active.as_ref().filter(|row| row.asset_id == asset_id)
            .map(|row| row.exam.preview_only())
    });
    state["sessionReady"] = json!(preview.is_some());
    state["previewOnly"] = json!(preview.unwrap_or(false));
    Ok(state)
}

#[derive(Default)]
pub(super) struct ReadingSession {
    catalog: HashSet<String>,
    active: Option<Active>,
}

struct Active {
    asset_id: String,
    exam: Exam,
    round: u64,
    revision: Value,
}

fn digest(value: &Value) -> String {
    hex::encode(Sha256::digest(value.to_string().as_bytes()))
}

fn pending_key(owner: &str, test: &str) -> String {
    digest(&json!([owner, test]))
}

fn reading_asset_id(owner: &str, exam: &Exam) -> String {
    format!("{PREFIX}{}", digest(&json!([owner, exam.test_id, exam.fingerprint])))
}

fn stored_reading_payload(asset_id: &str, exam: &Exam) -> Value {
    let mut payload = exam.payload.clone();
    payload["examId"] = json!(asset_id);
    payload["answerKey"] = json!(exam.official_answers);
    payload
}

fn saved_test_id(conn: &rusqlite::Connection, asset_id: &str) -> ielts_db::DbResult<String> {
    let invalid = || DbError::Validation("练习记录与爱听写真题不一致".into());
    if !asset_id.starts_with(PREFIX) {
        return Err(invalid());
    }
    let loaded = reading::load_practice_asset_payload(conn, asset_id)?;
    let source = &loaded.payload["idictation"];
    if source["subject"] != "reading" || loaded.payload["examId"] != asset_id {
        return Err(invalid());
    }
    source["testId"].as_str().filter(|id| id.parse::<u64>().is_ok_and(|n| n > 0))
        .map(str::to_owned).ok_or_else(invalid)
}

/// A submitted round always belongs to its original edition, including when a
/// later edition is already listed. Restore only the local, account-bound copy.
fn frozen_exam(
    conn: &rusqlite::Connection,
    owner: &str,
    test_id: &str,
    asset_id: &str,
) -> ielts_db::DbResult<Exam> {
    let invalid = || DbError::Validation("练习记录与爱听写真题不一致".into());
    let mut payload = reading::load_practice_asset_payload(conn, asset_id)?.payload;
    if payload["idictation"]["testId"] != test_id || payload["idictation"]["subject"] != "reading"
        || payload["examId"] != asset_id
    {
        return Err(invalid());
    }
    payload.as_object_mut().ok_or_else(invalid)?.remove("examId");
    let official_answers = payload["answerKey"].as_object().cloned().ok_or_else(invalid)?;
    payload["answerKey"] = json!({});
    let exam = Exam {
        subject: Subject::Reading,
        test_id: test_id.to_owned(),
        fingerprint: digest(&json!([payload, official_answers, []])),
        questions: serde_json::from_value(payload["idictation"]["questions"].clone()).map_err(|_| invalid())?,
        payload,
        official_answers,
        transcript: vec![],
        annotations: Value::Null,
    };
    if reading_asset_id(owner, &exam) != asset_id {
        return Err(invalid());
    }
    Ok(exam)
}

fn owner(session: &Session) -> Result<&str, String> {
    session
        .owner
        .as_deref()
        .ok_or_else(|| "请先连接爱听写账号".into())
}

async fn fetch(app: &AppHandle, session: &mut Session, id: &str) -> Result<Value, String> {
    let raw = transport::read(app, "readingExam", json!({"testId":id})).await?;
    verify(app, session).await?;
    Ok(raw)
}

fn revision(raw: &Value) -> Value {
    json!([raw["practice_result"], raw["practice_result_shoudong"]])
}

fn draft_key(asset_id: &str) -> String {
    format!("draft:{asset_id}")
}

fn answer_digest(answers: &Value) -> Option<String> {
    let mut rows: Vec<_> = answers
        .as_array()?
        .iter()
        .map(|row| {
            let mut value = row["answer"].clone();
            if value == "" { value = Value::Null; }
            if let Some(items) = value.as_array_mut() {
                items.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
            }
            json!([row["id"], row["type"], row["group_id"], value, row["mark"]])
        })
        .collect();
    rows.sort_by_key(|row| (row[0].as_u64(), row[2].as_u64()));
    Some(digest(&json!(rows)))
}

#[tauri::command]
pub async fn idictation_reading_catalog(
    app: AppHandle,
    account: State<'_, Account>,
) -> Result<Value, String> {
    let mut session = account.0.lock().await;
    load_catalog(&app, &mut session).await
}

async fn load_catalog(app: &AppHandle, session: &mut Session) -> Result<Value, String> {
    session.reading.catalog.clear();
    super::directory::load(app, session, "readingCatalog", json!({}), reading_catalog).await
}

fn reading_catalog(session: &mut Session, rows: &Value) -> Result<Value, String> {
    let rows = rows
        .as_array()
        .filter(|r| r.len() <= 200)
        .ok_or("爱听写阅读目录格式异常")?;
    let mut grants = HashSet::new();
    let mut cards = Vec::new();
    for row in rows {
        let id = exam::number(row, "id")?.to_string();
        let title = row["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("爱听写真题缺少标题")?;
        if !grants.insert(id.clone()) {
            return Err("爱听写目录存在重复套卷".into());
        }
        cards.push(json!({"testId":id,"title":title}));
    }
    session.reading.catalog = grants;
    Ok(json!(cards))
}

#[tauri::command]
pub async fn idictation_reading_open(
    app: AppHandle,
    account: State<'_, Account>,
    db: State<'_, AppDb>,
    test_id: Option<String>,
    asset_id: Option<String>,
) -> Result<String, String> {
    let expected = asset_id;
    let test_id = match (test_id, expected.as_deref()) {
        (Some(test), None) => test,
        (None, Some(id)) => db.with_conn(|conn| saved_test_id(conn, id)).map_err(|e| e.to_string())?,
        _ => return Err("请先从当前账号的爱听写目录选择套卷".into()),
    };
    let mut session = account.0.lock().await;
    if expected.is_some() {
        verify(&app, &mut session).await?;
    } else {
        super::service::verify_source(&app, &mut session).await?;
    }
    let account_owner = owner(&session)?.to_owned();
    let key = pending_key(&account_owner, &test_id);
    let pending = db.with_conn(|conn| submission::get(conn, &key)).map_err(|e| e.to_string())?;
    if expected.is_none() && pending.is_some() {
        verify(&app, &mut session).await?;
    }
    let round = pending.as_ref().and_then(|row| row.request["key"].as_u64())
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis() as u64);
    if let Some(row) = pending.as_ref().filter(|row| row.phase == submission::Phase::Unknown) {
        if expected.as_ref().is_some_and(|id| id != &row.asset_id) {
            return Err("请从原草稿恢复待核对的交卷".into());
        }
        let exam = db.with_conn(|conn| frozen_exam(conn, &account_owner, &test_id, &row.asset_id))
            .map_err(|e| e.to_string())?;
        session.reading.active = Some(Active {
            asset_id: row.asset_id.clone(), exam, revision: Value::Null, round,
        });
        return Ok(row.asset_id.clone());
    }
    if expected.is_some() && !session.reading.catalog.contains(&test_id) {
        load_catalog(&app, &mut session).await?;
    }
    if !session.reading.catalog.contains(&test_id) {
        return Err("请先从当前账号的爱听写目录选择套卷".into());
    }
    let from_page = expected.is_none() && pending.is_none();
    let raw = transport::read(&app, "readingExam", json!({"testId":test_id,"fromPage":from_page})).await?;
    if from_page {
        super::service::verify_source(&app, &mut session).await?;
    } else {
        verify(&app, &mut session).await?;
    }
    let exam = exam::convert(Subject::Reading, &test_id, &raw)?;
    let owner = owner(&session)?;
    let asset_id = reading_asset_id(owner, &exam);
    if expected.as_ref().is_some_and(|expected| expected != &asset_id) {
        return Err("练习记录与爱听写真题不一致".into());
    }
    if pending.as_ref().is_some_and(|row| row.asset_id != asset_id) {
        return Err("请从原草稿恢复待核对的交卷".into());
    }
    if expected.is_some() && session.reading.active.as_ref()
        .is_some_and(|active| active.asset_id == asset_id && active.revision == revision(&raw))
    {
        return Ok(asset_id);
    }
    let payload = stored_reading_payload(&asset_id, &exam);
    let paths = app.state::<AppPaths>();
    let dir = paths
        .app_data
        .join("providers")
        .join("idictation-reading-assets");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{asset_id}.json"));
    let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    // The id hashes the source exam, not the converter: an app upgrade can
    // convert the same exam differently, so keep the file only if it is this payload.
    if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
        let staged = dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::write(&staged, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&staged, &path).map_err(|e| e.to_string())?;
    }
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let asset = reading::import_asset_payload(
            &tx,
            &payload,
            Some(path.to_string_lossy().into_owned()),
        )?;
        let draft = &raw["practice_result"];
        let current = reading::get_open_reading_draft(&tx, &asset.id)?;
        let saved_revision = settings::get_setting(&tx, PENDING, &draft_key(&asset.id))?;
        let local_matches_source = saved_revision.as_ref().is_some_and(|entry| {
            entry.value["revision"] == digest(&revision(&raw))
                || (draft["action"] == "自动保存"
                    && entry.value["round"] == draft["key"]
                    && answer_digest(&draft["answer"])
                        .is_some_and(|hash| entry.value["answers"] == hash))
        });
        if current.is_some()
            && !local_matches_source
            && saved_revision
                .as_ref()
                .is_some_and(|entry| entry.value["unconfirmed"] == true)
            && pending.is_none()
        {
            return Err(DbError::Validation(
                "本机草稿尚未同步，原站记录也已变化。本机草稿已保留".into(),
            ));
        }
        if !exam.preview_only() && draft["action"] == "自动保存"
            && !(current.is_some() && local_matches_source)
            && !(saved_revision.is_none() && current.as_ref()
                .is_some_and(|draft| draft.id.starts_with("idictation-recovered-")))
            && pending.is_none()
        {
            let (answers, marks) =
                resume_answers(&exam, owner, draft).map_err(DbError::Validation)?;
            let attempt_id = current
                .map(|a| a.id)
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let now = chrono::Utc::now().timestamp_millis();
            let elapsed = draft["duration"]
                .as_u64()
                .filter(|n| *n <= 604800)
                .ok_or_else(|| DbError::Validation("爱听写草稿计时无效".into()))?;
            let mut timer =
                ielts_db::modes::timer::TimerState::new_suite(now - elapsed as i64 * 1000);
            timer.source = "idictation".into();
            timer.running = false;
            timer.paused_at_ms = Some(now);
            reading::save_reading_draft_in_transaction(
                &tx,
                &ReadingDraftCommand {
                    attempt_id,
                    asset_id: asset.id,
                    asset_revision: Some(asset.schema_version),
                    asset_fingerprint: Some(asset.fingerprint),
                    answers: Value::Object(answers),
                    marked_questions: marks,
                    question_timeline: vec![],
                    title_snapshot: None,
                    timer_snapshot: Some(timer),
                    idempotency_key: uuid::Uuid::new_v4().to_string(),
                },
            )?;
        }
        tx.commit()?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    session.reading.active = Some(Active {
        asset_id: asset_id.clone(),
        exam,
        revision: revision(&raw),
        round,
    });
    Ok(asset_id)
}

fn resume_answers(
    exam: &Exam,
    owner: &str,
    draft: &Value,
) -> Result<(Map<String, Value>, Vec<String>), String> {
    check_result_identity(exam, owner, draft)?;
    exam::result::expand_answers(exam, draft)
}

fn check_result_identity(exam: &Exam, owner: &str, record: &Value) -> Result<(), String> {
    if !record.is_object() {
        return Err("原站暂未返回本次作答记录，本机草稿已保留".into());
    }
    if super::vocabulary::id(&record["user_id"]).as_deref() != Ok(owner) {
        return Err("爱听写回读记录的账号不一致或缺失".into());
    }
    if super::vocabulary::id(&record["jianya_test_id"]).as_deref() != Ok(exam.test_id.as_str()) {
        return Err("爱听写回读记录的套卷身份不一致或缺失".into());
    }
    Ok(())
}

async fn checked(app: &AppHandle, session: &mut Session, asset_id: &str) -> Result<Value, String> {
    verify(app, session).await?;
    let active = session
        .reading
        .active
        .as_ref()
        .filter(|a| a.asset_id == asset_id)
        .ok_or("请从爱听写题库重新打开这套题")?;
    if active.exam.preview_only() { return Err("预览试卷不能同步草稿".into()); }
    let test = active.exam.test_id.clone();
    fetch(app, session, &test).await
}

/// A preview paper keeps the same local draft as any other paper, so highlights and flags have an
/// attempt to belong to. Nothing of it goes to the site, and it can never be submitted.
fn save_preview_draft(
    conn: &rusqlite::Connection,
    active: Option<&Active>,
    cmd: &ReadingDraftCommand,
) -> ielts_db::DbResult<Option<ielts_domain::dto::AttemptRecord>> {
    active
        .filter(|active| active.asset_id == cmd.asset_id && active.exam.preview_only())
        .map(|_| reading::save_reading_draft(conn, cmd))
        .transpose()
}

#[tauri::command]
pub async fn idictation_reading_save(
    app: AppHandle,
    account: State<'_, Account>,
    db: State<'_, AppDb>,
    cmd: ReadingDraftCommand,
) -> Result<ielts_domain::dto::AttemptRecord, String> {
    let mut session = account.0.lock().await;
    if let Some(record) = db
        .with_conn(|conn| save_preview_draft(conn, session.reading.active.as_ref(), &cmd))
        .map_err(|e| e.to_string())?
    {
        return Ok(record);
    }
    let raw = checked(&app, &mut session, &cmd.asset_id).await?;
    let account_owner = owner(&session)?.to_owned();
    let active = session.reading.active.as_mut().ok_or("爱听写会话已失效")?;
    if exam::convert(Subject::Reading, &active.exam.test_id, &raw)?.fingerprint
        != active.exam.fingerprint
    {
        return Err("原站题目已变化，请重新打开".into());
    }
    let duration = cmd
        .timer_snapshot
        .as_ref()
        .map(|t| t.elapsed_seconds(chrono::Utc::now().timestamp_millis()))
        .unwrap_or(0);
    let request = build(active, &cmd.answers, &cmd.marked_questions, duration, false)?;
    let submitted = json!({"user_id":account_owner,"jianya_test_id":active.exam.test_id.parse::<u64>().ok(),"answer":request["answer"]});
    let expected = resume_answers(&active.exam, &account_owner, &submitted)?;
    let record = db
        .with_conn(|conn| {
            let key = pending_key(&account_owner, &active.exam.test_id);
            if submission::get(conn, &key)?.is_some_and(|entry| {
                entry.phase != submission::Phase::Rejected
                    || entry.attempt_id != cmd.attempt_id || entry.asset_id != cmd.asset_id
            }) {
                return Err(DbError::Validation(
                    "存在待核对的交卷，请先核对官方结果".into(),
                ));
            }
            if revision(&raw) != active.revision {
                return Err(DbError::Validation(
                    "原站草稿已变化，请返回题库重新打开".into(),
                ));
            }
            let tx = conn.unchecked_transaction()?;
            let record = reading::save_reading_draft_in_transaction(&tx, &cmd)?;
            settings::upsert_setting(
                &tx,
                PENDING,
                &draft_key(&active.asset_id),
                &json!({
                    "revision": digest(&active.revision),
                    "round":request["key"].to_string(),
                "answers":answer_digest(&request["answer"]),
                    "unconfirmed":true
                }),
            )?;
            tx.commit()?;
            Ok(record)
        })
        .map_err(|e| e.to_string())?;
    transport::read(
        &app,
        "readingSubmit",
        json!({"expectedOwner":account_owner,"request":request}),
    )
    .await?;
    let latest = checked(&app, &mut session, &cmd.asset_id).await?;
    let saved = &latest["practice_result"];
    let active = session.reading.active.as_mut().ok_or("爱听写会话已失效")?;
    tracing::debug!(
        record_present = saved.is_object(),
        owner_matches = super::vocabulary::id(&saved["user_id"]).as_deref() == Ok(account_owner.as_str()),
        test_matches = super::vocabulary::id(&saved["jianya_test_id"]).as_deref() == Ok(active.exam.test_id.as_str()),
        draft_action = saved["action"] == "自动保存",
        round_matches = saved["key"] == request["key"].to_string(),
        "idictation reading draft readback"
    );
    let (answers, marks) = resume_answers(&active.exam, &account_owner, saved)?;
    if saved["action"] != "自动保存"
        || saved["key"] != request["key"].to_string()
        || answers != expected.0
        || marks.into_iter().collect::<HashSet<_>>() != expected.1.into_iter().collect()
    {
        return Err("爱听写草稿回读未确认，请重新打开检查进度".into());
    }
    active.revision = revision(&latest);
    db.with_conn(|conn| {
        settings::upsert_setting(
            conn,
            PENDING,
            &draft_key(&cmd.asset_id),
            &json!({"revision":digest(&active.revision),"unconfirmed":false}),
        )?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(record)
}

fn build(
    active: &Active,
    answers: &Value,
    marks: &[String],
    duration: u64,
    finish: bool,
) -> Result<Value, String> {
    exam::submission(
        &active.exam,
        answers.as_object().ok_or("作答格式无效")?,
        &marks.iter().cloned().collect(),
        active.round,
        duration,
        finish,
    )
}

#[tauri::command]
pub async fn idictation_reading_submit(
    app: AppHandle,
    account: State<'_, Account>,
    db: State<'_, AppDb>,
    cmd: ReadingSubmitCommand,
) -> Result<Value, String> {
    let mut session = account.0.lock().await;
    verify(&app, &mut session).await?;
    let account_owner = owner(&session)?.to_owned();
    let active = session.reading.active.as_ref().filter(|active| active.asset_id == cmd.asset_id)
        .ok_or("请从爱听写题库重新打开这套题")?;
    if active.exam.preview_only() { return Err("预览试卷不能交卷".into()); }
    let test_id = active.exam.test_id.clone();
    let key = pending_key(&account_owner, &test_id);
    let existing = db.with_conn(|conn| submission::get(conn, &key)).map_err(|e| e.to_string())?;
    let replay = existing.as_ref().is_some_and(|row| row.phase == submission::Phase::Unknown);
    let raw = if replay && existing.as_ref().is_some_and(|row| row.receipt.is_some()) {
        Value::Null
    } else {
        fetch(&app, &mut session, &test_id).await?
    };
    let active = session.reading.active.as_ref().ok_or("爱听写会话已失效")?;
    if !replay && exam::convert(Subject::Reading, &active.exam.test_id, &raw)?.fingerprint
        != active.exam.fingerprint
    {
        return Err("原站题目已变化，请重新打开".into());
    }
    let mut pending = db.with_conn(|conn| submission::prepare(conn, &key, active, &raw, &cmd))
        .map_err(|e| e.to_string())?;
    let result = if pending.phase == submission::Phase::Prepared {
        let mut sent = None;
        let response = transport::dispatch_reading(&app, &account_owner, &pending.request, || {
            sent = Some(db.with_conn(|conn| submission::claim_dispatch(conn, &key, &pending))
                .map_err(|e| e.to_string())?);
            Ok(())
        }).await;
        pending = sent.ok_or_else(|| response.as_ref().err().cloned()
            .unwrap_or_else(|| "请从原草稿恢复待核对的交卷".into()))?;
        if matches!(response, Ok(transport::ReadingReply::RejectedBeforeWrite)) {
            db.with_conn(|conn| submission::reject(conn, &key, &pending)).map_err(|e| e.to_string())?;
            return Err("idictation.reading.rejected".into());
        }
        // Even an apparent success needs an independent official readback.
        checked(&app, &mut session, &cmd.asset_id).await?
    } else {
        raw
    };
    let active = session.reading.active.as_ref().ok_or("爱听写会话已失效")?;
    let receipt = pending.receipt.as_ref().unwrap_or(&result["practice_result_shoudong"]);
    let mut verified = exam::result::verify_reading(
        &active.exam,
        &account_owner,
        &cmd.asset_id,
        &pending.request,
        receipt,
    )
    .map_err(|e| format!("爱听写交卷待核对，未重复发送。{e}"))?;
    if pending.receipt.is_none() {
        pending = db.with_conn(|conn| submission::remember_receipt(conn, &key, &pending, receipt))
            .map_err(|e| e.to_string())?;
    }
    let comparisons:Vec<_> = verified.attempt.answers.iter().map(|answer| json!({
        "questionId":answer.question_id,"userAnswer":answer.answer,"correctAnswer":verified.official_answers[&answer.question_id],
        "isCorrect":answer.is_correct,"weight":answer.weight,"questionKind":answer.question_kind
    })).collect();
    let correct = verified.attempt.correct_count.unwrap_or(0.0);
    let total = verified.attempt.question_count.unwrap_or(0);
    let ratio = verified.attempt.score_value.unwrap_or(0.0);
    let recovered = db.with_conn(|conn| submission::finish(conn, &key, &pending, &mut verified))
        .map_err(|e| e.to_string())?;
    session.reading.active = None;
    Ok(
        json!({"attempt":verified.attempt,"score":{"correct":correct,"total":total,"accuracy":ratio,"percentage":ratio*100.0},
        "comparisons":comparisons,"recoveredDraftId":recovered,"review":{"answerKey":verified.official_answers}}),
    )
}

#[tauri::command]
pub fn idictation_reading_review(
    db: State<'_, AppDb>,
    asset_id: String,
    attempt_id: String,
) -> Result<Value, String> {
    db.with_conn(|conn| {
        let detail = ielts_db::get_history_detail(conn, &attempt_id)?;
        if !asset_id.starts_with(PREFIX)
            || detail.attempt.asset_id.as_deref() != Some(&asset_id)
            || detail.attempt.status != ielts_domain::AttemptStatus::Completed
        {
            return Err(DbError::Validation("练习记录与爱听写真题不一致".into()));
        }
        let loaded = reading::load_practice_asset_payload(conn, &asset_id)?;
        Ok(json!({"answerKey":loaded.payload["answerKey"]}))
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "../../developer/tests/rust/idictation_reading_flow.rs"]
mod tests;
