use super::{canonical_activity_windows_in, enqueue_job, reflection, ActivityWindow, DAILY_JOURNAL_PRIORITY};
use crate::journal::calendar::{changed_days, DayUpdate};
use crate::sqlite::{DbError, DbResult};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

/// At most this many days are committed before returning the shared writer.
pub const DAILY_SCAN_BATCH: usize = 8;

/// Capture and compare on the same writer. Its own commits never bump
/// data_version. Its total_changes counter, in contrast, also sees foreground
/// work performed on that connection between our batches.
#[derive(PartialEq, Eq)]
pub struct DailyScanRevision {
    external: i64,
    local: i64,
}

impl DailyScanRevision {
    pub fn begin(writer: &Connection, include_facts: bool) -> DbResult<Option<Self>> {
        if !super::automatic_learning_enabled(writer)? { return Ok(None) }
        let before = Self::capture(writer)?;
        if !include_facts { return Ok(Some(before)) }
        crate::learner_projections_refresh(writer)?;
        let after = Self::capture(writer)?;
        // No external practice may slip between projection refresh and the
        // snapshot. Refresh can legitimately advance this connection's count.
        Ok((before.external == after.external).then_some(after))
    }

    pub fn capture(writer: &Connection) -> DbResult<Self> {
        Ok(Self {
            external: writer.query_row("PRAGMA data_version", [], |row| row.get(0))?,
            local: writer.query_row("SELECT total_changes()", [], |row| row.get(0))?,
        })
    }
}

struct Work {
    window: ActivityWindow,
    update: Option<DayUpdate>,
    note_journal: Option<String>,
}

impl Work {
    fn enqueue(&self, conn: &Connection, now: &str) -> DbResult<String> {
        let ActivityWindow { user_id, day } = &self.window;
        enqueue_job(conn, "daily_journal", user_id, now, DAILY_JOURNAL_PRIORITY,
            Some(&format!("daily_journal:{user_id}:{day}")),
            Some(&serde_json::json!({"day": day, "userId": user_id})))
    }

    fn needs_job(&self) -> bool {
        self.note_journal.is_some() || self.update.as_ref().is_none_or(|update| update.facts.is_some())
    }

