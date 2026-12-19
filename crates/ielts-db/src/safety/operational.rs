//! Age-based retention for class D (operational) records.
//!
//! Run traces, context snapshots (which hold rendered prompts, answers
//! included), LLM invocation logs and finished jobs grow on
//! every model call and are never read again once the run is over. They are
//! pruned by age. Nothing else is: no raw truth, no ledger, no memory, no
//! journal, no digest. The raw tables are additionally protected by the delete
//! gate, which this module never opens, so a mistake in the statements below
//! fails with an error instead of deleting a learner's data.
//!
//! Provenance is not operational: an agent run that created a memory is the audit
//! trail of that memory and is kept. Only the run rows nothing durable points at are removed.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection};

use crate::sqlite::DbResult;

/// Operational records older than this are pruned.
pub const OPERATIONAL_RETENTION_DAYS: i64 = 90;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperationalPruneReport {
    pub agent_runs: usize,
    pub context_snapshots: usize,
    pub llm_invocations: usize,
    pub finished_jobs: usize,
}

impl OperationalPruneReport {
    pub fn total(&self) -> usize {
        self.agent_runs
            + self.context_snapshots
            + self.llm_invocations
            + self.finished_jobs
    }
}

/// Delete operational records older than `keep_days` before `now`, in one
/// transaction. `julianday()` compares instants, so the mixed `Z` / `+00:00`
/// timestamp spellings in these tables order correctly; an unparsable stamp
/// yields NULL and is kept.
pub fn prune_operational_records(
    conn: &Connection,
    now: DateTime<Utc>,
    keep_days: i64,
) -> DbResult<OperationalPruneReport> {
    let cutoff = (now - Duration::days(keep_days)).to_rfc3339();
    let tx = conn.unchecked_transaction()?;
    let mut report = OperationalPruneReport::default();
    // Finished runs past the cutoff. Their
    // tool calls go with them (cascade); the traces that point at a run are
    // detached (SET NULL) and pruned by their own age below.
    report.agent_runs = tx.execute(
        "DELETE FROM agent_runs
         WHERE status != 'running'
           AND julianday(COALESCE(completed_at, updated_at)) < julianday(?1)",
        params![cutoff],
    )?;
    report.context_snapshots = tx.execute(
        "DELETE FROM agent_context_snapshots WHERE julianday(created_at) < julianday(?1)",
        params![cutoff],
    )?;
    report.llm_invocations = tx.execute(
        "DELETE FROM llm_invocations WHERE julianday(created_at) < julianday(?1)",
        params![cutoff],
    )?;
    // Retain the latest outstanding note failure for the current published
    // source and each still usable configuration. Completed facts without such
    // a failure, superseded days and retired profiles age out normally.
    let revisions = match crate::list_ai_configs(&tx) {
        Ok(configs) => {
            let mut revisions = Vec::new();
            for config in configs {
                if let Some(revision) = crate::ai_config_revision(&tx, &config.id)? {
                    revisions.push(revision);
                }
            }
            Some(serde_json::json!(revisions).to_string())
        }
        // Keep outstanding failures until an invalid setting is repaired.
        Err(crate::DbError::Validation(_)) => None,
        Err(error) => return Err(error),
    };
    report.finished_jobs = tx.execute(
        "WITH outstanding AS (
            SELECT MAX(b.rowid) AS receipt FROM background_jobs b JOIN daily_journals j
              ON j.id=json_extract(b.checkpoint_json,'$.journalId')
             AND j.source_hash=json_extract(b.checkpoint_json,'$.sourceHash')
            WHERE j.status='published' AND j.rendered_markdown IS NULL
              AND json_type(b.checkpoint_json,'$.reflection.revision')='text'
              AND (?2 IS NULL OR json_extract(b.checkpoint_json,'$.reflection.revision') IN (SELECT value FROM json_each(?2)))
            GROUP BY j.id, json_extract(b.checkpoint_json,'$.reflection.revision')
         )
         DELETE FROM background_jobs
         WHERE status = 'completed' AND julianday(updated_at) < julianday(?1)
           AND rowid NOT IN (SELECT receipt FROM outstanding)",
        params![cutoff, revisions],
    )?;
    tx.commit()?;
    Ok(report)
}
