//! Byte-for-byte snapshots of the weekly pack JSON and of the week's facts for
//! one representative seeded week. Refactors of how the pack and the report
//! derive their facts must leave both fixtures unchanged.
//! Regenerate deliberately with `UPDATE_SNAPSHOT=1`.

use chrono::{DateTime, FixedOffset, Utc};
use ielts_db::weekly_report::week_facts;
use ielts_db::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

const PACK_FIXTURE: &str = include_str!("fixtures/weekly_pack_snapshot.json");
const FACTS_FIXTURE: &str = include_str!("fixtures/weekly_facts_snapshot.txt");

fn at(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value).unwrap().with_timezone(&Utc)
}

fn import(conn: &Connection, dir: &tempfile::TempDir, id: &str) {
    let path = dir.path().join(format!("{id}.json"));
    let payload = json!({
        "examId": id, "meta": {"title": format!("Passage {id}"), "category": id},
        "questionCount": 3, "questionOrder": ["q1", "q2", "q3"],
        "answerKey": {"q1": "TRUE", "q2": "FALSE", "q3": "B"},
        "questionDisplayMap": {"q1": "14", "q2": "15", "q3": "16"},
        "passage": {"blocks": [{"html": "<p>Never leaves the host.</p>"}]},
        "questionGroups": [
            {"kind": "tfng", "questionIds": ["q1", "q2"]},
            {"kind": "matching", "questionIds": ["q3"]}
        ]
    });
    std::fs::write(&path, serde_json::to_vec(&payload).unwrap()).unwrap();
    import_asset_payload_file(conn, &path).unwrap();
}

fn submit(conn: &Connection, attempt: &str, asset: &str, answers: Value, when: &str) {
    let command = json!({"attemptId": attempt, "assetId": asset, "answers": answers, "idempotencyKey": attempt});
    submit_reading_attempt(conn, &serde_json::from_value(command).unwrap()).unwrap();
    conn.execute(
        "UPDATE learning_events SET occurred_at = ?1 WHERE json_extract(payload_json, '$.attemptId') = ?2",
        params![when, attempt],
    )
    .unwrap();
    conn.execute("UPDATE attempts SET completed_at = ?1, duration_ms = 600000 WHERE id = ?2", params![when, attempt]).unwrap();
}

fn coach_feedback(conn: &Connection, attempt: &str, asset: &str, at: &str, kinds: &[&str], reasks: usize) {
    let thread = format!("thread-{attempt}-{at}");
    conn.execute(
        "INSERT INTO coach_threads (id, attempt_id, asset_id, status, created_at, updated_at) VALUES (?1, ?2, ?3, 'open', ?4, ?4)",
        params![thread, attempt, asset, at],
    )
    .unwrap();
    for (index, role) in ["assistant", "user"].into_iter().enumerate() {
        conn.execute(
            "INSERT INTO coach_messages (id, thread_id, role, content, status, created_at, sequence)
             VALUES (?1, ?2, ?3, 'text', 'completed', ?4, ?5)",
            params![format!("{thread}-m{index}"), thread, role, at, index as i64 + 1],
        )
        .unwrap();
    }
    for kind in kinds {
        conn.execute(
            "INSERT INTO coach_feedback (id, user_id, coach_message_id, feedback_kind, created_at) VALUES (?1, 'local', ?2, ?3, ?4)",
            params![format!("cfb-{thread}-{kind}"), format!("{thread}-m0"), kind, at],
        )
        .unwrap();
    }
    for _ in 0..reasks {
        conn.execute(
            "INSERT INTO coach_reask_links (parent_assistant_message_id, new_user_message_id, feedback_kind, created_at)
             VALUES (?1, ?2, 'reask_same_question', ?3)",
            params![format!("{thread}-m0"), format!("{thread}-m1"), at],
        )
        .unwrap();
    }
}

fn coach_turn(conn: &Connection, thread: &str, attempt: &str, asset: &str, at: &str, notes: Value) {
    ensure_coach_thread(
        conn,
        &EnsureCoachThreadCommand {
            thread_id: Some(thread.into()),
            attempt_id: Some(attempt.into()),
            asset_id: Some(asset.into()),
            kind: "chat".into(),
        },
    )
    .unwrap();
    let say = |role: &str, payload: Value| {
        let message = append_coach_message(
            conn,
            &AppendCoachMessageCommand {
                thread_id: thread.into(),
                role: role.into(),
                content: "free words".into(),
                structured_payload: Some(payload),
                status: "completed".into(),
            },
        )
        .unwrap();
        conn.execute("UPDATE coach_messages SET created_at = ?1 WHERE id = ?2", params![at, message.id]).unwrap();
    };
    say("user", json!({"promptKind": "freeform"}));
    say("assistant", json!({"answer": "x", "teachingNotes": notes}));
}

