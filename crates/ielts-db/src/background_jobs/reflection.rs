//! Facts and optional commentary have separate receipts. The ordinary daily
//! lease owns both writes, but a failed note never unpublishes the facts.

use super::{automatic_learning_enabled, enqueue_job, BackgroundJob, DAILY_JOURNAL_PRIORITY};
use crate::sqlite::{DbError, DbResult};
use ielts_domain::DailyJournal;
use rusqlite::{params, Connection, OptionalExtension};

/// One send per attempt. After the third failure the same source and profile
/// wait for an explicit retry. A rejected credential or configuration waits
/// immediately, and so does every other journal under the same revision: a new
/// source hash does not make a broken credential work. That stop lapses after a
/// day, so a transient misdiagnosis cannot silence reflections for good.
const RETRY_DELAYS_SECONDS: [i64; 2] = [15 * 60, 2 * 60 * 60];
const CONFIGURATION_STOP_SECONDS: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflectionFailure {
    Temporary,
    InvalidReply,
    Configuration,
}

fn unix_time(now: &str) -> DbResult<i64> {
    chrono::DateTime::parse_from_rfc3339(now)
        .map(|date| date.timestamp())
        .map_err(|_| DbError::Validation("invalid reflection timestamp".into()))
}

fn unix_millis(now: &str) -> DbResult<i64> {
    chrono::DateTime::parse_from_rfc3339(now)
        .map(|date| date.timestamp_millis())
        .map_err(|_| DbError::Validation("invalid reflection timestamp".into()))
}

