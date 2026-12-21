//! M7-01 background job worker tests: atomic claim, lease recovery, dedupe,
//! startup recovery.

use ielts_db::{
    claim_job, enqueue_job, heartbeat, lease_recover, load_job, startup_recovery,
    startup_recovery_with_catch_up, list_recent_jobs,
};
use rusqlite::Connection;
use tempfile::tempdir;

use ielts_db::{migrate, open_connection, DbOpenOptions};

/// Journal days are local calendar days (`ielts_db::local_day`). These fixtures
/// are written in UTC days, so the harness pins the process zone to UTC; zone
/// behaviour itself is covered by the fixed-offset unit tests.
fn pin_utc_local_zone() {
    static PIN: std::sync::Once = std::sync::Once::new();
    PIN.call_once(|| std::env::set_var("TZ", "UTC"));
}

fn open_db() -> (tempfile::TempDir, Connection) {
    pin_utc_local_zone();
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

const NOW: &str = "2026-08-16T00:00:00Z";
const WORKER_A: &str = "worker-a";
const WORKER_B: &str = "worker-b";

#[test]
fn claim_is_atomic_two_workers_one_job() {
    let (_dir, conn) = open_db();
    enqueue_job(
        &conn,
        "daily_journal",
        "local",
        NOW,
        1,
        Some("daily_journal:local:2026-08-16"),
        None,
    )
    .unwrap();

    // Worker A claims first.
    let claimed_a = claim_job(&conn, NOW, WORKER_A).unwrap();
    assert!(claimed_a.is_some());
    let job_a = claimed_a.unwrap();
    assert_eq!(job_a.locked_by.as_deref(), Some(WORKER_A));
    assert_eq!(job_a.status, "running");
    assert_eq!(job_a.attempts, 1);

    // Worker B tries to claim: the only queued job is now running, so nothing.
    let claimed_b = claim_job(&conn, NOW, WORKER_B).unwrap();
    assert!(claimed_b.is_none());
}

#[test]
fn claim_respects_priority_and_scheduled_at_order() {
    let (_dir, conn) = open_db();
    // Lower priority — should be claimed second.
    enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    // Higher priority — should be claimed first.
    enqueue_job(&conn, "daily_journal", "local", NOW, 5, None, None).unwrap();

    let first = claim_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    assert_eq!(first.priority, 5);

    let second = claim_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    assert_eq!(second.priority, 1);
}

#[test]
fn heartbeat_updates_running_job() {
    let (_dir, conn) = open_db();
    enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    let job = claim_job(&conn, NOW, WORKER_A).unwrap().unwrap();

    let beat = heartbeat(&conn, &job.id, WORKER_A, "2026-08-16T00:01:00Z").unwrap();
    assert!(beat);

    // A different worker cannot heartbeat.
    let beat_other = heartbeat(&conn, &job.id, WORKER_B, "2026-08-16T00:02:00Z").unwrap();
    assert!(!beat_other);
}

#[test]
fn lease_recover_reclaims_expired_running_jobs() {
    let (_dir, conn) = open_db();
    enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    let job = claim_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    // Heartbeat was set to NOW (00:00:00). With a 300s lease, a heartbeat at
    // 00:05:01 is expired.
    let recovered = lease_recover(&conn, "2026-08-16T00:05:01Z", 300).unwrap();
    assert_eq!(recovered, 1);
    let after = load_job(&conn, &job.id).unwrap().unwrap();
    assert_eq!(after.status, "interrupted");
    assert!(after.locked_by.is_none());
}

#[test]
fn dedupe_key_prevents_duplicate_queued_jobs() {
    let (_dir, conn) = open_db();
    let first = enqueue_job(
        &conn,
        "daily_journal",
        "local",
        NOW,
        1,
        Some("daily_journal:local:2026-08-16"),
        None,
    )
    .unwrap();
    let second = enqueue_job(
        &conn,
        "daily_journal",
        "local",
        NOW,
        1,
        Some("daily_journal:local:2026-08-16"),
        None,
    )
    .unwrap();
    // Same dedupe_key while queued → idempotent, returns the same id.
    assert_eq!(first, second);

    // Once claimed, a new enqueue with the same dedupe_key creates a new job
    // (the queued one is now running).
    claim_job(&conn, NOW, WORKER_A).unwrap();
    let third = enqueue_job(
        &conn,
        "daily_journal",
        "local",
        NOW,
        1,
        Some("daily_journal:local:2026-08-16"),
        None,
    )
    .unwrap();
    assert_ne!(first, third);
}

#[test]
fn startup_recovery_requeues_interrupted_within_attempts() {
    let (_dir, conn) = open_db();
    enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    let job = claim_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    // Simulate a crash: lease expires.
    lease_recover(&conn, "2026-08-16T00:05:01Z", 300).unwrap();
    let interrupted = load_job(&conn, &job.id).unwrap().unwrap();
    assert_eq!(interrupted.status, "interrupted");
    assert_eq!(interrupted.attempts, 1);

    // Startup recovery requeues interrupted jobs with attempts < max_attempts.
    let requeued = startup_recovery(&conn, "2026-08-16T00:06:00Z", 300).unwrap();
    assert_eq!(requeued, 1);
    let after = load_job(&conn, &job.id).unwrap().unwrap();
    assert_eq!(after.status, "queued");
}

#[test]
fn startup_recovery_does_not_requeue_exhausted_jobs() {
    let (_dir, conn) = open_db();
    let job_id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    // Burn all attempts: claim → lease_recover → startup_recovery requeue, until
    // max_attempts (3) is reached. Each cycle increments attempts by 1.
    for _ in 0..3 {
        claim_job(&conn, NOW, WORKER_A).unwrap();
        lease_recover(&conn, "2026-08-16T00:05:01Z", 300).unwrap();
        startup_recovery(&conn, "2026-08-16T00:06:00Z", 300).unwrap();
    }
    let interrupted = load_job(&conn, &job_id).unwrap().unwrap();
    assert_eq!(interrupted.status, "failed");
    assert_eq!(interrupted.attempts, 3);

    // Startup recovery must not requeue: attempts == max_attempts.
    let requeued = startup_recovery(&conn, "2026-08-16T00:07:00Z", 300).unwrap();
    assert_eq!(requeued, 0);
    let after = load_job(&conn, &job_id).unwrap().unwrap();
    assert_eq!(after.status, "failed");
}

fn seed_recovery_activity(conn: &Connection) {
    conn.execute(
        "INSERT INTO attempts
           (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
         VALUES ('attempt-recovery', 'reading', 'single', 'completed', ?1, 0, 2, ?1, ?1)",
        [NOW],
    ).unwrap();
}

#[test]
fn startup_recovery_preserves_queued_replacement_without_blocking_catch_up() {
    let (_dir, conn) = open_db();
    seed_recovery_activity(&conn);
    let key = "daily_journal:local:2026-08-16";
    let old = enqueue_job(&conn, "daily_journal", "local", NOW, 1, Some(key), None).unwrap();
    claim_job(&conn, NOW, WORKER_A).unwrap();
    let replacement = enqueue_job(&conn, "daily_journal", "local", NOW, 1, Some(key), None).unwrap();
    let report = startup_recovery_with_catch_up(&conn, "2026-08-17T00:06:00Z", 300).unwrap();
    assert_eq!(report.requeued_jobs, 0);
    assert_eq!(report.journal_jobs_enqueued, 0);
    let retired = load_job(&conn, &old).unwrap().unwrap();
    assert_eq!(retired.status, "failed");
    assert_eq!(retired.attempts, 1);
    assert!(retired.last_error.unwrap().contains("duplicate window"));
    assert_eq!(load_job(&conn, &replacement).unwrap().unwrap().status, "queued");
    let again = startup_recovery_with_catch_up(&conn, "2026-08-17T00:07:00Z", 300).unwrap();
    assert_eq!(again.requeued_jobs, 0);
    assert_eq!(again.journal_jobs_enqueued, 0);
}

#[test]
fn startup_recovery_collapses_multiple_interrupted_rows_but_not_other_users() {
    let (_dir, conn) = open_db();
    let mut local_ids = Vec::new();
    for _ in 0..3 {
        let id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, Some("same-window"), None).unwrap();
        claim_job(&conn, NOW, WORKER_A).unwrap();
        local_ids.push(id);
    }
    let other = enqueue_job(&conn, "daily_journal", "other", NOW, 1, Some("same-window"), None).unwrap();
    claim_job(&conn, NOW, WORKER_B).unwrap();
    let report = startup_recovery_with_catch_up(&conn, "2026-08-16T00:06:00Z", 300).unwrap();
    assert_eq!(report.requeued_jobs, 2);
    let states: Vec<_> = local_ids.iter().map(|id| load_job(&conn, id).unwrap().unwrap()).collect();
    assert_eq!(states.iter().filter(|job| job.status == "queued").count(), 1);
    assert_eq!(states.iter().filter(|job| job.status == "failed").count(), 2);
    assert_eq!(load_job(&conn, &other).unwrap().unwrap().status, "queued");
}

#[test]
fn startup_catch_up_does_not_reset_terminal_failure_budget() {
    for crash in [false, true] {
        let (_dir, conn) = open_db();
        seed_recovery_activity(&conn);
        let id = enqueue_job(&conn, "daily_journal", "local", NOW, 1,
            Some("daily_journal:local:2026-08-16"), None).unwrap();
        claim_job(&conn, NOW, WORKER_A).unwrap();
        conn.execute("UPDATE background_jobs SET attempts = max_attempts WHERE id = ?1", [&id]).unwrap();
        if !crash {
            ielts_db::fail_job(&conn, &id, WORKER_A, NOW, "exhausted", 0).unwrap();
        }
        for _ in 0..2 {
            let report = startup_recovery_with_catch_up(&conn, "2026-08-16T00:06:00Z", 300).unwrap();
            assert_eq!(report.journal_jobs_enqueued, 0);
            assert_eq!(report.requeued_jobs, 0);
            let job = load_job(&conn, &id).unwrap().unwrap();
            assert_eq!(job.status, "failed");
            assert_eq!(job.attempts, job.max_attempts);
        }
        // Only explicit enqueue may create a fresh user-authorized retry.
        let manual = enqueue_job(&conn, "daily_journal", "local", NOW, 1,
            Some("daily_journal:local:2026-08-16"), None).unwrap();
        assert_ne!(manual, id);
    }
}

#[test]
fn startup_recovery_rolls_back_when_catch_up_enqueue_fails() {
    let (_dir, conn) = open_db();
    seed_recovery_activity(&conn);
    let id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    claim_job(&conn, NOW, WORKER_A).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER reject_journal_enqueue BEFORE INSERT ON background_jobs
         WHEN NEW.job_kind = 'daily_journal'
         BEGIN SELECT RAISE(ABORT, 'simulated enqueue failure'); END;",
    ).unwrap();
    assert!(startup_recovery_with_catch_up(&conn, "2026-08-17T00:06:00Z", 300).is_err());
    let job = load_job(&conn, &id).unwrap().unwrap();
    assert_eq!(job.status, "running");
    assert_eq!(job.locked_by.as_deref(), Some(WORKER_A));
    assert_eq!(list_recent_jobs(&conn, 20).unwrap().len(), 1);
    conn.execute_batch("DROP TRIGGER reject_journal_enqueue").unwrap();
    let report = startup_recovery_with_catch_up(&conn, "2026-08-17T00:06:00Z", 300).unwrap();
    assert_eq!(report.requeued_jobs, 1);
    assert_eq!(report.journal_jobs_enqueued, 1);
}