fn essay(conn: &Connection, id: &str, when: &str, score: Value) {
    conn.execute(
        "INSERT INTO attempts (id, activity, mode, status, started_at, submitted_at, completed_at,
             schema_version, created_at, updated_at, task_type)
         VALUES (?1, 'writing', 'practice', 'completed', ?2, ?2, ?2, 1, ?2, ?2, 'task2')",
        params![id, when],
    )
    .unwrap();
    let payload = json!({
        "evaluationId": id, "attemptId": id, "status": "completed", "stage": "finalizing",
        "taskType": "task2", "providerId": "fake", "model": "fake", "score": score
    })
    .to_string();
    conn.execute(
        "INSERT INTO learning_events (id, user_id, event_type, source_kind, source_id, idempotency_key, activity,
            occurred_at, payload_json, schema_version, consolidation_state, sensitivity, created_at, updated_at)
         VALUES (?1, 'local', 'writing_evaluation_completed', 'test', ?2, ?2, 'writing', ?3, ?4, 1, 'pending', 'normal', ?3, ?3)",
        params![format!("ev-{id}"), id, when, payload],
    )
    .unwrap();
}

fn seeded() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("snap.db"))).unwrap();
    migrate(&mut conn).unwrap();
    for id in ["P1", "P2", "P3"] {
        import(&conn, &dir, id);
    }
    submit(&conn, "old", "P2", json!({"q1": "FALSE", "q2": "TRUE", "q3": "A"}), "2026-09-20T09:00:00Z");
    submit(&conn, "a1", "P1", json!({"q1": "FALSE", "q2": "FALSE", "q3": "A"}), "2026-10-04T09:00:00Z");
    submit(&conn, "a3", "P2", json!({"q2": "FALSE", "q3": "A"}), "2026-10-05T09:00:00Z");
    submit(&conn, "a4", "P3", json!({"q1": "TRUE", "q2": "FALSE", "q3": "B"}), "2026-10-06T23:30:00Z");
    submit(&conn, "a2", "P1", json!({"q1": "TRUE", "q2": "TRUE", "q3": "A"}), "2026-10-07T09:00:00Z");
    coach_feedback(&conn, "a1", "P1", "2026-10-04T10:00:00Z", &["too_long", "need_example"], 1);
    coach_feedback(&conn, "old", "P2", "2026-10-06T10:00:00Z", &[], 0);
    let note = json!([{"kind": "difficulty", "text": "Confuses NOT GIVEN with FALSE", "skillKey": "reading.tfng"}]);
    coach_turn(&conn, "t-sig-1", "a1", "P1", "2026-10-04T11:00:00Z", note.clone());
    coach_turn(&conn, "t-sig-2", "a3", "P2", "2026-10-05T11:00:00Z", note);
    essay(&conn, "w1", "2026-10-06T09:00:00Z", json!({"overall": 6.0, "taskResponse": 6.5, "coherence": 6.0, "lexical": 6.0, "grammar": 5.5}));
    essay(&conn, "w2", "2026-10-08T09:00:00Z", json!({"overall": 6.5, "taskResponse": 7.0, "coherence": 6.5, "lexical": 6.0, "grammar": 6.0}));
    (dir, conn)
}

/// Every fact the report reads, one line each, so the snapshot does not move
/// when a fact struct grows an extra field.
fn facts_text(conn: &Connection) -> String {
    let offset = FixedOffset::east_opt(8 * 3600).unwrap();
    let facts = week_facts(conn, "local", at("2026-10-03T00:00:00Z"), at("2026-10-10T00:00:00Z"), offset).unwrap();
    let mut out = Vec::new();
    out.push(format!("days {:?}", facts.days));
    out.push(format!("active_days {}", facts.active_days()));
    for r in &facts.reading {
        out.push(format!(
            "reading {} {} {} {} {} total={} correct={} wrong={} dur={} ord={}",
            r.obs_id, r.attempt_id, r.asset_id, r.title, r.day, r.total, r.correct, r.wrong, r.duration_ms, r.ordinal
        ));
    }
    for m in &facts.misses {
        out.push(format!(
            "miss {} {} {} {} {} {} {} {}",
            m.obs_id, m.attempt_id, m.asset_id, m.title, m.question_id, m.label, m.qtype, m.day
        ));
    }
    for r in &facts.redos {
        out.push(format!(
            "redo {} {} {} {} fixed={:?} still={:?} newly={:?}",
            r.attempt_id, r.asset_id, r.title, r.day, r.fixed, r.still_wrong, r.newly_wrong
        ));
    }
    for w in &facts.writing {
        out.push(format!(
            "writing {} {} {} {} {:?} {}",
            w.obs_id, w.attempt_id, w.task_type, w.band, w.criteria, w.day
        ));
    }
    let coach = facts.coach.iter().map(|c| format!(
        "CoachFact {{ attempt_id: {:?}, asset_id: {:?}, day: {:?}, feedback: {:?}, reasks: {:?}, asks: {:?}, notes: {:?} }}",
        c.attempt_id, c.asset_id, c.day, c.feedback, c.reasks, c.asks, c.notes,
    )).collect::<Vec<_>>().join(", ");
    out.push(format!("coach [{coach}]"));
    out.push(format!("coach_questions {:?}", facts.coach_questions));
    out.push(format!("coach_redos {:?}", facts.coach_redos));
    out.push(format!("coach_strategies {:?}", facts.coach_strategies));
    out.push(format!("type_totals {:?}", facts.type_totals));
    // Rows of one instant come back in id order, which is random: sort the
    // lines once the ids are named.
    let mut lines: Vec<String> = stable(conn, out.join("\n")).split('\n').map(str::to_owned).collect();
    lines.sort();
    lines.join("\n") + "\n"
}