/// A scheduling hint only. The host verifies availability in the local vault
/// and reserves against the actual selected revision before spending anything.
pub fn reflection_revision(conn: &Connection) -> DbResult<Option<String>> {
    let configs = match crate::list_ai_configs(conn) {
        Ok(configs) => configs,
        // A malformed optional configuration must not roll back facts recovery.
        Err(DbError::Validation(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut eligible = configs.iter().filter(|config| config.is_enabled && config.has_secret);
    let selected = eligible.clone().find(|config| config.is_default).or_else(|| eligible.next());
    match selected {
        Some(config) => crate::ai_config_revision(conn, &config.id),
        None => Ok(None),
    }
}

/// Only a configuration failure or a successful send changes the revision's
/// state. A failed manual retry cannot prove that a previous stop has lifted.
///
/// "Most recent" is execution order, not enqueue order: a backfill enqueues
/// days newest-last but runs them in any order, so `rowid` would let an older
/// success hide a later quota stop. `finishedAt` (see `finish_daily_reflection`)
/// is strictly increasing. Receipts without it were written by earlier builds;
/// they rank below every stamped receipt and among themselves by `rowid`, which
/// is what they always used. Releases before the
/// expiry wrote a NULL `retryAt` for every non-retryable failure (oversized
/// journals included), and that receipt only ever blocked its own source; a
/// NULL `retryAt` is therefore not a revision-wide stop.
fn revision_rejected(conn: &Connection, revision: &str, now: i64) -> DbResult<bool> {
    let latest: Option<(Option<String>, Option<i64>)> = conn.query_row(
        "SELECT json_extract(checkpoint_json,'$.reflection.reason'),
                json_extract(checkpoint_json,'$.reflection.retryAt') FROM background_jobs
         WHERE job_kind='daily_journal' AND user_id='local'
           AND json_extract(checkpoint_json,'$.reflection.revision')=?1
           AND json_extract(checkpoint_json,'$.reflection.reason') IN ('configuration','saved')
         ORDER BY COALESCE(json_extract(checkpoint_json,'$.reflection.finishedAt'),0) DESC, rowid DESC LIMIT 1",
        params![revision],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    Ok(latest.is_some_and(|(reason, retry)| {
        reason.as_deref() == Some("configuration") && retry.is_some_and(|at| at > now)
    }))
}

/// Called separately on configuration changes and at retry time. No fresh
/// fact projection is needed to decide whether a published note is missing.
pub fn enqueue_due_reflections(conn: &Connection, now: &str) -> DbResult<u64> {
    let Some(today) = crate::local_day::day_of_timestamp_in(now, &chrono::Local) else { return Ok(0) };
    let days = due_reflections(conn, now, &today)?;
    for (day, _) in &days {
        enqueue_job(conn, "daily_journal", "local", now, DAILY_JOURNAL_PRIORITY,
            Some(&format!("daily_journal:local:{day}")),
            Some(&serde_json::json!({"day": day, "userId": "local"})))?;
    }
    Ok(days.len() as u64)
}

pub(super) fn due_reflections(conn: &Connection, now: &str, today: &str) -> DbResult<Vec<(String, String)>> {
    if !automatic_learning_enabled(conn)? { return Ok(Vec::new()) }
    let Some(revision) = reflection_revision(conn)? else { return Ok(Vec::new()) };
    let now_ts = unix_time(now)?;
    if revision_rejected(conn, &revision, now_ts)? { return Ok(Vec::new()) }
    let mut statement = conn.prepare(
        "WITH latest AS (
            SELECT dedupe_key, json_extract(checkpoint_json,'$.sourceHash') AS source, MAX(rowid) AS receipt
            FROM background_jobs WHERE job_kind='daily_journal' AND user_id='local'
              AND json_extract(checkpoint_json,'$.reflection.revision')=?1
            GROUP BY dedupe_key, source
         ), blocked AS (
            SELECT DISTINCT dedupe_key FROM background_jobs
            WHERE job_kind='daily_journal' AND user_id='local' AND status!='completed'
         )
         SELECT j.journal_date, j.id FROM daily_journals j
         LEFT JOIN blocked b ON b.dedupe_key='daily_journal:local:' || j.journal_date
         LEFT JOIN latest l ON l.dedupe_key='daily_journal:local:' || j.journal_date AND l.source=j.source_hash
         LEFT JOIN background_jobs r ON r.rowid=l.receipt
         WHERE j.user_id='local' AND j.status='published' AND j.journal_date < ?2
           AND j.rendered_markdown IS NULL AND b.dedupe_key IS NULL
           AND json_array_length(j.facts_json,'$.dailyReview.findings') > 0
           AND (l.receipt IS NULL OR json_extract(r.checkpoint_json,'$.reflection.retryAt') <= ?3)
           AND NOT EXISTS (SELECT 1 FROM daily_journals newer WHERE newer.user_id=j.user_id
               AND newer.journal_date=j.journal_date AND newer.version>j.version)
         ORDER BY j.journal_date DESC",
    )?;
    let days = statement.query_map(params![revision, today, now_ts], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(days)
}

/// Reserve before the network call. A crash after sending retains the same
/// backoff and the ordinary lease recovery can close the facts receipt.
pub fn reserve_daily_reflection(
    conn: &Connection,
    job: &BackgroundJob,
    worker: &str,
    journal: &DailyJournal,
    revision: &str,
    now: &str,
) -> DbResult<bool> {
    let now = unix_time(now)?;
    let tx = conn.unchecked_transaction()?;
    let manual = worker == "manual-dream";
    if !manual && !automatic_learning_enabled(&tx)? { return Ok(false) }
    if !manual && revision_rejected(&tx, revision, now)? { return Ok(false) }
    let prior: Option<(usize, Option<i64>)> = tx.query_row(
        "SELECT json_extract(checkpoint_json,'$.reflection.attempts'),
                json_extract(checkpoint_json,'$.reflection.retryAt')
         FROM background_jobs
         WHERE user_id=?1 AND dedupe_key=?2 AND json_extract(checkpoint_json,'$.sourceHash')=?3
           AND json_extract(checkpoint_json,'$.reflection.revision')=?4
         ORDER BY rowid DESC LIMIT 1",
        params![job.user_id, job.dedupe_key, journal.source_hash, revision],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    if !manual && prior.is_some_and(|(_, retry)| retry.is_none_or(|at| at > now)) {
        return Ok(false);
    }
    let spent = prior.map_or(0, |(count, _)| count.min(RETRY_DELAYS_SECONDS.len()));
    let retry_at = RETRY_DELAYS_SECONDS.get(spent).map(|delay| now + *delay);
    let receipt = serde_json::json!({
        "revision": revision, "attempts": spent + 1, "retryAt": retry_at, "reason": "interrupted",
    });
    let changed = tx.execute(
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,'$.reflection',json(?1))
         WHERE id=?2 AND locked_by=?3 AND status='running'
           AND json_extract(checkpoint_json,'$.journalId')=?4
           AND json_extract(checkpoint_json,'$.sourceHash')=?5
           AND json_type(checkpoint_json,'$.reflection') IS NULL
           AND EXISTS(SELECT 1 FROM daily_journals j WHERE j.id=?4 AND j.source_hash=?5
               AND j.status='published' AND j.rendered_markdown IS NULL)",
        params![receipt.to_string(), job.id, worker, journal.id, journal.source_hash],
    )?;
    tx.commit()?;
    Ok(changed == 1)
}

pub fn finish_daily_reflection(
    conn: &Connection, job: &BackgroundJob, worker: &str, journal: &DailyJournal, now: &str,
    result: Result<&str, ReflectionFailure>,
) -> DbResult<()> {
    let stop_until = unix_time(now)? + CONFIGURATION_STOP_SECONDS;
    let tx = conn.unchecked_transaction()?;
    // Milliseconds since the epoch, forced past every earlier stamp so equal or
    // backwards clocks still order two finishes the way they happened.
    let latest: Option<i64> = tx.query_row(
        "SELECT MAX(json_extract(checkpoint_json,'$.reflection.finishedAt')) FROM background_jobs
         WHERE job_kind='daily_journal'", [], |row| row.get(0),
    )?;
    let finished_at = unix_millis(now)?.max(latest.map_or(0, |at| at + 1));
    let reason = match result {
        Ok(_) => "saved",
        Err(ReflectionFailure::Configuration) => "configuration",
        Err(ReflectionFailure::InvalidReply) => "invalid",
        Err(ReflectionFailure::Temporary) => "temporary",
    };
    let changed = tx.execute(
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,
             '$.reflection.reason',?1, '$.reflection.finishedAt',?7, '$.reflection.retryAt',
             CASE WHEN ?1 IN ('invalid','temporary') THEN json_extract(checkpoint_json,'$.reflection.retryAt')
                  WHEN ?1='configuration' THEN ?6 END)
         WHERE id=?2 AND locked_by=?3 AND status='running'
           AND json_extract(checkpoint_json,'$.journalId')=?4
           AND json_extract(checkpoint_json,'$.sourceHash')=?5
           AND json_extract(checkpoint_json,'$.reflection.reason')='interrupted'",
        params![reason, job.id, worker, journal.id, journal.source_hash, stop_until, finished_at],
    )?;
    if changed != 1 {
        return Err(DbError::Validation("daily reflection lease lost".into()));
    }
    if let Ok(note) = result {
        tx.execute(
            "UPDATE daily_journals SET rendered_markdown=?1, updated_at=?2
             WHERE id=?3 AND source_hash=?4 AND status='published' AND rendered_markdown IS NULL",
            params![note, chrono::Utc::now().to_rfc3339(), journal.id, journal.source_hash],
        )?;
    }
    tx.commit()?;
    Ok(())
}
