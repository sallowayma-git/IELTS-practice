use crate::*;
use ielts_domain::{
    display_title, rendered_hash, BlockKind, MemoryForgetCommand, ReportBlock,
    WeeklyMemoryChange, WeeklyReport, WeeklyReportState, WEEKLY_REPORT_SCHEMA_VERSION,
};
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
fn a_practice_receipt_revokes_model_history_without_erasing_the_local_transcript() {
    let conn = fixture();
    let append = |role: &str, content: &str| append_coach_message(&conn, &AppendCoachMessageCommand {
        thread_id: "practice".into(), role: role.into(), content: content.into(),
        structured_payload: None, status: "completed".into(),
    }).unwrap();
    append("user", "original question");
    let answer = append("assistant", SECRET);
    conn.execute(
        "INSERT INTO coach_strategy_assignments_v0
           (id,user_id,coach_message_id,strategy_id,skills_addressed_json,memory_ids_used_json,followup_type,created_at)
         VALUES('assignment','local',?1,'concise_direct_v1','[]',?2,'none',?3)",
        params![answer.id, json!([FORGOTTEN]).to_string(), NOW],
    ).unwrap();
    append("user", "new question");
    append("assistant", "unrelated");
    let replay = CoachReplay::default();
    let before = list_recent_coach_turns(&conn, "practice", 10).unwrap();
    assert_eq!(before.len(), 4);
    replay.track(before.iter().map(|item| item.id.as_str()));
    assert!(replay.current(&conn).unwrap());
    forget(&conn);
    assert!(!replay.current(&conn).unwrap());
    let visible = list_recent_coach_turns(&conn, "practice", 10).unwrap();
    assert_eq!(visible, before[2..]);
    assert_eq!(list_recent_coach_messages(&conn, "practice", 10).unwrap(), before);
}

