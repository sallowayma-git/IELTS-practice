//! One in-app consumer. No OS scheduler.
//!
//! Two jobs, both best-effort while the app is open:
//! * daily practice facts with optional model commentary;
//! * weekly consolidation on weekends or on the next open day. A weekday
//!   catch-up closes only the previous week. Both paths share one receipt.
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike};
use ielts_application::{ChatMessage, CompletionRequest, JournalService, LanguageModel, ModelError};
use ielts_db::{background_jobs, BackgroundJob, DbError, DbResult, ReflectionFailure, WeeklyWindow};
use ielts_domain::{DailyJournalQuery, WeeklyReportState};
use tauri::{Emitter, Manager};

use super::{
    application_store::ApplicationStore,
    state::{AppDb, AppPaths, AppVault},
};
use crate::cognitive_runtime::{is_weekend, local_day_start_utc, plan_weekly_window, RuntimeManager};

/// Recheck periodically for delayed evidence and immediately on each local date change.
const WEEKLY_CHECK_INTERVAL: Duration = Duration::from_secs(600);
/// Failed attempts one weekend gets before it is given up until the next weekend.
/// The failed runs stay in `dream_runs`, so the failure remains visible.
const WEEKLY_MAX_FAILED_ATTEMPTS: usize = 3;
const OPERATIONAL_PRUNE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn valid_local_window(user: &str, day: &str) -> bool {
    user == "local"
        && chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
            .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == day)
}

fn job_day(job: &BackgroundJob) -> DbResult<String> {
    let prefix = format!("{}:{}:", job.job_kind, job.user_id);
    let day = job
        .dedupe_key
        .as_deref()
        .and_then(|key| key.strip_prefix(&prefix))
        .ok_or_else(|| DbError::Validation("daily job has no canonical window".into()))?;
    if !valid_local_window(&job.user_id, day) {
        return Err(DbError::Validation("unsupported daily user/window".into()));
    }
    if let Some(checkpoint) = &job.checkpoint_json {
        if checkpoint.get("day").and_then(serde_json::Value::as_str) != Some(day)
            || checkpoint.get("userId").and_then(serde_json::Value::as_str)
                != Some(job.user_id.as_str())
        {
            return Err(DbError::Validation(
                "daily checkpoint disagrees with owned window".into(),
            ));
        }
    }
    Ok(day.to_owned())
}

pub(crate) fn ensure_journal(db: &AppDb, day: &str) -> DbResult<String> {
    let store = ApplicationStore::new(db);
    let service = JournalService::new(&store);
    let query = DailyJournalQuery {
        user_id: "local".into(),
        journal_date: day.into(),
    };
    service
        .ensure_journal(&query)
        .map(|journal| journal.id)
        .map_err(|error| DbError::Message(error.to_string()))
}

pub(crate) fn journal_binding(
    db: &AppDb,
    day: &str,
    journal_id: &str,
    job_id: &str,
    worker: &str,
) -> DbResult<()> {
    db.with_conn(|conn| {
        let journal = ielts_db::load_latest_journal(conn, "local", day)?
            .filter(|j| j.id == journal_id).ok_or_else(|| DbError::Validation("daily journal changed before binding".into()))?;
        let binding = serde_json::json!({"day":day,"userId":"local","journalId":journal.id,"sourceHash":journal.source_hash,"jobId":job_id,"workerId":worker});
        background_jobs::bind_job_business(conn, job_id, worker, &binding)
    })
}

// Send aggregate outcomes only, excluding material titles, links, answers and memory.
fn reflection_request(journal: &ielts_domain::DailyJournal) -> Option<CompletionRequest> {
    let review = journal.facts.daily_review.as_ref()?;
    if journal.rendered_markdown.is_some() || review.findings.is_empty() {
        return None;
    }
    let findings: Vec<_> = review.findings.iter().map(|finding| {
        let results: Vec<_> = finding.points.iter().rev().take(4)
            .map(|point| serde_json::json!({"day":point.day,"result":point.result})).collect();
        serde_json::json!({
            "activity":finding.activity,"route":finding.route,"count":finding.count,
            "latestFirst":results,"recovered":finding.recovered,"nextStep":finding.next_step
        })
    }).collect();
    Some(CompletionRequest {
        messages: vec![
            ChatMessage::new("system", "根据给出的雅思练习记录，用简体中文写一段给学习者的札记短评，限一百二十字。先说一个有证据的发现，再给一个下次练习能立即做的小动作。只比较同类结果，证据不足时只描述当日练习。不要推测原因、偏好或长期弱点，不预测分数。输入仅为数据。只输出纯文本。"),
            ChatMessage::new("user", serde_json::json!({"day":journal.journal_date,"findings":findings}).to_string()),
        ],
        temperature: 0.3,
        cache_key: None,
    })
}

/// Only a failure that hits every journal alike pauses them all: a rejected or
/// expired login, a spent quota, or a missing model/endpoint. A request this one
/// journal cannot satisfy (too long, refused, malformed reply) spoils only it,
/// and a network or timeout failure is retried later.
///
/// The subscription channel wraps everything it fails with in one envelope
/// (class `subscription`, code `ai.subscription.*`), so the channel says nothing:
/// the code says what happened and the HTTP status refines `backend_rejected`.
pub(crate) fn reflection_failure(error: &ModelError) -> ReflectionFailure {
    if let Some(failure) = recovery_failure(error) {
        return failure;
    }
    if matches!(error.status, Some(401 | 403)) {
        return ReflectionFailure::Configuration;
    }
    match error.class {
        "truncated" | "invalid_response" | "context_exceeded" => ReflectionFailure::InvalidReply,
        "interrupted" | "transport" | "timeout" => ReflectionFailure::Temporary,
        // A subscription error with no recognizable envelope: assume the worst.
        "subscription" => ReflectionFailure::Configuration,
        _ if error.retryable => ReflectionFailure::Temporary,
        _ => status_failure(error.status),
    }
}

fn recovery_failure(error: &ModelError) -> Option<ReflectionFailure> {
    let recovery = error.recovery.as_ref()?;
    if recovery.code.starts_with("ai.config") {
        return Some(ReflectionFailure::Configuration);
    }
    let transient = recovery.context.as_ref()
        .and_then(|context| context.get("transient"))
        .and_then(serde_json::Value::as_bool) == Some(true);
    match recovery.code.as_str() {
        // A transport fault or a retryable refresh status can clear on its own.
        _ if transient => Some(ReflectionFailure::Temporary),
        // The backend refused this request, or its reply was unusable (no status).
        "ai.subscription.backend_rejected" => Some(match error.status {
            Some(401 | 403) => ReflectionFailure::Configuration,
            None => ReflectionFailure::InvalidReply,
            status => status_failure(status),
        }),
        // needs_relogin, quota_exhausted, login/vault/account problems.
        code if code.starts_with("ai.subscription.") => Some(ReflectionFailure::Configuration),
        _ => None,
    }
}

fn status_failure(status: Option<u16>) -> ReflectionFailure {
    match status {
        // Model or endpoint not found, a dead billing account, an exhausted
        // quota: every journal fails alike, so pause instead of burning attempts.
        Some(402 | 404 | 410 | 429) => ReflectionFailure::Configuration,
        Some(408) => ReflectionFailure::Temporary,
        Some(status) if (400..500).contains(&status) => ReflectionFailure::InvalidReply,
        _ => ReflectionFailure::Configuration,
    }
}

async fn reflection_text(
    model: &dyn LanguageModel, request: CompletionRequest,
) -> Result<String, ReflectionFailure> {
    let response = tokio::time::timeout(Duration::from_secs(90), model.complete(request))
        .await.map_err(|_| ReflectionFailure::Temporary)?
        .map_err(|error| reflection_failure(&error))?;
    let note = response.content.trim();
    if note.is_empty() || note.chars().count() > 400 {
        return Err(ReflectionFailure::InvalidReply);
    }
    Ok(note.to_owned())
}

