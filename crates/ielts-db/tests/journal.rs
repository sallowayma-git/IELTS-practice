//! M7-03 Daily Journal tests: deterministic facts, same-day rerun versioning,
//! source_hash stability.

use ielts_db::{
    build_daily_facts, insert_journal, load_latest_journal, migrate, open_connection, DbOpenOptions,
};
use ielts_domain::{
    DailyJournalStatus, MemoryChangeSummary, SkillTrend, WritingEvalSummary, WritingEvaluationV4,
};
use rusqlite::params;
use tempfile::tempdir;

/// Journal days are local calendar days (`ielts_db::local_day`). These fixtures
/// are written in UTC days, so the harness pins the process zone to UTC; zone
/// behaviour itself is covered by the fixed-offset unit tests.
fn pin_utc_local_zone() {
    static PIN: std::sync::Once = std::sync::Once::new();
    PIN.call_once(|| std::env::set_var("TZ", "UTC"));
}

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    pin_utc_local_zone();
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

const DAY: &str = "2026-08-16";

fn seed_attempt(conn: &rusqlite::Connection, id: &str, started_at: &str, duration_ms: i64) {
    conn.execute(
        "INSERT INTO attempts (
           id, activity, asset_id, mode, suite_id, status, started_at, submitted_at,
           completed_at, duration_ms, score_value, score_scale, correct_count,
           question_count, title_snapshot, prompt_snapshot, content_text, schema_version,
           created_at, updated_at
         ) VALUES (?1, 'reading', NULL, 'single', NULL, 'completed', ?2, ?2, ?2, ?3,
                   1.0, 'ratio', 1.0, 1, 'Title', NULL, NULL, 2, ?2, ?2)",
        params![id, started_at, duration_ms],
    )
    .unwrap();
}

fn seed_writing_eval(
    conn: &rusqlite::Connection,
    eval_id: &str,
    attempt_id: &str,
    overall_band: f64,
    completed_at: &str,
) {
    conn.execute(
        "INSERT INTO writing_evaluations (
           id, attempt_id, status, stage, provider_id, model, rubric_version,
           prompt_version, result_json, degradation_json, error_json, started_at,
           completed_at, updated_at
         ) VALUES (?1, ?2, 'completed', 'done', 'openai', 'gpt', 'rubric-1', 'prompt-1',
                   ?3, '[]', NULL, ?4, ?4, ?4)",
        params![
            eval_id,
            attempt_id,
            // Real persisted shape: a WritingEvaluationV4 with `score.overall`.
            serde_json::json!({
                "schemaVersion": 4,
                "id": eval_id,
                "status": "completed",
                "stage": "finalizing",
                "score": {
                    "overall": overall_band,
                    "taskResponse": overall_band,
                    "coherence": overall_band,
                    "lexical": overall_band,
                    "grammar": overall_band
                }
            })
            .to_string(),
            completed_at
        ],
    )
    .unwrap();
}

fn seed_coach_feedback(conn: &rusqlite::Connection, message_id: &str, created_at: &str) {
    // coach_feedback requires a coach_message; seed a minimal thread + message.
    conn.execute(
        "INSERT INTO coach_threads (id, attempt_id, asset_id, status, created_at, updated_at, kind, last_error_json)
         VALUES ('thread-1', NULL, NULL, 'active', ?1, ?1, 'chat', NULL)",
        [created_at],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO coach_messages (id, thread_id, role, content, structured_payload, status, created_at, sequence)
         VALUES (?1, 'thread-1', 'assistant', 'body', NULL, 'completed', ?2, 1)",
        params![message_id, created_at],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO coach_feedback (id, user_id, coach_message_id, feedback_kind, payload_json, created_at)
         VALUES ('cfb-1', 'local', ?1, 'thumbs_up', NULL, ?2)",
        params![message_id, created_at],
    )
    .unwrap();
}

#[test]
fn deterministic_facts_exact_for_empty_day() {
    let (_dir, conn) = open_db();
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.journal_date, DAY);
    assert_eq!(facts.attempts_count, 0);
    assert_eq!(facts.writing_eval_summary.completed, 0);
    assert_eq!(facts.writing_eval_summary.degraded, 0);
    assert_eq!(facts.writing_eval_summary.average_band, None);
    assert!(facts.skill_deltas.is_empty());
    assert_eq!(facts.coach_feedback_count, 0);
    assert_eq!(facts.coach_reask_count, 0);
    assert_eq!(facts.time_spent_ms, 0);
    assert!(!facts.source_hash.is_empty());
}

#[test]
fn deterministic_facts_aggregate_attempts_and_time() {
    let (_dir, conn) = open_db();
    seed_attempt(&conn, "att-1", "2026-08-16T10:00:00Z", 600_000);
    seed_attempt(&conn, "att-2", "2026-08-16T11:00:00Z", 900_000);
    // An attempt outside the day must not be counted.
    seed_attempt(&conn, "att-3", "2026-08-17T10:00:00Z", 1_200_000);

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.attempts_count, 2);
    assert_eq!(facts.time_spent_ms, 1_500_000);
}

#[test]
fn imported_offsets_are_bounded_as_instants_not_text() {
    let (_dir, conn) = open_db();
    // Inside 2026-08-16 UTC, though the text sorts after the day's end / before its start.
    seed_attempt(&conn, "plus-14", "2026-08-17T08:30:00+14:00", 60_000); // 2026-08-16T18:30Z
    seed_attempt(&conn, "minus-12", "2026-08-15T13:00:00-12:00", 120_000); // 2026-08-16T01:00Z
    // Outside, though the text falls inside the day.
    seed_attempt(&conn, "plus-14-early", "2026-08-16T05:00:00+14:00", 240_000); // 2026-08-15T15:00Z
    seed_attempt(&conn, "minus-12-late", "2026-08-16T20:00:00-12:00", 480_000); // 2026-08-17T08:00Z
    seed_coach_feedback(&conn, "msg-offset", "2026-08-17T09:00:00+14:00"); // 2026-08-16T19:00Z

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.attempts_count, 2);
    assert_eq!(facts.time_spent_ms, 180_000);
    assert_eq!(facts.coach_feedback_count, 1);
}

#[test]
fn deterministic_facts_aggregate_writing_evals() {
    let (_dir, conn) = open_db();
    // Need attempts for the FK.
    seed_attempt(&conn, "att-w1", "2026-08-16T10:00:00Z", 0);
    seed_attempt(&conn, "att-w2", "2026-08-16T11:00:00Z", 0);
    seed_writing_eval(&conn, "eval-1", "att-w1", 7.0, "2026-08-16T10:30:00Z");
    seed_writing_eval(&conn, "eval-2", "att-w2", 6.5, "2026-08-16T11:30:00Z");

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.writing_eval_summary.completed, 2);
    assert_eq!(facts.writing_eval_summary.degraded, 0);
    assert!((facts.writing_eval_summary.average_band.unwrap() - 6.75).abs() < 0.01);
}