#[test]
fn finish_job_marks_completed() {
    use ielts_db::finish_job;
    let (_dir, conn) = open_db();
    let job_id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    claim_job(&conn, NOW, WORKER_A).unwrap();
    let finished = finish_job(&conn, &job_id, WORKER_A, "2026-08-16T00:01:00Z").unwrap();
    assert!(finished);
    let after = load_job(&conn, &job_id).unwrap().unwrap();
    assert_eq!(after.status, "completed");
}

#[test]
fn fail_job_reschedules_within_max_attempts() {
    use ielts_db::fail_job;
    let (_dir, conn) = open_db();
    let job_id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    claim_job(&conn, NOW, WORKER_A).unwrap();
    let failed = fail_job(&conn, &job_id, WORKER_A, "2026-08-16T00:01:00Z", "llm timeout", 60).unwrap();
    assert!(failed);
    let after = load_job(&conn, &job_id).unwrap().unwrap();
    assert_eq!(after.status, "queued");
    assert!(after.last_error.as_deref().is_some());
    // Rescheduled at now + 60s.
    assert_ne!(after.scheduled_at, NOW);
}

#[test]
fn fail_job_marks_failed_when_attempts_exhausted() {
    use ielts_db::fail_job;
    let (_dir, conn) = open_db();
    let job_id = enqueue_job(&conn, "daily_journal", "local", NOW, 1, None, None).unwrap();
    // Three cycles: claim → fail. fail_job reschedules with a 60s delay when
    // attempts < max_attempts. Advance now past the rescheduled time so the
    // next claim picks it up. On the third failure attempts == max_attempts,
    // so fail_job marks it terminal.
    let times = [
        ("2026-08-16T00:01:00Z", "2026-08-16T00:02:00Z"),
        ("2026-08-16T00:03:00Z", "2026-08-16T00:04:00Z"),
        ("2026-08-16T00:05:00Z", "2026-08-16T00:06:00Z"),
    ];
    for (claim_now, fail_now) in times {
        claim_job(&conn, claim_now, WORKER_A).unwrap();
        fail_job(&conn, &job_id, WORKER_A, fail_now, "llm timeout", 60).unwrap();
    }
    let after = load_job(&conn, &job_id).unwrap().unwrap();
    assert_eq!(after.status, "failed");
}

