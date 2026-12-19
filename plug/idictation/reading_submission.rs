//! Only a prepared manual submission may cross the dispatch boundary.
//! A pending row from an older version may already have crossed it.
use super::*;
use ielts_db::DbResult;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Phase {
    Prepared,
    #[default]
    Unknown,
    Rejected,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pending {
    pub asset_id: String,
    pub attempt_id: String,
    pub request: Value,
    // Local only. A recovered receipt must use the timing and counters of
    // the original answers even when the open draft has since changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    question_timeline: Vec<ielts_db::reading::ReadingQuestionProgress>,
    #[serde(default)]
    pub phase: Phase,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    pub receipt: Option<Value>,
}

fn invalid(message: &str) -> DbError {
    DbError::Validation(message.to_owned())
}

pub(super) fn get(conn: &Connection, key: &str) -> DbResult<Option<Pending>> {
    settings::get_setting(conn, PENDING, key)?
        .map(|entry| serde_json::from_value(entry.value))
        .transpose()
        .map_err(|_| invalid("请从原草稿恢复待核对的交卷"))
}

pub(super) fn state(conn: &Connection, asset_id: &str, attempt_id: Option<&str>) -> DbResult<Value> {
    if !asset_id.starts_with(PREFIX) {
        return Err(invalid("练习记录与爱听写真题不一致"));
    }
    if let Some(attempt_id) = attempt_id {
        let completed: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1 AND asset_id=?2
             AND status='completed' AND activity='reading' AND mode='single')",
            (attempt_id, asset_id),
            |row| row.get(0),
        )?;
        if completed {
            let recovered = settings::get_setting(conn, PENDING, &format!("receipt:{attempt_id}"))?
                .filter(|entry| entry.value["assetId"] == asset_id)
                .and_then(|entry| entry.value.get("recoveredDraftId").cloned());
            return Ok(json!({"phase":"completed","attemptId":attempt_id,"recoveredDraftId":recovered}));
        }
    }
    // The asset id binds account, test and version. The UI may need this
    // information offline but must not receive the private submission body.
    let key: Option<String> = conn.query_row(
        "SELECT key FROM settings WHERE namespace=?1 AND key NOT LIKE '%:%'
         AND value_json->>'$.assetId' = ?2 LIMIT 1",
        (PENDING, asset_id),
        |row| row.get(0),
    ).optional()?;
    let Some(key) = key else { return Ok(json!({"phase":"ready"})) };
    let pending = get(conn, &key)?.ok_or_else(|| invalid("请从原草稿恢复待核对的交卷"))?;
    Ok(json!({"phase":pending.phase, "attemptId":pending.attempt_id,
        "durationMs":pending.request["duration"].as_u64().and_then(|s| s.checked_mul(1000))}))
}