#[test]
fn writing_eval_fixture_matches_persisted_dto() {
    let (_dir, conn) = open_db();
    seed_attempt(&conn, "att-w1", "2026-08-16T10:00:00Z", 0);
    seed_writing_eval(&conn, "eval-1", "att-w1", 7.0, "2026-08-16T10:30:00Z");
    let json: String = conn
        .query_row("SELECT result_json FROM writing_evaluations", [], |row| {
            row.get(0)
        })
        .unwrap();
    let parsed: WritingEvaluationV4 = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.score.unwrap().overall, 7.0);
}

#[test]
fn writing_eval_average_is_none_when_no_completed_eval_has_a_score() {
    let (_dir, conn) = open_db();
    seed_attempt(&conn, "att-w1", "2026-08-16T10:00:00Z", 0);
    seed_writing_eval(&conn, "eval-1", "att-w1", 7.0, "2026-08-16T10:30:00Z");
    // A completed evaluation without a score must not be averaged in as 0,
    // and alone must not produce a fake 0 average.
    conn.execute(
        r#"UPDATE writing_evaluations SET result_json = '{"schemaVersion":4}'"#,
        [],
    )
    .unwrap();
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.writing_eval_summary.completed, 1);
    assert_eq!(facts.writing_eval_summary.average_band, None);

    seed_attempt(&conn, "att-w2", "2026-08-16T11:00:00Z", 0);
    seed_writing_eval(&conn, "eval-2", "att-w2", 6.0, "2026-08-16T11:30:00Z");
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.writing_eval_summary.completed, 2);
    assert_eq!(facts.writing_eval_summary.average_band, Some(6.0));
}

fn seed_skill_obs(conn: &rusqlite::Connection, id: &str, skill: &str, outcome: f64, at: &str) {
    // Facts only read this projection; skip the event/catalog FKs.
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    conn.execute(
        "INSERT INTO learner_skill_observations (
           id, user_id, event_id, skill_key, outcome, mapping_weight, evidence_weight,
           novelty_weight, familiarity_weight, time_weight, error_type, context_json,
           observed_at
         ) VALUES (?1, 'local', ?1, ?2, ?3, 1, 1, 1, 1, 1, NULL,
                   json_object('assetId', 'asset', 'questionId', 'q'), ?4)",
        params![id, skill, outcome, at],
    )
    .unwrap();
}

#[test]
fn skill_deltas_compare_today_with_prior_baseline_and_classify() {
    let (_dir, conn) = open_db();
    // improving: wrong before, right today.
    seed_skill_obs(&conn, "o1", "reading.improve", 0.0, "2026-08-10T10:00:00Z");
    seed_skill_obs(&conn, "o2", "reading.improve", 1.0, "2026-08-16T10:00:00Z");
    // recurring: failed before and fails again today.
    seed_skill_obs(&conn, "o3", "reading.recur", 0.0, "2026-08-10T10:00:00Z");
    seed_skill_obs(&conn, "o4", "reading.recur", 0.0, "2026-08-16T10:00:00Z");
    // recurring without history: failed twice today.
    seed_skill_obs(&conn, "o5", "reading.twice", 0.0, "2026-08-16T10:00:00Z");
    seed_skill_obs(&conn, "o6", "reading.twice", 0.0, "2026-08-16T11:00:00Z");
    // steady: first contact, one correct answer, no baseline.
    seed_skill_obs(&conn, "o7", "reading.new", 1.0, "2026-08-16T10:00:00Z");
    // steady: a single slip on a skill that never failed before.
    seed_skill_obs(&conn, "o8", "reading.slip", 1.0, "2026-08-10T10:00:00Z");
    seed_skill_obs(&conn, "o9", "reading.slip", 0.0, "2026-08-16T10:00:00Z");
    // Not practised today: no entry; tomorrow's observation is ignored.
    seed_skill_obs(&conn, "o10", "reading.old", 0.0, "2026-08-10T10:00:00Z");
    seed_skill_obs(&conn, "o11", "reading.improve", 0.0, "2026-08-17T10:00:00Z");

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    let got: Vec<(&str, f64, u64, SkillTrend)> = facts
        .skill_deltas
        .iter()
        .map(|d| (d.skill_key.as_str(), d.delta, d.evidence_count, d.trend))
        .collect();
    assert_eq!(
        got,
        vec![
            ("reading.improve", 1.0, 1, SkillTrend::Improving),
            ("reading.new", 0.0, 1, SkillTrend::Steady),
            ("reading.recur", 0.0, 1, SkillTrend::Recurring),
            ("reading.slip", -1.0, 1, SkillTrend::Steady),
            ("reading.twice", 0.0, 2, SkillTrend::Recurring),
        ]
    );

    // The trend survives persistence; legacy rows without it read as steady.
    insert_journal(&conn, "local", &facts, None).unwrap();
    let reloaded = load_latest_journal(&conn, "local", DAY).unwrap().unwrap();
    assert_eq!(reloaded.facts.skill_deltas, facts.skill_deltas);
    let legacy: ielts_domain::SkillDelta =
        serde_json::from_str(r#"{"skillKey":"s","delta":0.8,"evidenceCount":2}"#).unwrap();
    assert_eq!(legacy.trend, SkillTrend::Steady);
}

#[test]
fn deterministic_facts_aggregate_coach_feedback() {
    let (_dir, conn) = open_db();
    seed_coach_feedback(&conn, "cmsg-1", "2026-08-16T12:00:00Z");
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.coach_feedback_count, 1);
}

#[test]
fn source_hash_is_stable_for_same_input() {
    let (_dir, conn) = open_db();
    seed_attempt(&conn, "att-1", "2026-08-16T10:00:00Z", 600_000);
    let facts1 = build_daily_facts(&conn, "local", DAY).unwrap();
    let facts2 = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts1.source_hash, facts2.source_hash);
}

#[test]
fn source_hash_changes_when_input_changes() {
    let (_dir, conn) = open_db();
    seed_attempt(&conn, "att-1", "2026-08-16T10:00:00Z", 600_000);
    let facts1 = build_daily_facts(&conn, "local", DAY).unwrap();
    seed_attempt(&conn, "att-2", "2026-08-16T11:00:00Z", 900_000);
    let facts2 = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_ne!(facts1.source_hash, facts2.source_hash);
}

