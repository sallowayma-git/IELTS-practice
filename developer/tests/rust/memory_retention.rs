use crate::*;
use ielts_domain::MemoryForgetCommand;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

const SECRET: &str = "unique forgotten learning preference";
const FORGOTTEN: &str = "mem-forgotten";

fn fixture() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    for (id, text) in [(FORGOTTEN, SECRET), ("mem-kept", "retained preference")] {
        conn.execute(
            "INSERT INTO memory_items(id,namespace,scope,canonical_key,normalized_label,
             content,source_class,created_by,content_hash,created_at,updated_at)
             VALUES(?1,'preference','global',?1,?2,?2,'user_explicit','local',?1,'2026-12-10','2026-12-10')",
            params![id, text],
        ).unwrap();
    }
    ensure_coach_thread(&conn, &EnsureCoachThreadCommand {
        thread_id: Some("practice".into()), attempt_id: None, asset_id: None, kind: "chat".into(),
    }).unwrap();
    conn
}

fn forget(conn: &Connection) {
    forget_memory(conn, &MemoryForgetCommand {
        memory_id: FORGOTTEN.into(), expected_version: 1,
        actor_type: "user".into(), actor_id: Some("local".into()), reason: "forget".into(),
    }).unwrap();
}

fn set_profile(conn: &Connection, raw: &str) {
    conn.execute("UPDATE coach_threads SET learner_profile_json=?1 WHERE id='practice'", [raw]).unwrap();
}

#[test]
fn permanent_forget_revokes_old_profiles_and_in_flight_coach_requests_only() {
    let conn = fixture();
    let forgotten = json!({"id":FORGOTTEN,"statement":SECRET});
    let retained = json!({"id":"mem-kept","statement":"still frozen"});
    let raw = json!({
        "preferences":[forgotten,{"id":"preference:global:tone","statement":"brief"}],
        "memories":[forgotten,retained], "legacy":{"keep":true}
    }).to_string();
    set_profile(&conn, &raw);
    conn.execute("UPDATE memory_items SET status='archived' WHERE id='mem-kept'", []).unwrap();
    let frozen = freeze_coach_learner_profile(&conn, "practice").unwrap();
    let request = json!({"messages":[{"role":"user","content":coach_profile_message(&frozen).unwrap()}]});
    let assistant = json!({"system":[{"text":format!("frozen\n{}",json!({"global_memories":[forgotten]}))}]});
    let tool = json!({"input":[{"output":json!({"entries":[{"memoryId":FORGOTTEN,"text":SECRET}]}).to_string()}]});
    for body in [&request, &assistant, &tool] {
        let ids = coach_request_memory_ids(body);
        assert!(ids.contains(FORGOTTEN));
        ensure_coach_memories_current(&conn, &ids).unwrap();
    }
    forget(&conn);
    let stored: String = conn.query_row(
        "SELECT learner_profile_json FROM coach_threads WHERE id='practice'", [], |row| row.get(0),
    ).unwrap();
    assert!(!stored.contains(SECRET));
    let stored: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(stored["memories"], json!([retained]));
    assert_eq!(stored["legacy"]["keep"], true);
    for body in [&request, &assistant, &tool] {
        assert!(ensure_coach_memories_current(&conn, &coach_request_memory_ids(body)).is_err());
    }
    // Simulate a reopened old database with an unfiltered frozen profile.
    set_profile(&conn, &raw);
    for _ in 0..2 {
        let snapshot = freeze_coach_learner_profile(&conn, "practice").unwrap();
        let sent = coach_profile_message(&snapshot).unwrap();
        assert!(!sent.contains(SECRET));
        assert!(sent.contains("still frozen") && sent.contains("brief"));
        assert_eq!(frozen_profile_memory_ids(&conn, "practice").unwrap(), vec!["mem-kept"]);
    }
}