/// Persist the draft and its exact request together. The product window has
/// no permission to send anything until claim_dispatch commits separately.
pub(super) fn prepare(
    conn: &Connection,
    key: &str,
    active: &Active,
    raw: &Value,
    cmd: &ReadingSubmitCommand,
) -> DbResult<Pending> {
    let tx = conn.unchecked_transaction()?;
    let existing = get(&tx, key)?;
    if let Some(row) = &existing {
        if active.asset_id != cmd.asset_id || row.attempt_id != cmd.attempt_id || row.asset_id != cmd.asset_id
            || row.request["jianya_test_id"] != active.exam.test_id
            || row.request["action"] != "手动提交"
            || (row.receipt.is_some() && row.phase != Phase::Unknown)
        {
            return Err(invalid("请从原草稿恢复待核对的交卷"));
        }
        if row.phase == Phase::Unknown {
            return Ok(row.clone());
        }
    }
    let asset = ielts_db::get_practice_asset(&tx, &cmd.asset_id)?;
    if active.asset_id != cmd.asset_id || cmd.asset_fingerprint.as_deref() != Some(&asset.fingerprint)
        || revision(raw) != active.revision
    {
        return Err(invalid("题目或原站草稿已变化，请返回题库重新打开"));
    }
    let revision = digest(&active.revision);
    if let Some(row) = existing.filter(|row| row.phase == Phase::Prepared) {
        if row.revision.as_deref() != Some(revision.as_str()) {
            return Err(invalid("原站草稿已变化，请返回题库重新打开"));
        }
        return Ok(row);
    }
    let request = build(active, &cmd.answers, &cmd.marked_questions, cmd.duration_ms.unwrap_or(0) / 1000, true)
        .map_err(DbError::Validation)?;
    let now = chrono::Utc::now().timestamp_millis();
    let duration = cmd.duration_ms.unwrap_or_default().min(604_800_000) as i64;
    let mut timer = ielts_db::modes::timer::TimerState::new_suite(now - duration);
    timer.source = "single".into();
    timer.pause(now);
    reading::save_reading_draft_in_transaction(
        &tx,
        &ReadingDraftCommand {
            attempt_id: cmd.attempt_id.clone(),
            asset_id: cmd.asset_id.clone(),
            answers: cmd.answers.clone(),
            marked_questions: cmd.marked_questions.clone(),
            question_timeline: cmd.question_timeline.clone(),
            asset_revision: cmd.asset_revision,
            asset_fingerprint: cmd.asset_fingerprint.clone(),
            title_snapshot: cmd.title_snapshot.clone(),
            timer_snapshot: Some(timer),
            idempotency_key: uuid::Uuid::new_v4().to_string(),
        },
    )?;
    let row = Pending {
        asset_id: cmd.asset_id.clone(),
        attempt_id: cmd.attempt_id.clone(),
        request,
        question_timeline: cmd.question_timeline.clone(),
        phase: Phase::Prepared,
        revision: Some(revision),
        receipt: None,
    };
    settings::upsert_setting(&tx, PENDING, key, &json!(row))?;
    tx.commit()?;
    Ok(row)
}

fn transition(
    conn: &Connection,
    key: &str,
    expected: &Pending,
    phase: Phase,
    receipt: Option<Value>,
) -> DbResult<Pending> {
    let tx = conn.unchecked_transaction()?;
    if get(&tx, key)?.as_ref() != Some(expected) {
        return Err(invalid("请从原草稿恢复待核对的交卷"));
    }
    let row = Pending { phase, receipt, ..expected.clone() };
    settings::upsert_setting(&tx, PENDING, key, &json!(row))?;
    tx.commit()?;
    Ok(row)
}

pub(super) fn claim_dispatch(conn: &Connection, key: &str, prepared: &Pending) -> DbResult<Pending> {
    if prepared.phase != Phase::Prepared || prepared.receipt.is_some() {
        return Err(invalid("存在待核对的交卷，请先核对官方结果"));
    }
    transition(conn, key, prepared, Phase::Unknown, None)
}

pub(super) fn reject(conn: &Connection, key: &str, sent: &Pending) -> DbResult<()> {
    if sent.phase != Phase::Unknown || sent.receipt.is_some() {
        return Err(invalid("存在待核对的交卷，请先核对官方结果"));
    }
    transition(conn, key, sent, Phase::Rejected, None).map(|_| ())
}

pub(super) fn remember_receipt(
    conn: &Connection,
    key: &str,
    sent: &Pending,
    verified: &Value,
) -> DbResult<Pending> {
    if sent.phase != Phase::Unknown || sent.receipt.as_ref().is_some_and(|old| old != verified) {
        return Err(invalid("存在待核对的交卷，请先核对官方结果"));
    }
    transition(conn, key, sent, Phase::Unknown, Some(verified.clone()))
}

