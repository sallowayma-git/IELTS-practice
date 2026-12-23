//! Suite submission and cancellation share the same transaction for all subjects.
//! Source adapters own the remote paper, the request and its receipt.
use crate::app::state::AppDb;
use crate::jiufen::{practice::suite as jiufen, service::Account};
use ielts_db::reading::attempt::Revisions;
use ielts_db::ReadingSuiteSession;
use ielts_domain::domain::{SuiteFlowMode, SuiteStatus};
use ielts_domain::ErrorEnvelope;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmittedPart {
    asset_id: String,
    attempt_id: String,
    /// Answers changed after the request was frozen are kept in this draft.
    #[serde(skip_serializing_if = "Option::is_none")]
    recovered_draft_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedPart {
    asset_id: String,
    category: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuiteSubmission {
    suite: ReadingSuiteSession,
    submitted: Vec<SubmittedPart>,
    failed: Option<FailedPart>,
}

/// Keep the saved answers available even when a missing source paper cannot be
/// restored. Only refresh the snapshot if a paper actually became available.
pub(crate) async fn review(account: &Account, db: &AppDb, id: &str) -> ielts_db::DbResult<serde_json::Value> {
    let read = || db.with_conn(|conn| ielts_db::get_suite_review(conn, id));
    let saved = read()?;
    let missing = saved["passages"].as_array().into_iter().flatten()
        .filter(|part| part["resourceAvailable"] == false && !part["detail"].is_null())
        .filter_map(|part| part["entry"]["assetId"].as_str());
    let mut restored = false;
    for asset_id in missing {
        restored |= jiufen::load_current_paper(account, db, asset_id).await.unwrap_or(false);
    }
    if restored { read() } else { Ok(saved) }
}

/// Submit one part (classic and stationary) or, with no `asset_id`, every part
/// still open (simulation). Every part is graded before any is booked, all in one
/// transaction: a simulation shows no score until the whole paper is in. A
/// graded part keeps its receipt, so a retry sends only the rest.
pub(crate) async fn submit_suite(
    account: &Account,
    db: &AppDb,
    suite_id: &str,
    asset_id: Option<&str>,
    revisions: Option<&Revisions>,
    expected_updated_at: &str,
) -> Result<SuiteSubmission, String> {
    // Question ids repeat across parts, so revisions only belong to a lone part.
    let revisions = revisions.filter(|_| asset_id.is_some());
    let read = || {
        db.with_conn(|conn| ielts_db::get_suite_session(conn, suite_id))
            .map_err(|e| e.to_string())
    };
    let suite = read()?;
    let simulation = suite.workflow.is_some() && suite.flow_mode == SuiteFlowMode::Simulation;
    if simulation && asset_id.is_some() {
        return Err("模拟模式请整套交卷".into());
    }
    if !simulation && asset_id.is_none() {
        return Err("当前练习模式请逐篇交卷".into());
    }
    let targets: Vec<usize> = (0..suite.sequence.len())
        .filter(|index| asset_id.is_none_or(|id| suite.sequence[*index].asset_id == id))
        .collect();
    if targets.is_empty() {
        return Err("题目不属于套题".into());
    }
    let open = targets.iter().copied()
        .filter(|&index| suite.sequence[index].status != ielts_db::PassageStatus::Submitted)
        .collect::<Vec<_>>();
    if !open.is_empty() && suite.updated_at != expected_updated_at {
        return Err("套题已变更，请刷新后核对答案再交卷".into());
    }
    if !open.is_empty() && suite.status != SuiteStatus::Active {
        return Err("套题已结束".into());
    }
    if !simulation && suite.flow_mode != SuiteFlowMode::Classic
        && open.iter().any(|&i| i as u32 != suite.current_index)
    {
        return Err("请先提交当前这一篇".into());
    }
    let failed = match grade_parts(account, db, &suite, &open).await {
        Ok(parts) if parts.is_empty() => None,
        Ok(parts) => {
            book(db, &suite, parts, revisions, false, |_| Ok(()))?;
            None
        }
        Err(failure) => Some(failure),
    };
    let suite = read()?;
    let submitted = targets.into_iter()
        .filter(|&i| suite.sequence[i].status == ielts_db::PassageStatus::Submitted)
        .map(|i| {
            let attempt_id = ielts_db::suite_attempt_id(suite.subject(), suite_id, i);
            let asset_id = suite.sequence[i].asset_id.clone();
            // Read the durable receipt even when the first command reply was lost.
            let recovered_draft_id = jiufen::recovered_draft_id(db, &attempt_id, &asset_id);
            SubmittedPart { asset_id, attempt_id, recovered_draft_id }
        })
        .collect();
    Ok(SuiteSubmission { suite, submitted, failed })
}

enum Part {
    Site(jiufen::SuiteGrade),
    Local(usize),
}

/// Validate the entire selection before the first irreversible request. Local
/// papers are graded in the transaction, so only mixed sets need a dry read.
async fn grade_parts(
    account: &Account,
    db: &AppDb,
    suite: &ReadingSuiteSession,
    open: &[usize],
) -> Result<Vec<Part>, FailedPart> {
    let failed = |index: usize, message: String| FailedPart {
        asset_id: suite.sequence[index].asset_id.clone(),
        category: suite.sequence[index].category.clone(),
        message,
    };
    // Only source papers need an intermediate result. Keep the original order
    // when booking, since the final currentIndex must not depend on the source.
    let mut papers = std::collections::HashMap::new();
    for &index in open {
        let asset = db.with_conn(|conn| ielts_db::get_practice_asset(conn, &suite.sequence[index].asset_id))
            .map_err(|e| failed(index, e.to_string()))?;
        if jiufen::is_jiufen(&asset) {
            let paper = jiufen::prepare_part(account, db, suite, index, asset).await
                .map_err(|message| failed(index, message))?;
            papers.insert(index, paper);
        }
    }
    if !papers.is_empty() {
        for &index in open.iter().filter(|&index| !papers.contains_key(index)) {
            db.with_conn(|conn| ielts_db::preflight_local_suite_part(conn, suite, index))
                .map_err(|e| failed(index, e.to_string()))?;
        }
    }
    let mut graded = vec![];
    for &index in open {
        let Some(paper) = papers.remove(&index) else {
            graded.push(Part::Local(index));
            continue;
        };
        let grade = jiufen::grade_part(account, db, suite, paper).await
            .map_err(|message| failed(index, message))?;
        graded.extend(grade.map(Part::Site));
    }
    Ok(graded)
}

/// Book the parts and run `then`, all in one transaction. With `skip_failed` a
/// part that cannot be booked is rolled back alone and the rest still go in.
fn book<T>(
    db: &AppDb,
    suite: &ReadingSuiteSession,
    parts: Vec<Part>,
    revisions: Option<&Revisions>,
    skip_failed: bool,
    then: impl FnOnce(&rusqlite::Connection) -> ielts_db::DbResult<T>,
) -> Result<T, String> {
    db.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        let suite_id = suite.session_id.as_str();
        ielts_db::ensure_suite_version(&tx, suite)?;
        for part in parts {
            tx.execute_batch("SAVEPOINT suite_part")?;
            match book_part(&tx, suite_id, part, revisions) {
                Ok(()) => {}
                Err(_) if skip_failed => tx.execute_batch("ROLLBACK TO suite_part")?,
                Err(error) => return Err(error),
            }
            tx.execute_batch("RELEASE suite_part")?;
        }
        let done = then(&tx)?;
        tx.commit()?;
        Ok(done)
    })
    .map_err(|e| e.to_string())
}

