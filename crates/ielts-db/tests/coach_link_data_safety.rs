//! P0 data-safety regressions for coach result links.
//!
//! 1. Deleting ONE history attempt runs the M2 projection rebuild. The
//!    observations of the surviving attempts must come back with the same
//!    deterministic ids, and the deleted attempt's observations must go.
//! 2. A backup containing coach strategy assignments with a
//!    `context_snapshot_id` could not be restored on a fresh device: the
//!    referenced `agent_context_snapshots` table was not part of the backup, so
//!    the restore aborted with "foreign key violation after restore".

use ielts_db::{
    append_coach_message, delete_attempt, ensure_coach_thread, migrate, open_connection,
    AppendCoachMessageCommand, DbOpenOptions, EnsureCoachThreadCommand,
};
use rusqlite::{params, Connection};
use tempfile::tempdir;

fn open(path: &std::path::Path) -> Connection {
    let mut conn = open_connection(&DbOpenOptions::create(path)).unwrap();
    migrate(&mut conn).unwrap();
    conn
}

fn insert_attempt(conn: &Connection, id: &str) {
    let now = "2026-08-16T00:00:00Z";
    conn.execute(
        "INSERT INTO attempts (
            id, activity, asset_id, mode, suite_id, status, started_at, submitted_at,
            completed_at, duration_ms, score_value, score_scale, correct_count,
            question_count, title_snapshot, prompt_snapshot, content_text,
            schema_version, created_at, updated_at, task_type
         ) VALUES (?1, 'writing', NULL, 'freeform', NULL, 'completed', ?2, ?2, ?2,
                   0, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 2, ?2, ?2, 'task2')",
        params![id, now],
    )
    .unwrap();
}

/// A reading-question ledger event owned by `attempt_id`, so the projection
/// derives observations from it and history deletion cascades it away.
fn insert_question_event(conn: &Connection, event_id: &str, attempt_id: &str, asset_id: &str) {
    let payload = format!(
        r#"{{"attemptId":"{attempt_id}","assetId":"{asset_id}","questionId":"q-1","attemptOrdinal":1,"isCorrect":true,"questionKind":"mcq","changeCount":0,"visitCount":1,"elapsedMs":900,"firstTryCorrect":true}}"#
    );
    let digest = {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(payload.as_bytes()))
    };
    conn.execute(
        "INSERT INTO learning_events
           (id, user_id, event_type, source_kind, source_id, idempotency_key, activity,
            asset_id, attempt_id, question_id, skill_key, occurred_at, payload_json,
            content_hash, schema_version, consolidation_state, sensitivity, created_at,
            updated_at)
         VALUES (?1,'local','reading_question_outcome','test',?1,?1,'reading',
                 ?2,?3,'q-1',NULL,'2026-08-16T00:00:00Z',?4,?5,1,'pending',
                 'normal','2026-08-16T00:00:00Z','2026-08-16T00:00:00Z')",
        params![event_id, asset_id, attempt_id, payload, digest],
    )
    .unwrap();
}

/// The outcome observation projected from `event_id`.
fn observation_for_event(conn: &Connection, event_id: &str) -> String {
    conn.query_row(
        "SELECT o.id FROM learner_observations o
         JOIN learner_observation_evidence e ON e.observation_id = o.id
         WHERE e.event_id = ?1 AND o.observation_type = 'reading.question.outcome'",
        params![event_id],
        |row| row.get(0),
    )
    .unwrap()
}

fn coach_message(conn: &Connection) -> String {
    let thread = ensure_coach_thread(
        conn,
        &EnsureCoachThreadCommand {
            thread_id: None,
            attempt_id: None,
            asset_id: None,
            kind: "review".into(),
        },
    )
    .unwrap();
    append_coach_message(
        conn,
        &AppendCoachMessageCommand {
            thread_id: thread.id,
            role: "assistant".into(),
            content: "strategy".into(),
            structured_payload: None,
            status: "completed".into(),
        },
    )
    .unwrap()
    .id
}

fn insert_coach_assignment(conn: &Connection, id: &str, message_id: &str, snapshot: Option<&str>) {
    conn.execute(
        "INSERT INTO coach_strategy_assignments_v0
           (id, user_id, coach_message_id, strategy_id, skills_addressed_json,
            memory_ids_used_json, context_snapshot_id, followup_type, created_at)
         VALUES (?1,'local',?2,'evidence_first_v1','[]','[]',?3,'explain',
                 '2026-08-16T00:00:00Z')",
        params![id, message_id, snapshot],
    )
    .unwrap();
}