#[test]
fn startup_catch_up_discovers_canonical_activity_dates_and_dedupes() {
    let (_dir, conn) = open_db();
    conn.execute(
        "INSERT INTO attempts
           (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
         VALUES ('attempt-catchup', 'reading', 'single', 'completed',
                 '2026-08-15T10:00:00Z', 0, 2, '2026-08-15T10:00:00Z', '2026-08-15T10:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO learning_events
           (id, user_id, event_type, source_kind, source_id, idempotency_key, activity,
            asset_id, attempt_id, question_id, skill_key, occurred_at, payload_json,
            schema_version, consolidation_state, sensitivity, created_at, updated_at)
         VALUES ('lev-catchup', 'u2', 'reading.question.outcome', 'reading_question',
                 'source-catchup', 'idem-catchup', 'reading', NULL, NULL, NULL, NULL,
                 '2026-08-16T11:00:00Z', '{}', 1, 'pending', 'normal',
                 '2026-08-16T11:00:00Z', '2026-08-16T11:00:00Z')",
        [],
    )
    .unwrap();
    // Future activity is not a recoverable daily window yet.
    conn.execute(
        "INSERT INTO attempts
           (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
         VALUES ('attempt-future', 'writing', 'single', 'draft',
                 '2026-08-18T10:00:00Z', 0, 2, '2026-08-18T10:00:00Z', '2026-08-18T10:00:00Z')",
        [],
    )
    .unwrap();

    let report = startup_recovery_with_catch_up(&conn, "2026-08-17T00:00:00Z", 300).unwrap();
    assert_eq!(report.requeued_jobs, 0);
    assert_eq!(report.journal_jobs_enqueued, 2);

    // One daily job kind: catch-up never enqueues a `daily_dream`.
    let jobs = list_jobs(&conn);
    assert_eq!(
        jobs,
        vec![
            "daily_journal:local:2026-08-15".to_string(),
            "daily_journal:u2:2026-08-16".to_string(),
        ]
    );

    // A second startup sees the queued rows through the same dedupe keys and
    // does not create another copy.
    let second = startup_recovery_with_catch_up(&conn, "2026-08-17T00:00:00Z", 300).unwrap();
    assert_eq!(second.journal_jobs_enqueued, 0);
    assert_eq!(list_recent_jobs(&conn, 20).unwrap().len(), 2);
}

#[test]
fn startup_catch_up_skips_dates_with_an_up_to_date_journal() {
    let (_dir, conn) = open_db();
    conn.execute(
        "INSERT INTO attempts
           (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
         VALUES ('attempt-covered', 'reading', 'single', 'completed',
                 '2026-08-15T10:00:00Z', 0, 2, '2026-08-15T10:00:00Z', '2026-08-15T10:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO daily_journals
           (id, user_id, journal_date, version, status, facts_json, source_hash,
            rendered_markdown, superseded_by, created_at, updated_at)
         VALUES ('djnl-covered', 'local', '2026-08-15', 1, 'published', '{}', 'hash',
                 NULL, NULL, '2026-08-15T23:00:00Z', '2026-08-15T23:00:00Z')",
        [],
    )
    .unwrap();
    let facts = ielts_db::build_daily_facts(&conn, "local", "2026-08-15").unwrap();
    conn.execute("UPDATE daily_journals SET source_hash=?1 WHERE id='djnl-covered'", [&facts.source_hash]).unwrap();
    let report = startup_recovery_with_catch_up(&conn, "2026-08-17T00:00:00Z", 300).unwrap();
    assert_eq!(report.journal_jobs_enqueued, 0);
    assert!(list_recent_jobs(&conn, 20).unwrap().is_empty());
}

fn journal_binding(conn: &Connection, id: &str, day: &str) -> serde_json::Value {
    let facts = ielts_db::build_daily_facts(conn, "local", day).unwrap();
    let journal = ielts_db::insert_journal(conn, "local", &facts, None).unwrap();
    let binding = serde_json::json!({"jobId": id, "workerId": WORKER_A, "day": day, "userId": "local",
        "journalId": journal.id, "sourceHash": journal.source_hash});
    ielts_db::bind_job_business(conn, id, WORKER_A, &binding).unwrap();
    binding
}

fn publish_offline_day(conn: &Connection, day: &str) {
    let at = format!("{day}T12:00:00Z");
    conn.execute(
        "INSERT INTO attempts
           (id,activity,mode,status,started_at,submitted_at,completed_at,duration_ms,schema_version,created_at,updated_at)
         VALUES (?1,'reading','single','completed',?2,?2,?2,500,2,?2,?2)",
        [day, &at],
    ).unwrap();
    let journal = ielts_db::ensure_journal(conn, "local", day).unwrap();
    assert!(!journal.facts.daily_review.unwrap().findings.is_empty());
    assert!(journal.rendered_markdown.is_none());
}

fn install_reflection_fixture(conn: &Connection) {
    ielts_db::upsert_ai_config(conn, &ielts_domain::dto::AiConfigDto {
        id: "reflection".into(), config_name: "fixture".into(), provider: "custom".into(),
        protocol: Default::default(), credential: Default::default(),
        base_url: "https://example.invalid".into(), default_model: "fixture".into(),
        is_default: true, is_enabled: true, has_secret: true,
    }).unwrap();
    ielts_db::put_secret_ref(conn, &ielts_db::ai_secret_name("reflection"), "fixture-reference").unwrap();
}

fn note_attempt(
    conn: &Connection, now: &str, result: Option<Result<&str, ielts_db::ReflectionFailure>>,
) -> String {
    note_attempt_as(conn, now, result, WORKER_A)
}

fn note_attempt_as(
    conn: &Connection, now: &str, result: Option<Result<&str, ielts_db::ReflectionFailure>>, worker: &str,
) -> String {
    let job = ielts_db::claim_closed_daily_job(conn, now, worker).unwrap().unwrap();
    let day = job.checkpoint_json.as_ref().unwrap()["day"].as_str().unwrap();
    let journal = ielts_db::load_latest_journal(conn, "local", day).unwrap().unwrap();
    let binding = serde_json::json!({"jobId":job.id,"workerId":worker,"day":day,"userId":"local",
        "journalId":journal.id,"sourceHash":journal.source_hash});
    ielts_db::bind_job_business(conn, &job.id, worker, &binding).unwrap();
    let revision = ielts_db::reflection_revision(conn).unwrap().unwrap();
    assert!(ielts_db::reserve_daily_reflection(conn, &job, worker, &journal, &revision, now).unwrap());
    assert!(!ielts_db::reserve_daily_reflection(conn, &job, worker, &journal, &revision, now).unwrap());
    if let Some(result) = result {
        ielts_db::finish_daily_reflection(conn, &job, worker, &journal, now, result).unwrap();
        assert!(ielts_db::finish_bound_daily_job(conn, &job.id, worker, now).unwrap());
    }
    job.id
}

#[test]
fn only_a_successful_manual_retry_lifts_the_configuration_stop() {
    use ielts_db::ReflectionFailure::{Configuration, InvalidReply, Temporary};
    let (_dir, conn) = open_db();
    for day in ["2026-08-12", "2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 4);
    note_attempt(&conn, NOW, Some(Err(Configuration)));
    publish_offline_day(&conn, "2026-08-11");
    for failure in [Temporary, InvalidReply] {
        note_attempt_as(&conn, NOW, Some(Err(failure)), "manual-dream");
        assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 0);
    }
    note_attempt_as(&conn, NOW, Some(Ok("note")), "manual-dream");
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 1);
}

#[test]
fn offline_first_note_then_durable_failure_backoff_across_restarts_and_rotation() {
    use ielts_db::ReflectionFailure::{InvalidReply, Temporary};
    let (dir, conn) = open_db();
    for day in ["2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 0);
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 3);
    for reason in [InvalidReply, InvalidReply, Temporary] {
        note_attempt(&conn, NOW, Some(Err(reason)));
    }
    drop(conn);
    for _ in 0..2 {
        let reopened = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
        let report = startup_recovery_with_catch_up(&reopened, "2026-08-16T00:14:59Z", 300).unwrap();
        assert_eq!(report.journal_jobs_enqueued, 0);
        let jobs = list_recent_jobs(&reopened, 50).unwrap();
        assert_eq!(jobs.len(), 3);
        assert!(jobs.iter().all(|j| j.status == "completed" && j.last_error.is_none()));
        assert!(!format!("{jobs:?}").contains("fixture-reference"));
    }
    let conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    for now in ["2026-08-16T00:15:00Z", "2026-08-16T02:15:00Z"] {
        assert_eq!(ielts_db::enqueue_due_reflections(&conn, now).unwrap(), 3);
        for reason in [InvalidReply, InvalidReply, Temporary] {
            note_attempt(&conn, now, Some(Err(reason)));
        }
        assert_eq!(ielts_db::enqueue_due_reflections(&conn, now).unwrap(), 0);
    }
    let later = "2027-01-01T00:00:00Z";
    let clock = chrono::DateTime::parse_from_rfc3339(later).unwrap().to_utc();
    ielts_db::prune_operational_records(&conn, clock, 90).unwrap();
    assert_eq!(list_recent_jobs(&conn, 10).unwrap().len(), 3);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, later).unwrap(), 0);
    ielts_db::put_secret_ref(&conn, &ielts_db::ai_secret_name("reflection"), "rotated").unwrap();
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, later).unwrap(), 3);
    for _ in 0..3 {
        note_attempt(&conn, later, Some(Ok("Done")));
    }
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, later).unwrap(), 0);
    ielts_db::prune_operational_records(&conn, clock + chrono::Duration::days(100), 90).unwrap();
    assert!(list_recent_jobs(&conn, 10).unwrap().is_empty());
}