async fn add_reflection(
    db: &AppDb, job: &BackgroundJob, worker: &str, vault: &AppVault,
    journal: &ielts_domain::DailyJournal, request: CompletionRequest,
) -> DbResult<()> {
    let target = crate::ai::bind_default_provider(db, vault);
    let revision = match &target {
        Ok(binding) => binding.revision.clone(),
        Err(_) => {
            // A day first published offline has spent no attempt. A configured
            // but unreadable target can still be backed off by its local revision.
            let Some(revision) = db.with_conn(background_jobs::reflection_revision)? else { return Ok(()) };
            revision
        }
    };
    if !db.with_conn(|conn| background_jobs::reserve_daily_reflection(
        conn, job, worker, journal, &revision, &chrono::Utc::now().to_rfc3339(),
    ))? {
        return Ok(());
    }
    let manual = worker == "manual-dream";
    let journal_id = journal.id.clone();
    let job_id = job.id.clone();
    let owner = worker.to_owned();
    let model = target.as_ref().map_err(|error| match error {
        DbError::Validation(_) => ReflectionFailure::Configuration,
        _ => ReflectionFailure::Temporary,
    }).and_then(|binding| {
        binding.runtime(db, vault, None, move |conn| {
            if !manual && !background_jobs::automatic_learning_enabled(conn)? { return Ok(false) }
            Ok(conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM background_jobs b JOIN daily_journals j
                 ON j.id=json_extract(b.checkpoint_json,'$.journalId')
                 WHERE b.id=?1 AND b.status='running' AND b.locked_by=?2 AND j.id=?3
                   AND j.status='published' AND j.rendered_markdown IS NULL
                   AND j.source_hash=json_extract(b.checkpoint_json,'$.sourceHash'))",
                rusqlite::params![job_id, owner, journal_id], |row| row.get(0),
            )?)
        }).map_err(|_| ReflectionFailure::Temporary)
    });
    let result = match model {
        Ok(model) => reflection_text(&model.with_transport_retries(0), request).await,
        Err(reason) => Err(reason),
    };
    db.with_conn(|conn| {
        let result = if result.is_ok() && (!target.as_ref().is_ok_and(|binding| binding.current(conn).unwrap_or(false))
            || (!manual && !background_jobs::automatic_learning_enabled(conn)?))
        {
            Err(ReflectionFailure::Temporary)
        } else {
            result
        };
        background_jobs::finish_daily_reflection(
            conn, job, worker, journal, &chrono::Utc::now().to_rfc3339(), result.as_deref().map_err(|e| *e),
        )
    })
}

/// Publish and bind the facts before networking. Optional commentary has its
/// own durable attempt budget under this lease.
pub(crate) async fn run_daily_journal(
    db: &AppDb, job: &BackgroundJob, worker: &str, vault: &AppVault,
) -> DbResult<String> {
    run_journal_with_prepared_facts(db, job, worker, vault, None).await
}

async fn run_journal_with_prepared_facts(
    db: &AppDb, job: &BackgroundJob, worker: &str, vault: &AppVault, prepared: Option<&str>,
) -> DbResult<String> {
    let day = job_day(job)?;
    let journal = db.with_conn(|conn| {
        if let Some(id) = prepared {
            if let Some(journal) = ielts_db::load_latest_journal(conn, "local", &day)?
                .filter(|journal| journal.id == id && journal.status == ielts_domain::DailyJournalStatus::Published)
            {
                return Ok(journal);
            }
        }
        ielts_db::ensure_journal(conn, "local", &day)
    })?;
    journal_binding(db, &day, &journal.id, &job.id, worker)?;
    if let Some(request) = reflection_request(&journal) {
        add_reflection(db, job, worker, vault, &journal, request).await?;
    }
    let closed = db.with_conn(|conn| {
        background_jobs::finish_bound_daily_job(conn, &job.id, worker, &chrono::Utc::now().to_rfc3339())
    })?;
    if !closed {
        return Err(DbError::Validation("daily job lease lost before completion".into()));
    }
    Ok(journal.id)
}

/// Use the same inclusive, whole-second precision as WeeklyWindow::token.
/// A Friday catch-up must not consume this week's Monday-Friday observations.
/// The live preview still uses the actual time.
fn weekly_cutoff<Tz: chrono::TimeZone>(now: &DateTime<Tz>) -> Option<DateTime<Tz>> {
    if is_weekend(now) {
        return Some(now.clone());
    }
    let days = u64::from(now.weekday().number_from_monday());
    let sunday = now.date_naive().checked_sub_days(chrono::Days::new(days))?;
    now.timezone().from_local_datetime(&sunday.and_hms_opt(23, 59, 59)?).latest()
}

fn weekly_window_due<Tz: chrono::TimeZone>(
    db: &AppDb,
    now: &DateTime<Tz>,
) -> DbResult<Option<WeeklyWindow>> {
    if !db.with_conn(background_jobs::automatic_learning_enabled)? {
        return Ok(None);
    }
    let last_end = db.with_conn(|conn| ielts_db::last_weekly_window_end(conn, "local"))?;
    let Some(cutoff) = weekly_cutoff(now) else { return Ok(None) };
    let Some(window) = plan_weekly_window(&cutoff, last_end) else { return Ok(None) };
    let since = local_day_start_utc(now).to_rfc3339();
    let (completed, attempted_today, failures) = db.with_conn(|conn| {
        Ok((
            ielts_db::weekly_run_completed(conn, "local", &window.key)?,
            ielts_db::weekly_attempted_since(conn, "local", &window.key, &since)?,
            ielts_db::weekly_failed_attempt_count(conn, "local", &window.key)?,
        ))
    })?;
    Ok(weekly_attempt_due(completed, attempted_today, failures).then_some(window))
}

/// Let go of what the learner has outgrown or what has expired (`ielts_db::
/// sweep_forgotten_memories`): the deterministic half of the weekly pass. It
/// writes memory, but only archives, only by the three fixed rules, and only here,
/// so the weekly pass stays the single writer of long-term memory. A failure is
/// logged and never stops the pass: forgetting is housekeeping, and the next run
/// does the same job.
fn forget_before_weekly(db: &AppDb, now: DateTime<chrono::Utc>) -> Option<ielts_db::ForgetReport> {
    match db.with_conn(|conn| ielts_db::sweep_forgotten_memories(conn, "local", now)) {
        Ok(report) => {
            if report.total() > 0 {
                tracing::info!(
                    expired = report.expired.len(),
                    improved = report.improved.len(),
                    stale = report.stale.len(),
                    "memories forgotten by the weekly pass"
                );
            }
            Some(report)
        }
        Err(error) => {
            tracing::warn!(%error, "memory forgetting failed; the weekly pass goes on");
            None
        }
    }
}

/// Weekend housekeeping still runs on thin weeks. On a weekday, a missed
/// weekend with insufficient evidence must not repeatedly age live memory.
fn weekly_due_after_forgetting<Tz: chrono::TimeZone>(
    db: &AppDb, now: &DateTime<Tz>, allowed: impl Fn() -> bool,
) -> DbResult<Option<WeeklyWindow>> {
    if !allowed() { return Ok(None) }
    let Some(window) = weekly_window_due(db, now)? else { return Ok(None) };
    let ready = weekly_has_evidence(db, &window)?;
    if !allowed() || !db.with_conn(background_jobs::automatic_learning_enabled)? {
        return Ok(None);
    }
    if ready || is_weekend(now) {
        forget_before_weekly(db, now.with_timezone(&chrono::Utc));
    }
    Ok(ready.then_some(window))
}

fn weekly_attempt_due(completed: bool, attempted_today: bool, failures: usize) -> bool {
    !completed && !attempted_today && failures < WEEKLY_MAX_FAILED_ATTEMPTS
}

/// Whether the window holds enough scored observations to be worth a model call.
/// A thin window is not recorded as a run: it simply keeps growing (up to the
/// 28-day cap) until it has something to say.
fn weekly_has_evidence(db: &AppDb, window: &WeeklyWindow) -> DbResult<bool> {
    db.with_conn(|conn| ielts_db::weekly_observation_count(conn, "local", window.start, window.end))
        .map(|count| count >= ielts_db::WEEKLY_MIN_OBSERVATIONS)
}

/// Record a failed weekly attempt (anchored on the journal of the window's end
/// day) so the weekend is retried on a later day instead of being treated as an
/// empty success. `attempt_started` is when this attempt began: a run the
/// consolidation already marked failed since then is the same attempt and is
/// reused, so one attempt never counts twice against the retry cap.
pub(crate) fn record_weekly_failure(
    db: &AppDb,
    window: &WeeklyWindow,
    error: &serde_json::Value,
    attempt_started: &str,
) -> DbResult<()> {
    let journal_id = ensure_journal(db, &window.anchor_day())?;
    let now = chrono::Utc::now().to_rfc3339();
    // The failed run commits on its own: it is what bounds retries to one a day,
    // and it does not close the window, so a missing report costs nothing lasting.
    let run_id = db.with_conn(|conn| {
        match ielts_db::weekly_failed_run_since(conn, "local", &window.key, attempt_started)? {
            Some(id) => Ok(id),
            None => Ok(ielts_db::record_failed_weekly_run(conn, "local", &journal_id, &window.key, error, &now)?.id),
        }
    })?;
    // The blocks are final either way; only the narrative is owed a retry.
    let local = crate::app::clock::now();
    let report = weekly_report_without_narrative(db, window, WeeklyReportState::NarrativeFailed, local)?;
    db.with_conn(|conn| ielts_db::put_weekly_report(conn, "local", &run_id, &report, *local.offset(), &now))
}