#[test]
fn journal_identity_comes_from_columns_and_round_trips_in_the_dto() {
    let (_dir, conn) = open_db();
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    let journal = insert_journal(&conn, "local", &facts, None).unwrap();
    let identity_keys: (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT json_type(facts_json, '$.journalDate'), json_type(facts_json, '$.sourceHash')
             FROM daily_journals WHERE id = ?1",
            [&journal.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(identity_keys, (None, None));

    let latest = load_latest_journal(&conn, "local", DAY).unwrap().unwrap();
    let dto = serde_json::to_value(&latest).unwrap();
    assert_eq!(dto["facts"]["journalDate"], dto["journalDate"]);
    assert_eq!(dto["facts"]["sourceHash"], dto["sourceHash"]);
    assert_eq!(latest, journal);

    conn.execute(
        "UPDATE daily_journals
         SET facts_json = json_set(facts_json, '$.journalDate', '2026-01-01', '$.sourceHash', 'stale')
         WHERE id = ?1",
        [&journal.id],
    )
    .unwrap();
    assert_eq!(load_latest_journal(&conn, "local", DAY).unwrap(), Some(journal));
}

#[test]
fn same_day_rerun_creates_new_version_and_supersedes() {
    let (_dir, conn) = open_db();
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    let first = insert_journal(&conn, "local", &facts, Some("# V1")).unwrap();
    assert_eq!(first.version, 1);
    assert_eq!(first.status, DailyJournalStatus::Published);

    // Rerun: new facts (add an attempt) → new version, old superseded.
    seed_attempt(&conn, "att-1", "2026-08-16T10:00:00Z", 600_000);
    let facts2 = build_daily_facts(&conn, "local", DAY).unwrap();
    let second = insert_journal(&conn, "local", &facts2, Some("# V2")).unwrap();
    assert_eq!(second.version, 2);

    // The first journal is now superseded.
    let prev = load_latest_journal(&conn, "local", DAY).unwrap();
    // load_latest returns the highest version (the new one).
    assert_eq!(prev.as_ref().unwrap().version, 2);
    assert_eq!(prev.as_ref().unwrap().status, DailyJournalStatus::Published);

    // Verify the old row is superseded.
    let old_status: String = conn
        .query_row(
            "SELECT status FROM daily_journals WHERE id = ?1",
            params![first.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(old_status, "superseded");
    let superseded_by: String = conn
        .query_row(
            "SELECT superseded_by FROM daily_journals WHERE id = ?1",
            params![first.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(superseded_by, second.id);
}

#[test]
fn memory_changes_aggregate_by_operation() {
    let (_dir, conn) = open_db();
    // Seed a memory_item + candidate so the FK is valid.
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,version,created_by,content_hash,created_at,updated_at) VALUES ('mem-1','local','strategy','activity:reading','key-1','label-1','content','active','consolidated',0.5,'baseline',1,'system','hash-1','2026-08-16T00:00:00Z','2026-08-16T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_mutations (
           id, memory_id, operation, actor_type, actor_id, run_id,
           before_json, after_json, reason, created_at
         ) VALUES
           ('mmut-1', 'mem-1', 'promote', 'agent', 'a', NULL, NULL, NULL, 'r', '2026-08-16T01:00:00Z'),
           ('mmut-2', 'mem-1', 'reinforce', 'agent', 'a', NULL, NULL, NULL, 'r', '2026-08-16T02:00:00Z'),
           ('mmut-3', NULL, 'create', 'agent', 'a', NULL, NULL, NULL, 'r', '2026-08-17T01:00:00Z')",
        [],
    )
    .unwrap();

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.memory_changes.promoted, 1);
    assert_eq!(facts.memory_changes.reinforced, 1);
    // mmut-3 is on the 17th, outside the day, so its create is not counted.
    assert_eq!(facts.memory_changes.new_candidates, 0);
    // The MemoryChangeSummary default has all zeros; verify the shape.
    let _expected = MemoryChangeSummary::default();
}

#[test]
fn memory_events_carry_identity_and_past_tense_kinds() {
    let (_dir, conn) = open_db();
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,version,created_by,content_hash,created_at,updated_at) VALUES ('mem-evt-1','local','strategy','activity:reading','evt-key-1','label-1','content','active','consolidated',0.5,'baseline',1,'system','hash-evt-1','2026-08-16T00:00:00Z','2026-08-16T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_mutations (
           id, memory_id, operation, actor_type, actor_id, run_id,
           before_json, after_json, reason, created_at
         ) VALUES ('mmut-evt-1', 'mem-evt-1', 'reinforce', 'agent', 'a', NULL,
                   NULL, NULL, 'r', '2026-08-16T01:00:00Z')",
        [],
    )
    .unwrap();

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.memory_events.len(), 1);
    let event = &facts.memory_events[0];
    assert_eq!(event.memory_id, "mem-evt-1");
    assert_eq!(event.namespace, "strategy");
    assert_eq!(event.canonical_key, "evt-key-1");
    // The DB operation is present-tense; the wire change_kind is past-tense.
    assert_eq!(event.change_kind, "reinforced");

    // The persisted facts_json round-trips the identity-bearing fields.
    let journal = insert_journal(&conn, "local", &facts, None).unwrap();
    let reloaded = load_latest_journal(&conn, "local", DAY).unwrap().unwrap();
    assert_eq!(reloaded.id, journal.id);
    assert_eq!(reloaded.facts.memory_events.len(), 1);
    assert_eq!(reloaded.facts.memory_events[0].canonical_key, "evt-key-1");
    assert_eq!(
        reloaded.facts.today_observation_ids,
        facts.today_observation_ids
    );
}

#[test]
fn today_observation_ids_scope_and_order() {
    let (_dir, conn) = open_db();
    conn.execute(
        "INSERT INTO learner_observations (
           id, user_id, observation_type, namespace, scope_kind, scope_key, payload_json,
           confidence, evidence_strength, observed_at, projector_key, projector_version,
           source_fingerprint, created_at
         ) VALUES
           ('obs-in-1', 'local', 'outcome', 'strategy', 'activity', 'reading', '{}',
            1.0, 1.0, '2026-08-16T09:00:00Z', 'proj', 1, 'fp-1', '2026-08-16T09:00:00Z'),
           ('obs-in-2', 'local', 'outcome', 'strategy', 'activity', 'reading', '{}',
            1.0, 1.0, '2026-08-16T15:00:00Z', 'proj', 1, 'fp-2', '2026-08-16T15:00:00Z'),
           ('obs-out', 'local', 'outcome', 'strategy', 'activity', 'reading', '{}',
            1.0, 1.0, '2026-08-17T09:00:00Z', 'proj', 1, 'fp-3', '2026-08-17T09:00:00Z')",
        [],
    )
    .unwrap();

    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    // Most-recent-first; the next-day observation is excluded.
    assert_eq!(facts.today_observation_ids, vec!["obs-in-2", "obs-in-1"]);
    // Persistence round-trips the list for Dream evidence (M7-06).
    insert_journal(&conn, "local", &facts, None).unwrap();
    let reloaded = load_latest_journal(&conn, "local", DAY).unwrap().unwrap();
    assert_eq!(
        reloaded.facts.today_observation_ids,
        vec!["obs-in-2", "obs-in-1"]
    );
}

#[test]
fn writing_eval_summary_default() {
    let summary = WritingEvalSummary::default();
    assert_eq!(summary.completed, 0);
    assert_eq!(summary.degraded, 0);
    assert_eq!(summary.average_band, None);
}

fn seed_dream_memory(conn: &rusqlite::Connection, id: &str, user: &str) {
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,created_by,content_hash,created_at,updated_at) VALUES (?1,?2,'strategy','activity:reading',?1,'label','content','active','consolidated','system',?1,'2026-08-16T00:00:00Z','2026-08-16T00:00:00Z')",
        params![id, user],
    ).unwrap();
    conn.execute(
        "INSERT INTO memory_mutations (id, memory_id, operation, actor_type, actor_id, reason, created_at)
         VALUES (?1, ?2, 'reinforce', 'agent', 'test', 'test', '2026-08-16T10:00:00Z')",
        params![format!("mmut-{id}"), id],
    ).unwrap();
}