#[test]
fn a_rejected_configuration_stops_every_journal_for_a_day_or_until_the_revision_changes() {
    use ielts_db::ReflectionFailure::Configuration;
    let (_dir, conn) = open_db();
    for day in ["2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 3);
    note_attempt(&conn, NOW, Some(Err(Configuration)));
    // The other two days are not attempted within the day the stop lasts.
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 0);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, "2026-08-16T23:59:59Z").unwrap(), 0);
    let job = ielts_db::claim_closed_daily_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    let day = job.checkpoint_json.as_ref().unwrap()["day"].as_str().unwrap().to_owned();
    let journal = ielts_db::load_latest_journal(&conn, "local", &day).unwrap().unwrap();
    let revision = ielts_db::reflection_revision(&conn).unwrap().unwrap();
    let binding = serde_json::json!({"jobId":job.id,"workerId":WORKER_A,"day":day,"userId":"local",
        "journalId":journal.id,"sourceHash":journal.source_hash});
    ielts_db::bind_job_business(&conn, &job.id, WORKER_A, &binding).unwrap();
    assert!(!ielts_db::reserve_daily_reflection(&conn, &job, WORKER_A, &journal, &revision, NOW).unwrap());
    assert!(!ielts_db::reserve_daily_reflection(
        &conn, &job, WORKER_A, &journal, &revision, "2026-08-16T23:59:59Z",
    ).unwrap());
    // After a day the stop lapses on its own: the failed day is due again and
    // another journal may spend an attempt under the unchanged revision.
    let lapsed = "2026-08-17T00:00:01Z";
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, lapsed).unwrap(), 1);
    assert!(ielts_db::reserve_daily_reflection(&conn, &job, WORKER_A, &journal, &revision, lapsed).unwrap());
}

