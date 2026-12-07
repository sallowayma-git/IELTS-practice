//! Regression coverage for full history retention and explicit deletion.

use ielts_domain::domain::{Activity, AttemptMode, AttemptStatus, ScoreScale};
use ielts_domain::dto::AttemptRecord;
use serde_json::json;
use tempfile::tempdir;

use ielts_db::{
    clear_history, delete_attempt, delete_history_attempts,
    import_asset_payload_file, migrate, open_connection, submit_reading_attempt, upsert_attempt,
    DbOpenOptions, ReadingSubmitCommand,
};

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn terminal_attempt(id: &str) -> AttemptRecord {
    AttemptRecord {
        schema_version: AttemptRecord::SCHEMA_VERSION,
        id: id.into(),
        activity: Activity::Reading,
        asset_id: None,
        mode: AttemptMode::Single,
        suite_id: None,
        status: AttemptStatus::Completed,
        started_at: "2025-01-01T00:00:00Z".into(),
        submitted_at: Some("2025-01-01T00:00:00Z".into()),
        completed_at: Some("2025-01-01T00:00:00Z".into()),
        duration_ms: 1,
        score_value: Some(1.0),
        score_scale: Some(ScoreScale::Ratio),
        correct_count: Some(1.0),
        question_count: Some(1),
        title_snapshot: Some(id.into()),
        prompt_snapshot: None,
        content_text: None,
        task_type: None,
        answers: vec![],
        annotations: vec![],
    }
}

fn open_attempt(id: &str, status: AttemptStatus) -> AttemptRecord {
    let mut attempt = terminal_attempt(id);
    attempt.status = status;
    attempt.submitted_at = None;
    attempt.completed_at = None;
    attempt.score_value = None;
    attempt.score_scale = None;
    attempt.correct_count = None;
    attempt.question_count = None;
    attempt
}

fn terminal_count(conn: &rusqlite::Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM attempts
         WHERE mode != 'memorize'
           AND lower(status) IN ('completed', 'cancelled', 'failed', 'interrupted')",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

fn insert_answerable_asset(dir: &tempfile::TempDir, conn: &rusqlite::Connection) {
    let path = dir.path().join("retention-p1.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "examId": "retention-p1",
            "meta": { "title": "Retention passage", "category": "P1" },
            "questionCount": 1,
            "questionOrder": ["q1"],
            "answerKey": { "q1": "A" }
        }))
        .unwrap(),
    )
    .unwrap();
    import_asset_payload_file(conn, &path).unwrap();
}

fn submit_terminal_reading(conn: &rusqlite::Connection, attempt_id: &str, key: &str) {
    let result = submit_reading_attempt(
        conn,
        &ReadingSubmitCommand {
            attempt_id: attempt_id.into(),
            asset_id: "retention-p1".into(),
            asset_revision: None,
            asset_fingerprint: None,
            answers: json!({ "q1": "A" }),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(1),
            title_snapshot: None,
            idempotency_key: key.into(),
        },
    )
    .unwrap();
    assert!(!result.idempotent_replay);
}

#[test]
fn submission_never_prunes_history() {
    let (dir, conn) = open_db();
    insert_answerable_asset(&dir, &conn);
    for index in 0..500 {
        upsert_attempt(&conn, &terminal_attempt(&format!("seed-{index:03}"))).unwrap();
    }
    upsert_attempt(&conn, &open_attempt("draft-kept", AttemptStatus::Draft)).unwrap();
    upsert_attempt(&conn, &open_attempt("active-kept", AttemptStatus::Active)).unwrap();

    submit_terminal_reading(&conn, "reading-501", "retention-submit-501");

    assert_eq!(terminal_count(&conn), 501);
    assert!(attempt_exists(&conn, "reading-501"));
    assert!(attempt_exists(&conn, "seed-000"));
    assert!(attempt_exists(&conn, "draft-kept"));
    assert!(attempt_exists(&conn, "active-kept"));
}