#[test]
fn permanent_forget_revokes_old_profiles_and_in_flight_coach_requests_only() {
    let conn = fixture();
    let forgotten = json!({"id":FORGOTTEN,"statement":SECRET});
    let retained = json!({"id":"mem-kept","statement":"still frozen"});
    upsert_explicit_preference(&conn, &ielts_domain::ExplicitPreferenceUpsert {
        user_id: "local".into(), preference_key: "tone".into(), scope: "global".into(),
        value: json!("brief"), source: "user".into(),
    }).unwrap();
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

const NOW: &str = "2026-12-12T09:30:00Z";

fn weekly(conn: &Connection) -> (String, WeeklyReport) {
    let facts = build_daily_facts(conn, "local", "2026-12-12").unwrap();
    let journal = insert_journal(conn, "local", &facts, None).unwrap();
    let key = "weekly:2026-W50:2026-12-05T09:30:00Z..2026-12-12T09:30:00Z";
    let run = insert_dream_run(conn, "local", &journal.id, Some(key)).unwrap();
    start_dream_run(conn, &run.id, NOW).unwrap();
    let blocks = vec![ReportBlock::new(BlockKind::Volume, json!({"readingAttempts":3,"writingEssays":0}))];
    let report = WeeklyReport {
        schema_version: WEEKLY_REPORT_SCHEMA_VERSION, window: "2026-W50".into(),
        window_start: "2026-12-05T09:30:00Z".into(), window_end: NOW.into(),
        state: WeeklyReportState::FinalNoAi, generated_at: NOW.into(),
        display_title: display_title(None, &blocks),
        facts: project_weekly_facts(&blocks, None, chrono::NaiveDate::from_ymd_opt(2026,12,12).unwrap()),
        blocks, narrative: None, profile_edits: Vec::new(),
        memory_changes: vec![
            WeeklyMemoryChange { action:"ADD".into(), memory_id:FORGOTTEN.into(), statement:SECRET.into() },
            WeeklyMemoryChange { action:"REFINE".into(), memory_id:"mem-kept".into(), statement:"retained preference".into() },
        ],
    };
    put_weekly_report(conn, "local", &run.id, &report, chrono::FixedOffset::east_opt(0).unwrap(), NOW).unwrap();
    finish_dream_run(conn, &run.id, "weekly-receipt", NOW).unwrap();
    (run.id, report)
}

fn scalar(conn: &Connection, sql: &str) -> String {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn check_retained(conn: &Connection, report: &WeeklyReport) {
    let mut expected = report.clone();
    expected.memory_changes[0].statement.clear();
    assert_eq!(list_weekly_reports(conn, "local", 10).unwrap(), vec![expected]);
    assert!(!scalar(conn, "SELECT digest_json FROM weekly_digests").contains(SECRET));
    assert!(!scalar(conn, "SELECT body FROM recall_fts WHERE source='weekly'").contains(SECRET));
    assert_eq!(scalar(conn, "SELECT output_hash FROM dream_runs"), "weekly-receipt");
    assert_eq!(scalar(conn, "SELECT content_text FROM attempts WHERE id='essay'"), "original essay");
    assert_eq!(scalar(conn, "SELECT result_json FROM writing_evaluations WHERE id='grade'"), "{}");
    assert_eq!(scalar(conn, "SELECT content FROM coach_messages WHERE role='user'"), "why");
    assert!(!scalar(conn, "SELECT learner_profile_json FROM coach_threads WHERE id='practice'").contains(SECRET));
    let (rendered, hash): (String, String) = conn.query_row(
        "SELECT rendered_context,content_hash FROM agent_context_snapshots WHERE planner_version='coach-evidence-seed-v1'",
        [], |r| Ok((r.get(0)?, r.get(1)?)),
    ).unwrap();
    assert_eq!(rendered_hash(&rendered), hash);
    assert_eq!(serde_json::from_str::<Value>(&rendered).unwrap()["storage"], "forgotten_memory_digest");
    assert!(!scalar(conn, "SELECT group_concat(rendered_context) FROM agent_context_snapshots").contains(SECRET));
    let (revision, payload): (String, String) = conn.query_row(
        "SELECT revision,payload FROM sync_revisions WHERE object_key GLOB 'v:aiWeekly:*'",
        [], |r| Ok((r.get(0)?, r.get(1)?)),
    ).unwrap();
    assert!(!payload.contains(SECRET));
    let record: device_sync::Record = serde_json::from_str(&payload).unwrap();
    assert_eq!(revision, device_sync::digest(&record).unwrap());
}

#[test]
fn forgotten_reports_traces_and_backups_keep_receipts_and_original_practice() {
    use sha2::{Digest, Sha256};
    let conn = fixture();
    let (run, report) = weekly(&conn);
    conn.execute_batch(
        "INSERT INTO attempts(id,activity,mode,status,started_at,completed_at,content_text,schema_version,created_at,updated_at)
         VALUES('essay','writing','freeform','completed','2026-12-10','2026-12-10','original essay',1,'2026-12-10','2026-12-10');
         INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,result_json,updated_at)
         VALUES('grade','essay','completed','done','r','p','{}','2026-12-10');
         INSERT INTO sync_binding VALUES(1,'test',1);"
    ).unwrap();
    let key = format!("v:aiWeekly:{run}");
    let original = device_sync::export(&conn, &key).unwrap().unwrap();
    device_sync::published(&conn, "test", &key, &original).unwrap();
    let raw = json!({"memories":[{"id":FORGOTTEN,"statement":SECRET}]}).to_string();
    set_profile(&conn, &raw);
    let user = append_coach_message(&conn, &AppendCoachMessageCommand {
        thread_id: "practice".into(), role: "user".into(), content: "why".into(),
        structured_payload: None, status: "completed".into(),
    }).unwrap();
    let request = json!({"messages":[{"role":"user","content":format!("profile\n{raw}")}]});
    let trace = begin_coach_trace(&conn, "practice", &user.id, &request, "fake", "mock", 30000).unwrap();
    begin_coach_evidence_round(&conn, &trace, 1, &request, 30000).unwrap();
    let old = create_backup_package(&conn, "before").unwrap();
    let hash = scalar(&conn, "SELECT request_hash FROM llm_invocations WHERE kind='completion'");
    forget(&conn);
    check_retained(&conn, &report);
    assert!(begin_coach_trace(&conn, "practice", &user.id, &request, "fake", "mock", 30000).is_err());
    assert!(begin_coach_evidence_round(&conn, &trace, 2, &request, 30000).is_err());
    let receipt = scalar(&conn, "SELECT rendered_context FROM agent_context_snapshots LIMIT 1");
    assert_eq!(serde_json::from_str::<Value>(&receipt).unwrap()["requestHash"], hash);
    assert_eq!(scalar(&conn, "SELECT request_hash FROM llm_invocations WHERE kind='completion'"), hash);
    assert!(!serde_json::to_string(&device_sync::export(&conn, &key).unwrap()).unwrap().contains(SECRET));
    let fresh = create_backup_package(&conn, "after").unwrap();
    assert!(!serde_json::to_string(&fresh).unwrap().contains(SECRET));
    let target = fixture();
    let restored = import_backup(&target, &fresh, false).unwrap();
    assert!(restored.ok, "{:?}", restored.errors);
    check_retained(&target, &report);

    // A legacy package can have a valid checksum over a deleted memory row
    // and the pre-forget versions of its derived tables.
    let mut legacy = fresh.clone();
    for name in ["coach_threads", "weekly_digests", "agent_context_snapshots"] {
        let before = old.database.iter().find(|t| t.name == name).unwrap();
        *legacy.database.iter_mut().find(|t| t.name == name).unwrap() = before.clone();
    }
    let sync = legacy.database.iter_mut().find(|t| t.name == "sync_revisions").unwrap();
    let previous = old.database.iter().find(|t| t.name == "sync_revisions").unwrap();
    let key_col = sync.columns.iter().position(|name| name == "object_key").unwrap();
    let row = sync.rows.iter_mut().find(|row| {
        matches!(&row[key_col], ielts_domain::dto::BackupSqlValue::Text(value) if value == &key)
    }).unwrap();
    *row = previous.rows[0].clone();
    legacy.manifest.checksum_sha256.clear();
    legacy.manifest.checksum_sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&legacy).unwrap()));
    assert!(serde_json::to_string(&legacy).unwrap().contains(SECRET));
    let preview = import_backup(&target, &legacy, true).unwrap();
    assert!(preview.ok, "{:?}", preview.errors);
    let restored = import_backup(&target, &legacy, false).unwrap();
    assert!(restored.ok, "{:?}", restored.errors);
    check_retained(&target, &report);

    // A full rollback to a backup predating deletion retains its own data.
    assert!(import_backup(&target, &old, false).unwrap().ok);
    assert_eq!(list_weekly_reports(&target, "local", 10).unwrap(), vec![report]);
}