/// A backfill enqueues three days but runs them in a different order. The stop
/// follows the most recently finished receipt, not the highest rowid.
#[test]
fn a_stop_written_by_a_later_finish_pauses_jobs_that_were_enqueued_earlier() {
    use ielts_db::ReflectionFailure::Configuration;
    let (_dir, conn) = open_db();
    for day in ["2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 3);
    let revision = ielts_db::reflection_revision(&conn).unwrap().unwrap();
    let mut claimed = Vec::new();
    for _ in 0..3 {
        let job = ielts_db::claim_closed_daily_job(&conn, NOW, WORKER_A).unwrap().unwrap();
        let day = job.checkpoint_json.as_ref().unwrap()["day"].as_str().unwrap().to_owned();
        let journal = ielts_db::load_latest_journal(&conn, "local", &day).unwrap().unwrap();
        let binding = serde_json::json!({"jobId":job.id,"workerId":WORKER_A,"day":day,"userId":"local",
            "journalId":journal.id,"sourceHash":journal.source_hash});
        ielts_db::bind_job_business(&conn, &job.id, WORKER_A, &binding).unwrap();
        let rowid: i64 = conn.query_row("SELECT rowid FROM background_jobs WHERE id=?1", [&job.id], |r| r.get(0)).unwrap();
        claimed.push((rowid, job, journal));
    }
    claimed.sort_by_key(|(rowid, ..)| *rowid);
    let [(_, first, first_journal), (_, second, second_journal), (_, third, third_journal)] = &claimed[..] else { unreachable!() };
    // Highest rowid finishes first with a success, the middle one is then refused
    // for its quota, and the lowest rowid is last to check.
    for (job, journal, result) in [(third, third_journal, Ok("note")), (second, second_journal, Err(Configuration))] {
        assert!(ielts_db::reserve_daily_reflection(&conn, job, WORKER_A, journal, &revision, NOW).unwrap());
        ielts_db::finish_daily_reflection(&conn, job, WORKER_A, journal, NOW, result).unwrap();
    }
    assert!(!ielts_db::reserve_daily_reflection(&conn, first, WORKER_A, first_journal, &revision, NOW).unwrap());
    // The stop still lapses on its own a day later.
    assert!(ielts_db::reserve_daily_reflection(
        &conn, first, WORKER_A, first_journal, &revision, "2026-08-17T00:00:01Z",
    ).unwrap());
}

#[test]
fn a_legacy_configuration_receipt_without_expiry_blocks_only_its_own_source() {
    use ielts_db::ReflectionFailure::Configuration;
    let (_dir, conn) = open_db();
    for day in ["2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 3);
    note_attempt(&conn, NOW, Some(Err(Configuration)));
    // Shipped releases wrote reason "configuration" with a null retryAt.
    assert_eq!(conn.execute(
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,'$.reflection.retryAt',NULL)
         WHERE json_extract(checkpoint_json,'$.reflection.reason')='configuration'", [],
    ).unwrap(), 1);
    let legacy_type: String = conn.query_row(
        "SELECT json_type(checkpoint_json,'$.reflection.retryAt') FROM background_jobs
         WHERE json_extract(checkpoint_json,'$.reflection.reason')='configuration'", [], |row| row.get(0),
    ).unwrap();
    assert_eq!(legacy_type, "null");
    // The other days still reserve and finish: no revision-wide stop.
    note_attempt(&conn, NOW, Some(Ok("note one")));
    note_attempt(&conn, NOW, Some(Ok("note two")));
    // The legacy source itself stays blocked as it always was, now and later.
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 0);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, "2026-09-30T00:00:00Z").unwrap(), 0);
}