#[test]
fn deleting_an_attempt_cascades_only_its_mode_replays() {
    let (_dir, conn) = open_db();
    upsert_attempt(&conn, &terminal_attempt("a1")).unwrap();
    upsert_attempt(&conn, &terminal_attempt("a100")).unwrap();

    conn.execute(
        "INSERT INTO mode_idempotency (scope, idempotency_key, entity_id, response_json, created_at, attempt_id)
         VALUES
           ('suite.submit', 'exact-attempt', 'suite-1', '{}', '2026-01-01T00:00:00Z', 'a1'),
           ('suite.submit', 'similar-id', 'suite-2', '{}', '2026-01-01T00:00:00Z', 'a100'),
           ('timer.pause', 'unlinked-row', 'timer-1', '{}', '2026-01-01T00:00:00Z', NULL),
           ('memorize.create', 'memorize-exact-entity', 'a1', '{}', '2026-01-01T00:00:00Z', 'a1')",
        [],
    )
    .unwrap();

    assert!(delete_attempt(&conn, "a1").unwrap());
    assert!(!mode_idempotency_exists(&conn, "suite.submit", "exact-attempt"));
    assert!(!mode_idempotency_exists(&conn, "memorize.create", "memorize-exact-entity"));
    assert!(mode_idempotency_exists(&conn, "suite.submit", "similar-id"));
    assert!(mode_idempotency_exists(&conn, "timer.pause", "unlinked-row"));
}

