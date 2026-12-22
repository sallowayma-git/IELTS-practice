use std::path::Path;

use chrono::{Duration, Utc};
use ielts_db::practice_sets::{apply, Action};
use ielts_db::{migrate, open_connection, with_delete_gate, DbOpenOptions};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use tempfile::tempdir;

struct TestDb {
    _dir: tempfile::TempDir,
    conn: Connection,
}

fn open_db() -> TestDb {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sets.db");
    let mut conn = open_connection(&DbOpenOptions::create(path)).unwrap();
    migrate(&mut conn).unwrap();
    asset(&conn, "r1", "reading", "builtin");
    asset(&conn, "l1", "listening", "builtin");
    asset(&conn, "w1", "writing", "imported");
    conn.execute_batch(
        "INSERT INTO writing_topics (asset_id, task_type, title_json, is_official, created_at, updated_at)
         VALUES ('w1', 'task2', 'Topic', 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .unwrap();
    TestDb { _dir: dir, conn }
}

fn asset(conn: &Connection, id: &str, activity: &str, source: &str) {
    conn.execute(
        "INSERT INTO practice_assets (id, activity, source_kind, title, content_ref, schema_version,
             fingerprint, pdf_only, created_at, updated_at, metadata_json)
         VALUES (?1, ?2, ?3, ?1, ?4, 2, ?1, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', ?5)",
        params![id, activity, source, concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
                json!({"answerable": true}).to_string()],
    )
    .unwrap();
}

/// An attempt submitted `minutes` from now.
fn attempt(conn: &Connection, id: &str, asset_id: &str, mode: &str, status: &str, minutes: i64) {
    let at = (Utc::now() + Duration::minutes(minutes)).to_rfc3339();
    conn.execute(
        "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at, submitted_at,
             correct_count, question_count, schema_version, created_at, updated_at)
         SELECT ?1, activity, id, ?3, ?4, ?5, ?5, 9, 13, 2, ?5, ?5
         FROM practice_assets WHERE id = ?2",
        params![id, asset_id, mode, status, at],
    )
    .unwrap();
}

fn run(conn: &Connection, action: Value) -> Result<Value, String> {
    // Only authored listening papers look at the folder.
    run_in(conn, Path::new("no-authored-folder"), action)
}

fn run_in(conn: &Connection, dir: &Path, action: Value) -> Result<Value, String> {
    let action: Action = serde_json::from_value(action).unwrap();
    apply(conn, dir, action).map_err(|error| error.to_string())
}

fn create(conn: &Connection, ids: &[&str]) -> String {
    let made = run(conn, json!({"kind": "create", "title": "Mock", "assetIds": ids})).unwrap();
    made["set"]["id"].as_str().unwrap().into()
}

fn start(conn: &Connection, set: &str) -> Value {
    run(conn, json!({"kind": "start", "id": set})).unwrap()["session"].clone()
}

fn open(conn: &Connection, session: &Value, position: u32) {
    run(conn, json!({"kind": "open", "sessionId": session["id"], "position": position})).unwrap();
}

fn read(conn: &Connection, session: &Value) -> Value {
    run(conn, json!({"kind": "session", "id": session["id"]})).unwrap()["session"].clone()
}

#[test]
fn only_ordinary_work_submitted_after_opening_counts_once() {
    let db = open_db();
    let conn = &db.conn;
    let session = start(conn, &create(conn, &["r1"]));
    attempt(conn, "unopened", "r1", "single", "completed", 1);
    assert_eq!(read(conn, &session)["items"][0]["submittedAt"], Value::Null);
    conn.execute_batch("UPDATE attempts SET submitted_at = '2000-01-01T00:00:00Z'").unwrap();

    open(conn, &session, 0);
    attempt(conn, "memorised", "r1", "memorize", "completed", 1);
    attempt(conn, "endless", "r1", "endless", "completed", 1);
    attempt(conn, "suite", "r1", "suite", "completed", 1);
    attempt(conn, "draft", "r1", "single", "draft", 1);
    attempt(conn, "zyz-reading:x", "r1", "single", "completed", 1);
    assert_eq!(read(conn, &session)["status"], "active");

    attempt(conn, "first", "r1", "single", "completed", 2);
    attempt(conn, "second", "r1", "single", "completed", 3);
    let done = read(conn, &session);
    assert_eq!(done["status"], "completed");
    assert_eq!(done["items"][0]["attemptId"], "first");
    assert_eq!(done["items"][0]["correctCount"], 9.0);
    assert_eq!(done["items"][0]["questionCount"], 13);
    assert_eq!(done["endedAt"], done["items"][0]["submittedAt"]);

    with_delete_gate(conn, || {
        Ok(conn.execute("DELETE FROM attempts WHERE id = 'first'", [])?)
    })
    .unwrap();
    let kept = read(conn, &session);
    assert_eq!(kept["items"][0]["attemptId"], Value::Null);
    assert_eq!(kept["items"][0]["correctCount"], Value::Null);
    assert!(kept["items"][0]["submittedAt"].is_string());
}

#[test]
fn essays_count_from_submission_and_simulations_do_not() {
    let db = open_db();
    let conn = &db.conn;
    let session = start(conn, &create(conn, &["w1", "l1"]));
    assert_eq!(session["items"][0]["taskType"], "task2");
    open(conn, &session, 0);

    attempt(conn, "simulated", "w1", "bank", "submitted", 1);
    conn.execute_batch(
        "INSERT INTO writing_simulations (id, start_request_id, task1_attempt_id, task1_topic_id,
             task2_topic_id, task1_topic_category, task2_topic_category, started_at, deadline_at)
         VALUES ('sim', 'sim', 'simulated', 'w1', 'w1', 'x', 'x', '2026-01-01', '2026-01-02')",
    )
    .unwrap();
    assert_eq!(read(conn, &session)["items"][0]["submittedAt"], Value::Null);

    attempt(conn, "essay", "w1", "bank", "submitted", 2);
    let pending = read(conn, &session);
    assert_eq!(pending["items"][0]["attemptId"], "essay");
    assert_eq!(pending["items"][0]["scoreValue"], Value::Null);
    assert_eq!(pending["status"], "active");

    conn.execute_batch("UPDATE attempts SET status = 'completed', score_value = 6.5 WHERE id = 'essay'")
        .unwrap();
    assert_eq!(read(conn, &session)["items"][0]["scoreValue"], 6.5);
}