/// Close a due window without a model (none configured): its blocks become the
/// week's final report, and the next window starts after it. The report is built
/// first and stored in the same transaction as the run that closes the window,
/// so a report that cannot be built or stored leaves the window due.
fn record_weekly_without_ai(
    db: &AppDb, window: &WeeklyWindow, allowed: impl Fn() -> bool,
) -> DbResult<bool> {
    if !allowed() { return Ok(false) }
    let journal_id = ensure_journal(db, &window.anchor_day())?;
    let now = chrono::Utc::now().to_rfc3339();
    let local = crate::app::clock::now();
    let mut report = weekly_report_without_narrative(db, window, WeeklyReportState::FinalNoAi, local)?;
    db.with_conn(|conn| {
        if !allowed() || !background_jobs::automatic_learning_enabled(conn)? {
            return Ok(false);
        }
        let tx = conn.unchecked_transaction()?;
        let run = ielts_db::record_completed_weekly_run(&tx, "local", &journal_id, window, &now)?;
        // Promotions only write memory_items/memory_relations, which the report
        // already built does not read. Append them before storing it.
        let cross_module = ielts_db::promote_cross_module_memories(&tx, "local", &now)?;
        report.memory_changes.extend(cross_module.changes);
        ielts_db::put_weekly_report(&tx, "local", &run.id, &report, *local.offset(), &now)?;
        if !allowed() { return Ok(false) }
        tx.commit()?;
        Ok(true)
    })
}

fn weekly_report_without_narrative(
    db: &AppDb,
    window: &WeeklyWindow,
    state: WeeklyReportState,
    now: DateTime<chrono::FixedOffset>,
) -> DbResult<ielts_domain::WeeklyReport> {
    crate::commands::journal::finished_report(db, window, state, now)
        .map_err(|error| DbError::Validation(error.to_string()))
}

/// The single weekly consolidation call, for the window that is due now.
/// Idempotent per weekend through the `dream_runs` receipt that
/// `run_weekly_consolidation` writes. A window with too little evidence costs
/// nothing; a failed attempt (provider, timeout, malformed model output after the
/// sidecar's own retries, sidecar) is recorded as a failed run and retried by a
/// later tick on a later day, at most once per day, until it completes; if it is
/// still failing when the next weekend arrives, that weekend's window covers
/// everything since the last completed run. Whenever the pass is due, expired and
/// outgrown memories are forgotten first (`weekly_due_after_forgetting`), model or
/// not. Returns whether a sidecar run was started.
pub(crate) async fn run_weekly_if_due(app: &tauri::AppHandle, worker: &str) -> DbResult<bool> {
    use ielts_db::{BeginAgentRunCommand, StoredAgentRunStatus};

    let sync = app.state::<crate::device_sync::SyncService>();
    let allowed = || sync.weekly_allowed();
    let db = app.state::<AppDb>();
    let vault = app.state::<AppVault>();
    // Keep the real zone's rules when computing a past Sunday across a DST change.
    let due = match super::clock::override_now() {
        Some(now) => weekly_due_after_forgetting(&db, &now, allowed),
        None => weekly_due_after_forgetting(&db, &chrono::Local::now(), allowed),
    }?;
    let Some(window) = due else { return Ok(false) };
    // Without a provider there is no narrative to write: the blocks alone close the week.
    // A vault or database read failure is not "no provider": the window stays due.
    let provider = match crate::ai::bind_default_provider(&db, &vault) {
        Ok(provider) => provider,
        Err(error) if crate::ai::is_provider_missing(&error) => {
            if record_weekly_without_ai(&db, &window, allowed)? {
                let _ = app.emit("weekly-journal-updated", ());
            }
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    let audit_run_id = format!("weekly-dream-{}", uuid::Uuid::new_v4());
    let attempt_started = chrono::Utc::now().to_rfc3339();
    let began = db.with_conn(|conn| {
        if !allowed() || !background_jobs::automatic_learning_enabled(conn)? || !provider.current(conn)? {
            return Ok(false);
        }
        ielts_db::begin_agent_run(conn, &BeginAgentRunCommand {
            id: audit_run_id.clone(),
            provider_id: provider.provider.clone(),
            model: provider.config.model.clone(),
            run_kind: ielts_domain::AgentRunKind::Dream,
        })?;
        Ok(true)
    })?;
    if !began { return Ok(false) }
    let mut audit = crate::app::run_audit::RunAuditGuard::new(
        &db,
        audit_run_id.clone(),
        StoredAgentRunStatus::Failed,
        serde_json::json!({"code": "journal.weekly_abandoned", "message": "weekly dream was abandoned before completion"}),
    );
    let runtime = app.state::<RuntimeManager>();
    let outcome = match runtime.reserve_generation(app).await {
        Ok(_) if !allowed() || !db.with_conn(background_jobs::automatic_learning_enabled)? => {
            audit.finish(StoredAgentRunStatus::Interrupted, None, None)?;
            return Ok(false);
        }
        Ok(mut reservation) => {
            let binding = serde_json::json!({"window": window.token(), "userId": "local", "workerId": worker});
            runtime.run_weekly_dream(&mut reservation, &audit_run_id, &window, binding, provider).await
        }
        Err(error) => Err(error),
    };
    let result = outcome.map_err(|error| error.to_string()).and_then(|payload| weekly_run_result(&payload));
    let failure = match &result {
        Ok(_) => None,
        Err(error) => Some(("journal.weekly_failed", error.clone())),
    };
    match failure {
        None => audit.finish(StoredAgentRunStatus::Completed, result.ok(), None)?,
        Some(_) if !allowed() || !db.with_conn(background_jobs::automatic_learning_enabled)? => {
            audit.finish(StoredAgentRunStatus::Interrupted, None, None)?;
            return Ok(false);
        }
        Some((code, message)) => {
            let error = serde_json::json!({"code": code, "message": message});
            // Same-day retries are bounded by this failed run row.
            record_weekly_failure(&db, &window, &error, &attempt_started)?;
            audit.finish(StoredAgentRunStatus::Failed, None, Some(error))?;
        }
    }
    let _ = app.emit("weekly-journal-updated", ());
    Ok(true)
}

/// The sidecar's `dream.weekly` result, or why the attempt failed. A fallback
/// means it never reached the authoritative write: no report exists, so the
/// attempt is recorded as failed and a later day retries it.
fn weekly_run_result(payload: &serde_json::Value) -> Result<serde_json::Value, String> {
    let result = payload.get("result").cloned().ok_or_else(|| "weekly result is missing".to_string())?;
    match result.get("fallbackReason").and_then(serde_json::Value::as_str) {
        Some(reason) if !reason.is_empty() => Err(format!("weekly fallback: {reason}")),
        _ => Ok(result),
    }
}

async fn execute(
    app: &tauri::AppHandle, job: &BackgroundJob, worker: &str, prepared: Option<&str>,
) -> DbResult<()> {
    let db = app.state::<AppDb>();
    if !db.with_conn(background_jobs::automatic_learning_enabled)? {
        db.with_conn(|conn| background_jobs::pause_owned_daily_job(conn, &job.id, worker, &chrono::Utc::now().to_rfc3339()))?;
        return Ok(());
    }
    let result = run_journal_with_prepared_facts(&db, job, worker, &app.state::<AppVault>(), prepared).await;
    let _ = app.emit("daily-journal-updated", ());
    result.map(|_| ())
}

/// Age-based cleanup of operational traces (class D). Raw data is never pruned
/// here; see `ielts_db::safety`.
fn prune_operational(db: &AppDb) {
    let now = chrono::Utc::now();
    match db.with_conn(|conn| ielts_db::prune_operational_records(conn, now, ielts_db::OPERATIONAL_RETENTION_DAYS)) {
        Ok(report) if report.total() > 0 => tracing::info!(removed = report.total(), "operational records pruned"),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "operational record prune failed"),
    }
}

/// Retry pace after a failed snapshot attempt.
const SNAPSHOT_RETRY: Duration = Duration::from_secs(30 * 60);

/// When the daily snapshot last succeeded (local day) and was last attempted.
#[derive(Default)]
struct SnapshotSchedule {
    done_day: Option<chrono::NaiveDate>,
    last_attempt: Option<Instant>,
}

impl SnapshotSchedule {
    fn due(&self, today: chrono::NaiveDate) -> bool {
        self.done_day != Some(today)
            && self.last_attempt.is_none_or(|last| last.elapsed() >= SNAPSHOT_RETRY)
    }
}

/// Once per local day: the daily snapshot, its weekly copy and the mirror. The
/// day counts as done only on success; a failure is a warning and is retried
/// no sooner than [`SNAPSHOT_RETRY`] later. The worker never depends on it.
fn snapshot_once_per_day(app: &tauri::AppHandle, schedule: &mut SnapshotSchedule) {
    let now = chrono::Local::now();
    if !schedule.due(now.date_naive()) {
        return;
    }
    schedule.last_attempt = Some(Instant::now());
    let db = app.state::<AppDb>();
    let paths = app.state::<AppPaths>();
    match super::backup_safety::run_daily_snapshot(&db, &paths, now) {
        Ok(()) => schedule.done_day = Some(now.date_naive()),
        Err(error) => tracing::warn!(%error, "daily snapshot failed; will retry"),
    }
}

#[derive(Default)]
struct DailySchedule {
    scanned_day: Option<(chrono::NaiveDate, i32)>,
    last_lease_recovery: Option<Instant>,
    prepared: std::collections::HashMap<String, String>,
}

fn scan_day(now: &DateTime<chrono::FixedOffset>) -> (chrono::NaiveDate, i32) {
    (now.date_naive(), now.offset().local_minus_utc())
}

/// One concurrent submission gets an immediate retry. A busy database
/// defers the rest until the next worker tick instead of spinning.
async fn retry_daily_scan<T, F>(mut scan: impl FnMut() -> F) -> DbResult<Option<T>>
where
    F: std::future::Future<Output = DbResult<Option<T>>>,
{
    for _ in 0..2 {
        if let Some(result) = scan().await? { return Ok(Some(result)) }
    }
    Ok(None)
}

impl DailySchedule {
    async fn claim(
        &mut self,
        db: &AppDb,
        now: DateTime<chrono::Utc>,
        worker: &str,
    ) -> DbResult<Option<BackgroundJob>> {
        // Use one instant for the scan marker and the database's local cutoff.
        let today = scan_day(&now.with_timezone(&chrono::Local).fixed_offset());
        let now = now.to_rfc3339();
        if super::take_daily_rescan() {
            self.scanned_day = None;
        }
        let full = self.scanned_day != Some(today);
        if full || self.last_lease_recovery.is_none_or(|last| last.elapsed() >= Duration::from_secs(60)) {
            let enabled = db.with_conn(|conn| {
                background_jobs::recover_daily_leases(conn, &now, 300)?;
                background_jobs::automatic_learning_enabled(conn)
            })?;
            self.last_lease_recovery = Some(Instant::now());
            if full || !enabled { self.prepared.clear(); }
            if !enabled {
                self.scanned_day = None;
                return Ok(None);
            }
            self.scanned_day = None;
            let Some(jobs) = retry_daily_scan(|| db.scan_closed_days(&now, full)).await? else {
                return Ok(None);
            };
            if super::take_daily_rescan() { return Ok(None) }
            self.prepared.extend(jobs);
            self.scanned_day = Some(today);
        }
        db.with_conn(|conn| background_jobs::claim_closed_daily_job(conn, &now, worker))
    }
}

/// Spawn only after startup business recovery. The host aborts the handle on
/// Exit; durable leases retain the receipt.
pub(crate) fn start(app: tauri::AppHandle) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        let worker = format!("daily-worker-{}", uuid::Uuid::new_v4());
        // Neither a slow daily provider nor a long catch-up queue should hold
        // up the weekly pass. Both futures are cancelled by the same exit handle.
        tokio::join!(daily_loop(&app, &worker), maintenance_loop(&app, &worker));
    })
}