    fn publish(&self, conn: &Connection) -> DbResult<Option<String>> {
        let Some(update) = &self.update else { return Ok(self.note_journal.clone()) };
        let Some(facts) = &update.facts else {
            if let Some(version) = update.previous_version {
                update.mark(conn, version)?;
            }
            return Ok(self.note_journal.clone());
        };
        let journal = match crate::journal::insert_journal_in_transaction(conn, "local", facts, None) {
            Ok(journal) => journal,
            // Oversize facts fail before any write. Keep this date on the
            // ordinary job's retry budget without starving unrelated dates.
            Err(DbError::Validation(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        update.mark(conn, journal.version)?;
        Ok(Some(journal.id))
    }
}

/// A read-only plan. The desktop validates the originating snapshot before
/// each page. Nothing here makes a model call, holds a lease or keeps prompts.
pub struct DailyScan {
    now: String,
    work: VecDeque<Work>,
    recovered: Vec<(String, String)>,
    pub recomputed_days: usize,
}

impl DailyScan {
    pub fn pending(&self) -> usize {
        self.work.len()
    }

    pub(super) fn enqueue_only(&self, conn: &Connection) -> DbResult<u64> {
        let mut jobs = 0;
        for work in &self.work {
            if let Some(update) = &work.update {
                if let (None, Some(version)) = (&update.facts, update.previous_version) {
                    update.mark(conn, version)?;
                }
            }
            if work.needs_job() {
                work.enqueue(conn, &self.now)?;
                jobs += 1;
            }
        }
        Ok(jobs)
    }

    /// Publish fresh facts alongside the queue entry in one short transaction.
    /// A later claim may reuse only its exact, still-current journal. After a
    /// restart only queued work verified against the new snapshot is reusable.
    pub fn apply_batch(
        &mut self, conn: &Connection, revision: &mut DailyScanRevision,
    ) -> DbResult<Option<Vec<(String, String)>>> {
        let count = self.pending().min(DAILY_SCAN_BATCH);
        let tx = if count == 0 {
            conn.unchecked_transaction()?
        } else {
            Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?
        };
        if *revision != DailyScanRevision::capture(&tx)? || !super::automatic_learning_enabled(&tx)? {
            return Ok(None);
        }
        let mut prepared = Vec::new();
        for work in self.work.iter().take(count) {
            let id = work.publish(&tx)?;
            if work.needs_job() {
                let job = work.enqueue(&tx, &self.now)?;
                if let Some(id) = id { prepared.push((job, id)); }
            }
        }
        tx.commit()?;
        // Never advance the external baseline. A second writer committing
        // immediately after this transaction must invalidate the next page.
        revision.local = conn.query_row("SELECT total_changes()", [], |row| row.get(0))?;
        self.work.drain(..count);
        if self.work.is_empty() { prepared.append(&mut self.recovered); }
        Ok(Some(prepared))
    }
}

pub fn prepare_daily_scan(conn: &Connection, now: &str, include_facts: bool) -> DbResult<DailyScan> {
    prepare_daily_scan_in(conn, now, include_facts, &chrono::Local)
}

#[derive(Default)]
struct ExistingJobs {
    blocked: HashSet<String>,
    queued: BTreeMap<String, (String, String)>,
}

/// Keep explicit failures and live leases across restarts. A queued job
/// may recover an in-memory shortcut once its marker has been verified.
fn existing_jobs(conn: &Connection, today: &str) -> DbResult<ExistingJobs> {
    let mut statement = conn.prepare(
        "SELECT b.dedupe_key, b.id, j.id FROM background_jobs b
         LEFT JOIN daily_journals j ON b.status='queued' AND b.user_id='local'
           AND j.user_id='local' AND j.status='published' AND j.journal_date < ?1
           AND j.journal_date=substr(b.dedupe_key,-10)
         WHERE b.job_kind='daily_journal' AND b.status!='completed' AND b.dedupe_key IS NOT NULL",
    )?;
    let mut existing = ExistingJobs::default();
    let mut rows = statement.query([today])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        if let Some(journal) = row.get::<_, Option<String>>(2)? {
            existing.queued.insert(key.clone(), (row.get(1)?, journal));
        }
        existing.blocked.insert(key);
    }
    Ok(existing)
}

// Retain legacy multi-user queue discovery. Only the local account is
// ever claimed by this desktop.
fn needs_other_user_job(conn: &Connection, window: &ActivityWindow) -> DbResult<bool> {
    let latest: Option<String> = conn.query_row(
        "SELECT source_hash FROM daily_journals WHERE user_id=?1 AND journal_date=?2
         ORDER BY version DESC LIMIT 1",
        [&window.user_id, &window.day], |row| row.get(0),
    ).optional()?;
    let Some(hash) = latest else { return Ok(true) };
    let facts = crate::build_daily_facts(conn, &window.user_id, &window.day)?;
    Ok(hash != facts.source_hash)
}

fn prepare_daily_scan_in<Tz: chrono::TimeZone + Send + 'static>(
    conn: &Connection, now: &str, include_facts: bool, zone: &Tz,
) -> DbResult<DailyScan> {
    let mut scan = DailyScan {
        now: now.into(), work: VecDeque::new(), recovered: Vec::new(), recomputed_days: 0,
    };
    let Some(today) = crate::local_day::day_of_timestamp_in(now, zone) else { return Ok(scan) };
    let mut notes: BTreeMap<_, _> = reflection::due_reflections(conn, now, &today)?.into_iter().collect();
    if include_facts {
        let ExistingJobs { blocked, mut queued } = existing_jobs(conn, &today)?;
        let mut local = BTreeSet::new();
        for window in canonical_activity_windows_in(conn, now, zone)? {
            if window.user_id == "local" {
                local.insert(window.day);
            } else if !blocked.contains(&format!("daily_journal:{}:{}", window.user_id, window.day))
                && needs_other_user_job(conn, &window)?
            {
                scan.work.push_back(Work { window, update: None, note_journal: None });
            }
        }
        let updates = changed_days(conn, local, &today, zone)?;
        scan.recomputed_days = updates.len();
        for update in updates {
            let note_journal = notes.remove(&update.day);
            let key = format!("daily_journal:local:{}", update.day);
            if blocked.contains(&key) {
                queued.remove(&key);
                continue;
            }
            let window = ActivityWindow { user_id: "local".into(), day: update.day.clone() };
            scan.work.push_back(Work { window, update: Some(update), note_journal });
        }
        scan.recovered.extend(queued.into_values());
    }
    for (day, id) in notes {
        let window = ActivityWindow { user_id: "local".into(), day };
        scan.work.push_back(Work { window, update: None, note_journal: Some(id) });
    }
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn changing_calendar_zone_moves_the_event_and_revisits_the_abandoned_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = crate::open_connection(&crate::DbOpenOptions::create(dir.path().join("zone.db"))).unwrap();
        crate::migrate(&mut db).unwrap();
        db.execute(
            "INSERT INTO attempts
               (id, activity, mode, status, started_at, submitted_at, completed_at,
                duration_ms, schema_version, created_at, updated_at)
             VALUES ('early', 'reading', 'single', 'completed', ?1, ?1, ?1, 700, 2, ?1, ?1)",
            ["2026-10-12T17:30:00Z"],
        ).unwrap();
        let now = "2026-10-15T08:00:00Z";
        let utc = FixedOffset::east_opt(0).unwrap();
        let beijing = FixedOffset::east_opt(8 * 3600).unwrap();
        for (zone, changed, old_count, new_count) in [
            (utc, 1, 1, 0), (beijing, 2, 0, 1), (beijing, 0, 0, 1), (utc, 2, 1, 0),
        ] {
            let mut revision = DailyScanRevision::capture(&db).unwrap();
            let mut scan = prepare_daily_scan_in(&db, now, true, &zone).unwrap();
            assert_eq!(scan.recomputed_days, changed);
            let jobs = scan.apply_batch(&db, &mut revision).unwrap().unwrap();
            assert_eq!(jobs.len(), changed);
            for (id, _) in jobs {
                assert!(crate::claim_job_by_id(&db, &id, now, "worker").unwrap());
                assert!(crate::finish_job(&db, &id, "worker", now).unwrap());
            }
            for (day, expected) in [("2026-10-12", old_count), ("2026-10-13", new_count)] {
                let journal = crate::load_latest_journal(&db, "local", day).unwrap();
                if let Some(journal) = journal {
                    assert_eq!(journal.facts.attempts_count, expected);
                    assert_eq!(journal.facts.time_spent_ms, expected * 700);
                    assert_eq!(journal.facts.daily_review.unwrap().findings.len() as u64, expected);
                } else {
                    assert_eq!(expected, 0);
                }
            }
        }
    }
}
