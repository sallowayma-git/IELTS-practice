//! Read-only compatibility for practice timestamps from any source.
use chrono::{Local, TimeZone};
use rusqlite::{functions::FunctionFlags, Connection};

/// Preserve the spelling of zoned timestamps, dates and invalid imports.
/// Do not feed these display values back into archives, sync or the ledger.
fn resolve_in<Tz: TimeZone>(stamp: &mut String, tz: &Tz) {
    let raw = stamp.trim();
    // Most rows are already zoned. Skip parsing them on every aggregate scan.
    if raw.len() < 19
        || raw.ends_with(['Z', 'z'])
        || raw.get(11..).is_some_and(|s| s.contains(['+', '-']))
    {
        return;
    }
    if let Some(time) = crate::local_day::wall_time_in(raw, tz) {
        *stamp = time.to_rfc3339();
    }
}

pub(crate) fn for_display(stamp: &mut String) {
    resolve_in(stamp, &Local);
}

pub(crate) fn register(conn: &Connection) -> rusqlite::Result<()> {
    register_in(conn, Local)
}

pub(crate) fn register_in<Tz: TimeZone + Send + 'static>(conn: &Connection, tz: Tz) -> rusqlite::Result<()> {
    conn.create_scalar_function(
        "ielts_attempt_time",
        1,
        FunctionFlags::SQLITE_UTF8,
        move |ctx| {
            let mut stamp = ctx.get::<Option<String>>(0)?;
            if let Some(raw) = &mut stamp {
                resolve_in(raw, &tz);
            }
            Ok(stamp)
        },
    )
}

// Read projections only. Never use them for backup, sync or rewriting rows.
macro_rules! timed_attempts {
    () => {
        "(SELECT id, activity, asset_id, mode, suite_id, status,
                 ielts_attempt_time(started_at) AS started_at,
                 ielts_attempt_time(submitted_at) AS submitted_at,
                 ielts_attempt_time(completed_at) AS completed_at,
                 duration_ms, score_value, score_scale, correct_count, question_count,
                 title_snapshot, prompt_snapshot, content_text, schema_version, task_type,
                 submitted_asset_fingerprint
          FROM attempts)"
    };
}
pub(crate) use timed_attempts;
pub(crate) const TIMED_ATTEMPTS: &str = timed_attempts!();

// The original suite writer compared only parseable timestamps, dropping
// unzoned parts in a mixed set. Recompute only affected, finished sets.
macro_rules! timed_suites {
    () => {
        "(SELECT s.id, s.status, s.created_at, s.updated_at, s.flow_mode, s.current_index, s.frequency_scope, s.workflow_json,
            CASE WHEN s.status='completed' AND EXISTS (
                SELECT 1 FROM attempts a WHERE a.suite_id=s.id AND a.status='completed'
                  AND a.submitted_at <> ielts_attempt_time(a.submitted_at)
            ) THEN (SELECT ielts_attempt_time(a.submitted_at) AS stamp
                    FROM attempts a WHERE a.suite_id=s.id AND a.status='completed'
                    ORDER BY julianday(ielts_attempt_time(a.submitted_at)) DESC, a.id LIMIT 1)
              ELSE ielts_attempt_time(s.completed_at) END AS completed_at
          FROM reading_suites s)"
    };
}
pub(crate) use timed_suites;
pub(crate) const TIMED_SUITES: &str = timed_suites!();

// Older projections copied the source clock. Resolve it on read, leaving
// evidence IDs, source fingerprints and stored reports unchanged.
pub(crate) const TIMED_OBSERVATIONS: &str =
    "(SELECT id, user_id, observation_type, polarity, value_num, value_text, payload_json,
             projector_key, projector_version, evidence_strength, source_fingerprint,
             ielts_attempt_time(observed_at) AS observed_at FROM learner_observations)";

pub(crate) const TIMED_SKILLS: &str =
    "(SELECT user_id, skill_key, outcome, evidence_weight,
             ielts_attempt_time(observed_at) AS observed_at FROM learner_skill_observations)";