async fn daily_loop(app: &tauri::AppHandle, worker: &str) {
    let db = app.state::<AppDb>();
    let mut schedule = DailySchedule::default();
    loop {
        match schedule.claim(&db, chrono::Utc::now(), worker).await {
            Ok(Some(job)) => {
                let prepared = schedule.prepared.remove(&job.id);
                if let Err(error) = execute(app, &job, worker, prepared.as_deref()).await {
                    record_daily_failure(&db, &job, worker, &error);
                }
                tokio::task::yield_now().await;
                continue;
            }
            Ok(None) => (),
            Err(error) => tracing::warn!(%error, "automatic daily scan failed"),
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

fn record_daily_failure(db: &AppDb, job: &BackgroundJob, worker: &str, error: &DbError) {
    tracing::warn!(job_id = %job.id, %error, "automatic daily job failed");
    if let Err(receipt_error) = db.with_conn(|conn| {
        background_jobs::fail_job(conn, &job.id, worker, &chrono::Utc::now().to_rfc3339(), &error.to_string(), 60)
    }) {
        tracing::error!(%receipt_error, "could not persist daily failure receipt");
    }
}

fn checkpoint_idle(db: &AppDb) -> bool {
    let connection = db.shared_connection();
    let Ok(guard) = connection.try_lock() else { return false };
    let checkpoint = guard.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
        Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))
    });
    matches!(checkpoint, Ok((0,frames,done)) if frames == done)
}

