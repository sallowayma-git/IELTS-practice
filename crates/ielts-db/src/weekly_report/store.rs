//! Persistence of finished weekly reports (`weekly_digests.digest_json`).
//!
//! Reports reuse the table of the v1 prose digests: one row per weekly run.
//! Old prose rows stay where they are and are simply not reports. A v3 report is
//! written by exactly one path, which first re-projects the fact map from the
//! blocks and the Soul profile and refuses a report whose facts (or title) are
//! not that exact projection.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset, Utc};
use ielts_domain::{
    display_title, WeeklyMemoryChange, WeeklyReport,
    WEEKLY_REPORT_SCHEMA_VERSION,
};
use rusqlite::{params, Connection};

use crate::dream::normalize_user_id;
use crate::memory::redaction;
use crate::sqlite::{DbError, DbResult};
use crate::weekly_report::project_weekly_facts;

const MAX_PAGE_SIZE: u32 = 52;

/// What one weekly run changed in memory, oldest first: the changes its report
/// owes. Read from the run's `memory_mutations`, which the run wrote in the same
/// transaction as the report, so a run that did not complete left none behind.
pub fn weekly_memory_changes(conn: &Connection, run_id: &str) -> DbResult<Vec<WeeklyMemoryChange>> {
    let mut statement = conn.prepare(
        "SELECT m.operation, m.memory_id, CASE WHEN i.status='deleted' THEN '' ELSE COALESCE(i.content, '') END
           FROM memory_mutations m
           LEFT JOIN memory_items i ON i.id = m.memory_id
          WHERE m.run_id = ?1 AND m.memory_id IS NOT NULL
          ORDER BY m.created_at, m.rowid",
    )?;
    let rows = statement.query_map([run_id], |row| {
        let operation: String = row.get(0)?;
        Ok(WeeklyMemoryChange {
            action: change_action(&operation).to_owned(),
            memory_id: row.get(1)?,
            statement: row.get(2)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

/// The proposal action a stored mutation operation came from (the report's wording).
fn change_action(operation: &str) -> &'static str {
    match operation {
        "promote" => "ADD",
        "reinforce" => "REINFORCE",
        "refine" => "REFINE",
        "improve" => "IMPROVE",
        "regress" => "REGRESS",
        "contradict" => "CONTRADICT",
        "supersede" => "SUPERSEDE",
        "archive" => "ARCHIVE",
        _ => "REFINE",
    }
}

/// Store the report of a weekly run. Idempotent per run.
///
/// `offset` is the local UTC offset of the run, used to turn `generatedAt` into
/// the local day the exam countdown was computed from. The facts in the report
/// must equal a fresh projection of its own blocks and the active Soul profile:
/// one writer, one projection, no hand-written facts.
pub fn put_weekly_report(
    conn: &Connection,
    user_id: &str,
    run_id: &str,
    report: &WeeklyReport,
    offset: FixedOffset,
    now: &str,
) -> DbResult<()> {
    if run_id.trim().is_empty() {
        return Err(DbError::Validation("runId is required".into()));
    }
    if report.schema_version != WEEKLY_REPORT_SCHEMA_VERSION {
        return Err(DbError::Validation(format!(
            "weekly report schema_version {} is not {WEEKLY_REPORT_SCHEMA_VERSION}",
            report.schema_version
        )));
    }
    match (report.state, report.narrative.as_ref()) {
        (ielts_domain::WeeklyReportState::Final, Some(narrative)) if !narrative.body.is_empty() => {}
        (ielts_domain::WeeklyReportState::Final, _) => {
            return Err(DbError::Validation("a final weekly report needs a narrative body".into()))
        }
        (_, None) => {}
        (state, Some(_)) => {
            return Err(DbError::Validation(format!(
                "weekly report in state {state:?} must not carry a narrative"
            )))
        }
    }
    if report.display_title != display_title(report.narrative.as_ref(), &report.blocks) {
        return Err(DbError::Validation(
            "weekly report displayTitle is not the one derived title".into(),
        ));
    }
    let as_of = DateTime::parse_from_rfc3339(&report.generated_at)
        .map_err(|error| DbError::Validation(format!("invalid generatedAt: {error}")))?
        .with_timezone(&offset)
        .date_naive();
    let exam_date = crate::soul::soul_exam_date(conn, user_id)?;
    let projected = project_weekly_facts(&report.blocks, exam_date, as_of);
    if report.facts != projected {
        return Err(DbError::Validation(
            "weekly report facts do not match project(blocks, soul)".into(),
        ));
    }
    // A delayed write may still hold a report built before a permanent
    // forget. Check and persist in the weekly run's transaction or our own.
    let tx = conn.is_autocommit().then(|| conn.unchecked_transaction()).transpose()?;
    let ids = report.memory_changes.iter().map(|change| change.memory_id.clone()).collect();
    let deleted = redaction::deleted_references(conn, &ids)?;
    let raw = serde_json::to_string(report)?;
    let value = redaction::redact_weekly(&raw, &deleted)?.unwrap_or(raw);
    conn.execute(
        "INSERT INTO weekly_digests (run_id, digest_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(run_id) DO UPDATE SET digest_json = excluded.digest_json, updated_at = excluded.updated_at",
        params![run_id, value, now],
    )?;
    if let Some(tx) = tx {
        tx.commit()?;
    }
    Ok(())
}

/// The narrative of the last completed report before `window_start`, with its
/// fact placeholders resolved: prompt context, never a citation source.
pub fn previous_weekly_digest(
    conn: &Connection,
    user_id: &str,
    window_start: DateTime<Utc>,
) -> DbResult<Option<serde_json::Value>> {
    let user_id = normalize_user_id(user_id);
    let previous = candidates(conn, &user_id)?
        .into_iter()
        .filter(|candidate| candidate.rank.0)
        .filter_map(|candidate| {
            let end = end_of(&candidate.report)?;
            (end <= window_start).then_some((end, candidate.report))
        })
        .max_by_key(|(end, _)| *end);
    let Some((_, report)) = previous else { return Ok(None) };
    let Some(narrative) = report.narrative.as_ref() else { return Ok(None) };
    let mut summary = serde_json::json!({
        "title": narrative.title,
        "body": narrative.body,
        "nextSteps": narrative.next_steps,
    });
    resolve_references(&mut summary, &report.facts);
    Ok(Some(summary))
}

/// Share the visible text projection. The stored JSON also contains memory
/// changes, profile edits and audit data which do not belong in a tool result.
fn visible_lines(report: &WeeklyReport) -> Vec<&str> {
    let mut lines = vec![report.display_title.as_str()];
    if let Some(n) = &report.narrative {
        lines.extend(n.body.iter().map(String::as_str));
        for items in [&n.next_steps, &n.changes, &n.strengths, &n.weaknesses] {
            lines.extend(items.iter().map(|item| item.text.as_str()));
        }
    }
    lines
}

pub fn latest_companion_digest(conn: &Connection) -> DbResult<Option<(String, String)>> {
    let latest = candidates(conn, "local")?.into_iter()
        .filter(|candidate| candidate.rank.0)
        .max_by_key(|candidate| (window_order(&candidate.report), candidate.rank.clone()));
    let Some(Candidate { rank, report }) = latest else { return Ok(None) };
    let mut text = serde_json::Value::String(visible_lines(&report).join("\n"));
    resolve_references(&mut text, &report.facts);
    Ok(Some((rank.3, text.as_str().unwrap_or_default().chars().take(1800).collect())))
}

pub(crate) fn recall_excerpt(run_id: &str, raw: &str, term: &str) -> Option<String> {
    let report = parse_report(run_id, raw)?;
    let lines = visible_lines(&report);
    let line = lines.into_iter().find(|s| "周记".contains(term) || s.to_lowercase().contains(term))?;
    let mut value = serde_json::Value::String(line.to_owned());
    resolve_references(&mut value, &report.facts);
    Some(value.as_str()?.chars().take(160).collect())
}

fn resolve_references(value: &mut serde_json::Value, facts: &BTreeMap<String, ielts_domain::WeeklyFact>) {
    match value {
        serde_json::Value::String(text) => {
            for (id, fact) in facts {
                *text = text.replace(&format!("{{{{f:{id}}}}}"), &fact.value.to_string());
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|item| resolve_references(item, facts)),
        serde_json::Value::Object(map) => map.values_mut().for_each(|item| resolve_references(item, facts)),
        _ => {}
    }
}

/// A stored report ranked for "which report of this window wins": a completed
/// run over a failed one, then finished_at, updated_at, run id (newest wins).
struct Candidate {
    rank: (bool, String, String, String),
    report: WeeklyReport,
}

/// Only v3 rows are reports. Anything else is logged and skipped: one bad row
/// must not take the whole archive down with it.
fn parse_report(run_id: &str, raw: &str) -> Option<WeeklyReport> {
    let report = match serde_json::from_str::<WeeklyReport>(raw) {
        Ok(report) if report.schema_version == WEEKLY_REPORT_SCHEMA_VERSION => report,
        Ok(report) => {
            tracing::error!(run_id, schema_version = report.schema_version, "weekly report is not schema v3; skipped");
            return None;
        }
        Err(error) => {
            tracing::error!(run_id, %error, "weekly digest does not parse as a report; skipped");
            return None;
        }
    };
    (!report.is_empty()).then_some(report)
}

type Row = (String, String, String, String, String);

fn candidates(conn: &Connection, user_id: &str) -> DbResult<Vec<Candidate>> {
    let mut statement = conn.prepare(
        "SELECT r.id, r.status, COALESCE(r.finished_at, ''), r.updated_at, d.digest_json
           FROM dream_runs r JOIN weekly_digests d ON d.run_id = r.id
          WHERE r.user_id = ?1 AND r.status IN ('completed', 'failed')
            AND r.input_hash LIKE 'weekly:%'",
    )?;
    let rows = statement
        .query_map(params![user_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        })?
        .collect::<Result<Vec<Row>, _>>()?;
    let deleted = redaction::deleted_ids(conn)?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, status, finished_at, updated_at, raw)| {
            let mut report = parse_report(&id, &raw)?;
            for change in &mut report.memory_changes {
                if deleted.contains(&change.memory_id) {
                    change.statement.clear();
                }
            }
            Some(Candidate { rank: (status == "completed", finished_at, updated_at, id), report })
        })
        .collect())
}

fn end_of(report: &WeeklyReport) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(&report.window_end).ok().map(|end| end.with_timezone(&Utc))
}

fn window_order(report: &WeeklyReport) -> (Option<DateTime<Utc>>, String) {
    (end_of(report), report.window.clone())
}

/// Newest persisted weekly reports (window end descending), one per window.
/// Rows that are not v3 reports, reports without blocks, and failed reports
/// that end at or before the latest completed report are skipped.
pub fn list_weekly_reports(conn: &Connection, user_id: &str, limit: u32) -> DbResult<Vec<WeeklyReport>> {
    list_weekly_reports_page(conn, user_id, limit, 0)
}

/// Page the final visible history, after retries have been deduplicated and
/// superseded failures removed. The page-size cap never limits the archive.
pub fn list_weekly_reports_page(
    conn: &Connection,
    user_id: &str,
    limit: u32,
    offset: u32,
) -> DbResult<Vec<WeeklyReport>> {
    let user_id = normalize_user_id(user_id);
    let mut best: BTreeMap<String, Candidate> = BTreeMap::new();
    for candidate in candidates(conn, &user_id)? {
        let beaten = best.get(&candidate.report.window).is_some_and(|current| current.rank >= candidate.rank);
        if !beaten {
            best.insert(candidate.report.window.clone(), candidate);
        }
    }
    // A failed week that a completed run has reached past can never retry: the
    // weekly boundary moved beyond it. Its practice was folded into that run, or
    // dropped by the run's lookback cap; either way the failure is retired.
    let boundary = best.values().filter(|candidate| candidate.rank.0).filter_map(|candidate| end_of(&candidate.report)).max();
    let superseded = |candidate: &Candidate| {
        !candidate.rank.0 && boundary.zip(end_of(&candidate.report)).is_some_and(|(boundary, end)| end <= boundary)
    };
    let mut reports: Vec<WeeklyReport> =
        best.into_values().filter(|candidate| !superseded(candidate)).map(|candidate| candidate.report).collect();
    for report in &mut reports {super::adapt_suite_links(conn,report)?;}
    reports.sort_by_key(|report| Reverse(window_order(report)));
    Ok(reports.into_iter().skip(offset as usize).take(limit.clamp(1, MAX_PAGE_SIZE) as usize).collect())
}