#[test]
fn memory_changes_and_source_hash_are_scoped_to_memory_owner() {
    let (_dir, conn) = open_db();
    let local_before = build_daily_facts(&conn, "local", DAY).unwrap();

    seed_dream_memory(&conn, "mem-other", "other");
    let local_after_other = build_daily_facts(&conn, "local", DAY).unwrap();
    let other_before_local = build_daily_facts(&conn, "other", DAY).unwrap();
    assert_eq!(local_after_other.memory_changes.reinforced, 0);
    assert!(local_after_other.memory_events.is_empty());
    assert_eq!(local_after_other.source_hash, local_before.source_hash);
    assert_eq!(other_before_local.memory_changes.reinforced, 1);
    assert_eq!(other_before_local.memory_events.len(), 1);

    seed_dream_memory(&conn, "mem-local", "local");
    let local_with_own = build_daily_facts(&conn, "local", DAY).unwrap();
    let other_after_local = build_daily_facts(&conn, "other", DAY).unwrap();
    assert_eq!(local_with_own.memory_changes.reinforced, 1);
    assert_eq!(local_with_own.memory_events.len(), 1);
    assert_ne!(local_with_own.source_hash, local_before.source_hash);
    assert_eq!(other_after_local.memory_changes.reinforced, 1);
    assert_eq!(other_after_local.source_hash, other_before_local.source_hash);

    // A mutation with no memory owner cannot be attributed to either user.
    conn.execute(
        "INSERT INTO memory_mutations
         (id, memory_id, operation, actor_type, reason, created_at)
         VALUES ('mmut-unowned', NULL, 'reinforce', 'agent', 'test', '2026-08-16T10:00:00Z')",
        [],
    )
    .unwrap();
    let local_after_unowned = build_daily_facts(&conn, "local", DAY).unwrap();
    let other_after_unowned = build_daily_facts(&conn, "other", DAY).unwrap();
    assert_eq!(local_after_unowned.memory_changes.reinforced, 1);
    assert_eq!(other_after_unowned.memory_changes.reinforced, 1);
    assert_eq!(local_after_unowned.source_hash, local_with_own.source_hash);
    assert_eq!(other_after_unowned.source_hash, other_after_local.source_hash);
}

fn seed_dream_observation(conn: &rusqlite::Connection, id: &str, user: &str, at: &str) {
    conn.execute(
        "INSERT INTO learner_observations (
         id, user_id, observation_type, namespace, scope_kind, scope_key, payload_json,
         observed_at, projector_key, projector_version, source_fingerprint, created_at
         ) VALUES (?1, ?2, 'outcome', 'strategy', 'activity', 'reading', '{}', ?3, 'test', 1, ?1, ?3)",
        params![id, user, at],
    ).unwrap();
    if id == "obs-writing" {
        conn.execute(
            "UPDATE learner_observations SET scope_key = 'writing' WHERE id = ?1",
            [id],
        ).unwrap();
    }
}

fn link_dream_evidence(conn: &rusqlite::Connection, memory: &str, observation: &str) {
    conn.execute(
        "INSERT INTO memory_evidence (memory_id, observation_id, source_fingerprint,
         projector_key, projector_version, event_ids_json, evidence_hash, created_at)
         VALUES (?1, ?2, ?2, 'test', 1, '[]', 'hash', '2026-08-16T10:00:00Z')",
        params![memory, observation],
    )
    .unwrap();
}

#[test]
fn memory_event_evidence_is_linked_day_user_scoped_and_round_trips() {
    let (_dir, conn) = open_db();
    seed_dream_memory(&conn, "mem-reading", "local");
    seed_dream_memory(&conn, "mem-other", "other");
    // An imported timestamp outside this LOCAL day, also on DST machines.
    // The old 00:30+01:00 fixture was inside the day in summer London.
    let start = ielts_db::local_day::day_bounds(DAY).unwrap().0;
    let outside = chrono::DateTime::parse_from_rfc3339(&start).unwrap() - chrono::Duration::minutes(30);
    let outside = outside.with_timezone(&chrono::FixedOffset::east_opt(3600).unwrap()).to_rfc3339();
    for (id, user, at) in [
        ("obs-related", "local", "2026-08-16T09:00:00Z"),
        ("obs-writing", "local", "2026-08-16T15:00:00Z"),
        ("obs-old", "local", "2026-08-15T09:00:00Z"),
        ("obs-other", "other", "2026-08-16T09:00:00Z"),
        ("obs-offset", "local", outside.as_str()),
    ] {
        seed_dream_observation(&conn, id, user, at);
    }
    let before = build_daily_facts(&conn, "local", DAY).unwrap();
    for id in ["obs-related", "obs-old", "obs-other", "obs-offset"] {
        link_dream_evidence(&conn, "mem-reading", id);
    }
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.memory_events.len(), 1);
    assert_eq!(
        facts.memory_events[0].evidence_observation_ids,
        ["obs-related"]
    );
    assert_ne!(before.source_hash, facts.source_hash);
    insert_journal(&conn, "local", &facts, None).unwrap();
    assert_eq!(
        load_latest_journal(&conn, "local", DAY)
            .unwrap()
            .unwrap()
            .facts,
        facts
    );
    let mut legacy = serde_json::to_value(&facts).unwrap();
    legacy["memoryEvents"][0]
        .as_object_mut()
        .unwrap()
        .remove("evidenceObservationIds");
    let legacy: ielts_domain::JournalFacts = serde_json::from_value(legacy).unwrap();
    assert!(legacy.memory_events[0].evidence_observation_ids.is_empty());
}