#[test]
fn legacy_reads_exports_and_late_weekly_writes_filter_without_rewriting_the_live_db() {
    let conn = fixture();
    let (run, report) = weekly(&conn);
    let raw = scalar(&conn, "SELECT digest_json FROM weekly_digests");
    forget(&conn);
    conn.execute("UPDATE weekly_digests SET digest_json=?1", [&raw]).unwrap();
    set_profile(&conn, &json!({"memories":[{"id":FORGOTTEN,"statement":SECRET}]}).to_string());
    assert!(list_weekly_reports(&conn, "local", 10).unwrap()[0].memory_changes[0].statement.is_empty());
    let (id, text) = weekly_report::store::latest_companion_digest(&conn).unwrap().unwrap();
    assert_eq!(id, run);
    assert_eq!(text, report.display_title);
    assert!(!text.contains(SECRET));
    let package = create_backup_package(&conn, "legacy").unwrap();
    assert!(!serde_json::to_string(&package).unwrap().contains(SECRET));
    let dir = tempfile::tempdir().unwrap();
    let manual = snapshot_before(&conn, dir.path(), "manual").unwrap();
    let copy = Connection::open(manual).unwrap();
    assert!(!scalar(&copy, "SELECT digest_json FROM weekly_digests").contains(SECRET));
    assert!(!scalar(&copy, "SELECT body FROM recall_fts WHERE source='weekly'").contains(SECRET));
    let safety = snapshot_before(&conn, dir.path(), "restore").unwrap();
    let safety = Connection::open(safety).unwrap();
    assert_eq!(scalar(&safety, "SELECT digest_json FROM weekly_digests"), raw);
    assert_eq!(scalar(&conn, "SELECT digest_json FROM weekly_digests"), raw);
    put_weekly_report(&conn, "local", &run, &report, chrono::FixedOffset::east_opt(0).unwrap(), NOW).unwrap();
    assert!(!scalar(&conn, "SELECT digest_json FROM weekly_digests").contains(SECRET));
}