/// Reading observation ids hash a random event id; name each by what it observes.
fn stable(conn: &Connection, mut text: String) -> String {
    let mut statement = conn
        .prepare(
            "SELECT id, observation_type || '|' || COALESCE(json_extract(payload_json,'$.attemptId'),
                    json_extract(payload_json,'$.currentAttemptId'), '') || '|' ||
                    COALESCE(json_extract(payload_json,'$.questionId'), '') || '|' || COALESCE(value_text, '') || '|' ||
                    COALESCE(json_extract(payload_json,'$.threadId'), '')
               FROM learner_observations",
        )
        .unwrap();
    let rows: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .filter(|(id, _)| text.contains(id.as_str()))
        .collect();
    let mut labels: Vec<&String> = rows.iter().map(|(_, label)| label).collect();
    labels.sort();
    labels.dedup();
    assert_eq!(labels.len(), rows.len(), "observation labels must be unique");
    for (id, label) in rows {
        text = text.replace(&id, &format!("<{label}>"));
    }
    text
}

fn pack_text(conn: &Connection) -> String {
    // The JSON fixture dates are UTC. Keep the original snapshot portable.
    let pack = weekly_pack_in(conn, "local", at("2026-10-03T00:00:00Z"), at("2026-10-10T00:00:00Z"),
                              Some(FixedOffset::east_opt(0).unwrap())).unwrap();
    let mut value = pack.to_value();
    let dimensions = value.as_object_mut().unwrap().remove("learnerDimensions").unwrap();
    assert!(dimensions.as_array().unwrap().iter().any(|d| d["key"] == "reading.unanswered_share"));
    stable(conn, serde_json::to_string_pretty(&value).unwrap() + "\n")
}

fn check(name: &str, expected: &str, actual: &str) {
    if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
        std::fs::write(path, actual).unwrap();
        return;
    }
    assert_eq!(expected, actual, "snapshot {name} changed");
}

#[test]
fn pack_and_report_agree_on_a_late_utc_submission_in_the_desktop_zone() {
    let (_dir, conn) = seeded();
    let start = at("2026-10-03T00:00:00Z");
    let end = at("2026-10-10T00:00:00Z");
    let instant = at("2026-10-06T23:30:00Z");
    let desktop = weekly_pack(&conn, "local", start, end).unwrap();
    for (pack, offset, expected) in [
        (desktop, None, instant.with_timezone(&chrono::Local).date_naive()),
        {
            let zone = FixedOffset::east_opt(20700).unwrap();
            (weekly_pack_in(&conn, "local", start, end, Some(zone)).unwrap(),
             Some(zone), instant.with_timezone(&zone).date_naive())
        },
    ] {
        let facts = week_facts(&conn, "local", start, end, offset).unwrap();
        let reading = facts.reading.iter().find(|row| row.attempt_id == "a4").unwrap();
        assert_eq!(reading.day, expected);
        let line = pack.lines.iter().find(|line| line.kind == "reading" && line.ids.contains(&reading.obs_id)).unwrap();
        assert_eq!(line.date, expected.to_string());
    }
}

#[test]
fn the_weekly_pack_json_is_byte_stable() {
    let (_dir, conn) = seeded();
    check("weekly_pack_snapshot.json", PACK_FIXTURE, &pack_text(&conn));
}

#[test]
fn the_week_facts_are_stable() {
    let (_dir, conn) = seeded();
    check("weekly_facts_snapshot.txt", FACTS_FIXTURE, &facts_text(&conn));
}