#[test]
fn a_set_keeps_one_running_session_with_the_newest_authored_version() {
    let db = open_db();
    let conn = &db.conn;
    asset(conn, "user-e-v1", "reading", "imported");
    conn.execute_batch(
        "INSERT INTO authored_exams (id, activity, title, draft_json, created_at, updated_at)
         VALUES ('e', 'reading', 'Mine', '{}', 'now', 'now');
         INSERT INTO authored_versions (asset_id, exam_id, version, payload_json, created_at)
         VALUES ('user-e-v1', 'e', 1, '{}', 'now');",
    )
    .unwrap();
    let set = create(conn, &["user-e-v1", "l1"]);
    asset(conn, "user-e-v2", "reading", "imported");
    conn.execute_batch(
        "INSERT INTO authored_versions (asset_id, exam_id, version, payload_json, created_at)
         VALUES ('user-e-v2', 'e', 2, '{}', 'now')",
    )
    .unwrap();

    let found = run(conn, json!({"kind": "candidates", "activity": "reading"})).unwrap();
    let ids: Vec<_> = found["items"].as_array().unwrap().iter().map(|i| i["assetId"].as_str().unwrap()).collect();
    assert_eq!(ids, ["user-e-v2", "r1"]);

    let session = start(conn, &set);
    assert_eq!(session["items"][0]["assetId"], "user-e-v2");
    assert_eq!(start(conn, &set)["id"], session["id"]);

    run(conn, json!({"kind": "cancel", "sessionId": session["id"]})).unwrap();
    assert!(run(conn, json!({"kind": "open", "sessionId": session["id"], "position": 0})).is_err());
    assert_ne!(start(conn, &set)["id"], session["id"]);

    conn.execute_batch("UPDATE authored_exams SET deleted_at = 'now'").unwrap();
    let list = run(conn, json!({"kind": "list"})).unwrap();
    assert_eq!(list["sets"][0]["items"][0]["missing"], true);
    run(conn, json!({"kind": "delete", "id": set})).unwrap();
    let list = run(conn, json!({"kind": "list"})).unwrap();
    assert!(list["sets"].as_array().unwrap().is_empty());
    // Both ended runs stay readable; none is still going.
    let sessions = list["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert!(sessions.iter().all(|session| session["status"] == "cancelled"));
}

#[test]
fn unscorable_or_missing_papers_are_excluded_even_after_a_set_was_saved() {
    let db = open_db();
    let conn = &db.conn;
    let set = create(conn, &["r1"]);
    asset(conn, "idictation-reading-x", "reading", "builtin");
    asset(conn, "missing", "reading", "builtin");
    conn.execute_batch(
        "UPDATE practice_assets SET metadata_json = '{\"answerable\":false}' WHERE id = 'r1';
         UPDATE practice_assets SET content_ref = NULL WHERE id = 'missing';",
    ).unwrap();
    let found = run(conn, json!({"kind": "candidates", "activity": "reading"})).unwrap();
    assert_eq!(found["items"], json!([]));
    for id in ["r1", "idictation-reading-x", "missing"] {
        let result = run(conn, json!({"kind": "create", "title": "Mock", "assetIds": [id]}));
        assert!(result.unwrap_err().contains("practice_sets.missing_paper"));
    }
    let result = run(conn, json!({"kind": "start", "id": set}));
    assert!(result.unwrap_err().contains("practice_sets.missing_paper"));
}

#[test]
fn invalid_sets_are_refused_and_leave_nothing_behind() {
    let db = open_db();
    let conn = &db.conn;
    let many = vec!["r1"; 13];
    for (title, ids, code) in [
        ("  ", vec!["r1"], "practice_sets.title"),
        ("A", vec![], "practice_sets.count"),
        ("A", many, "practice_sets.count"),
        ("A", vec!["nothing"], "practice_sets.missing_paper"),
        ("A", vec!["r1", "r1"], "practice_sets.repeated"),
    ] {
        let error = run(conn, json!({"kind": "create", "title": title, "assetIds": ids})).unwrap_err();
        assert!(error.contains(code), "{error}");
    }
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM practice_sets", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn one_submission_goes_to_the_member_opened_last() {
    let db = open_db();
    let conn = &db.conn;
    let a = start(conn, &create(conn, &["r1"]));
    let b = start(conn, &create(conn, &["r1"]));
    open(conn, &a, 0);
    open(conn, &b, 0);
    attempt(conn, "one", "r1", "single", "completed", 1);
    // Reading the other run first changes nothing.
    assert_eq!(read(conn, &a)["items"][0]["submittedAt"], Value::Null);
    assert_eq!(read(conn, &b)["items"][0]["attemptId"], "one");

    open(conn, &a, 0);
    attempt(conn, "two", "r1", "single", "completed", 2);
    assert_eq!(read(conn, &a)["items"][0]["attemptId"], "two");
    assert_eq!(read(conn, &b)["items"][0]["attemptId"], "one");
}

#[test]
fn reopening_moves_the_next_submission_but_not_an_earlier_one() {
    let db = open_db();
    let conn = &db.conn;
    let a = start(conn, &create(conn, &["r1"]));
    let b = start(conn, &create(conn, &["r1"]));
    open(conn, &a, 0);
    open(conn, &b, 0);
    open(conn, &a, 0);
    attempt(conn, "one", "r1", "single", "completed", 1);
    assert_eq!(read(conn, &b)["items"][0]["submittedAt"], Value::Null);
    assert_eq!(read(conn, &a)["items"][0]["attemptId"], "one");

    // Already linked: opening B and reading it cannot take it again.
    open(conn, &b, 0);
    assert_eq!(read(conn, &b)["items"][0]["submittedAt"], Value::Null);
    let twice = conn.execute(
        "UPDATE practice_set_session_items SET attempt_id = 'one' WHERE attempt_id IS NULL",
        [],
    );
    assert!(twice.is_err());
}

#[test]
fn finished_runs_are_ordered_by_when_they_ended() {
    let db = open_db();
    let conn = &db.conn;
    let older = start(conn, &create(conn, &["r1"]));
    let newer = start(conn, &create(conn, &["l1"]));
    for run_of in [&newer, &older] {
        let cancelled = run(conn, json!({"kind": "cancel", "sessionId": run_of["id"]})).unwrap();
        assert!(cancelled["session"]["endedAt"].is_string());
    }
    let list = run(conn, json!({"kind": "list"})).unwrap();
    assert_eq!(list["sessions"][0]["id"], older["id"]);
    assert_eq!(list["sessions"][1]["id"], newer["id"]);
}

/// Publishes a one-question listening paper that plays `file`.
fn publish_listening(conn: &Connection, dir: &Path, file: &str) -> String {
    let paper = json!({
        "schemaVersion": 1,
        "activity": "listening",
        "title": "Talk",
        "audio": { "file": file, "name": "talk.mp3" },
        "groups": [{
            "id": "g1",
            "taskType": "single_choice",
            "options": [{ "label": "A", "text": "one" }, { "label": "B", "text": "two" }],
            "questions": [{ "id": "a", "prompt": "Which one?", "answer": ["A"] }]
        }]
    });
    let authoring = |action: Value| {
        let action = serde_json::from_value(action).unwrap();
        ielts_db::authoring::apply(conn, dir, action).unwrap()
    };
    let made = authoring(json!({"kind": "create", "paper": paper}));
    let published = authoring(json!({"kind": "publish", "id": made["id"], "revision": 1}));
    published["latestAssetId"].as_str().unwrap().into()
}

#[test]
fn a_paper_without_its_recording_cannot_be_added_started_or_opened() {
    let db = open_db();
    let conn = &db.conn;
    let folder = tempdir().unwrap();
    let dir = folder.path();
    let file = format!("{}.mp3", "a".repeat(64));
    let recording = dir.join("audio").join(&file);
    std::fs::create_dir_all(dir.join("audio")).unwrap();
    std::fs::write(&recording, b"sound").unwrap();
    let asset = publish_listening(conn, dir, &file);

    let ok = |action: Value| run_in(conn, dir, action).unwrap();
    let refused = |action: Value| {
        let error = run_in(conn, dir, action).unwrap_err();
        assert!(error.contains("practice_sets.audio_missing"), "{error}");
    };
    let new_set = json!({"kind": "create", "title": "Mock", "assetIds": [asset, "r1"]});
    let set = ok(new_set.clone())["set"]["id"].clone();
    let session = ok(json!({"kind": "start", "id": set}))["session"].clone();
    std::fs::remove_file(&recording).unwrap();

    let found = ok(json!({"kind": "candidates", "activity": "listening"}));
    assert_eq!(found["items"][0]["audioMissing"], true);
    let list = ok(json!({"kind": "list"}));
    assert_eq!(list["sets"][0]["items"][0]["audioMissing"], true);
    assert_eq!(list["sets"][0]["items"][0]["missing"], false);
    assert_eq!(list["sessions"][0]["items"][0]["audioMissing"], true);
    refused(new_set);
    let open_first = json!({"kind": "open", "sessionId": session["id"], "position": 0});
    refused(open_first);

    // A paper that went missing stays through a rename.
    let renamed = ok(json!({"kind": "update", "id": set, "title": "Renamed", "assetIds": ["r1", asset]}));
    assert_eq!(renamed["set"]["title"], "Renamed");
    assert_eq!(renamed["set"]["items"][1]["audioMissing"], true);

    // The set can still be edited to replace the paper; then it starts again.
    ok(json!({"kind": "cancel", "sessionId": session["id"]}));
    refused(json!({"kind": "start", "id": set}));
    ok(json!({"kind": "update", "id": set, "title": "Mock", "assetIds": ["r1"]}));
    ok(json!({"kind": "start", "id": set}));

    // Choosing the same file again restores the name, and a submitted member of
    // a run stays viewable even when it goes missing once more.
    std::fs::write(&recording, b"sound").unwrap();
    let again = ok(json!({"kind": "create", "title": "Again", "assetIds": [asset]}))["set"]["id"].clone();
    let run_of = ok(json!({"kind": "start", "id": again}))["session"].clone();
    ok(json!({"kind": "open", "sessionId": run_of["id"], "position": 0}));
    attempt(conn, "heard", &asset, "single", "completed", 1);
    std::fs::remove_file(&recording).unwrap();
    let done = ok(json!({"kind": "session", "id": run_of["id"]}))["session"].clone();
    assert_eq!(done["status"], "completed");
    assert_eq!(done["items"][0]["attemptId"], "heard");
}