#[test]
fn a_rotated_credential_lifts_a_configuration_stop_at_once() {
    use ielts_db::ReflectionFailure::Configuration;
    let (_dir, conn) = open_db();
    for day in ["2026-08-13", "2026-08-14", "2026-08-15"] {
        publish_offline_day(&conn, day);
    }
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 3);
    note_attempt(&conn, NOW, Some(Err(Configuration)));
    let job = ielts_db::claim_closed_daily_job(&conn, NOW, WORKER_A).unwrap().unwrap();
    let day = job.checkpoint_json.as_ref().unwrap()["day"].as_str().unwrap().to_owned();
    let journal = ielts_db::load_latest_journal(&conn, "local", &day).unwrap().unwrap();
    let binding = serde_json::json!({"jobId":job.id,"workerId":WORKER_A,"day":day,"userId":"local",
        "journalId":journal.id,"sourceHash":journal.source_hash});
    ielts_db::bind_job_business(&conn, &job.id, WORKER_A, &binding).unwrap();
    // A rotated credential is a new revision and may try again. The two jobs
    // still pending keep their days out of the queue; the finished day returns.
    ielts_db::put_secret_ref(&conn, &ielts_db::ai_secret_name("reflection"), "rotated").unwrap();
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 1);
    let revision = ielts_db::reflection_revision(&conn).unwrap().unwrap();
    assert!(ielts_db::reserve_daily_reflection(&conn, &job, WORKER_A, &journal, &revision, NOW).unwrap());
}

#[test]
fn abandoned_note_keeps_its_backoff_but_late_practice_is_a_new_source() {
    let (_dir, conn) = open_db();
    let day = "2026-08-15";
    publish_offline_day(&conn, day);
    install_reflection_fixture(&conn);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, NOW).unwrap(), 1);
    let id = note_attempt(&conn, NOW, None);
    let restart = "2026-08-16T00:06:00Z";
    let report = startup_recovery_with_catch_up(&conn, restart, 300).unwrap();
    assert_eq!(report.journal_jobs_enqueued, 0);
    let recovered = load_job(&conn, &id).unwrap().unwrap();
    assert_eq!(recovered.status, "completed");
    assert_eq!(recovered.last_error.as_deref(), Some("completed business receipt recovered"));
    conn.execute("UPDATE attempts SET duration_ms=750 WHERE id=?1", [day]).unwrap();
    let revised = ielts_db::ensure_journal(&conn, "local", day).unwrap();
    assert_eq!(revised.version, 2);
    assert_eq!(ielts_db::enqueue_due_reflections(&conn, restart).unwrap(), 1);
    note_attempt(&conn, restart, Some(Ok("Fresh")));
    let latest = ielts_db::load_latest_journal(&conn, "local", day).unwrap().unwrap();
    assert_eq!(latest.rendered_markdown.as_deref(), Some("Fresh"));
}

#[test]
fn only_the_daily_journal_kind_can_be_enqueued() {
    let (_dir, conn) = open_db();
    assert!(enqueue_job(&conn, "daily_dream", "local", NOW, 4, Some("daily_dream:local:2026-08-15"), None).is_err());
    assert!(enqueue_job(&conn, "weekly_dream", "local", NOW, 4, None, None).is_err());
    assert!(enqueue_job(&conn, "daily_journal", "local", NOW, 4, None, None).is_ok());
}