#[test]
fn deleting_a_suite_attempt_leaves_unrelated_suites_alone() {
    let (_dir, conn) = open_db();
    for suite in ["s1", "s2", "s3"] {
        conn.execute(
            "INSERT INTO reading_suites (id, mode, flow_mode, status, created_at, updated_at)
             VALUES (?1, 'suite', 'classic', 'completed', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [suite],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO reading_suite_items (suite_id, item_index, asset_id, status)
             VALUES (?1, 0, 'asset', 'submitted')",
            [suite],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO mode_idempotency (scope, idempotency_key, entity_id, response_json, created_at)
             VALUES ('suite.create', ?1, ?1, '{}', '2026-01-01T00:00:00Z')",
            [suite],
        )
        .unwrap();
    }
    for (attempt, suite) in [("s1-a", "s1"), ("s2-a", "s2")] {
        let mut record = terminal_attempt(attempt);
        record.mode = AttemptMode::Suite;
        record.suite_id = Some(suite.into());
        upsert_attempt(&conn, &record).unwrap();
    }

    assert!(delete_attempt(&conn, "s1-a").unwrap());

    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM reading_suites WHERE id = 's1'"), 0);
    assert_eq!(count("SELECT COUNT(*) FROM mode_idempotency WHERE entity_id = 's1'"), 0);
    // s2 still has its attempt; s3 never had one and is not this deletion's business.
    assert_eq!(count("SELECT COUNT(*) FROM reading_suites WHERE id IN ('s2', 's3')"), 2);
    assert_eq!(count("SELECT COUNT(*) FROM reading_suite_items WHERE suite_id IN ('s2', 's3')"), 2);
    assert_eq!(count("SELECT COUNT(*) FROM mode_idempotency WHERE entity_id IN ('s2', 's3')"), 2);
}

fn insert_coach_request(conn: &rusqlite::Connection, attempt_id: &str, suffix: &str) {
    let thread = format!("thread-{suffix}");
    let run = format!("run-{suffix}");
    let snapshot = format!("snapshot-{suffix}");
    let message = format!("message-{suffix}");
    let secret = format!("ANSWER-SECRET-{suffix}");
    conn.execute(
        "INSERT INTO coach_threads (id, attempt_id, status, created_at, updated_at)
         VALUES (?1, ?2, 'active', '2026-01-01', '2026-01-01')",
        rusqlite::params![thread, attempt_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO coach_messages (id, thread_id, role, content, status, created_at)
         VALUES (?1, ?2, 'user', ?3, 'completed', '2026-01-01')",
        rusqlite::params![message, thread, format!("transcript {suffix}")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO agent_runs (id, provider_id, model, status, result_json, created_at, updated_at)
         VALUES (?1, 'fixture', 'fixture', 'completed', ?2, '2026-01-01', '2026-01-01')",
        rusqlite::params![run, json!({"runKind":"coach", "threadId":thread}).to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO agent_context_snapshots
         (id, run_id, planner_version, scope, query_plan_json, token_budget,
          used_tokens, rendered_context, content_hash, created_at)
         VALUES (?1, ?2, 'canonical-coach-v1', ?3, ?4, 100, 10, ?5, 'original-hash', '2026-01-01')",
        rusqlite::params![
            snapshot,
            run,
            format!("coach:{thread}"),
            json!({"kind":"canonical_coach", "threadId":thread}).to_string(),
            secret
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO agent_context_items
         (snapshot_id, item_type, item_id, rank, score, estimated_tokens, inclusion_reason, provenance_json)
         VALUES (?1, 'CURRENT_TASK', ?2, 0, 1, 10, ?3, ?4)",
        rusqlite::params![snapshot, message, format!("request {secret}"),
            json!({"sourceId":message, "contentHash":"original-hash", "answer":secret}).to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO llm_invocations (id, run_id, kind, request_hash, created_at)
         VALUES (?1, ?2, 'completion', 'original-hash', '2026-01-01')",
        rusqlite::params![format!("invocation-{suffix}"), run],
    )
    .unwrap();
}

fn assert_coach_request(conn: &rusqlite::Connection, suffix: &str, redacted: bool) {
    let thread = format!("thread-{suffix}");
    let snapshot = format!("snapshot-{suffix}");
    let (attempt_id, transcript): (Option<String>, String) = conn
        .query_row(
            "SELECT t.attempt_id, m.content FROM coach_threads t
             JOIN coach_messages m ON m.thread_id = t.id WHERE t.id = ?1",
            [&thread],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(transcript, format!("transcript {suffix}"));
    assert_eq!(attempt_id.is_none(), redacted);
    let (rendered, hash, plan, reason, provenance, request_hash): (
        String,
        String,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT s.rendered_context, s.content_hash, s.query_plan_json,
                    i.inclusion_reason, i.provenance_json, v.request_hash
             FROM agent_context_snapshots s
             JOIN agent_context_items i ON i.snapshot_id = s.id
             JOIN llm_invocations v ON v.run_id = s.run_id
             WHERE s.id = ?1",
            [&snapshot],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap();
    if redacted {
        assert_eq!(rendered, "[redacted: deleted attempt]");
        assert_eq!(hash, "redacted");
        assert_eq!(request_hash, "redacted");
        assert_eq!(reason, "redacted");
        assert_eq!(json!({"redacted":true}).to_string(), provenance);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&plan).unwrap()["redacted"],
            true
        );
    } else {
        assert_eq!(rendered, format!("ANSWER-SECRET-{suffix}"));
        assert_eq!(hash, "original-hash");
        assert_eq!(request_hash, "original-hash");
        assert!(reason.contains(&rendered));
        assert!(provenance.contains(&rendered));
    }
}

#[test]
fn single_delete_redacts_only_its_bound_coach_requests() {
    let (_dir, conn) = open_db();
    for suffix in ["deleted", "kept"] {
        upsert_attempt(&conn, &terminal_attempt(suffix)).unwrap();
        insert_coach_request(&conn, suffix, suffix);
    }
    insert_coach_request(&conn, "deleted", "deleted-second-thread");
    assert!(delete_attempt(&conn, "deleted").unwrap());
    assert_coach_request(&conn, "deleted", true);
    assert_coach_request(&conn, "deleted-second-thread", true);
    assert_coach_request(&conn, "kept", false);
    assert!(attempt_exists(&conn, "kept"));
}

#[test]
fn deleted_run_set_null_snapshot_is_still_redacted_by_thread_scope() {
    let (_dir, conn) = open_db();
    upsert_attempt(&conn, &terminal_attempt("orphan")).unwrap();
    insert_coach_request(&conn, "orphan", "orphan");
    conn.execute("DELETE FROM agent_runs WHERE id = 'run-orphan'", [])
        .unwrap();
    let run_id: Option<String> = conn
        .query_row(
            "SELECT run_id FROM agent_context_snapshots WHERE id = 'snapshot-orphan'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(run_id, None);
    assert!(delete_attempt(&conn, "orphan").unwrap());
    let (rendered, hash, plan, reason, provenance): (String, String, String, String, String) = conn
        .query_row(
            "SELECT s.rendered_context, s.content_hash, s.query_plan_json,
                    i.inclusion_reason, i.provenance_json
             FROM agent_context_snapshots s
             JOIN agent_context_items i ON i.snapshot_id = s.id
             WHERE s.id = 'snapshot-orphan'",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(rendered, "[redacted: deleted attempt]");
    assert_eq!(hash, "redacted");
    assert_eq!(plan, "{\"redacted\":true}");
    assert_eq!(reason, "redacted");
    assert_eq!(provenance, "{\"redacted\":true}");
}

#[test]
fn coach_run_receipt_redacts_snapshot_with_noncanonical_scope() {
    let (_dir, conn) = open_db();
    upsert_attempt(&conn, &terminal_attempt("receipt")).unwrap();
    insert_coach_request(&conn, "receipt", "receipt");
    conn.execute(
        "INSERT INTO agent_context_snapshots
         (id, run_id, planner_version, scope, query_plan_json, token_budget,
          used_tokens, rendered_context, content_hash, created_at)
         VALUES ('extra-receipt', 'run-receipt', 'fixture', 'other-scope',
                 '{\"secret\":\"ANSWER-SECRET-receipt\"}', 100, 10,
                 'ANSWER-SECRET-receipt', 'original-hash', '2026-01-01')",
        [],
    )
    .unwrap();
    assert!(delete_attempt(&conn, "receipt").unwrap());
    let (rendered, plan): (String, String) = conn
        .query_row(
            "SELECT rendered_context, query_plan_json FROM agent_context_snapshots
             WHERE id = 'extra-receipt'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(rendered, "[redacted: deleted attempt]");
    assert_eq!(plan, "{\"redacted\":true}");
}

#[test]
fn bulk_delete_and_clear_redact_coach_requests() {
    for operation in ["bulk", "clear"] {
        let (_dir, conn) = open_db();
        upsert_attempt(&conn, &terminal_attempt("old")).unwrap();
        insert_coach_request(&conn, "old", "old");
        match operation {
            "bulk" => assert_eq!(delete_history_attempts(&conn, &["old".into()]).unwrap(), 1),
            "clear" => assert_eq!(clear_history(&conn, None).unwrap(), 1),
            _ => unreachable!(),
        }
        assert!(!attempt_exists(&conn, "old"));
        assert_coach_request(&conn, "old", true);
    }
}

#[test]
fn failed_delete_rolls_back_coach_redaction_and_unlink() {
    let (_dir, conn) = open_db();
    upsert_attempt(&conn, &terminal_attempt("blocked")).unwrap();
    insert_coach_request(&conn, "blocked", "blocked");
    conn.execute_batch(
        "CREATE TRIGGER block_attempt_delete BEFORE DELETE ON attempts
         WHEN OLD.id = 'blocked' BEGIN SELECT RAISE(ABORT, 'blocked'); END;",
    )
    .unwrap();
    assert!(delete_attempt(&conn, "blocked").is_err());
    assert!(attempt_exists(&conn, "blocked"));
    assert_coach_request(&conn, "blocked", false);
}

fn mode_idempotency_exists(conn: &rusqlite::Connection, scope: &str, key: &str) -> bool {
    conn.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM mode_idempotency WHERE scope = ?1 AND idempotency_key = ?2
         )",
        [scope, key],
        |row| row.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

fn attempt_exists(conn: &rusqlite::Connection, attempt_id: &str) -> bool {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM attempts WHERE id = ?1)",
        [attempt_id],
        |row| row.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

#[test]
fn delete_removes_jiufen_provider_records_of_that_attempt_only() {
    let (_dir, conn) = open_db();
    for id in ["gone", "kept"] {
        upsert_attempt(&conn, &terminal_attempt(id)).unwrap();
        for prefix in ["receipt-v2", "submit-v1", "suite-submit-v1"] {
            conn.execute(
                "INSERT INTO settings(namespace, key, value_json, updated_at) VALUES ('jiufen.online', ?1, '{}', '0')",
                [format!("{prefix}-{id}")],
            )
            .unwrap();
        }
    }
    assert!(delete_attempt(&conn, "gone").unwrap());
    let keys: Vec<String> = conn
        .prepare("SELECT key FROM settings WHERE namespace='jiufen.online'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|k| k.ends_with("-kept")));
}

#[test]
fn deleting_an_attempt_nulls_vocabulary_source_via_foreign_key() {
    let (_dir, conn) = open_db();
    upsert_attempt(&conn, &terminal_attempt("a1")).unwrap();
    conn.execute(
        "INSERT INTO vocabulary_items (id, term, normalized_term, source_attempt_id, created_at, updated_at)
         VALUES ('v1', 'term', 'term', 'a1', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    assert!(delete_attempt(&conn, "a1").unwrap());
    let source: Option<String> = conn
        .query_row("SELECT source_attempt_id FROM vocabulary_items WHERE id = 'v1'", [], |row| row.get(0))
        .unwrap();
    assert_eq!(source, None);
}

#[test]
fn activity_days_count_completed_practices_per_local_day() {
    let (_dir, conn) = open_db();
    let mut noon = terminal_attempt("a1");
    noon.submitted_at = Some("2025-03-10T12:00:00Z".into());
    let mut same_day = terminal_attempt("a2");
    same_day.submitted_at = Some("2025-03-10T12:30:00Z".into());
    let mut other_day = terminal_attempt("a3");
    other_day.submitted_at = Some("2025-03-20T12:00:00Z".into());
    for attempt in [&noon, &same_day, &other_day, &open_attempt("a4", AttemptStatus::Active)] {
        upsert_attempt(&conn, attempt).unwrap();
    }
    let all = ielts_db::history_activity_days(&conn, None, None).unwrap();
    assert_eq!(all.iter().map(|row| row.count).sum::<u32>(), 3);
    assert!(all.iter().all(|row| row.activity == "reading"));
    let march_10 = ielts_db::history_activity_days(&conn, Some("2025-03-10"), Some("2025-03-10")).unwrap();
    assert_eq!(march_10.len(), 1);
    assert_eq!(march_10[0].count, 2);
}

fn insert_finished_suite(conn: &rusqlite::Connection, id: &str, status: &str, aggregate: &str) {
    conn.execute(
        "INSERT INTO reading_suites (id, mode, flow_mode, status, aggregate_json, created_at, updated_at)
         VALUES (?1, 'suite', 'classic', ?2, ?3, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        rusqlite::params![id, status, aggregate],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO mode_idempotency (scope, idempotency_key, entity_id, response_json, created_at)
         VALUES ('suite.create', ?1, ?1, '{}', '2026-01-01T00:00:00Z')",
        [id],
    )
    .unwrap();
}

fn suite_ids(conn: &rusqlite::Connection) -> Vec<String> {
    conn.prepare("SELECT id FROM reading_suites ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn zero_attempt_finished_suite_can_be_deleted_by_id() {
    let (_dir, conn) = open_db();
    insert_finished_suite(&conn, "cancelled-suite", "cancelled", "{}");
    insert_finished_suite(&conn, "other-suite", "cancelled", "{}");
    let ids = vec!["cancelled-suite".to_string()];

    assert_eq!(ielts_db::count_deletable_history_attempts(&conn, &ids).unwrap(), 1);
    assert_eq!(delete_history_attempts(&conn, &ids).unwrap(), 1);

    assert_eq!(suite_ids(&conn), vec!["other-suite".to_string()]);
    assert!(!mode_idempotency_exists(&conn, "suite.create", "cancelled-suite"));
}

#[test]
fn clear_history_removes_zero_attempt_suites_but_not_active_ones() {
    let (_dir, conn) = open_db();
    insert_finished_suite(&conn, "failed-suite", "failed", "{}");
    insert_finished_suite(&conn, "live-suite", "active", "{}");

    assert_eq!(ielts_db::count_clearable_history(&conn, Some(Activity::Writing)).unwrap(), 0);
    assert_eq!(ielts_db::count_clearable_history(&conn, None).unwrap(), 1);
    assert_eq!(clear_history(&conn, None).unwrap(), 1);

    assert_eq!(suite_ids(&conn), vec!["live-suite".to_string()]);
}

#[test]
fn malformed_suite_json_does_not_abort_the_grouped_history_list() {
    let (_dir, conn) = open_db();
    insert_finished_suite(&conn, "broken-suite", "completed", "{not json");
    conn.execute("UPDATE reading_suites SET workflow_json = 'nope' WHERE id = 'broken-suite'", []).unwrap();

    let query = serde_json::from_value(json!({})).unwrap();
    let page = ielts_db::list_history_records(&conn, &query).unwrap();
    assert!(page.items.iter().any(|item| item.id == "broken-suite"));
}
