//! Per-turn question-type memories count as recalled on the run's trace:
//! recall bump, ACTIVE_MEMORY context rows, idempotence, and the `signal:` skip.
use ielts_db::*;
use rusqlite::{params, Connection};
use serde_json::json;

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("turn-memory.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

/// A coach thread with one persisted user message, and a begun trace for it.
fn begun_trace(conn: &Connection) -> String {
    let thread = ensure_coach_thread(
        conn,
        &EnsureCoachThreadCommand { thread_id: None, attempt_id: None, asset_id: None, kind: "chat".into() },
    )
    .unwrap();
    let user = append_coach_message(
        conn,
        &AppendCoachMessageCommand {
            thread_id: thread.id.clone(),
            role: "user".into(),
            content: "why".into(),
            structured_payload: None,
            status: "completed".into(),
        },
    )
    .unwrap();
    begin_coach_trace(
        conn,
        &thread.id,
        &user.id,
        &json!({"messages":[{"role":"user","content":"why"}]}),
        "fake-provider",
        "requested-model",
        30_000,
    )
    .unwrap()
}

fn memory(conn: &Connection, id: &str) {
    conn.execute(
        "INSERT INTO memory_items (id,namespace,scope,memory_type,canonical_key,normalized_label,subject_key,content,status,
           source_class,confidence,importance,sensitivity,created_by,content_hash,created_at,updated_at)
         VALUES (?1,'strategy','activity:reading','semantic',?1,?1,'reading.tfng',?1,'active','inferred',0.8,0.5,'normal','test',?1,
           '2026-10-01T00:00:00Z','2026-10-01T00:00:00Z')",
        [id],
    )
    .unwrap();
}

/// A row the frozen learner profile would already have written for this run.
fn frozen_row(conn: &Connection, run: &str, memory_id: &str) {
    conn.execute(
        "INSERT INTO agent_context_items (snapshot_id,item_type,item_id,rank,score,estimated_tokens,inclusion_reason,provenance_json)
         VALUES (?1,'ACTIVE_MEMORY',?2,1,1,0,'frozen coach learner profile','{}')",
        params![format!("context-{run}"), memory_id],
    )
    .unwrap();
}

fn recall(conn: &Connection, id: &str) -> (i64, Option<String>) {
    conn.query_row("SELECT recall_count,last_recalled_at FROM memory_items WHERE id=?1", [id], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })
    .unwrap()
}

fn context_rows(conn: &Connection, run: &str) -> Vec<(String, i64)> {
    let mut stmt = conn
        .prepare("SELECT item_id,rank FROM agent_context_items WHERE snapshot_id=?1 AND item_type='ACTIVE_MEMORY' ORDER BY rank")
        .unwrap();
    stmt.query_map([format!("context-{run}")], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| id.to_string()).collect()
}

#[test]
fn recording_two_memories_bumps_recall_and_appends_context_rows_after_the_frozen_one() {
    let (_dir, conn) = open();
    let run = begun_trace(&conn);
    memory(&conn, "mem-a");
    memory(&conn, "mem-b");
    frozen_row(&conn, &run, "mem-frozen");

    record_turn_memories(&conn, &run, &ids(&["mem-a", "mem-b"])).unwrap();

    for id in ["mem-a", "mem-b"] {
        let (count, last) = recall(&conn, id);
        assert_eq!(count, 1, "{id} recalled once");
        assert!(last.is_some(), "{id} has last_recalled_at");
    }
    assert_eq!(
        context_rows(&conn, &run),
        vec![("mem-frozen".to_string(), 1), ("mem-a".to_string(), 2), ("mem-b".to_string(), 3)]
    );
    let provenance: String = conn
        .query_row(
            "SELECT provenance_json FROM agent_context_items WHERE snapshot_id=?1 AND item_id='mem-a'",
            [format!("context-{run}")],
            |row| row.get(0),
        )
        .unwrap();
    assert!(provenance.contains("coach_question_type_memory"));
}

#[test]
fn recording_the_same_run_twice_does_not_double_count() {
    let (_dir, conn) = open();
    let run = begun_trace(&conn);
    memory(&conn, "mem-a");

    record_turn_memories(&conn, &run, &ids(&["mem-a"])).unwrap();
    record_turn_memories(&conn, &run, &ids(&["mem-a"])).unwrap();

    assert_eq!(recall(&conn, "mem-a").0, 1);
    assert_eq!(context_rows(&conn, &run), vec![("mem-a".to_string(), 1)]);
}

#[test]
fn signal_and_other_non_memory_ids_are_ignored() {
    let (_dir, conn) = open();
    let run = begun_trace(&conn);
    memory(&conn, "mem-a");

    record_turn_memories(&conn, &run, &ids(&["signal:msg-1:0", "mem-a", "pref:x"])).unwrap();

    assert_eq!(recall(&conn, "mem-a").0, 1);
    assert_eq!(context_rows(&conn, &run), vec![("mem-a".to_string(), 1)]);
}

#[test]
fn an_unknown_run_is_ok_and_writes_nothing() {
    let (_dir, conn) = open();
    let _ = begun_trace(&conn);
    memory(&conn, "mem-a");

    record_turn_memories(&conn, "coach-run-missing", &ids(&["mem-a"])).unwrap();

    assert_eq!(recall(&conn, "mem-a").0, 0);
    assert!(context_rows(&conn, "coach-run-missing").is_empty());
}