#[test]
fn automatic_claim_only_closed_local_windows_and_preserves_retry_identity() {
    let (_dir, conn) = open_db();
    let now = "2026-08-17T00:00:00Z";
    let old = enqueue_job(&conn,"daily_journal","local",now,4,Some("daily_journal:local:2026-08-16"),None).unwrap();
    enqueue_job(&conn,"daily_journal","local",now,10,Some("daily_journal:local:2026-08-17"),None).unwrap();
    enqueue_job(&conn,"daily_journal","u2",now,20,Some("daily_journal:u2:2026-08-16"),None).unwrap();
    let claimed = ielts_db::claim_closed_daily_job(&conn,now,WORKER_A).unwrap().unwrap();
    assert_eq!(claimed.id,old);
    assert!(ielts_db::claim_closed_daily_job(&conn,now,WORKER_B).unwrap().is_none());
    assert!(heartbeat(&conn,&old,WORKER_A,"2026-08-17T00:00:30Z").unwrap());
    ielts_db::fail_job(&conn,&old,WORKER_A,"2026-08-17T00:00:31Z","journal build failed",60).unwrap();
    assert!(ielts_db::claim_closed_daily_job(&conn,"2026-08-17T00:01:00Z",WORKER_A).unwrap().is_none());
    let retry = ielts_db::claim_closed_daily_job(&conn,"2026-08-17T00:01:32Z",WORKER_A).unwrap().unwrap();
    assert_eq!(retry.id,old);
    assert_eq!(retry.attempts,2);
}

#[test]
fn open_day_is_not_scheduled_and_closed_day_checkpoint_is_authoritative() {
    let (_dir,conn) = open_db();
    seed_recovery_activity(&conn);
    let today = startup_recovery_with_catch_up(&conn,"2026-08-16T20:00:00Z",300).unwrap();
    assert_eq!(today.journal_jobs_enqueued,0);
    startup_recovery_with_catch_up(&conn,"2026-08-17T00:00:00Z",300).unwrap();
    let job = ielts_db::claim_closed_daily_job(&conn,"2026-08-17T00:00:00Z",WORKER_A).unwrap().unwrap();
    assert_eq!(job.job_kind,"daily_journal");
    assert_eq!(job.checkpoint_json.unwrap(),serde_json::json!({"day":"2026-08-16","userId":"local"}));
}

#[test]
fn exhausted_attempt_recovers_completed_business_receipt_without_reexecution() {
    {
        let (_dir,conn) = open_db();
        let day = "2026-08-15";
        let id = enqueue_job(&conn,"daily_journal","local",NOW,4,Some(&format!("daily_journal:local:{day}")),None).unwrap();
        ielts_db::claim_closed_daily_job(&conn,"2026-08-17T00:00:00Z",WORKER_A).unwrap().unwrap();
        journal_binding(&conn, &id, day);
        conn.execute("UPDATE background_jobs SET attempts=max_attempts WHERE id=?1",[&id]).unwrap();
        startup_recovery_with_catch_up(&conn,"2026-08-17T00:06:00Z",300).unwrap();
        let receipt = load_job(&conn,&id).unwrap().unwrap();
        assert_eq!(receipt.status,"completed");
        assert_eq!(receipt.attempts,receipt.max_attempts);
        assert!(ielts_db::claim_closed_daily_job(&conn,"2026-08-17T00:06:00Z",WORKER_A).unwrap().is_none());
    }
}

#[test]
fn failure_with_queued_manual_replacement_does_not_hit_unique_constraint() {
    let (_dir,conn) = open_db();
    let key = "daily_journal:local:2026-08-15";
    let old = enqueue_job(&conn,"daily_journal","local",NOW,1,Some(key),None).unwrap();
    claim_job(&conn,NOW,WORKER_A).unwrap().unwrap();
    let replacement = enqueue_job(&conn,"daily_journal","local",NOW,1,Some(key),None).unwrap();
    assert!(ielts_db::fail_job(&conn,&old,WORKER_A,NOW,"superseded by manual retry",60).unwrap());
    assert_eq!(load_job(&conn,&old).unwrap().unwrap().status,"failed");
    assert_eq!(load_job(&conn,&replacement).unwrap().unwrap().status,"queued");
}

#[test]
fn a_job_completes_only_against_the_exact_bound_journal_version() {
    for corruption in [
        "UPDATE daily_journals SET user_id='other'",
        "UPDATE daily_journals SET source_hash='another-hash'",
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,'$.sourceHash','wrong-hash')",
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,'$.day','2026-08-14')",
        "UPDATE background_jobs SET checkpoint_json=json_set(checkpoint_json,'$.journalId','missing-journal')",
    ] {
        let (_dir, conn) = open_db();
        let id = enqueue_job(&conn, "daily_journal", "local", NOW, 4, Some("daily_journal:local:2026-08-15"), None).unwrap();
        ielts_db::claim_job_by_id(&conn, &id, NOW, WORKER_A).unwrap();
        journal_binding(&conn, &id, "2026-08-15");
        conn.execute_batch(corruption).unwrap();
        assert!(!ielts_db::finish_bound_daily_job(&conn, &id, WORKER_A, NOW).unwrap(), "{corruption}");
        assert_eq!(load_job(&conn, &id).unwrap().unwrap().status, "running");
        // Recovery does not invent a receipt for a stale binding either: it retries.
        for now in ["2026-08-16T00:06:00Z", "2026-08-16T00:07:00Z"] {
            ielts_db::background_jobs::recover_daily_leases(&conn, now, 300).unwrap();
            assert_eq!(load_job(&conn, &id).unwrap().unwrap().status, "queued", "{corruption}");
        }
    }
}