fn book_part(
    conn: &rusqlite::Connection,
    suite_id: &str,
    part: Part,
    revisions: Option<&Revisions>,
) -> ielts_db::DbResult<()> {
    match part {
        Part::Site(graded) => graded.book(conn, suite_id),
        Part::Local(index) => {
            let key = format!("source-suite:{suite_id}:{index}");
            ielts_db::submit_suite_part_from_draft(conn, suite_id, index, &key, revisions)?;
            Ok(())
        }
    }
}

/// Give up a suite. Parts the site may already have graded are booked first, so
/// none is lost; from then on they count and review like any other. With `force`
/// those that cannot be fetched or booked are left behind instead of refusing.
pub(crate) async fn cancel(
    account: &Account,
    db: &AppDb,
    suite_id: &str,
    force: bool,
    expected_updated_at: Option<&str>,
    expected_sent_asset_ids: Option<&[String]>,
) -> Result<ReadingSuiteSession, ErrorEnvelope> {
    let suite = db
        .with_conn(|conn| ielts_db::get_suite_session(conn, suite_id))
        .map_err(|e| ErrorEnvelope::new("modes.error", e.to_string(), true))?;
    if suite.status != SuiteStatus::Active {
        return Ok(suite);
    }
    if expected_updated_at.is_some_and(|v| v != suite.updated_at)
        || expected_sent_asset_ids.is_some_and(|ids| ids != suite.sent_asset_ids.as_slice())
    {
        return Err(ielts_db::DbError::Conflict("套题已变更，请刷新后再确认结束".into())
            .into_envelope("modes.error"));
    }
    let sent: Vec<usize> = (0..suite.sequence.len())
        .filter(|&index| suite.sent_asset_ids.contains(&suite.sequence[index].asset_id))
        .collect();
    let refusal = |message: String| {
        let code = if sent.is_empty() { "modes.error" } else { "modes.suite_unsettled" };
        ErrorEnvelope::new(code, message, true)
    };
    let mut graded = vec![];
    for &index in &sent {
        match jiufen::recover_part(account, db, &suite, index).await {
            Ok(part) => graded.extend(part.map(Part::Site)),
            Err(_) if force => {}
            Err(error) => {
                return Err(refusal(format!(
                    "有题目已送交九分学长判分，结果还没取回。请联网并登录原账号后再放弃套题（{error}）"
                )))
            }
        }
    }
    let allowed = if force { suite.sent_asset_ids.as_slice() } else { &[] };
    book(db, &suite, graded, None, force, |conn| {
        ielts_db::cancel_suite_with_pending(conn, suite_id, allowed)
    }).map_err(refusal)
}
