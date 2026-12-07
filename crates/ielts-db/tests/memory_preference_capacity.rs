//! Capacity governance and the preference/goal namespaces. Preference and goal
//! memories are shielded from every other namespace's eviction; the learner's own
//! are never evicted at all.
use ielts_db::{
    apply_memory_mutations, learning_observations_rebuild, migrate, open_connection, DbOpenOptions,
    MemoryWriteContext,
};
use ielts_domain::{
    Activity, MemoryMutationProposal, MemoryNamespace, MemoryScope, MemorySourceClass,
    MAX_ACTIVE_MEMORY_PER_SCOPE,
};
use rusqlite::{params, Connection};
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

fn open_db() -> (tempfile::TempDir, Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("capacity.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn sha256(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn observation(conn: &Connection) -> String {
    let payload = json!({
        "attemptId": "attempt-1", "assetId": "asset-1", "questionId": "question-1", "attemptOrdinal": 1,
        "isCorrect": false, "questionKind": "mcq", "changeCount": 1, "visitCount": 2, "elapsedMs": 900,
        "firstTryCorrect": false
    })
    .to_string();
    conn.execute(
        "INSERT INTO learning_events
         (id,user_id,event_type,source_kind,source_id,idempotency_key,activity,asset_id,
          occurred_at,payload_json,schema_version,consolidation_state,sensitivity,
          created_at,updated_at)
         VALUES ('event-1','local','reading_question_outcome','test','event-1','event-1','reading','asset-1',
                 '2026-08-13T03:00:00Z',?1,1,'pending','normal','2026-08-13T03:00:00Z','2026-08-13T03:00:00Z')",
        params![payload],
    )
    .unwrap();
    learning_observations_rebuild(conn).unwrap();
    conn.query_row("SELECT id FROM learner_observations WHERE namespace='reading' ORDER BY id LIMIT 1", [], |row| row.get(0))
        .unwrap()
}

/// A scope at capacity: every memory is an observed strategy of equal value.
fn full_scope(conn: &Connection) {
    for index in 0..MAX_ACTIVE_MEMORY_PER_SCOPE {
        let id = format!("mem-capacity-{index}");
        let key = format!("strategy.reading.capacity_{index}");
        conn.execute(
            "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,last_observed_at,version,created_by,content_hash,created_at,updated_at) VALUES (?1,'local','strategy','activity:reading',?2,?2,?2,'active','consolidated',0.8,'baseline','2026-08-13T03:00:00Z',1,'test',?3,'2026-08-13T03:00:00Z','2026-08-13T03:00:00Z')",
            params![id, key, sha256(&key)],
        )
        .unwrap();
    }
}

fn make_preferences(conn: &Connection, count: usize, source_class: &str) {
    for index in 0..count {
        conn.execute(
            "UPDATE memory_items SET namespace='preference', source_class=?2 WHERE id=?1",
            params![format!("mem-capacity-{index}"), source_class],
        )
        .unwrap();
    }
}

fn status(conn: &Connection, id: &str) -> String {
    conn.query_row("SELECT status FROM memory_items WHERE id=?1", [id], |row| row.get(0)).unwrap()
}

fn active_in_scope(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM memory_items WHERE scope='activity:reading' AND status='active'", [], |row| row.get(0))
        .unwrap()
}

/// The weekly dream's ADD of a preference memory, applied; returns the new memory id.
fn add_preference(conn: &Connection, evidence: &str, key: &str) -> String {
    let proposal = MemoryMutationProposal::Add {
        namespace: MemoryNamespace::Preference,
        canonical_key: key.into(),
        scope: MemoryScope::Activity { key: Activity::Reading },
        statement: format!("{key} statement."),
        evidence_observation_ids: vec![evidence.into()],
        horizon: None,
    };
    let outcome = apply_memory_mutations(
        conn,
        &MemoryWriteContext {
            user_id: "local",
            source_class: MemorySourceClass::Consolidated,
            actor_type: "dream",
            actor_id: Some("weekly_dream"),
            run_id: None,
            reason: "weekly dream",
        },
        &[proposal],
    )
    .unwrap();
    assert_eq!(outcome.rejected, 0);
    outcome.applied[0].memory_id.clone().unwrap()
}

#[test]
fn the_learners_own_preferences_are_never_displaced() {
    let (_dir, conn) = open_db();
    let evidence = observation(&conn);
    full_scope(&conn);
    make_preferences(&conn, 40, "user_explicit");
    conn.execute("UPDATE memory_items SET confidence=0.1 WHERE id='mem-capacity-90'", []).unwrap();

    add_preference(&conn, &evidence, "preference.reading.new_wish");

    for index in 0..40 {
        assert_eq!(status(&conn, &format!("mem-capacity-{index}")), "active");
    }
    assert_eq!(status(&conn, "mem-capacity-90"), "archived", "the ordinary full-scope rule applies");
    assert_eq!(active_in_scope(&conn), MAX_ACTIVE_MEMORY_PER_SCOPE as i64);
}

fn weekly_context<'a>(run_id: Option<&'a str>) -> MemoryWriteContext<'a> {
    MemoryWriteContext {
        user_id: "local",
        source_class: MemorySourceClass::Consolidated,
        actor_type: "dream",
        actor_id: Some("weekly_dream"),
        run_id,
        reason: "weekly dream",
    }
}

fn reading_add(evidence: &str, key: &str) -> MemoryMutationProposal {
    MemoryMutationProposal::Add {
        namespace: MemoryNamespace::Strategy,
        canonical_key: key.into(),
        scope: MemoryScope::Activity { key: Activity::Reading },
        statement: format!("{key} statement."),
        evidence_observation_ids: vec![evidence.into()],
        horizon: None,
    }
}

#[test]
fn a_weekly_add_that_evicts_records_the_archive_under_its_run() {
    let (_dir, conn) = open_db();
    let evidence = observation(&conn);
    full_scope(&conn);
    // `run-evict` is not a dream_runs row; the FK is not what this test is about.
    conn.execute_batch("PRAGMA foreign_keys=OFF").unwrap();

    let outcome =
        apply_memory_mutations(&conn, &weekly_context(Some("run-evict")), &[reading_add(&evidence, "strategy.reading.fresh")])
            .unwrap();
    assert_eq!(outcome.rejected, 0);

    let changes = ielts_db::weekly_memory_changes(&conn, "run-evict").unwrap();
    let actions: Vec<&str> = changes.iter().map(|change| change.action.as_str()).collect();
    assert_eq!(actions, ["ARCHIVE", "ADD"], "the eviction precedes the add that caused it");
}

#[test]
fn a_failure_that_is_not_a_refusal_aborts_the_run_and_leaves_memory_alone() {
    let (_dir, conn) = open_db();
    let evidence = observation(&conn);
    conn.execute_batch("ALTER TABLE memory_mutations RENAME TO memory_mutations_gone").unwrap();

    let result = apply_memory_mutations(&conn, &weekly_context(None), &[reading_add(&evidence, "strategy.reading.doomed")]);

    assert!(result.is_err(), "a broken write is the run's failure, not a refused proposal");
    let items: i64 = conn.query_row("SELECT COUNT(*) FROM memory_items", [], |row| row.get(0)).unwrap();
    assert_eq!(items, 0);
}