#[test]
fn a_foreign_worker_cannot_complete_the_job() {
    let (_dir, conn) = open_db();
    let id = enqueue_job(&conn, "daily_journal", "local", NOW, 4, Some("daily_journal:local:2026-08-15"), None).unwrap();
    ielts_db::claim_job_by_id(&conn, &id, NOW, WORKER_A).unwrap();
    journal_binding(&conn, &id, "2026-08-15");
    assert!(!ielts_db::finish_bound_daily_job(&conn, &id, WORKER_B, NOW).unwrap());
    assert_eq!(load_job(&conn, &id).unwrap().unwrap().status, "running");
    assert!(ielts_db::bind_job_business(&conn, &id, WORKER_B, &serde_json::json!({})).is_err());
    assert!(ielts_db::finish_bound_daily_job(&conn, &id, WORKER_A, NOW).unwrap());
}

#[test]
fn job_completion_failure_rolls_back_direct_and_lease_recovery() {
    for recovery in [false, true] {
        let (_dir, conn) = open_db();
        let id = enqueue_job(&conn, "daily_journal", "local", NOW, 4, Some("daily_journal:local:2026-08-15"), None).unwrap();
        ielts_db::claim_job_by_id(&conn, &id, NOW, WORKER_A).unwrap();
        journal_binding(&conn, &id, "2026-08-15");
        let jobs_before = sqlite_rows(&conn, "SELECT * FROM background_jobs ORDER BY id");
        conn.execute_batch(
            "CREATE TRIGGER reject_job_completion BEFORE UPDATE OF status ON background_jobs
             WHEN NEW.status='completed'
             BEGIN SELECT RAISE(ABORT,'completion rejected'); END;",
        ).unwrap();
        let error = if recovery {
            ielts_db::background_jobs::recover_daily_leases(&conn, "2026-08-16T00:06:00Z", 300).unwrap_err()
        } else {
            ielts_db::finish_bound_daily_job(&conn, &id, WORKER_A, NOW).unwrap_err()
        };
        assert!(error.to_string().contains("completion rejected"), "{error}");
        assert!(conn.is_autocommit());
        // Includes the lease expiry UPDATE made before reconciliation in the outer transaction.
        assert_eq!(sqlite_rows(&conn, "SELECT * FROM background_jobs ORDER BY id"), jobs_before);
        conn.execute_batch("DROP TRIGGER reject_job_completion").unwrap();
        if recovery {
            ielts_db::background_jobs::recover_daily_leases(&conn, "2026-08-16T00:06:00Z", 300).unwrap();
        } else {
            assert!(ielts_db::finish_bound_daily_job(&conn, &id, WORKER_A, NOW).unwrap());
        }
        assert_eq!(load_job(&conn, &id).unwrap().unwrap().status, "completed");
    }
}

fn sqlite_rows(conn: &Connection, sql: &str) -> Vec<Vec<rusqlite::types::Value>> {
    let mut statement = conn.prepare(sql).unwrap();
    let columns = statement.column_count();
    statement.query_map([], |row| {
        (0..columns).map(|column| row.get(column)).collect()
    }).unwrap().collect::<Result<Vec<_>, _>>().unwrap()
}

#[test]
fn automatic_pause_before_claim_and_after_claim_refunds_attempt_and_resumes() {
    let (_dir, conn) = open_db();
    let worker = "daily-worker-test";
    let id = enqueue_job(&conn, "daily_journal", "local", NOW, 4,
        Some("daily_journal:local:2026-08-15"), None).unwrap();
    ielts_db::upsert_setting(&conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled")).unwrap();
    assert!(ielts_db::claim_closed_daily_job(&conn, NOW, worker).unwrap().is_none());
    assert_eq!(load_job(&conn, &id).unwrap().unwrap().attempts, 0);
    ielts_db::upsert_setting(&conn, "features", "memory_auto_candidates_v1", &serde_json::json!("proposal_only")).unwrap();
    let claim = ielts_db::claim_closed_daily_job(&conn, NOW, worker).unwrap().unwrap();
    assert_eq!(claim.id, id);
    ielts_db::upsert_setting(&conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled")).unwrap();
    assert!(ielts_db::fail_job(&conn, &id, worker, NOW, "paused during execution", 60).unwrap());
    let paused = load_job(&conn, &id).unwrap().unwrap();
    assert_eq!(paused.status, "queued");
    assert_eq!(paused.attempts, 0);
    assert!(paused.last_error.is_none());
    assert!(paused.locked_by.is_none());
    assert!(!ielts_db::background_jobs::pause_owned_daily_job(&conn, &id, worker, NOW).unwrap());
    ielts_db::delete_setting(&conn, "features", "memory_auto_candidates_v1").unwrap();
    let resumed = ielts_db::claim_closed_daily_job(&conn, NOW, worker).unwrap().unwrap();
    assert_eq!(resumed.id, id);
    assert_eq!(resumed.attempts, 1);
}

#[test]
fn periodic_lease_recovery_does_not_scan_activity_history() {
    let (_dir, conn) = open_db();
    seed_recovery_activity(&conn);
    let id = enqueue_job(&conn, "daily_journal", "local", NOW, 4, None, None).unwrap();
    claim_job(&conn, NOW, WORKER_A).unwrap();
    assert_eq!(ielts_db::background_jobs::recover_daily_leases(&conn, "2026-08-17T00:06:00Z", 300).unwrap(), 1);
    assert_eq!(load_job(&conn, &id).unwrap().unwrap().status, "queued");
    assert_eq!(list_recent_jobs(&conn, 20).unwrap().len(), 1);
}

fn list_jobs(conn: &Connection) -> Vec<String> {
    let mut jobs: Vec<String> = list_recent_jobs(conn, 20)
        .unwrap()
        .into_iter()
        .filter(|job| job.status == "queued")
        .filter_map(|job| job.dedupe_key)
        .collect();
    jobs.sort();
    jobs
}