#[test]
fn peer_forget_revokes_the_archive_and_prevents_replay_without_resigning_it() {
    use crate::device_sync::{digest, export, prepare, Record};
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    conn.execute("INSERT INTO sync_binding VALUES(1,'test',1)", []).unwrap();
    let deliver = |key: &str, record: &Record| {
        let revision = digest(record).unwrap();
        let send = prepare(key, &revision, record).unwrap();
        send(&conn, "test").unwrap();
    };
    let key = "v:aiWeekly:remote";
    let weekly = |statement: &str| Record::Document {
        body: json!({"run_id":"remote","digest_json":json!({
            "displayTitle":"archive", "memoryChanges":[{"memoryId":FORGOTTEN,"action":"ADD","statement":statement}]
        }).to_string()}),
        parents: vec![],
    };
    deliver(key, &weekly(SECRET));
    assert!(export(&conn, key).unwrap().is_some());
    deliver("v:aiMemory:mem-forgotten", &Record::Document {
        body: json!({"id":FORGOTTEN,"status":"deleted"}), parents: vec![],
    });
    let archived = scalar(&conn, "SELECT payload FROM sync_revisions WHERE state='archive'");
    assert!(!archived.contains(SECRET));
    assert!(archived.contains("archive"));
    deliver(key, &weekly(SECRET));
    assert!(export(&conn, key).unwrap().is_none());
    assert!(!serde_json::to_string(&create_backup_package(&conn, "peer").unwrap()).unwrap().contains(SECRET));
    deliver(key, &weekly(""));
    assert_eq!(digest(&export(&conn, key).unwrap().unwrap()).unwrap(), digest(&weekly("")).unwrap());
}

#[test]
fn a_failed_redaction_rolls_back_the_whole_forget() {
    let conn = fixture();
    weekly(&conn);
    set_profile(&conn, &json!({"preferences":[{"id":FORGOTTEN,"statement":SECRET}]}).to_string());
    conn.execute_batch(
        "CREATE TRIGGER reject_redaction BEFORE UPDATE ON weekly_digests
         BEGIN SELECT RAISE(ABORT, 'injected failure'); END;"
    ).unwrap();
    let failed = forget_memory(&conn, &MemoryForgetCommand {
        memory_id: FORGOTTEN.into(), expected_version: 1, actor_type: "user".into(),
        actor_id: Some("local".into()), reason: "forget".into(),
    });
    assert!(failed.is_err());
    assert_eq!(scalar(&conn, "SELECT content FROM memory_items WHERE id='mem-forgotten'"), SECRET);
    assert!(scalar(&conn, "SELECT learner_profile_json FROM coach_threads WHERE id='practice'").contains(SECRET));
    assert!(scalar(&conn, "SELECT digest_json FROM weekly_digests").contains(SECRET));
}