#[test]
fn late_contradiction_cannot_hide_behind_128_event_limit_or_borrow_support() {
    let (_dir, conn) = open_db();
    seed_dream_memory(&conn, "mem-reading", "local");
    seed_dream_observation(&conn, "obs-support", "local", "2026-08-16T09:00:00Z");
    seed_dream_observation(&conn, "obs-counter", "local", "2026-08-16T09:30:00Z");
    link_dream_evidence(&conn, "mem-reading", "obs-support");
    for index in 1..128 {
        let at = format!("2026-08-16T10:{:02}:{:02}Z", index / 60, index % 60);
        conn.execute(
            "INSERT INTO memory_mutations
             (id, memory_id, operation, actor_type, reason, created_at)
             VALUES (?1, 'mem-reading', 'reinforce', 'agent', 'test', ?2)",
            params![format!("mmut-extra-{index:03}"), at],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO memory_mutations
         (id, memory_id, operation, actor_type, reason, created_at)
         VALUES ('mmut-counter', 'mem-reading', 'contradict', 'agent', 'test',
                 '2026-08-16T11:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_evidence
         (memory_id, observation_id, source_fingerprint, projector_key,
          projector_version, evidence_role, event_ids_json, evidence_hash, created_at)
         VALUES ('mem-reading', 'obs-counter', 'obs-counter', 'test', 1,
                 'contradict', '[]', 'counter-hash', '2026-08-16T11:00:00Z')",
        [],
    )
    .unwrap();

    let overflow = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(overflow.memory_changes.reinforced, 128);
    assert_eq!(overflow.memory_changes.contradicted, 1);
    assert!(overflow.memory_events.is_empty());
    assert_eq!(
        overflow.source_hash,
        build_daily_facts(&conn, "local", DAY).unwrap().source_hash
    );

    conn.execute(
        "DELETE FROM memory_mutations WHERE id = 'mmut-extra-127'",
        [],
    )
    .unwrap();
    let bounded = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(bounded.memory_events.len(), 128);
    assert_ne!(overflow.source_hash, bounded.source_hash);
    assert_eq!(
        bounded.source_hash,
        build_daily_facts(&conn, "local", DAY).unwrap().source_hash
    );
    assert_eq!(
        bounded.memory_events[0].evidence_observation_ids,
        ["obs-support"]
    );
    let contradiction = bounded.memory_events.last().unwrap();
    assert_eq!(contradiction.change_kind, "contradicted");
    assert_eq!(contradiction.evidence_observation_ids, ["obs-counter"]);
}

fn submit_reading(dir: &std::path::Path, conn: &rusqlite::Connection) {
    let path = dir.join("journal-asset.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({
            "examId": "journal-asset", "meta": {"title": "Journal", "category": "P1"},
            "questionCount": 2, "questionOrder": ["q1", "q2"],
            "answerKey": {"q1": "TRUE", "q2": "B"},
            "questionGroups": [{"kind": "tfng", "questionIds": ["q1"]},
                               {"kind": "mcq", "questionIds": ["q2"]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let asset = ielts_db::import_asset_payload_file(conn, &path).unwrap();
    ielts_db::submit_reading_attempt(
        conn,
        &ielts_db::ReadingSubmitCommand {
            attempt_id: "journal-attempt-1".into(),
            asset_id: "journal-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint),
            answers: serde_json::json!({"q1": "FALSE", "q2": "B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(900),
            title_snapshot: Some("Journal".into()),
            idempotency_key: "journal-submit-1".into(),
        },
    )
    .unwrap();
}

#[test]
fn fresh_daily_facts_project_a_new_submit_before_summarising() {
    let (dir, conn) = open_db();
    submit_reading(dir.path(), &conn);
    // A submit only appends to the ledger: the derived rows are stale.
    assert!(!ielts_db::learning_observations_verify(&conn).unwrap().consistent);

    // The submit happened "now"; cover both the UTC and the local calendar day
    // so the test does not depend on how day bounds are interpreted.
    let days = [chrono::Utc::now().date_naive(), chrono::Local::now().date_naive()]
        .map(|day| day.format("%Y-%m-%d").to_string());
    let stale = days
        .iter()
        .map(|day| build_daily_facts(&conn, "local", day).unwrap())
        .collect::<Vec<_>>();
    assert!(stale
        .iter()
        .all(|f| f.today_observation_ids.is_empty() && f.skill_deltas.is_empty()));

    let fresh = days
        .iter()
        .map(|day| ielts_db::build_fresh_daily_facts(&conn, "local", day).unwrap())
        .collect::<Vec<_>>();
    assert!(ielts_db::learning_observations_verify(&conn).unwrap().consistent);
    assert!(ielts_db::learner_model_verify(&conn).unwrap().consistent);
    assert!(fresh
        .iter()
        .any(|f| !f.today_observation_ids.is_empty() && !f.skill_deltas.is_empty()));
    for (stale, fresh) in stale.iter().zip(&fresh) {
        if !fresh.today_observation_ids.is_empty() {
            assert_ne!(stale.source_hash, fresh.source_hash);
        }
    }
    // Once fresh, another build is a pure read with the same hash.
    let changes = conn.total_changes();
    let again = ielts_db::build_fresh_daily_facts(&conn, "local", &days[0]).unwrap();
    assert_eq!(again.source_hash, fresh[0].source_hash);
    assert_eq!(conn.total_changes(), changes);
}

fn seed_daily_practice(
    conn: &rusqlite::Connection,
    id: &str,
    activity: &str,
    asset: &str,
    group: &str,
    at: &str,
    answers: &[Option<bool>],
) {
    seed_attempt(conn, id, at, 0);
    if activity == "writing" {
        conn.execute(
            "UPDATE attempts SET activity = 'writing', task_type = ?2 WHERE id = ?1",
            params![id, group],
        ).unwrap();
        return;
    }
    conn.execute(
        "INSERT OR IGNORE INTO practice_assets
         (id, activity, source_kind, title, category, schema_version, fingerprint, created_at, updated_at)
         VALUES (?1, ?2, 'builtin', ?1, ?3, 1, 'rev', ?4, ?4)",
        params![asset, activity, group, at],
    ).unwrap();
    conn.execute(
        "UPDATE attempts SET activity = ?2, asset_id = ?3, submitted_asset_fingerprint = 'rev'
         WHERE id = ?1",
        params![id, activity, asset],
    ).unwrap();
    for (index, correct) in answers.iter().enumerate() {
        let qid = format!("q{index}");
        let raw = if correct.is_some() { "\"text\"" } else { "null" };
        conn.execute(
            "INSERT INTO attempt_answers (attempt_id, question_id, answer_json, is_correct, question_kind)
             VALUES (?1, ?2, ?3, ?4, 'tfng')",
            params![id, qid, raw, correct],
        ).unwrap();
        if activity == "listening" {
            conn.execute(
                "INSERT INTO learning_events (id, event_type, source_kind, idempotency_key, attempt_id,
                    question_id, occurred_at, payload_json, created_at, updated_at)
                 VALUES (?1, 'listening_question_outcome', 'listening_question', ?1, ?2,
                    ?3, ?4, json_object('section', ?5), ?4, ?4)",
                params![format!("{id}:{qid}"), id, qid, at, group.parse::<u8>().unwrap_or((index % 4 + 1) as u8)],
            ).unwrap();
        }
    }
}

#[test]
fn daily_review_routes_mixed_subjects_and_counts_canonical_essays_once() {
    use ielts_domain::{Activity, DailyNextStep, DailyResult, DailyRoute};
    let (_dir, conn) = open_db();
    let previous = [Some(false), Some(false), Some(true), Some(true), Some(true), None];
    let current = [Some(true), Some(true), Some(true), Some(false), Some(false), None];
    seed_daily_practice(&conn, "old", "reading", "article", "P2", "2026-08-02T10:00:00Z", &previous);
    seed_daily_practice(&conn, "new", "reading", "article", "P2", "2026-08-16T10:00:00Z", &current);
    seed_daily_practice(&conn, "audio", "listening", "audio", "full", "2026-08-16T11:00:00Z", &current);
    seed_daily_practice(&conn, "essay", "writing", "", "task2", "2026-08-16T12:00:00Z", &[]);
    seed_writing_eval(&conn, "draft-score", "essay", 5.5, "2026-08-16T12:02:00Z");
    seed_writing_eval(&conn, "current-score", "essay", 6.5, "2026-08-16T12:04:00Z");
    let journal = ielts_db::ensure_journal(&conn, "local", DAY).unwrap();
    let review = journal.facts.daily_review.unwrap();
    assert_eq!(review.findings.iter().map(|f| f.activity).collect::<Vec<_>>(),
        [Activity::Reading, Activity::Listening, Activity::Writing]);
    let reading = &review.findings[0];
    assert_eq!(reading.route, DailyRoute::Repeat);
    assert_eq!(reading.points[0].day, "2026-08-02");
    assert_eq!(reading.recovered, 2);
    assert_eq!(reading.points[1].result, DailyResult::Questions { correct: 3.0, total: 5.0, unanswered: 1 });
    assert_eq!(reading.next_step, Some(DailyNextStep::QuestionType("tfng".into())));
    assert_eq!(review.findings[1].points.len(), 4);
    assert_eq!(review.findings[1].review.as_ref().unwrap().name, "PracticeListeningReview");
    assert_eq!(review.findings[2].count, 1);
    assert_eq!(review.findings[2].points[0].result, DailyResult::Band { value: 6.5 });
    assert_eq!(ielts_db::ensure_journal(&conn, "local", DAY).unwrap().id, journal.id);
}

#[test]
fn estimated_writing_keeps_daily_practice_and_a_result_link_without_a_band_claim() {
    let (_dir, conn) = open_db();
    seed_daily_practice(&conn, "model", "writing", "", "task2", "2026-08-16T10:00:00Z", &[]);
    seed_daily_practice(&conn, "offline", "writing", "", "task2", "2026-08-16T11:00:00Z", &[]);
    seed_writing_eval(&conn, "model-score", "model", 6.0, "2026-08-16T10:02:00Z");
    seed_writing_eval(&conn, "estimate", "offline", 8.0, "2026-08-16T11:02:00Z");
    conn.execute_batch(
        "UPDATE writing_evaluations SET provider_id=NULL, model=NULL WHERE id='estimate';
         INSERT INTO learning_events
            (id,event_type,source_kind,source_id,idempotency_key,attempt_id,occurred_at,payload_json,created_at,updated_at)
         VALUES ('score-event','writing_evaluation_completed','writing_evaluation','estimate','score-event','offline',
                 '2026-08-16T11:02:00Z',json_object('providerId','deterministic','evaluationId','estimate'),
                 '2026-08-16T11:02:00Z','2026-08-16T11:02:00Z');"
    ).unwrap();
    let facts = build_daily_facts(&conn, "local", DAY).unwrap();
    assert_eq!(facts.writing_eval_summary.completed, 2);
    assert_eq!(facts.writing_eval_summary.scored, Some(1));
    assert_eq!(facts.writing_eval_summary.average_band, Some(6.0));
    let review = facts.daily_review.unwrap();
    let writing = &review.findings[0];
    assert_eq!(writing.count, 2);
    assert!(writing.points.is_empty());
    assert!(writing.next_step.is_none());
    assert_eq!(writing.review.as_ref().unwrap().name, "Result");
    conn.execute("UPDATE writing_evaluations SET provider_id='deterministic' WHERE id='model-score'", []).unwrap();
    let summary = build_daily_facts(&conn, "local", DAY).unwrap().writing_eval_summary;
    assert_eq!(summary.scored, Some(0));
    assert_eq!(summary.average_band, None);
}

#[test]
fn daily_review_falls_back_on_sparse_and_incomparable_work() {
    use ielts_domain::{Activity, DailyRoute};
    let (_dir, conn) = open_db();
    let scored = [Some(true); 6];
    seed_daily_practice(&conn, "too-old", "reading", "prior-p1", "P1", "2026-08-01T10:00:00Z", &scored);
    seed_daily_practice(&conn, "one", "reading", "p1", "P1", "2026-08-16T10:00:00Z", &[Some(true)]);
    seed_daily_practice(&conn, "only-section-2", "listening", "audio", "2", "2026-08-15T11:00:00Z", &scored);
    seed_daily_practice(&conn, "full", "listening", "audio", "full", "2026-08-16T11:00:00Z", &scored);
    seed_daily_practice(&conn, "pending", "writing", "", "task2", "2026-08-16T12:00:00Z", &[]);
    conn.execute("UPDATE attempts SET status = 'reviewing' WHERE id = 'pending'", []).unwrap();
    let review = build_daily_facts(&conn, "local", DAY).unwrap().daily_review.unwrap();
    let get = |activity| review.findings.iter().find(|f| f.activity == activity).unwrap();
    assert_eq!(get(Activity::Reading).route, DailyRoute::Record);
    assert!(get(Activity::Reading).next_step.is_none());
    assert_eq!(get(Activity::Listening).route, DailyRoute::Structure);
    assert!(get(Activity::Writing).points.is_empty());
    assert!(get(Activity::Writing).review.is_none());
}

#[test]
fn daily_review_counts_completed_suites_once_on_completion_day() {
    use ielts_domain::DailyRoute;
    let (_dir, conn) = open_db();
    let score = [Some(true); 5];
    for (suite, hour) in [("a", "10"), ("b", "12")] {
        let end = format!("2026-08-16T{hour}:00:00Z");
        conn.execute(
            "INSERT INTO reading_suites (id, flow_mode, status, completed_at, created_at, updated_at)
             VALUES (?1, 'classic', 'completed', ?2, ?2, ?2)",
            params![suite, end],
        ).unwrap();
        for i in 0..3 {
            let group = format!("P{}", i + 1);
            let attempt = format!("{suite}-{i}");
            let asset = format!("asset-{suite}-{i}");
            let at = if i == 0 && suite == "a" { "2026-08-15T10:00:00Z" } else { &end };
            seed_daily_practice(&conn, &attempt, "reading", &asset, &group, at, &score);
            conn.execute("UPDATE attempts SET suite_id = ?2, mode = 'suite' WHERE id = ?1",
                params![attempt, suite]).unwrap();
            conn.execute(
                "INSERT INTO reading_suite_items (suite_id, item_index, asset_id, attempt_id, status)
                 VALUES (?1, ?2, ?3, ?4, 'submitted')",
                params![suite, i, asset, attempt],
            ).unwrap();
        }
    }
    let today = build_daily_facts(&conn, "local", DAY).unwrap().daily_review.unwrap();
    let reading = &today.findings[0];
    assert_eq!(reading.count, 2);
    assert_eq!(reading.route, DailyRoute::Today);
    assert_eq!(reading.focus_label, "阅读套题");
    assert_eq!(reading.review.as_ref().unwrap().params["sessionId"], "b");
    let yesterday = build_daily_facts(&conn, "local", "2026-08-15").unwrap().daily_review.unwrap();
    assert_eq!(yesterday.findings[0].count, 1);
    assert_eq!(yesterday.findings[0].focus_label, "P1");
    assert_eq!(yesterday.findings[0].review.as_ref().unwrap().query["suiteSessionId"], "a");
}

// Distinct comparable activities may share a day without sharing a score scale.
#[test]
fn daily_review_selects_section_and_task_comparisons_before_volume() {
    use ielts_domain::{Activity, DailyResult, DailyRoute};
    let (_dir, conn) = open_db();
    let scores = [Some(true); 5];
    for (i, group) in ["P1", "P2", "P3"].into_iter().enumerate() {
        seed_daily_practice(
            &conn, group, "reading", group, group, "2026-08-16T09:00:00Z", &scores[..i + 1],
        );
    }
    for (id, at) in [("a1", "2026-08-16T10:00:00Z"), ("a2", "2026-08-16T11:00:00Z")] {
        seed_daily_practice(&conn, id, "listening", id, "2", at, &scores);
    }
    for (id, kind, at, band) in [
        ("w1", "task2", "2026-08-16T12:00:00Z", 5.5),
        ("w2", "task2", "2026-08-16T13:00:00Z", 6.5),
        ("w3", "task1", "2026-08-16T14:00:00Z", 7.0),
    ] {
        seed_daily_practice(&conn, id, "writing", "", kind, at, &[]);
        seed_writing_eval(&conn, &format!("eval-{id}"), id, band, at);
    }
    let review = build_daily_facts(&conn, "local", DAY).unwrap().daily_review.unwrap();
    let get = |activity| review.findings.iter().find(|f| f.activity == activity).unwrap();
    assert_eq!(get(Activity::Reading).route, DailyRoute::Structure);
    assert!(get(Activity::Reading).points.iter().all(|p| p.result == DailyResult::Volume { value: 1 }));
    assert_eq!(get(Activity::Listening).route, DailyRoute::Today);
    assert_eq!(get(Activity::Listening).focus_label, "Section 2");
    assert_eq!(get(Activity::Writing).route, DailyRoute::Today);
    assert_eq!(get(Activity::Writing).focus_label, "Task 2");
    assert_eq!(get(Activity::Writing).points[1].result, DailyResult::Band { value: 6.5 });
}

#[test]
fn daily_review_does_not_compare_an_unknown_version_of_the_same_passage() {
    use ielts_domain::DailyRoute;
    let (_dir, conn) = open_db();
    let score = [Some(true); 5];
    seed_daily_practice(&conn, "old", "reading", "p2", "P2", "2026-08-15T11:00:00Z", &score);
    seed_daily_practice(&conn, "new", "reading", "p2", "P2", "2026-08-16T11:00:00Z", &score);
    conn.execute("UPDATE attempts SET submitted_asset_fingerprint = NULL WHERE id = 'old'", []).unwrap();
    let review = build_daily_facts(&conn, "local", DAY).unwrap().daily_review.unwrap();
    assert_eq!(review.findings[0].route, DailyRoute::Record);
}

mod calendar_scan {
    use super::*;
    use ielts_db::{prepare_daily_scan, DailyScanRevision, DAILY_SCAN_BATCH};
    use rusqlite::Connection;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const NOW: &str = "2026-12-20T12:00:00Z";

    fn read_plan(dir: &tempfile::TempDir) -> ielts_db::DailyScan {
        let reader = open_connection(&DbOpenOptions::read_only(dir.path().join("v2.db"))).unwrap();
        let tx = reader.unchecked_transaction().unwrap();
        let plan = prepare_daily_scan(&tx, NOW, true).unwrap();
        tx.commit().unwrap();
        plan
    }

    fn close_jobs(conn: &Connection, jobs: &[(String, String)]) {
        let tx = conn.unchecked_transaction().unwrap();
        for (job, _) in jobs {
            assert!(ielts_db::claim_job_by_id(&tx, job, NOW, "worker").unwrap());
            assert!(ielts_db::finish_job(&tx, job, "worker", NOW).unwrap());
        }
        tx.commit().unwrap();
    }

    fn check_against_full_build(conn: &Connection, date: &str) -> u32 {
        let journal = load_latest_journal(conn, "local", date).unwrap().unwrap();
        assert_eq!(journal.facts, build_daily_facts(conn, "local", date).unwrap(), "{date}");
        journal.version
    }

    fn scan(dir: &tempfile::TempDir, conn: &Connection, expected: usize) -> usize {
        let mut revision = DailyScanRevision::capture(conn).unwrap();
        let mut plan = read_plan(dir);
        assert_eq!(plan.recomputed_days, expected);
        let mut jobs = Vec::new();
        loop {
            let before = plan.pending();
            jobs.extend(plan.apply_batch(conn, &mut revision).unwrap().unwrap());
            assert_eq!(plan.pending(), before.saturating_sub(DAILY_SCAN_BATCH));
            if plan.pending() == 0 { break }
        }
        close_jobs(conn, &jobs);
        jobs.len()
    }

    // Observe real mutex contention while the planner holds only a WAL reader.
    // Print timings for acceptance runs. Only deterministic counts are gated.
    fn profile(
        dir: &tempfile::TempDir, writer: &Mutex<Connection>, days: usize, expected: usize,
    ) -> Vec<(String, String)> {
        std::thread::scope(|scope| {
            let (done, signal) = std::sync::mpsc::channel::<()>();
            let foreground = scope.spawn(move || {
                let mut latency = Vec::new();
                loop {
                    let started = Instant::now();
                    let count: i64 = writer.lock().unwrap().query_row(
                        "SELECT COUNT(*) FROM attempts", [], |row| row.get(0),
                    ).unwrap();
                    latency.push(started.elapsed());
                    assert_eq!(count, days as i64);
                    if signal.recv_timeout(Duration::from_micros(250)).is_err_and(
                        |err| err == std::sync::mpsc::RecvTimeoutError::Disconnected
                    ) && latency.len() >= 20 { break }
                }
                latency.sort();
                latency[(latency.len() * 95).div_ceil(100) - 1]
            });
            let mut longest = Duration::ZERO;
            let mut revision = {
                let conn = writer.lock().unwrap();
                let start = Instant::now();
                let revision = DailyScanRevision::begin(&conn, true).unwrap().unwrap();
                longest = longest.max(start.elapsed());
                revision
            };
            let mut plan = read_plan(dir);
            assert_eq!(plan.recomputed_days, expected);
            let mut jobs = Vec::new();
            loop {
                let before = plan.pending();
                let conn = writer.lock().unwrap();
                let start = Instant::now();
                let batch = plan.apply_batch(&conn, &mut revision).unwrap().unwrap();
                longest = longest.max(start.elapsed());
                drop(conn);
                jobs.extend(batch);
                assert_eq!(plan.pending(), before.saturating_sub(DAILY_SCAN_BATCH));
                if plan.pending() == 0 { break }
                std::thread::yield_now();
            }
            drop(done);
            let p95 = foreground.join().unwrap();
            eprintln!("calendar days={days} recomputed={expected} max_writer={longest:?} foreground_p95={p95:?}");
            jobs.sort();
            jobs
        })
    }

    #[test]
    fn equal_density_histories_skip_unchanged_dates_and_a_single_duration_edit_touches_one() {
        for count in [30, 180, 365] {
            let (dir, conn) = open_db();
            let first = chrono::NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
            let days: Vec<_> = (0..count).map(|i| (first + chrono::Days::new(i as u64)).to_string()).collect();
            let tx = conn.unchecked_transaction().unwrap();
            for day in &days {
                seed_daily_practice(&tx, day, "reading", "article", "P2",
                    &format!("{day}T12:00:00Z"), &[Some(true); 5]);
            }
            tx.commit().unwrap();
            let writer = Mutex::new(conn);
            let initial = profile(&dir, &writer, count, count);
            assert_eq!(initial.len(), count);
            drop(writer);
            let writer = Mutex::new(open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap());
            // Crash before claiming: the stored version is reusable only after
            // the next reader verifies it. No duplicate jobs or new versions.
            assert_eq!(profile(&dir, &writer, count, 0), initial);
            close_jobs(&writer.lock().unwrap(), &initial);
            let before = writer.lock().unwrap().total_changes();
            assert!(profile(&dir, &writer, count, 0).is_empty());
            assert_eq!(writer.lock().unwrap().total_changes(), before);
            let edited = &days[count / 2];
            writer.lock().unwrap().execute(
                "UPDATE attempts SET duration_ms=999 WHERE id=?1", [edited],
            ).unwrap();
            let jobs = profile(&dir, &writer, count, 1);
            assert_eq!(jobs.len(), 1);
            let writer = writer.lock().unwrap();
            close_jobs(&writer, &jobs);
            for date in &days {
                let version = check_against_full_build(&writer, date);
                assert_eq!(version, if date == edited { 2 } else { 1 });
            }
        }
    }

    #[test]
    fn foreground_and_external_writes_each_cancel_remaining_pages_but_never_our_own() {
        for external in [false, true] {
            let (dir, writer) = open_db();
            let other = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
            let last = DAILY_SCAN_BATCH * 2 + 1;
            let date = format!("2026-08-{last:02}");
            for index in 1..=last {
                seed_attempt(&writer, &format!("a-{index}"), &format!("2026-08-{index:02}T12:00:00Z"), 10);
            }
            let mut revision = DailyScanRevision::capture(&writer).unwrap();
            let mut plan = read_plan(&dir);
            for _ in 0..2 {
                let jobs = plan.apply_batch(&writer, &mut revision).unwrap().unwrap();
                assert_eq!(jobs.len(), DAILY_SCAN_BATCH);
            }
            let concurrent = if external { &other } else { &writer };
            concurrent.execute("UPDATE attempts SET duration_ms=777 WHERE id=?1", [format!("a-{last}")]).unwrap();
            assert!(plan.apply_batch(&writer, &mut revision).unwrap().is_none());
            assert!(load_latest_journal(&writer, "local", &date).unwrap().is_none());
            assert_eq!(scan(&dir, &writer, 1), last);
            assert_eq!(check_against_full_build(&writer, &date), 1);
            assert_eq!(scan(&dir, &writer, 0), 0);
        }
    }

    #[test]
    fn pause_prevents_publication_and_one_oversize_day_keeps_its_own_retry_budget() {
        let (dir, conn) = open_db();
        seed_dream_observation(&conn, &format!("obs-{}", "a".repeat(65536)), "local", "2026-08-16T12:00:00Z");
        seed_attempt(&conn, "small", "2026-08-17T12:00:00Z", 700);
        let mut revision = DailyScanRevision::capture(&conn).unwrap();
        let mut plan = read_plan(&dir);
        ielts_db::upsert_setting(&conn, "features", "memory_auto_candidates_v1", &serde_json::json!("disabled")).unwrap();
        assert!(plan.apply_batch(&conn, &mut revision).unwrap().is_none());
        assert!(DailyScanRevision::begin(&conn, true).unwrap().is_none());
        assert!(ielts_db::list_recent_jobs(&conn, 10).unwrap().is_empty());
        ielts_db::upsert_setting(&conn, "features", "memory_auto_candidates_v1", &serde_json::json!("proposal_only")).unwrap();
        assert_eq!(scan(&dir, &conn, 2), 1);
        assert!(load_latest_journal(&conn, "local", DAY).unwrap().is_none());
        assert_eq!(check_against_full_build(&conn, "2026-08-17"), 1);
        let job = ielts_db::claim_closed_daily_job(&conn, NOW, "worker").unwrap().unwrap();
        assert_eq!(job.dedupe_key.as_deref(), Some("daily_journal:local:2026-08-16"));
        assert_eq!(job.attempts, 1);
    }

    #[test]
    fn late_sync_and_removal_invalidate_only_the_affected_review_window() {
        let (dir, conn) = open_db();
        let add = |day: &str| seed_daily_practice(
            &conn, day, "reading", "article", "P2", &format!("{day}T12:00:00Z"), &[Some(true); 5],
        );
        let late = "2026-08-02";
        let unaffected = "2026-08-17";
        add(DAY);
        add(unaffected);
        assert_eq!(scan(&dir, &conn, 2), 2);
        add(late);
        assert_eq!(scan(&dir, &conn, 2), 2);
        assert_eq!(check_against_full_build(&conn, late), 1);
        assert_eq!(check_against_full_build(&conn, DAY), 2);
        assert_eq!(check_against_full_build(&conn, unaffected), 1);
        ielts_db::with_delete_gate(&conn, || {
            Ok(conn.execute("DELETE FROM attempts WHERE id=?1", [late])?)
        }).unwrap();
        assert_eq!(scan(&dir, &conn, 2), 2);
        assert_eq!(check_against_full_build(&conn, late), 2);
        assert_eq!(check_against_full_build(&conn, DAY), 3);
        assert_eq!(check_against_full_build(&conn, unaffected), 1);
        assert_eq!(scan(&dir, &conn, 0), 0);
    }

    #[test]
    fn prefix_means_weight_each_observation_and_match_other_day_scoped_facts() {
        let (dir, conn) = open_db();
        let instant = "2026-08-16T10:00:00Z";
        seed_skill_obs(&conn, "first", "reading.tfng", 0.0, "2026-07-01T11:00:00Z");
        for id in ["second", "third", "fourth"] {
            seed_skill_obs(&conn, id, "reading.tfng", 1.0, "2026-07-02T12:00:00Z");
        }
        seed_skill_obs(&conn, "today", "reading.tfng", 1.0, instant);
        for index in 0..70 {
            seed_skill_obs(&conn, &format!("obs-{index}"), &format!("skill.{index}"), 0.0, instant);
        }
        seed_daily_practice(&conn, "audio", "listening", "audio", "full", instant, &[Some(true); 5]);
        seed_daily_practice(&conn, "essay", "writing", "", "task2", instant, &[]);
        seed_writing_eval(&conn, "estimate", "essay", 8.0, instant);
        conn.execute("UPDATE writing_evaluations SET provider_id='deterministic'", []).unwrap();
        seed_coach_feedback(&conn, "msg-scan", instant);
        seed_dream_memory(&conn, "mem-scan", "local");
        seed_dream_observation(&conn, "obs-scan", "local", instant);
        link_dream_evidence(&conn, "mem-scan", "obs-scan");
        assert_eq!(scan(&dir, &conn, 3), 3);
        let journal = load_latest_journal(&conn, "local", DAY).unwrap().unwrap();
        assert_eq!(journal.facts.skill_deltas.len(), 64);
        assert_eq!(journal.facts.skill_deltas[0].delta, 0.25);
        assert_eq!(journal.facts.writing_eval_summary.average_band, None);
        assert_eq!(journal.facts.memory_events[0].evidence_observation_ids, ["obs-scan"]);
        assert_eq!(check_against_full_build(&conn, DAY), 1);
        seed_skill_obs(&conn, "late", "reading.tfng", 0.0, "2026-07-02T11:00:00Z");
        assert_eq!(scan(&dir, &conn, 2), 2);
        assert_eq!(check_against_full_build(&conn, "2026-07-01"), 1);
        assert_eq!(check_against_full_build(&conn, "2026-07-02"), 2);
        assert_eq!(check_against_full_build(&conn, DAY), 2);
        assert_eq!(scan(&dir, &conn, 0), 0);
    }
}