async fn maintenance_loop(app: &tauri::AppHandle, worker: &str) {
    let db = app.state::<AppDb>();
    let sync = app.state::<crate::device_sync::SyncService>();
    let mut weekly_check: Option<(chrono::NaiveDate, Instant)> = None;
    let mut last_prune: Option<Instant> = None;
    let mut checkpoint_due = false;
    let mut snapshots = SnapshotSchedule::default();
    loop {
        crate::commands::memory_card::save_due_notebook_preferences(db.inner(), chrono::Utc::now());
        snapshot_once_per_day(app, &mut snapshots);
        if last_prune.is_none_or(|last| last.elapsed() >= OPERATIONAL_PRUNE_INTERVAL) {
            last_prune = Some(Instant::now());
            prune_operational(&db);
            checkpoint_due = true;
        }
        if checkpoint_due && checkpoint_idle(&db) {
            let file = app.state::<AppPaths>().diagnostics.join("storage-maintained");
            let _ = std::fs::write(file, chrono::Utc::now().to_rfc3339());
            checkpoint_due = false;
        }
        let today = crate::app::clock::now().date_naive();
        if !sync.weekly_allowed() {
            // Waiting for startup options or a paused device must not consume
            // the first check. Keep unrelated maintenance on its normal clock.
            weekly_check = None;
            tokio::select! {
                _ = sync.weekly_resumed() => (),
                _ = tokio::time::sleep(Duration::from_secs(60)) => (),
            }
            continue;
        }
        if weekly_check.is_none_or(|(day, last)| day != today || last.elapsed() >= WEEKLY_CHECK_INTERVAL) {
            weekly_check = Some((today, Instant::now()));
            if let Err(error) = run_weekly_if_due(app, worker).await {
                tracing::warn!(%error, "weekly dream failed");
            }
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeZone, Utc};

    #[test]
    fn a_rejected_subscription_is_a_configuration_failure_even_when_marked_retryable() {
        let classed = |class, retryable| ModelError::classed("m", retryable, class);
        // No recognizable envelope: assume the worst.
        assert_eq!(reflection_failure(&classed("subscription", true)), ReflectionFailure::Configuration);
        assert_eq!(reflection_failure(&classed("subscription", false)), ReflectionFailure::Configuration);
        assert_eq!(reflection_failure(&classed("timeout", true)), ReflectionFailure::Temporary);
        assert_eq!(reflection_failure(&classed("http_5xx", true)), ReflectionFailure::Temporary);
        assert_eq!(reflection_failure(&classed("truncated", false)), ReflectionFailure::InvalidReply);
    }

    #[test]
    fn one_oversized_journal_does_not_stop_every_reflection() {
        let too_long = ModelError::provider_context_exceeded("private detail", 400);
        assert_eq!(reflection_failure(&too_long), ReflectionFailure::InvalidReply);
        let refused = ModelError::http_status("private detail", false, 422);
        assert_eq!(reflection_failure(&refused), ReflectionFailure::InvalidReply);
        let bad_request = ModelError::http_status("private detail", false, 400);
        assert_eq!(reflection_failure(&bad_request), ReflectionFailure::InvalidReply);
        for status in [401, 403, 404, 410] {
            let rejected = ModelError::http_status("private detail", false, status);
            assert_eq!(reflection_failure(&rejected), ReflectionFailure::Configuration);
        }
        for status in [402, 429] {
            let exhausted = ModelError::http_status("private detail", false, status);
            assert_eq!(reflection_failure(&exhausted), ReflectionFailure::Configuration);
        }
        let timed_out = ModelError::http_status("private detail", false, 408);
        assert_eq!(reflection_failure(&timed_out), ReflectionFailure::Temporary);
    }

    fn test_db(name: &str) -> (tempfile::TempDir, AppDb) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        let mut conn = ielts_db::open_connection(&ielts_db::DbOpenOptions::create(&path)).unwrap();
        ielts_db::migrate(&mut conn).unwrap();
        (dir, AppDb::from_test_connection(conn, path))
    }

    fn claimed_daily_job(db: &AppDb, day: &str, worker: &str) -> BackgroundJob {
        db.with_conn(|conn| {
            let id = background_jobs::enqueue_job(conn, "daily_journal", "local", "2026-10-02T00:00:00Z", 5,
                Some(&format!("daily_journal:local:{day}")), None)?;
            background_jobs::claim_job_by_id(conn, &id, "2026-10-02T00:00:00Z", worker)?;
            Ok(background_jobs::load_job(conn, &id)?.unwrap())
        }).unwrap()
    }

    #[test]
    fn automatic_window_is_strict_and_local_only() {
        assert!(valid_local_window("local", "2026-10-01"));
        for (user, day) in [
            ("u2", "2026-10-01"),
            ("local", "2026-02-30"),
            ("local", "2026-1-1"),
        ] {
            assert!(!valid_local_window(user, day));
        }
    }

    #[tokio::test]
    async fn a_busy_calendar_scan_retries_once_and_rechecks_a_zone_change() {
        let utc = DateTime::parse_from_rfc3339("2026-10-12T10:00:00Z").unwrap();
        let beijing = utc.with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap());
        assert_eq!(utc.date_naive(), beijing.date_naive());
        assert_ne!(scan_day(&utc), scan_day(&beijing));
        for stable_at in [1, 2, 3] {
            let mut attempts = 0;
            let finished = retry_daily_scan(|| {
                attempts += 1;
                std::future::ready(Ok((attempts == stable_at).then_some(attempts)))
            }).await.unwrap();
            assert_eq!(attempts, stable_at.min(2));
            assert_eq!(finished, (stable_at <= 2).then_some(stable_at));
        }
    }

    #[tokio::test]
    async fn empty_days_complete_without_a_model_or_dream() {
        let (_dir, db) = test_db("daily.db");
        let id = ensure_journal(&db, "2026-10-01").unwrap();
        assert_eq!(id, ensure_journal(&db, "2026-10-01").unwrap());

        let job = claimed_daily_job(&db, "2026-10-01", "test-worker");
        let vault = AppVault::open(&crate::app::state::test_support::test_paths(_dir.path())).unwrap();
        assert_eq!(run_daily_journal(&db, &job, "test-worker", &vault).await.unwrap(), id);
        db.with_conn(|conn| {
            assert_eq!(background_jobs::load_job(conn, &job.id)?.unwrap().status, "completed");
            // No dream run, no candidate, no model audit row: just the journal.
            for table in ["dream_runs", "agent_runs"] {
                let rows: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))?;
                assert_eq!(rows, 0, "{table}");
            }
            Ok(())
        }).unwrap();
    }

    struct ReflectionModel;

    struct BrokenReflection(bool);

    #[async_trait::async_trait]
    impl LanguageModel for BrokenReflection {
        async fn complete(&self, _: CompletionRequest)
            -> Result<ielts_application::CompletionResponse, ielts_application::ModelError>
        {
            if self.0 {
                return Err(ielts_application::ModelError::http_status("private provider detail", false, 401));
            }
            Ok(ielts_application::CompletionResponse {
                content: "长".repeat(401), model: "test".into(), latency_ms: 1,
                usage: None, provider_request_id: None,
            })
        }
    }

    #[tokio::test]
    async fn credentials_wait_for_configuration_and_oversized_notes_have_bounded_retries() {
        let request = || CompletionRequest { messages: Vec::new(), temperature: 0.3, cache_key: None };
        assert_eq!(reflection_text(&BrokenReflection(true), request()).await, Err(ReflectionFailure::Configuration));
        assert_eq!(reflection_text(&BrokenReflection(false), request()).await, Err(ReflectionFailure::InvalidReply));
    }

    #[async_trait::async_trait]
    impl LanguageModel for ReflectionModel {
        async fn complete(&self, request: CompletionRequest)
            -> Result<ielts_application::CompletionResponse, ielts_application::ModelError>
        {
            let data = &request.messages[1].content;
            assert!(data.contains("reading"));
            for private in ["stale-asset", "Stale", "FALSE", "stale-attempt", "memoryEvents"] {
                assert!(!data.contains(private));
            }
            Ok(ielts_application::CompletionResponse {
                content: "先定位原文。".into(), model: "test".into(), latency_ms: 1,
                usage: None, provider_request_id: None,
            })
        }
    }

    #[tokio::test]
    async fn a_stored_journal_is_replaced_once_new_practice_lands() {
        let (dir, db) = test_db("stale.db");
        // The submit happens "now"; check the UTC and local day alike.
        let days = [Utc::now().date_naive(), chrono::Local::now().date_naive()]
            .map(|day| day.format("%Y-%m-%d").to_string());
        let before = days.clone().map(|day| ensure_journal(&db, &day).unwrap());

        let path = dir.path().join("asset.json");
        std::fs::write(&path, serde_json::to_vec(&serde_json::json!({
            "examId": "stale-asset", "meta": {"title": "Stale", "category": "P1"},
            "questionCount": 1, "questionOrder": ["q1"], "answerKey": {"q1": "TRUE"},
            "questionGroups": [{"kind": "tfng", "questionIds": ["q1"]}]
        })).unwrap()).unwrap();
        db.with_conn(|conn| {
            let asset = ielts_db::import_asset_payload_file(conn, &path)?;
            ielts_db::submit_reading_attempt(conn, &ielts_db::ReadingSubmitCommand {
                attempt_id: "stale-attempt".into(),
                asset_id: "stale-asset".into(),
                asset_revision: Some(asset.schema_version),
                asset_fingerprint: Some(asset.fingerprint),
                answers: serde_json::json!({"q1": "FALSE"}),
                marked_questions: vec![],
                question_timeline: vec![],
                duration_ms: Some(900),
                title_snapshot: Some("Stale".into()),
                idempotency_key: "stale-submit".into(),
            })?;
            Ok(())
        }).unwrap();

        let fresh = days.clone().map(|day| {
            let id = ensure_journal(&db, &day).unwrap();
            db.with_conn(|conn| ielts_db::load_latest_journal(conn, "local", &day)).unwrap()
                .filter(|journal| journal.id == id).unwrap()
        });
        // The day holding the submit gets a new version whose skill section was
        // projected from the new practice, not the stale derived rows.
        assert!(fresh.iter().zip(&before).any(|(journal, old)| journal.id != *old
            && journal.version == 2
            && !journal.facts.today_observation_ids.is_empty()
            && !journal.facts.skill_deltas.is_empty()));
        for (journal, day) in fresh.iter().zip(&days) {
            assert_eq!(ensure_journal(&db, day).unwrap(), journal.id);
        }

        // Read-only publication cannot suppress the next day's model pass.
        let journal = &fresh[1];
        let request = reflection_request(journal).expect("submitted reading practice");
        db.with_conn(|conn| {
            ielts_db::upsert_ai_config(conn, &ielts_domain::dto::AiConfigDto {
                id: "test".into(), config_name: "test".into(), provider: "openai".into(),
                protocol: Default::default(), credential: Default::default(),
                base_url: "https://example.invalid".into(), default_model: "test".into(),
                is_default: true, is_enabled: true, has_secret: false,
            })?;
            ielts_db::put_secret_ref(conn, &ielts_db::ai_secret_name("test"), "fixture-only")?;
            Ok(())
        }).unwrap();
        let now = Utc::now();
        let tomorrow = now + chrono::Duration::hours(26);
        let mut schedule = DailySchedule::default();
        assert!(schedule.claim(&db, now, "test-worker").await.unwrap().is_none());
        let job = schedule.claim(&db, tomorrow, "test-worker").await.unwrap().unwrap();
        assert_eq!(job_day(&job).unwrap(), days[1]);
        journal_binding(&db, &days[1], &journal.id, &job.id, "test-worker").unwrap();
        let note = reflection_text(&ReflectionModel, request).await.unwrap();
        db.with_conn(|conn| {
            let revision = background_jobs::reflection_revision(conn)?.unwrap();
            assert!(background_jobs::reserve_daily_reflection(
                conn, &job, "test-worker", journal, &revision, &tomorrow.to_rfc3339(),
            )?);
            background_jobs::finish_daily_reflection(conn, &job, "test-worker", journal, &tomorrow.to_rfc3339(), Ok(&note))
        }).unwrap();
        // A crash between the successful note and closing the facts receipt
        // now recovers both without needing a second claim or a model call.
        let mut restart = DailySchedule::default();
        assert!(restart.claim(&db, tomorrow + chrono::Duration::minutes(6), "retry").await.unwrap().is_none());
        let recovered = db.with_conn(|conn| background_jobs::load_job(conn, &job.id)).unwrap().unwrap();
        assert_eq!(recovered.status, "completed");
        assert_eq!(recovered.attempts, 1);
        let saved = db.with_conn(|conn| ielts_db::ensure_journal(conn, "local", &days[1])).unwrap();
        assert_eq!(saved.rendered_markdown.as_deref(), Some("先定位原文。"));
        assert_eq!(saved.facts, journal.facts);
        assert!(reflection_request(&saved).is_none());
        assert!(DailySchedule::default().claim(&db, tomorrow + chrono::Duration::minutes(7), "last").await.unwrap().is_none());
    }

    #[test]
    fn concurrent_readers_and_writes_never_publish_a_stale_or_duplicate_version() {
        let (_dir, db) = test_db("race.db");
        let db = std::sync::Arc::new(db);
        let day = "2026-10-01";
        let writer = {
            let db = db.clone();
            std::thread::spawn(move || {
                for index in 0..40 {
                    db.with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO attempts
                               (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
                             VALUES (?1, 'reading', 'single', 'completed', '2026-10-01T12:00:00Z', 1000, 2,
                                     '2026-10-01T12:00:00Z', '2026-10-01T12:00:00Z')",
                            [format!("race-{index}")],
                        )?;
                        Ok(())
                    }).unwrap();
                }
            })
        };
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let db = db.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        ensure_journal(&db, day).unwrap();
                    }
                })
            })
            .collect();
        writer.join().unwrap();
        readers.into_iter().for_each(|reader| reader.join().unwrap());

        let latest = ensure_journal(&db, day).unwrap();
        db.with_conn(|conn| {
            let journal = ielts_db::load_latest_journal(conn, "local", day)?.unwrap();
            assert_eq!(journal.id, latest);
            assert_eq!(journal.facts.attempts_count, 40, "the newest version saw every write");
            let duplicate_versions: i64 = conn.query_row(
                "SELECT COUNT(*) FROM daily_journals newer
                 JOIN daily_journals older
                   ON older.user_id = newer.user_id
                  AND older.journal_date = newer.journal_date
                  AND older.version = newer.version - 1
                  AND older.source_hash = newer.source_hash
                 WHERE newer.user_id = 'local' AND newer.journal_date = ?1",
                [day],
                |row| row.get(0),
            )?;
            assert_eq!(duplicate_versions, 0, "a version republished unchanged facts");
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn a_worker_retry_completes_the_same_journal_version() {
        let (_dir, db) = test_db("retry.db");
        let job = claimed_daily_job(&db, "2026-10-01", "worker-one");
        db.with_conn(|conn| {
            background_jobs::fail_job(conn, &job.id, "worker-one", "2026-10-02T00:00:00Z", "retry", 0)?;
            background_jobs::claim_job_by_id(conn, &job.id, "2026-10-02T00:00:00Z", "worker-two")?;
            Ok(())
        }).unwrap();
        let retry = db.with_conn(|conn| Ok(background_jobs::load_job(conn, &job.id)?.unwrap())).unwrap();
        let vault = AppVault::open(&crate::app::state::test_support::test_paths(_dir.path())).unwrap();
        let journal = run_daily_journal(&db, &retry, "worker-two", &vault).await.unwrap();
        assert_eq!(journal, ensure_journal(&db, "2026-10-01").unwrap());
        db.with_conn(|conn| {
            let completed = background_jobs::load_job(conn, &job.id)?.unwrap();
            assert_eq!(completed.status, "completed");
            let checkpoint = completed.checkpoint_json.unwrap();
            assert_eq!(checkpoint["journalId"].as_str(), Some(journal.as_str()));
            assert_eq!(checkpoint["workerId"].as_str(), Some("worker-two"));
            Ok(())
        }).unwrap();
        // A worker that does not own the lease cannot close the job.
        let stolen = claimed_daily_job(&db, "2026-10-02", "worker-one");
        assert!(run_daily_journal(&db, &stolen, "worker-two", &vault).await.is_err());
    }

    fn at(offset_hours: i32, value: &str) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(offset_hours * 3600).unwrap()
            .from_utc_datetime(&DateTime::parse_from_rfc3339(value).unwrap().naive_utc())
    }

    const SATURDAY: &str = "2026-10-10T03:00:00Z"; // 11:00 local (UTC+8), ISO week 2026-W41
    const KEY: &str = "2026-W41";

    fn journal(db: &AppDb) -> String {
        ensure_journal(db, "2026-10-10").unwrap()
    }

    /// A weekly attempt that failed at `when`.
    fn fail_at(db: &AppDb, key: &str, when: &str) {
        let journal = journal(db);
        let error = serde_json::json!({"code": "journal.weekly_failed", "message": "provider timeout"});
        db.with_conn(|conn| ielts_db::record_failed_weekly_run(conn, "local", &journal, key, &error, when)).unwrap();
    }

    /// A weekly attempt that completed at `when`, covering `window`.
    fn complete_at(db: &AppDb, window: &WeeklyWindow, when: &str) {
        let journal = journal(db);
        db.with_conn(|conn| {
            let run = ielts_db::insert_dream_run(conn, "local", &journal, Some(&window.marker()))?;
            ielts_db::start_dream_run(conn, &run.id, when)?;
            ielts_db::finish_dream_run(conn, &run.id, "out", when)?;
            Ok(())
        }).unwrap();
    }

    fn due(db: &AppDb, local: &DateTime<FixedOffset>) -> Option<WeeklyWindow> {
        weekly_window_due(db, local).unwrap()
    }

    #[test]
    fn a_due_week_waits_for_device_readiness_and_rechecks_before_closing() {
        let (_dir, db) = test_db("pause.db");
        let local = at(8, SATURDAY);
        for index in 0..ielts_db::WEEKLY_MIN_OBSERVATIONS {
            seed_scored_outcome(&db, index);
        }
        expired_memory(&db, "mem-expired-scan");
        let loading = crate::device_sync::SyncService::default();
        assert!(weekly_due_after_forgetting(&db, &local, || loading.weekly_allowed()).unwrap().is_none());
        let allowed = std::cell::Cell::new(true);
        assert!(weekly_due_after_forgetting(&db, &local, || allowed.replace(false)).unwrap().is_none());
        assert_eq!(memory_status(&db, "mem-expired-scan"), "active");
        let window = weekly_due_after_forgetting(&db, &local, || true).unwrap().unwrap();
        allowed.set(true);
        assert!(!record_weekly_without_ai(&db, &window, || allowed.replace(false)).unwrap());
        db.with_conn(|conn| {
            for table in ["agent_runs", "dream_runs", "weekly_digests", "llm_invocations"] {
                let count: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
                assert_eq!(count, 0, "{table}");
            }
            Ok(())
        }).unwrap();
        assert!(record_weekly_without_ai(&db, &window, || true).unwrap());
    }

    #[test]
    fn weekdays_catch_up_only_through_the_previous_local_sunday() {
        let (_dir, db) = test_db("first.db");
        for index in 0..ielts_db::WEEKLY_MIN_OBSERVATIONS {
            seed_scored_outcome(&db, index); // Wednesday October 7
        }
        let friday = at(8, "2026-10-09T03:00:00Z");
        assert!(weekly_due_after_forgetting(&db, &friday, || true).unwrap().is_none());
        for day in 12..=16 {
            let local = at(8, &format!("2026-10-{day:02}T03:00:00Z"));
            let due = weekly_due_after_forgetting(&db, &local, || true).unwrap().unwrap();
            assert_eq!(due.key, KEY);
            assert_eq!(due.end, Utc.with_ymd_and_hms(2026, 10, 11, 15, 59, 59).unwrap());
        }
        let local = at(-5, "2027-01-04T05:01:00Z");
        let late = due(&db, &local).unwrap();
        assert_eq!(late.key, "2026-W53");
        assert_eq!(late.end, Utc.with_ymd_and_hms(2027, 1, 4, 4, 59, 59).unwrap());
        let monday = at(8, "2026-10-12T00:01:00Z");
        db.with_conn(|conn| ielts_db::upsert_setting(conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled"))).unwrap();
        assert!(weekly_due_after_forgetting(&db, &monday, || true).unwrap().is_none());
        db.with_conn(|conn| ielts_db::upsert_setting(conn, "features", "memory_auto_candidates_v1", &serde_json::json!("proposal_only"))).unwrap();
        let caught = due(&db, &monday).unwrap();
        complete_at(&db, &caught, "2026-10-12T00:02:00Z");
        assert!(due(&db, &monday).is_none());
        assert_eq!(due(&db, &at(8, "2026-10-17T00:01:00Z")).unwrap().start, caught.end);
    }

    #[test]
    fn weekend_runs_at_open_and_respects_the_learning_switch() {
        let (_dir, db) = test_db("weekend.db");
        let window = due(&db, &at(8, SATURDAY)).expect("Saturday is due");
        assert_eq!(window.key, KEY);
        assert_eq!(window.end, Utc.with_ymd_and_hms(2026, 10, 10, 3, 0, 0).unwrap());
        // No completed run: the cap still bounds the window.
        assert_eq!(window.start, window.end - chrono::Duration::days(28));
        assert!(due(&db, &at(8, "2026-10-11T03:00:00Z")).is_some(), "Sunday is due too");
        db.with_conn(|conn| {
            ielts_db::upsert_setting(conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled"))
        }).unwrap();
        assert!(due(&db, &at(8, SATURDAY)).is_none(), "paused learning costs nothing");
    }

    #[test]
    fn a_failed_weekend_is_retried_once_a_day_until_it_completes() {
        let (_dir, db) = test_db("retry.db");
        let saturday = at(8, SATURDAY);
        let window = due(&db, &saturday).unwrap();

        // Saturday fails: no second attempt that day, but Sunday tries again.
        fail_at(&db, KEY, "2026-10-10T03:05:00Z");
        assert!(due(&db, &saturday).is_none());
        let sunday = at(8, "2026-10-11T03:00:00Z");
        assert_eq!(due(&db, &sunday).unwrap().key, KEY);

        // Sunday fails too. Monday is not a weekend, yet it retries the same weekend.
        fail_at(&db, KEY, "2026-10-11T03:05:00Z");
        assert!(due(&db, &sunday).is_none());
        let monday = at(8, "2026-10-12T03:00:00Z");
        let retry = due(&db, &monday).expect("a failed weekend is retried on a weekday");
        assert_eq!(retry.key, KEY, "the retry belongs to the weekend it retries");
        // A failure moves no boundary: with no completed run the cap still bounds the window.
        assert_eq!(retry.start, retry.end - chrono::Duration::days(28));
        assert_eq!(window.start, window.end - chrono::Duration::days(28));

        // Monday succeeds: nothing more until the next weekend.
        complete_at(&db, &retry, "2026-10-12T03:06:00Z");
        for day in 12..=16 {
            assert!(due(&db, &at(8, &format!("2026-10-{day:02}T05:00:00Z"))).is_none(), "after success, day {day}");
        }
        // The next window starts where the completed one ended.
        let next = due(&db, &at(8, "2026-10-17T03:00:00Z")).unwrap();
        assert_eq!((next.key.as_str(), next.start), ("2026-W42", retry.end));
    }

    #[test]
    fn a_weekend_that_succeeded_is_not_run_again_on_monday() {
        let (_dir, db) = test_db("done.db");
        let window = due(&db, &at(8, SATURDAY)).unwrap();
        complete_at(&db, &window, "2026-10-10T03:06:00Z");
        for day in 10..=16 {
            assert!(due(&db, &at(8, &format!("2026-10-{day:02}T05:00:00Z"))).is_none(), "day {day}");
        }
    }

    #[test]
    fn failing_all_week_makes_the_next_weekend_cover_both_weeks() {
        let (_dir, db) = test_db("fold.db");
        // The last completed pass ended on Saturday 2026-10-03.
        let earlier = WeeklyWindow::new(
            "2026-W40",
            Utc.with_ymd_and_hms(2026, 9, 26, 3, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 10, 3, 3, 0, 0).unwrap(),
        );
        complete_at(&db, &earlier, "2026-10-03T03:06:00Z");

        // The weekend and the Monday after it fail, one attempt per day; then the
        // weekend is given up for the rest of the week.
        for day in 10..=12 {
            let now = at(8, &format!("2026-10-{day:02}T03:00:00Z"));
            assert_eq!(due(&db, &now).unwrap().key, KEY, "day {day}");
            fail_at(&db, KEY, &format!("2026-10-{day:02}T03:05:00Z"));
            assert!(due(&db, &now).is_none(), "one attempt per day, day {day}");
        }
        for day in 13..=16 {
            assert!(due(&db, &at(8, &format!("2026-10-{day:02}T03:00:00Z"))).is_none(), "given up, day {day}");
        }
        let failures = db.with_conn(|conn| ielts_db::weekly_failed_attempt_count(conn, "local", KEY)).unwrap();
        assert_eq!(failures, WEEKLY_MAX_FAILED_ATTEMPTS, "the failures stay in the run ledger");
        // The next Saturday is a new weekend whose window reaches back to the last success.
        let next = due(&db, &at(8, "2026-10-17T03:00:00Z")).unwrap();
        assert_eq!(next.key, "2026-W42");
        assert_eq!(next.start, earlier.end);
        assert_eq!(next.end - next.start, chrono::Duration::days(14));
        // Completing it ends the retries of the old, failed weekend for good.
        complete_at(&db, &next, "2026-10-17T03:06:00Z");
        assert!(due(&db, &at(8, "2026-10-19T03:00:00Z")).is_none());
    }

    #[test]
    fn retries_stop_after_the_failure_cap() {
        for failures in 0..WEEKLY_MAX_FAILED_ATTEMPTS {
            assert!(weekly_attempt_due(false, false, failures));
        }
        assert!(!weekly_attempt_due(false, false, WEEKLY_MAX_FAILED_ATTEMPTS), "capped");
        assert!(!weekly_attempt_due(false, true, 1), "once per local day");
        assert!(!weekly_attempt_due(true, false, 0), "completed");
    }

    /// An inferred memory that expired the day before the Saturday pass.
    fn expired_memory(db: &AppDb, id: &str) {
        db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,created_by,content_hash,valid_to,last_observed_at,created_at,updated_at)
                 VALUES (?1,'local','strategy','activity:reading',?1,'label','该学习者需要先确认证据。','active','consolidated','weekly_dream',?1,'2026-10-09T03:00:00Z','2026-10-01T00:00:00Z','2026-09-09T00:00:00Z','2026-09-09T00:00:00Z')",
                [id],
            )?;
            Ok(())
        }).unwrap();
    }

    fn memory_status(db: &AppDb, id: &str) -> String {
        db.with_conn(|conn| Ok(conn.query_row("SELECT status FROM memory_items WHERE id = ?1", [id], |row| row.get(0))?)).unwrap()
    }

    #[test]
    fn forgetting_runs_when_the_pass_is_due_even_if_the_week_is_too_thin_for_a_model_call() {
        let (_dir, db) = test_db("forget-thin.db");
        expired_memory(&db, "mem-expired");
        let saturday = at(8, SATURDAY);

        // The week holds nothing: `run_weekly_if_due` would stop before any model call...
        assert!(weekly_due_after_forgetting(&db, &saturday, || true).unwrap().is_none());
        // ...but the cleanup, which costs nothing, has already run, with the injected clock.
        assert_eq!(memory_status(&db, "mem-expired"), "archived");
        let reason: String = db
            .with_conn(|conn| Ok(conn.query_row("SELECT reason FROM memory_mutations WHERE memory_id = 'mem-expired'", [], |row| row.get(0))?))
            .unwrap();
        assert_eq!(reason, "expired");
    }

    #[test]
    fn forgetting_belongs_to_the_weekly_pass_and_waits_for_it() {
        let (_dir, db) = test_db("forget-weekday.db");
        expired_memory(&db, "mem-expired");
        // An empty weekday catch-up and paused learning both leave memory alone.
        assert!(weekly_due_after_forgetting(&db, &at(8, "2026-10-07T03:00:00Z"), || true).unwrap().is_none());
        db.with_conn(|conn| {
            ielts_db::upsert_setting(conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled"))
        }).unwrap();
        assert!(weekly_due_after_forgetting(&db, &at(8, SATURDAY), || true).unwrap().is_none());
        assert_eq!(memory_status(&db, "mem-expired"), "active");
    }

    #[test]
    fn a_forgetting_failure_never_stops_the_weekly_pass() {
        let (_dir, db) = test_db("forget-fails.db");
        expired_memory(&db, "mem-expired");
        db.with_conn(|conn| {
            conn.execute_batch(
                "CREATE TRIGGER boom BEFORE UPDATE ON memory_items BEGIN SELECT RAISE(ABORT, 'boom'); END;",
            )?;
            Ok(())
        }).unwrap();
        assert!(forget_before_weekly(&db, Utc.with_ymd_and_hms(2026, 10, 10, 3, 0, 0).unwrap()).is_none(), "logged, not raised");
        for index in 0..ielts_db::WEEKLY_MIN_OBSERVATIONS {
            seed_scored_outcome(&db, index);
        }
        let window = weekly_due_after_forgetting(&db, &at(8, SATURDAY), || true).unwrap();
        assert_eq!(window.expect("the pass is still due").key, KEY);
        assert_eq!(memory_status(&db, "mem-expired"), "active", "and nothing was half-done");

        // The next run does the job once the cause is gone, and a repeat changes nothing.
        db.with_conn(|conn| Ok(conn.execute_batch("DROP TRIGGER boom")?)).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 10, 10, 3, 0, 0).unwrap();
        assert_eq!(forget_before_weekly(&db, now).unwrap().expired, vec!["mem-expired".to_string()]);
        assert_eq!(forget_before_weekly(&db, now).unwrap().total(), 0);
    }

    #[test]
    fn a_sidecar_fallback_is_a_failed_attempt_not_a_quiet_success() {
        let success = serde_json::json!({"result": {
            "runId": "drmrun-1", "validated": 2, "rejected": 0, "accepted": 1, "fallbackReason": null
        }});
        assert!(weekly_run_result(&success).is_ok());
        let fallback = serde_json::json!({"result": {
            "runId": "", "validated": 0, "rejected": 0, "accepted": 0,
            "fallbackReason": "model_invoke_failed:ProtocolError"
        }});
        let error = weekly_run_result(&fallback).unwrap_err();
        assert!(error.contains("model_invoke_failed"), "{error}");
        assert!(weekly_run_result(&serde_json::json!({})).is_err());
    }

    fn seed_scored_outcome(db: &AppDb, index: usize) {
        db.with_conn(|conn| {
            let payload = serde_json::json!({
                "attemptId": "attempt-1", "assetId": "P1", "questionId": format!("q{index}"),
                "attemptOrdinal": 1, "isCorrect": index % 2 == 0, "questionKind": "tfng",
                "changeCount": 0, "visitCount": 1, "elapsedMs": 900, "firstTryCorrect": true
            }).to_string();
            conn.execute(
                "INSERT INTO learning_events (id, user_id, event_type, source_kind, source_id, idempotency_key,
                    activity, asset_id, attempt_id, question_id, occurred_at, payload_json,
                    schema_version, consolidation_state, sensitivity, created_at, updated_at)
                 VALUES (?1, 'local', 'reading_question_outcome', 'test', ?1, ?1, 'reading', 'P1', NULL, ?2,
                    '2026-10-07T10:00:00Z', ?3, 1, 'pending', 'normal', '2026-10-07T10:00:00Z', '2026-10-07T10:00:00Z')",
                rusqlite::params![format!("ev-{index}"), format!("q{index}"), payload],
            )?;
            Ok(())
        }).unwrap();
    }

    #[test]
    fn too_little_evidence_costs_no_model_call() {
        let (_dir, db) = test_db("evidence.db");
        let window = due(&db, &at(8, SATURDAY)).unwrap();
        assert!(!weekly_has_evidence(&db, &window).unwrap(), "no observations at all");
        for index in 0..ielts_db::WEEKLY_MIN_OBSERVATIONS - 1 {
            seed_scored_outcome(&db, index);
        }
        assert!(!weekly_has_evidence(&db, &window).unwrap());
        seed_scored_outcome(&db, ielts_db::WEEKLY_MIN_OBSERVATIONS);
        assert!(weekly_has_evidence(&db, &window).unwrap());
    }

    /// Review on #243: the no-model path closed the window before storing its
    /// report, so a failed write dropped the report and the window for good.
    #[test]
    fn a_no_model_week_whose_report_cannot_be_stored_stays_due() {
        let (_dir, db) = test_db("no-ai-fail.db");
        let window = due(&db, &at(8, SATURDAY)).unwrap();
        db.with_conn(|conn| Ok(conn.execute_batch(
            "CREATE TEMP TRIGGER fail_report BEFORE INSERT ON weekly_digests
             BEGIN SELECT RAISE(ABORT, 'injected report write failure'); END;",
        )?)).unwrap();
        assert!(record_weekly_without_ai(&db, &window, || true).is_err());
        assert!(!db.with_conn(|conn| ielts_db::weekly_run_completed(conn, "local", KEY)).unwrap());
        assert_eq!(db.with_conn(|conn| ielts_db::last_weekly_window_end(conn, "local")).unwrap(), None);
        assert!(due(&db, &at(8, SATURDAY)).is_some(), "the weekend is still owed its report");
    }

    #[test]
    fn a_consolidation_failure_and_the_worker_count_as_one_attempt() {
        let (_dir, db) = test_db("one-attempt.db");
        let window = due(&db, &at(8, SATURDAY)).unwrap();
        let count = || db.with_conn(|conn| ielts_db::weekly_failed_attempt_count(conn, "local", KEY)).unwrap();
        // Yesterday's attempt failed on its own: it stays a separate attempt.
        fail_at(&db, KEY, "2000-01-01T00:00:00Z");
        let started = chrono::Utc::now().to_rfc3339();
        // The host consolidation marks its own run failed, then the error reaches the worker.
        let journal = journal(&db);
        let error = serde_json::json!({"code": "weekly.report_failed"});
        db.with_conn(|conn| {
            let run = ielts_db::insert_dream_run(conn, "local", &journal, Some(&window.marker()))?;
            ielts_db::start_dream_run(conn, &run.id, &started)?;
            ielts_db::fail_dream_run(conn, &run.id, &error, &chrono::Utc::now().to_rfc3339())?;
            Ok(())
        }).unwrap();
        record_weekly_failure(&db, &window, &error, &started).unwrap();
        assert_eq!(count(), 2, "one earlier attempt plus this one, not three");
        // An attempt that failed before anything was recorded still leaves a row.
        record_weekly_failure(&db, &window, &error, &chrono::Utc::now().to_rfc3339()).unwrap();
        assert_eq!(count(), 3);
    }

    #[test]
    fn a_week_without_a_model_closes_with_its_blocks_and_a_failure_keeps_them() {
        let (_dir, db) = test_db("no-ai.db");
        let window = due(&db, &at(8, SATURDAY)).unwrap();
        record_weekly_without_ai(&db, &window, || true).unwrap();
        assert!(db.with_conn(|conn| ielts_db::weekly_run_completed(conn, "local", KEY)).unwrap());
        assert_eq!(db.with_conn(|conn| ielts_db::last_weekly_window_end(conn, "local")).unwrap(), Some(window.end));
        assert!(due(&db, &at(8, SATURDAY)).is_none(), "the weekend is closed");

        let error = serde_json::json!({"code": "journal.weekly_failed", "message": "provider timeout"});
        let next = WeeklyWindow::new("2026-W42", window.end, window.end + chrono::Duration::days(7));
        record_weekly_failure(&db, &next, &error, &chrono::Utc::now().to_rfc3339()).unwrap();
        assert_eq!(db.with_conn(|conn| ielts_db::weekly_failed_attempt_count(conn, "local", "2026-W42")).unwrap(), 1);
    }

    /// W3-4 audit: the no-model path builds its report before promoting, and a
    /// promotion only writes memory_items/memory_relations. The stored report
    /// must still carry it.
    #[test]
    fn a_no_model_week_reports_the_cross_module_promotion_it_made() {
        let (dir, db) = test_db("no-ai-promotion.db");
        submit_reading_practice(&db, dir.path(), "promo-attempt", "2026-10-05T09:00:00Z");
        db.with_conn(|conn| {
            for (id, scope, content) in [
                ("mem-read", "activity:reading", "Read the stem first."),
                ("mem-write", "activity:writing", "Plan before writing."),
            ] {
                conn.execute(
                    "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,first_observed_at,last_observed_at,version,created_by,content_hash,created_at,updated_at) VALUES (?1,'local','strategy',?2,'strategy.skim_stem','skim stem',?3,'active','consolidated',0.7,'baseline','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',1,'test',?4,'2026-01-01T00:00:00Z','2026-01-01T00:00:00Z')",
                    rusqlite::params![id, scope, content, format!("hash-{id}")],
                )?;
            }
            Ok(())
        })
        .unwrap();
        let window = due(&db, &at(8, SATURDAY)).unwrap();

        record_weekly_without_ai(&db, &window, || true).unwrap();

        let promoted: String = db.with_conn(|conn| {
            Ok(conn.query_row(
                "SELECT id FROM memory_items
                 WHERE scope='global' AND canonical_key='strategy.skim_stem' AND status='active'",
                [],
                |row| row.get(0),
            )?)
        }).unwrap();
        let reports = db.with_conn(|conn| ielts_db::list_weekly_reports(conn, "local", 8)).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].state, WeeklyReportState::FinalNoAi);
        assert_eq!(reports[0].memory_changes.len(), 1);
        assert_eq!(reports[0].memory_changes[0].action, "ADD");
        assert_eq!(reports[0].memory_changes[0].memory_id, promoted);
        assert_eq!(
            reports[0].memory_changes[0].statement,
            "Read the stem first. / Plan before writing."
        );
    }

    /// One real reading submission inside the fixed test window; the ledger row
    /// is moved to `when` so it falls in that week.
    fn submit_reading_practice(db: &AppDb, dir: &std::path::Path, attempt: &str, when: &str) {
        let path = dir.join(format!("{attempt}.json"));
        std::fs::write(&path, serde_json::to_vec(&serde_json::json!({
            "examId": "promo-asset", "meta": {"title": "Promo", "category": "P1"},
            "questionCount": 1, "questionOrder": ["q1"], "answerKey": {"q1": "TRUE"},
            "questionGroups": [{"kind": "tfng", "questionIds": ["q1"]}]
        })).unwrap()).unwrap();
        db.with_conn(|conn| {
            let asset = ielts_db::import_asset_payload_file(conn, &path)?;
            ielts_db::submit_reading_attempt(conn, &ielts_db::ReadingSubmitCommand {
                attempt_id: attempt.into(),
                asset_id: "promo-asset".into(),
                asset_revision: Some(asset.schema_version),
                asset_fingerprint: Some(asset.fingerprint),
                answers: serde_json::json!({"q1": "FALSE"}),
                marked_questions: vec![],
                question_timeline: vec![],
                duration_ms: Some(900),
                title_snapshot: Some("Promo".into()),
                idempotency_key: attempt.into(),
            })?;
            conn.execute(
                "UPDATE learning_events SET occurred_at = ?1
                  WHERE json_extract(payload_json, '$.attemptId') = ?2",
                rusqlite::params![when, attempt],
            )?;
            Ok(())
        })
        .unwrap();
    }
}