#[test]
fn deleting_one_attempt_keeps_the_observation_ids_of_other_attempts() {
    let dir = tempdir().unwrap();
    let conn = open(&dir.path().join("delete.db"));
    insert_attempt(&conn, "att-keep");
    insert_attempt(&conn, "att-drop");
    insert_question_event(&conn, "ev-keep", "att-keep", "asset-keep");
    insert_question_event(&conn, "ev-drop", "att-drop", "asset-drop");
    ielts_db::learning_observations_rebuild(&conn).unwrap();
    let keep_obs = observation_for_event(&conn, "ev-keep");
    let drop_obs = observation_for_event(&conn, "ev-drop");

    assert!(delete_attempt(&conn, "att-drop").unwrap());

    // The surviving attempt's observation keeps its deterministic id ...
    assert_eq!(observation_for_event(&conn, "ev-keep"), keep_obs);
    // ... and the deleted attempt's observation is gone.
    let dropped: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM learner_observations WHERE id = ?1",
            params![drop_obs],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(dropped, 0);

    // A plain rebuild (the learning_observations_rebuild command) is also
    // non-destructive for observations whose evidence is unchanged.
    ielts_db::learning_observations_rebuild(&conn).unwrap();
    assert_eq!(observation_for_event(&conn, "ev-keep"), keep_obs);
}

fn insert_context_snapshot(conn: &Connection, id: &str) {
    conn.execute(
        "INSERT INTO agent_context_snapshots
           (id, run_id, planner_version, scope, query_plan_json, token_budget,
            used_tokens, rendered_context, content_hash, created_at)
         VALUES (?1, NULL, 'planner.v1', 'coach', '{}', 1000, 10, 'ctx', 'hash',
                 '2026-08-16T00:00:00Z')",
        params![id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO agent_context_items
           (snapshot_id, item_type, item_id, rank, score, estimated_tokens,
            inclusion_reason, provenance_json)
         VALUES (?1, 'memory', 'mem-1', 0, 1.0, 5, 'relevant', NULL)",
        params![id],
    )
    .unwrap();
}

fn snapshot_ref(conn: &Connection, table: &str, id: &str) -> Option<String> {
    conn.query_row(
        &format!("SELECT context_snapshot_id FROM {table} WHERE id = ?1"),
        params![id],
        |row| row.get(0),
    )
    .unwrap()
}

/// Keep the manifest's table and row counts in step with a fabricated payload.
fn recount(package: &mut ielts_domain::dto::BackupPackage) {
    package.manifest.table_count = package.database.len() as u32;
    package.manifest.row_count = package
        .database
        .iter()
        .map(|table| table.rows.len() as u64)
        .sum::<u64>()
        + package.secret_refs.len() as u64;
}

fn rechecksum(package: &mut ielts_domain::dto::BackupPackage) {
    recount(package);
    package.manifest.checksum_sha256.clear();
    package.manifest.checksum_sha256 = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(serde_json::to_vec(package).unwrap()))
    };
}

#[test]
fn backup_with_context_snapshot_references_restores_on_a_fresh_device() {
    let dir = tempdir().unwrap();
    let source = open(&dir.path().join("source.db"));
    insert_context_snapshot(&source, "ctx-1");
    let message = coach_message(&source);
    insert_coach_assignment(&source, "asg-1", &message, Some("ctx-1"));

    let package = ielts_db::create_backup_package(&source, "test").unwrap();

    let target = open(&dir.path().join("target.db"));
    let report = ielts_db::import_backup(&target, &package, false).unwrap();
    assert!(
        report.ok,
        "a backup with recent coach records must restore on a fresh device: {:?}",
        report.errors
    );

    // The coach records and their context provenance both survive.
    assert_eq!(
        snapshot_ref(&target, "coach_strategy_assignments_v0", "asg-1").as_deref(),
        Some("ctx-1")
    );
    let items: i64 = target
        .query_row(
            "SELECT COUNT(*) FROM agent_context_items WHERE snapshot_id = 'ctx-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(items, 1);
}

#[test]
fn a_table_outside_the_canonical_set_is_rejected() {
    let dir = tempdir().unwrap();
    let source = open(&dir.path().join("source.db"));
    let mut package = ielts_db::create_backup_package(&source, "test").unwrap();
    package.database.push(ielts_domain::dto::BackupTable {
        name: "future_only".to_owned(),
        columns: vec!["id".to_owned()],
        rows: vec![vec![ielts_domain::dto::BackupSqlValue::Text("row".to_owned())]],
    });
    rechecksum(&mut package);

    let error = ielts_db::validate_backup(&package).unwrap_err();
    assert!(error.to_string().contains("unsupported table: future_only"), "{error}");
    let target = open(&dir.path().join("target.db"));
    assert!(!ielts_db::import_backup(&target, &package, false).unwrap().ok);
}