fn preserve_later_edits(
    conn: &Connection,
    draft: &ielts_domain::dto::AttemptRecord,
    official: &ielts_domain::dto::AttemptRecord,
) -> DbResult<Option<String>> {
    use ielts_db::modes::timer::{load_reading_timer_state, save_reading_timer_state, TimerOwnerScope};
    // Opening a draft may merge edits from another device while the original
    // request awaits a receipt. A missing local row means an unmarked blank.
    let blank = |value: &Value| value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty());
    let unchanged = official.answers.iter().all(|answer| {
        match draft.answers.iter().find(|saved| saved.question_id == answer.question_id) {
            Some(saved) => saved.marked == answer.marked
                && (saved.answer == answer.answer || (blank(&saved.answer) && blank(&answer.answer))),
            None => !answer.marked && blank(&answer.answer),
        }
    });
    if unchanged && draft.answers.iter().all(|saved| {
        official.answers.iter().any(|answer| answer.question_id == saved.question_id)
    }) {
        return Ok(None);
    }
    let mut later = draft.clone();
    later.id = format!("idictation-recovered-{}", uuid::Uuid::new_v4());
    ielts_db::upsert_attempt(conn, &later)?;
    ielts_db::attempts::timeline::recover_draft(conn, &draft.id, &later, None)?;
    if let Some(mut timer) = load_reading_timer_state(conn, TimerOwnerScope::Attempt, &draft.id)? {
        timer.pause(chrono::Utc::now().timestamp_millis());
        save_reading_timer_state(conn, TimerOwnerScope::Attempt, &later.id, &timer)?;
    }
    Ok(Some(later.id))
}

pub(super) fn finish(
    conn: &Connection,
    key: &str,
    pending: &Pending,
    verified: &mut exam::result::VerifiedResult,
) -> DbResult<Option<String>> {
    if pending.phase != Phase::Unknown || pending.receipt.is_none() {
        return Err(invalid("存在待核对的交卷，请先核对官方结果"));
    }
    let tx = conn.unchecked_transaction()?;
    let asset = ielts_db::get_practice_asset(&tx, &pending.asset_id)?;
    if get(&tx, key)?.as_ref() != Some(pending) {
        return Err(DbError::Validation("请从原草稿恢复待核对的交卷".into()));
    }
    let draft = ielts_db::get_history_detail(&tx, &pending.attempt_id)?.attempt;
    if draft.asset_id.as_deref() != Some(pending.asset_id.as_str())
        || !matches!(draft.status, ielts_domain::AttemptStatus::Draft | ielts_domain::AttemptStatus::Active)
    {
        return Err(DbError::Validation("请从原草稿恢复待核对的交卷".into()));
    }
    let recovered = preserve_later_edits(&tx, &draft, &verified.attempt)?;
    verified.attempt.id = draft.id;
    verified.attempt.started_at = draft.started_at;
    for answer in &mut verified.attempt.answers {
        if let Some(row) = pending.question_timeline.iter().find(|row| row.question_id == answer.question_id) {
            answer.visit_count = row.visit_count;
            answer.change_count = row.change_count;
            answer.elapsed_ms = row.elapsed_ms;
            answer.answered_at = row.answered_at.clone();
        } else if let Some(row) = draft.answers.iter()
            .find(|a| a.question_id == answer.question_id && a.answer == answer.answer)
        {
            answer.visit_count = row.visit_count;
            answer.change_count = row.change_count;
            answer.elapsed_ms = row.elapsed_ms;
            answer.answered_at = row.answered_at.clone();
        }
    }
    ielts_db::attempts::persist_with_timeline(
        &tx, &verified.attempt, &asset.fingerprint, Some(&pending.question_timeline),
    )?;
    settings::upsert_setting(&tx, PENDING, &format!("receipt:{}", pending.attempt_id),
        &json!({"assetId":pending.asset_id, "resultId":verified.source_result_id,
            "round":pending.request["key"], "requestDigest":digest(&pending.request),
            "recoveredDraftId":recovered}))?;
    settings::delete_setting(&tx, PENDING, key)?;
    settings::delete_setting(&tx, PENDING, &draft_key(&pending.asset_id))?;
    tx.commit()?;
    Ok(recovered)
}
