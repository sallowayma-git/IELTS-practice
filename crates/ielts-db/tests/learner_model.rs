use std::collections::BTreeSet;

use ielts_db::{
    import_asset_payload_file, learner_model_rebuild, learner_model_verify,
    learning_observations_rebuild, migrate, open_connection, submit_reading_attempt,
    DbOpenOptions, ReadingSubmitCommand,
};
use ielts_domain::{LearnerStateQuery, SkillReviewNeedsQuery};
use rusqlite::{params, Connection};
use serde_json::json;
use tempfile::tempdir;

fn open_db() -> (tempfile::TempDir, Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

#[test]
fn rebuild_is_replayable_and_explains_transfer_need() {
    let (_dir, conn) = open_db();
    insert_question(
        &conn,
        "event-a-1",
        "asset-a",
        "q-a-1",
        "mcq",
        "2026-08-12T00:00:00Z",
        false,
        None,
    );
    insert_question(
        &conn,
        "event-a-2",
        "asset-a",
        "q-a-2",
        "multi_choice",
        "2026-08-12T01:00:00Z",
        true,
        None,
    );
    insert_question(
        &conn,
        "event-b-1",
        "asset-b",
        "q-b-1",
        "multi_choice",
        "2026-08-13T00:00:00Z",
        false,
        Some(("coach-1", "coach_micro_drill")),
    );
    insert_question(
        &conn,
        "event-b-2",
        "asset-b",
        "q-b-2",
        "multi_choice",
        "2026-08-13T01:00:00Z",
        true,
        None,
    );
    insert_question(
        &conn,
        "event-tfng",
        "asset-c",
        "q-tfng",
        "tfng",
        "2026-08-13T02:00:00Z",
        false,
        None,
    );

    learning_observations_rebuild(&conn).unwrap();
    let first = learner_model_rebuild(&conn).unwrap();
    assert_eq!(first.input_count, 5);
    assert_eq!(first.observation_count, 5);
    assert_eq!(first.state_count, 2);
    assert_eq!(first.schedule_count, 2);

    let multi_choice_weights = observation_weights(&conn, "reading.multi_choice");
    assert_eq!(multi_choice_weights.len(), 4);
    assert!(multi_choice_weights[0].0 > multi_choice_weights[1].0);
    assert!(multi_choice_weights[2].0 > multi_choice_weights[3].0);
    assert!(observation_has_intervention(&conn, "event-b-1", "coach-1"));

    let states = ielts_db::learner_state_snapshot(&conn, &LearnerStateQuery::default()).unwrap();
    let multi_choice = states
        .states
        .iter()
        .find(|state| state.skill_key == "reading.multi_choice")
        .unwrap();
    assert_eq!(multi_choice.evidence_count, 4);
    assert_eq!(multi_choice.distinct_asset_count, 2);
    assert_eq!(
        multi_choice.uncertainty_band,
        ielts_domain::UncertaintyBand::Medium
    );

    let needs =
        ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default()).unwrap();
    let multi_need = needs
        .needs
        .iter()
        .find(|need| need.skill_key == "reading.multi_choice")
        .unwrap();
    assert!(multi_need
        .avoid_asset_ids
        .iter()
        .any(|asset| asset == "asset-b"));
    let tfng_need = needs
        .needs
        .iter()
        .find(|need| need.skill_key == "reading.tfng")
        .unwrap();
    assert!(tfng_need
        .reason_codes
        .iter()
        .any(|reason| reason == "needs_new_asset_transfer"));
    assert_eq!(
        tfng_need.preferred_probe,
        ielts_domain::SkillReviewProbe::NovelItem
    );

    let observation_ids_before = observation_ids(&conn);
    let state_before = state(&conn);
    learner_model_rebuild(&conn).unwrap();
    assert_eq!(observation_ids_before, observation_ids(&conn));
    assert_rebuild_matches(&conn, &state_before);
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn mapping_version_and_skill_deactivation_are_replayed_without_orphans() {
    let (_dir, conn) = open_db();
    insert_question(
        &conn,
        "event-versioned",
        "asset-versioned",
        "q-versioned",
        "multi_choice",
        "2026-08-12T00:00:00Z",
        false,
        None,
    );
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let first_state = state(&conn);
    let first_observation_id: String = conn
        .query_row(
            "SELECT id FROM learner_skill_observations WHERE event_id = 'event-versioned'",
            [],
            |row| row.get(0),
        )
        .unwrap();

    conn.execute(
        "UPDATE question_skill_map
         SET mapping_version = 2
         WHERE asset_id = 'asset-versioned' AND question_id = 'q-versioned'",
        [],
    )
    .unwrap();
    learner_model_rebuild(&conn).unwrap();
    let second_state = state(&conn);
    let second_observation_id: String = conn
        .query_row(
            "SELECT id FROM learner_skill_observations WHERE event_id = 'event-versioned'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_ne!(first_observation_id, second_observation_id);
    assert_ne!(first_state.states, second_state.states);

    conn.execute(
        "UPDATE skill_catalog SET active = 0 WHERE skill_key = 'reading.multi_choice'",
        [],
    )
    .unwrap();
    let deactivated = learner_model_rebuild(&conn).unwrap();
    assert_eq!(deactivated.observation_count, 0);
    assert_eq!(deactivated.state_count, 0);
    assert_eq!(deactivated.schedule_count, 0);
    let orphan_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM learner_skill_observations o
             LEFT JOIN skill_catalog s ON s.skill_key = o.skill_key
             WHERE s.skill_key IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(orphan_count, 0);

    conn.execute(
        "UPDATE skill_catalog SET active = 1 WHERE skill_key = 'reading.multi_choice'",
        [],
    )
    .unwrap();
    let recovered = learner_model_rebuild(&conn).unwrap();
    assert_eq!(recovered.observation_count, 1);
    assert_eq!(recovered.state_count, 1);
    assert_eq!(recovered.schedule_count, 1);
}

#[test]
fn corrected_and_still_wrong_transitions_remain_explainable_in_skill_state() {
    let (_dir, conn) = open_db();
    insert_question(
        &conn,
        "corrected-a",
        "asset-transitions",
        "q-corrected",
        "tfng",
        "2026-08-12T00:00:00Z",
        false,
        None,
    );
    insert_question(
        &conn,
        "corrected-b",
        "asset-transitions",
        "q-corrected",
        "tfng",
        "2026-08-12T01:00:00Z",
        true,
        None,
    );
    insert_question(
        &conn,
        "still-wrong-a",
        "asset-transitions",
        "q-still-wrong",
        "tfng",
        "2026-08-12T02:00:00Z",
        false,
        None,
    );
    insert_question(
        &conn,
        "still-wrong-b",
        "asset-transitions",
        "q-still-wrong",
        "tfng",
        "2026-08-12T03:00:00Z",
        false,
        None,
    );

    learning_observations_rebuild(&conn).unwrap();
    let repeat_types = repeat_transitions(&conn);
    assert_eq!(
        repeat_types,
        BTreeSet::from(["corrected".to_string(), "still_wrong".to_string()])
    );

    learner_model_rebuild(&conn).unwrap();
    let state = ielts_db::learner_state_snapshot(
        &conn,
        &LearnerStateQuery {
            skill_keys: vec!["reading.tfng".into()],
            ..LearnerStateQuery::default()
        },
    )
    .unwrap()
    .states
    .pop()
    .unwrap();
    let transitions = state.explanation["repeatTransitions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|value| value.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(transitions, BTreeSet::from(["corrected", "still_wrong"]));
}

#[test]
fn mapping_priority_uses_curated_question_mapping_before_deterministic_kind() {
    let (_dir, conn) = open_db();
    insert_question(
        &conn,
        "event-curated",
        "asset-curated",
        "q-curated",
        "multi_choice",
        "2026-08-12T00:00:00Z",
        true,
        None,
    );
    conn.execute(
        "INSERT INTO question_skill_map
         (asset_id, question_id, skill_key, weight, mapping_source, mapping_version, active)
         VALUES ('asset-curated', 'q-curated', 'reading.matching_headings', 0.8, 'content_pack', 7, 1)",
        [],
    )
    .unwrap();

    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();

    let mapping: (String, f64) = conn
        .query_row(
            "SELECT skill_key, mapping_weight
             FROM learner_skill_observations
             WHERE event_id = 'event-curated'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(mapping.0, "reading.matching_headings");
    assert!((mapping.1 - 0.8).abs() < f64::EPSILON);
}

#[test]
fn same_session_success_adds_no_stability_but_a_later_success_does() {
    let (_dir, conn) = open_db();
    insert_question(&conn, "event-1", "asset-a", "q1", "tfng", "2026-08-12T00:00:00Z", false, None);
    // Redo of the same question minutes later: a same-session success.
    insert_question(&conn, "event-2", "asset-a", "q1", "tfng", "2026-08-12T00:05:00Z", true, None);
    // A different article minutes later is still the same session for the skill.
    insert_question(&conn, "event-3", "asset-b", "q1", "tfng", "2026-08-12T00:10:00Z", true, None);
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let stability = |conn: &Connection| state(conn).states[0].stability_days.unwrap();
    // First miss halves the 1.0 default; same-session successes leave it alone.
    assert!((stability(&conn) - 0.5).abs() < 1e-9);

    // A success a full day later grows stability by the observation weight.
    insert_question(&conn, "event-4", "asset-c", "q1", "tfng", "2026-08-13T00:10:00Z", true, None);
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    assert!((stability(&conn) - 1.5).abs() < 1e-9);
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

/// Equivalent spellings must preserve the interleaved practice clock and the
/// resulting review schedule, regardless of event insertion order.
#[test]
fn equivalent_timestamp_spellings_replay_by_instant_and_never_rewind_the_clock() {
    for wrong_at in [
        "2026-08-12T00:00:00Z",
        "2026-08-12T08:00:00+08:00",
        "2026-08-12T08:00:00.000000000+08:00",
        "2026-08-12T14:00:00+14:00",
        "2026-08-11T16:00:00-08:00",
    ] {
        for reverse in [false, true] {
            let (_dir, conn) = open_db();
            let mut events = [
                ("prior", "2026-08-11T00:00:00Z", true),
                ("correct", "2026-08-12T00:00:00Z", true),
                ("wrong", wrong_at, false),
                ("intervening", "2026-08-12T07:00:00Z", true),
                ("same-session", "2026-08-12T10:00:00Z", true),
            ];
            if reverse {
                events.reverse();
            }
            for (event, at, correct) in events {
                // Distinct assets keep every observation's effective weight at 1.
                insert_question(
                    &conn,
                    event,
                    &format!("asset-{event}"),
                    "q1",
                    "tfng",
                    at,
                    correct,
                    None,
                );
            }
            learning_observations_rebuild(&conn).unwrap();
            learner_model_rebuild(&conn).unwrap();
            let snapshot = state(&conn);
            let skill = &snapshot.states[0];
            // 1 -> 2 on the first success, -> 3 on the mixed midnight group,
            // -> 4 at 07:00. The 10:00 success is only three hours later.
            assert_eq!(
                skill.stability_days,
                Some(4.0),
                "{wrong_at}, reverse={reverse}",
            );
            assert_eq!(
                skill.last_practiced_at.as_deref(),
                Some("2026-08-12T10:00:00Z"),
                "{wrong_at}, reverse={reverse}",
            );
            assert!(skill.mastery_mean >= 0.70 && skill.uncertainty <= 0.55);
            // This mastery selects the stability-based delay: 4 * 1.5 + 3 = 9 days.
            assert_eq!(
                skill.next_review_at.as_deref(),
                Some("2026-08-21T10:00:00+00:00"),
                "{wrong_at}, reverse={reverse}",
            );
            assert_eq!(skill.explanation["referenceAt"], "2026-08-12T10:00:00Z");
            assert_eq!(snapshot.generated_at, "2026-08-12T10:00:00Z");
            let needs =
                ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default())
                    .unwrap();
            assert_eq!(needs.needs[0].due_at, "2026-08-21T10:00:00+00:00");
            assert!(learner_model_verify(&conn).unwrap().consistent);
            assert_rebuild_matches(&conn, &snapshot);
        }
    }
}

/// Mixed spellings inside one attempt: the attempt starts at 00:00Z even though its
/// text sorts after a 02:00Z source. The next attempt on the same asset (13:00Z) is
/// 13h later, so it gets the 12-72h familiarity weight, not the under-12h one.
#[test]
fn mixed_spelling_attempt_start_uses_the_earliest_instant_for_same_asset_gaps() {
    let familiarity_of_third = |second_at: &str| {
        let (_dir, conn) = open_db();
        insert_attempt_question(&conn, "event-1", "attempt-p1", "asset-a", "q1", "2026-08-12T02:00:00Z");
        insert_attempt_question(&conn, "event-2", "attempt-p1", "asset-a", "q2", second_at);
        insert_attempt_question(&conn, "event-3", "attempt-p2", "asset-a", "q3", "2026-08-12T13:00:00Z");
        learning_observations_rebuild(&conn).unwrap();
        learner_model_rebuild(&conn).unwrap();
        assert!(learner_model_verify(&conn).unwrap().consistent);
        conn.query_row(
            "SELECT familiarity_weight FROM learner_skill_observations WHERE event_id = 'event-3'",
            [],
            |row| row.get::<_, f64>(0),
        )
        .unwrap()
    };
    let utc = familiarity_of_third("2026-08-12T00:00:00Z");
    let offset = familiarity_of_third("2026-08-12T08:00:00+08:00");
    assert!((utc - 0.5).abs() < 1e-9, "12-72h familiarity expected, got {utc}");
    assert!((offset - utc).abs() < 1e-9, "+08:00 gave {offset}, Z gave {utc}");
}

/// The reference clock is the latest instant. "...T08:00:00+08:00" is 00:00Z, so it
/// is earlier than 02:00Z even though its text sorts later.
#[test]
fn mixed_spelling_reference_clock_is_the_latest_instant_not_the_latest_text() {
    let (_dir, conn) = open_db();
    insert_question(&conn, "event-1", "asset-a", "q1", "tfng", "2026-08-12T02:00:00Z", true, None);
    insert_question(&conn, "event-2", "asset-b", "q1", "tfng", "2026-08-12T08:00:00+08:00", false, None);
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let row = state(&conn).states.into_iter().next().unwrap();
    let reference = row.explanation["referenceAt"].as_str().unwrap();
    let parsed = chrono::DateTime::parse_from_rfc3339(reference).unwrap();
    assert_eq!(
        parsed,
        chrono::DateTime::parse_from_rfc3339("2026-08-12T02:00:00Z").unwrap(),
        "referenceAt {reference}"
    );
}

/// Like `insert_question`, but the event carries an attempt identity.
fn insert_attempt_question(
    conn: &Connection,
    event_id: &str,
    attempt_id: &str,
    asset_id: &str,
    question_id: &str,
    occurred_at: &str,
) {
    conn.execute(
        "INSERT OR IGNORE INTO practice_assets
         (id, activity, source_kind, title, schema_version, fingerprint, created_at, updated_at)
         VALUES (?1,'reading','builtin','Fixture',1,'fixture-edition',?2,?2)",
        params![asset_id, occurred_at],
    ).unwrap();
    conn.execute(
        "INSERT OR IGNORE INTO attempts
           (id, activity, mode, status, started_at, duration_ms, schema_version, created_at, updated_at,
            asset_id, submitted_asset_fingerprint)
         VALUES (?1, 'reading', 'single', 'completed', ?2, 0, 2, ?2, ?2, ?3, 'fixture-edition')",
        params![attempt_id, occurred_at, asset_id],
    )
    .unwrap();
    let payload = json!({
        "attemptId": attempt_id,
        "assetId": asset_id,
        "questionId": question_id,
        "attemptOrdinal": 1,
        "isCorrect": true,
        "questionKind": "tfng",
        "changeCount": 0,
        "visitCount": 1,
        "elapsedMs": 900,
        "firstTryCorrect": true,
    })
    .to_string();
    conn.execute(
        "INSERT INTO learning_events
         (id, user_id, event_type, source_kind, source_id, idempotency_key, activity, asset_id,
          attempt_id, question_id, skill_key, occurred_at, payload_json,
          schema_version, consolidation_state, sensitivity, created_at, updated_at)
         VALUES (?1, 'local', 'reading_question_outcome', 'test', ?1, ?1, 'reading', ?2,
                 ?3, ?4, NULL, ?5, ?6, 1, 'pending', 'normal', ?5, ?5)",
        params![
            event_id,
            asset_id,
            attempt_id,
            question_id,
            occurred_at,
            payload,
        ],
    )
    .unwrap();
}

#[test]
fn reused_asset_ids_do_not_discount_a_new_or_unverified_edition() {
    let (_dir, conn) = open_db();
    insert_attempt_question(&conn, "first", "a1", "passage", "q1", "2026-08-12T00:00:00Z");
    insert_attempt_question(&conn, "next", "a2", "passage", "q1", "2026-08-12T01:00:00Z");
    for revision in [Some("different-edition"), None] {
        conn.execute(
            "UPDATE attempts SET submitted_asset_fingerprint=?1 WHERE id='a2'",
            [revision],
        ).unwrap();
        learning_observations_rebuild(&conn).unwrap();
        learner_model_rebuild(&conn).unwrap();
        let weight: f64 = conn.query_row(
            "SELECT familiarity_weight FROM learner_skill_observations WHERE event_id='next'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(weight, 1.0);
        assert!(repeat_transitions(&conn).is_empty());
    }
}

#[test]
fn mastery_is_capped_by_independent_attempt_count() {
    let (dir, conn) = open_db();
    submit_trend_attempt(dir.path(), &conn, "cap-a", "cap-a-1", 12, &[true; 8], false);
    let one = state(&conn).states[0].mastery_mean;
    assert!(one <= 0.5 + 1e-12, "one independent attempt: {one}");

    submit_trend_attempt(dir.path(), &conn, "cap-b", "cap-b-1", 13, &[true; 8], false);
    let two = state(&conn).states[0].mastery_mean;
    assert!(two <= 0.8 + 1e-12 && two > 0.5, "two independent attempts: {two}");

    submit_trend_attempt(dir.path(), &conn, "cap-c", "cap-c-1", 14, &[true; 8], false);
    let three = state(&conn);
    assert!(three.states[0].mastery_mean > 0.9, "three attempts stay uncapped");
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn two_articles_finished_at_the_same_instant_are_two_independent_attempts() {
    let (_dir, conn) = open_db();
    for question in ["q1", "q2", "q3", "q4"] {
        insert_question(&conn, &format!("event-a-{question}"), "asset-a", question, "tfng", "2026-08-12T00:00:00Z", true, None);
        insert_question(&conn, &format!("event-b-{question}"), "asset-b", question, "tfng", "2026-08-12T00:00:00Z", true, None);
    }
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let row = &state(&conn).states[0];
    assert_eq!(row.distinct_asset_count, 2);
    // Two first attempts on two articles lift the ceiling to 0.8; they are not one timestamp bucket.
    assert!(row.mastery_mean > 0.5 + 1e-9, "not capped at one attempt: {}", row.mastery_mean);
    assert!(row.mastery_mean >= 0.6, "not a weak skill: {}", row.mastery_mean);
}

#[test]
fn repeat_practice_on_one_article_does_not_lift_the_cap() {
    let (dir, conn) = open_db();
    for (attempt, day) in [("same-1", 12), ("same-2", 13), ("same-3", 14)] {
        submit_trend_attempt(dir.path(), &conn, "cap-same", attempt, day, &[true; 8], false);
    }
    let snapshot = state(&conn);
    assert_eq!(snapshot.states[0].distinct_asset_count, 1);
    assert!(snapshot.states[0].mastery_mean <= 0.5 + 1e-12);
    assert_eq!(snapshot.states[0].explanation["trendOutcomes"], json!([1.0]));
}

#[test]
fn coach_assisted_second_article_does_not_make_a_strong_skill_look_weak() {
    let (_dir, conn) = open_db();
    insert_question(&conn, "event-solo", "asset-s", "q1", "tfng", "2026-08-12T00:00:00Z", true, None);
    insert_question(&conn, "event-helped2", "asset-t", "q1", "tfng", "2026-08-13T00:00:00Z", true,
        Some(("coach-t", "coach_micro_drill")));
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let row = &state(&conn).states[0];
    assert_eq!(row.distinct_asset_count, 2);
    // Two articles of evidence: the two-attempt ceiling applies, not the one-attempt cap,
    // so the skill stays above the weak-skill mastery line.
    assert!(row.mastery_mean >= 0.6, "mastery {}", row.mastery_mean);
}

fn insert_question(
    conn: &Connection,
    event_id: &str,
    asset_id: &str,
    question_id: &str,
    question_kind: &str,
    occurred_at: &str,
    is_correct: bool,
    intervention: Option<(&str, &str)>,
) {
    let payload = json!({
        "attemptId": format!("attempt-{event_id}"),
        "assetId": asset_id,
        "submittedAssetFingerprint": "fixture-edition",
        "questionId": question_id,
        "attemptOrdinal": 1,
        "isCorrect": is_correct,
        "questionKind": question_kind,
        "changeCount": 0,
        "visitCount": 1,
        "elapsedMs": 900,
        "firstTryCorrect": is_correct,
        "interventionId": intervention.map(|value| value.0),
        "interventionType": intervention.map(|value| value.1),
    })
    .to_string();
    conn.execute(
        "INSERT INTO learning_events
         (id, user_id, event_type, source_kind, source_id, idempotency_key, activity, asset_id,
          attempt_id, question_id, skill_key, occurred_at, payload_json,
          schema_version, consolidation_state, sensitivity, created_at, updated_at)
         VALUES (?1, 'local', 'reading_question_outcome', 'test', ?1, ?1, 'reading', ?2,
                 NULL, ?3, NULL, ?4, ?5, 1, 'pending', 'normal', ?4, ?4)",
        params![
            event_id,
            asset_id,
            question_id,
            occurred_at,
            payload,
        ],
    )
    .unwrap();
}

fn observation_weights(conn: &Connection, skill_key: &str) -> Vec<(f64, f64)> {
    let mut statement = conn
        .prepare(
            "SELECT novelty_weight, familiarity_weight
             FROM learner_skill_observations
             WHERE skill_key = ?1
             ORDER BY observed_at, id",
        )
        .unwrap();
    statement
        .query_map(params![skill_key], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

fn observation_has_intervention(conn: &Connection, event_id: &str, intervention_id: &str) -> bool {
    conn.query_row(
        "SELECT json_extract(context_json, '$.interventionId') FROM learner_skill_observations WHERE event_id = ?1",
        params![event_id],
        |row| row.get::<_, Option<String>>(0),
    )
    .unwrap()
    .as_deref()
        == Some(intervention_id)
}

fn repeat_transitions(conn: &Connection) -> BTreeSet<String> {
    let mut statement = conn
        .prepare(
            "SELECT DISTINCT value_text
             FROM learner_observations
             WHERE observation_type LIKE 'reading.repeat.%'",
        )
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<BTreeSet<String>, _>>()
        .unwrap()
}

fn observation_ids(conn: &Connection) -> BTreeSet<String> {
    let mut statement = conn
        .prepare("SELECT id FROM learner_skill_observations ORDER BY id")
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<BTreeSet<String>, _>>()
        .unwrap()
}

fn submit_fixture(dir: &std::path::Path, conn: &Connection, ordinal: u32) {
    let path = dir.join("freshness-asset.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "examId": "freshness-asset", "meta": {"title": "Freshness", "category": "P1"},
            "questionCount": 2, "questionOrder": ["q1", "q2"],
            "answerKey": {"q1": "TRUE", "q2": "B"},
            "questionGroups": [{"kind": "tfng", "questionIds": ["q1"]},
                               {"kind": "mcq", "questionIds": ["q2"]}]
        }))
        .unwrap(),
    )
    .unwrap();
    let asset = import_asset_payload_file(conn, &path).unwrap();
    submit_reading_attempt(
        conn,
        &ReadingSubmitCommand {
            attempt_id: format!("freshness-attempt-{ordinal}"),
            asset_id: "freshness-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint),
            answers: if ordinal == 1 {
                json!({"q1":"FALSE", "q2":"B"})
            } else {
                json!({"q1":"TRUE", "q2":"A"})
            },
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(900),
            title_snapshot: Some("Freshness".into()),
            idempotency_key: format!("freshness-submit-{ordinal}"),
        },
    )
    .unwrap();
}

fn state(conn: &Connection) -> ielts_domain::LearnerStateSnapshot {
    ielts_db::learner_state_snapshot(conn, &LearnerStateQuery::default()).unwrap()
}

fn assert_rebuild_matches(conn: &Connection, expected: &ielts_domain::LearnerStateSnapshot) {
    let needs = ielts_db::skill_review_needs_snapshot(conn, &SkillReviewNeedsQuery::default())
        .unwrap()
        .needs;
    let ids = observation_ids(conn);
    learner_model_rebuild(conn).unwrap();
    assert_eq!(&state(conn), expected);
    let rebuilt_needs = ielts_db::skill_review_needs_snapshot(conn, &SkillReviewNeedsQuery::default())
        .unwrap()
        .needs;
    assert_eq!(rebuilt_needs, needs);
    assert_eq!(observation_ids(conn), ids);
}

fn learner_marker_matches_current_epoch(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT EXISTS (
            SELECT 1 FROM learning_projection_runs p JOIN learning_ledger_epoch e
            ON e.singleton = 1 AND p.source_epoch = e.epoch
            WHERE p.projector_key = 'learner_model_v1'
         )",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn real_submit_refreshes_each_read_entry_without_manual_rebuild_or_hot_writes() {
    for entry in ["state", "needs", "combined"] {
        let (dir, conn) = open_db();
        submit_fixture(dir.path(), &conn, 1);
        match entry {
            "state" => assert_eq!(state(&conn).states.len(), 2),
            "needs" => assert_eq!(
                ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default())
                    .unwrap()
                    .needs
                    .len(),
                2
            ),
            _ => assert_eq!(
                ielts_db::learner_skill_snapshot(&conn, &LearnerStateQuery::default())
                    .unwrap()
                    .needs
                    .len(),
                2
            ),
        }
        let first = state(&conn);
        assert!(first.states.iter().all(|row| row.evidence_count == 1));
        assert!(learner_marker_matches_current_epoch(&conn));
        submit_fixture(dir.path(), &conn, 2);
        assert!(!learner_marker_matches_current_epoch(&conn));
        let second = state(&conn);
        assert_ne!(first.states, second.states);
        assert!(second.states.iter().all(|row| row.evidence_count == 2));
        assert!(
            ielts_db::learning_observations_verify(&conn)
                .unwrap()
                .consistent
        );
        assert!(learner_model_verify(&conn).unwrap().consistent);
        let changes = conn.total_changes();
        for _ in 0..3 {
            assert_eq!(state(&conn), second);
            ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default())
                .unwrap();
            ielts_db::learner_skill_snapshot(&conn, &LearnerStateQuery::default()).unwrap();
        }
        assert_eq!(
            conn.total_changes(),
            changes,
            "{entry}: hot reads must not rebuild"
        );
    }
}

#[test]
fn reads_repair_m2_m4_content_mapping_changes_and_deactivation() {
    let (dir, conn) = open_db();
    submit_fixture(dir.path(), &conn, 1);
    let original = state(&conn);
    for corruption in [
        "DELETE FROM learner_observations WHERE observation_type='reading.question.outcome'",
        "UPDATE learner_skill_observations SET outcome=0.25",
        "UPDATE learner_skill_observations SET context_json='{}'",
        "UPDATE learner_skill_state SET mastery_mean=0.99",
        "UPDATE learner_skill_state SET next_review_at='2030-01-01T00:00:00Z'",
    ] {
        conn.execute_batch(corruption).unwrap();
        assert_eq!(state(&conn), original, "{corruption}");
        assert!(learner_model_verify(&conn).unwrap().consistent);
    }
    let ids = observation_ids(&conn);
    conn.execute_batch(
        "UPDATE question_skill_map SET mapping_version=mapping_version+1, weight=0.5",
    )
    .unwrap();
    assert_ne!(state(&conn).states, original.states);
    assert_ne!(observation_ids(&conn), ids);
    conn.execute_batch("UPDATE question_skill_map SET active=0 WHERE skill_key='reading.tfng'")
        .unwrap();
    assert_eq!(state(&conn).states.len(), 1);
    conn.execute_batch("UPDATE question_skill_map SET active=1 WHERE skill_key='reading.tfng'; UPDATE skill_catalog SET active=0 WHERE skill_key='reading.multi_choice'").unwrap();
    let one = state(&conn);
    assert_eq!(one.states.len(), 1);
    assert_eq!(one.states[0].skill_key, "reading.tfng");
    conn.execute_batch("UPDATE skill_catalog SET active=1 WHERE skill_key='reading.multi_choice'")
        .unwrap();
    assert_eq!(state(&conn).states.len(), 2);
}

#[test]
fn projection_late_failures_reject_stale_success_and_roll_back() {
    for table in ["learning_projection_runs", "learner_skill_state"] {
        let (dir, conn) = open_db();
        submit_fixture(dir.path(), &conn, 1);
        let original = state(&conn);
        let original_ids = observation_ids(&conn);
        submit_fixture(dir.path(), &conn, 2);
        conn.execute_batch(&format!("CREATE TRIGGER reject_late BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT,'late failure'); END;")).unwrap();
        assert!(ielts_db::learner_state_snapshot(&conn, &LearnerStateQuery::default()).is_err());
        assert!(
            ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default())
                .is_err()
        );
        assert!(ielts_db::learner_skill_snapshot(&conn, &LearnerStateQuery::default()).is_err());
        assert_eq!(observation_ids(&conn), original_ids);
        let evidence: u64 = conn
            .query_row(
                "SELECT MAX(evidence_count) FROM learner_skill_state",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(evidence, 1);
        conn.execute_batch("DROP TRIGGER reject_late").unwrap();
        let latest = state(&conn);
        assert_ne!(latest.states, original.states);
        assert!(latest.states.iter().all(|row| row.evidence_count == 2));
    }
}

#[test]
fn review_priority_cursor_visits_each_skill_and_combined_filter_matches_state() {
    let (_dir, conn) = open_db();
    // Independent assets avoid same-asset discount obscuring the deliberately
    // reversed priority/lexical order. Real submit freshness is tested above.
    // Each skill clears the minimum-evidence rule (3 observations, 2 assets)
    // so priority is driven by mastery rather than being zeroed.
    for (index, asset) in ["a", "b", "b"].into_iter().enumerate() {
        insert_question(
            &conn,
            &format!("page-tfng-{index}"),
            &format!("asset-tfng-{asset}"),
            &format!("q1-{index}"),
            "tfng",
            "2026-08-12T00:00:00Z",
            false,
            None,
        );
        insert_question(
            &conn,
            &format!("page-mcq-{index}"),
            &format!("asset-mcq-{asset}"),
            &format!("q2-{index}"),
            "mcq",
            "2026-08-12T00:00:00Z",
            true,
            None,
        );
    }
    let full =
        ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default()).unwrap();
    assert_eq!(full.needs[0].skill_key, "reading.tfng"); // priority and lexical order disagree
    assert!(full.needs[0].priority > full.needs[1].priority);
    let first = ielts_db::skill_review_needs_snapshot(
        &conn,
        &SkillReviewNeedsQuery {
            limit: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(first.truncated);
    let second = ielts_db::skill_review_needs_snapshot(
        &conn,
        &SkillReviewNeedsQuery {
            limit: 1,
            after_skill_key: first.continuation,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(second.needs[0].skill_key, "reading.multi_choice");
    assert!(!second.truncated);
    let combined = ielts_db::learner_skill_snapshot(
        &conn,
        &LearnerStateQuery {
            skill_keys: vec!["reading.multi_choice".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(combined.state.states.len(), 1);
    assert_eq!(combined.needs.len(), 1);
    assert_eq!(
        combined.needs[0].skill_key,
        combined.state.states[0].skill_key
    );
    let bound = &full.needs[0].due_at;
    let due = ielts_db::skill_review_needs_snapshot(
        &conn,
        &SkillReviewNeedsQuery {
            due_before: Some(bound.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(due.needs.iter().any(|need| &need.due_at == bound));
}

#[test]
fn desktop_reads_exclude_other_users_and_their_reference_clock() {
    let (_dir, conn) = open_db();
    insert_question(
        &conn,
        "local-evidence",
        "local-asset",
        "q1",
        "tfng",
        "2026-08-12T00:00:00Z",
        false,
        None,
    );
    let before = state(&conn);
    let as_of = chrono::DateTime::parse_from_rfc3339("2026-10-02T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let needs_before = ielts_db::skill_review_needs_snapshot_as_of(
        &conn,
        &SkillReviewNeedsQuery::default(),
        as_of,
    )
    .unwrap();
    insert_question(
        &conn,
        "foreign-evidence",
        "foreign-asset",
        "q1",
        "tfng",
        "2026-09-12T00:00:00Z",
        true,
        None,
    );
    // Synthetic foreign ledger input: production submit still fixes user=local.
    conn.execute(
        "UPDATE learning_events SET user_id='other' WHERE id='foreign-evidence'",
        [],
    )
    .unwrap();
    let after = state(&conn);
    assert_eq!(after, before);
    assert_eq!(
        ielts_db::skill_review_needs_snapshot_as_of(
            &conn,
            &SkillReviewNeedsQuery::default(),
            as_of
        )
        .unwrap(),
        needs_before
    );
    let combined =
        ielts_db::learner_skill_snapshot_as_of(&conn, &LearnerStateQuery::default(), as_of)
            .unwrap();
    assert_eq!(combined.state, before);
    assert_eq!(combined.needs, needs_before.needs);
    assert!(combined.needs[0]
        .avoid_asset_ids
        .iter()
        .all(|asset| asset == "local-asset"));
    let users: i64 = conn
        .query_row(
            "SELECT COUNT(DISTINCT user_id) FROM learner_skill_state",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(users, 2, "admin projection still retains all users");
}

fn submit_payload(
    dir: &std::path::Path,
    conn: &Connection,
    payload: serde_json::Value,
    attempt: &str,
    answers: serde_json::Value,
) -> String {
    let path = dir.join("m4-production-fixture.json");
    std::fs::write(&path, serde_json::to_vec(&payload).unwrap()).unwrap();
    let asset = import_asset_payload_file(conn, &path).unwrap();
    submit_reading_attempt(
        conn,
        &ReadingSubmitCommand {
            attempt_id: attempt.into(),
            asset_id: payload["examId"].as_str().unwrap().into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint.clone()),
            answers,
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(900),
            title_snapshot: Some("M4 production fixture".into()),
            idempotency_key: format!("submit-{attempt}"),
        },
    )
    .unwrap();
    asset.fingerprint
}

fn submit_trend_attempt(
    dir: &std::path::Path,
    conn: &Connection,
    asset: &str,
    attempt: &str,
    day: u32,
    correct: &[bool; 8],
    reverse_ids: bool,
) {
    let ids = (1..=8).map(|id| format!("q{id}")).collect::<Vec<_>>();
    let answer_key = ids.iter().map(|id| (id.clone(), json!("TRUE")))
        .collect::<serde_json::Map<_, _>>();
    let answers = ids.iter().enumerate().map(|(index, id)| {
        let index = if reverse_ids { 7 - index } else { index };
        (id.clone(), json!(if correct[index] { "TRUE" } else { "FALSE" }))
    }).collect::<serde_json::Map<_, _>>();
    submit_payload(dir, conn, json!({
        "examId": asset, "meta": {"title": "Trend", "category": "P1"},
        "questionCount": 8, "questionOrder": ids, "answerKey": answer_key,
        "questionGroups": [{"kind": "tfng", "questionIds": ids}]
    }), attempt, json!(answers));
    // The submit API owns the clock. Pin the real submitted ledger for replay.
    conn.execute(
        "UPDATE learning_events SET occurred_at=?1 WHERE attempt_id=?2",
        params![format!("2026-08-{day:02}T00:00:00Z"), attempt],
    ).unwrap();
}

#[test]
fn real_mixed_eight_question_attempt_has_no_trend_even_with_swapped_ids() {
    let mut summaries = Vec::new();
    for reverse in [false, true] {
        let (dir, conn) = open_db();
        submit_trend_attempt(dir.path(), &conn, "mixed", "mixed-attempt", 12,
            &[false, false, false, false, true, true, true, true], reverse);
        let snapshot = state(&conn);
        let row = &snapshot.states[0];
        assert_eq!(row.trend, ielts_domain::TrendDirection::InsufficientEvidence);
        assert_eq!(row.explanation["trendOutcomes"], json!([0.5]));
        assert_eq!(row.evidence_count, 8);
        assert_eq!(row.mastery_mean, 0.5);
        summaries.push((row.trend.clone(), row.mastery_mean, row.uncertainty));
        assert_rebuild_matches(&conn, &snapshot);
        assert!(learner_model_verify(&conn).unwrap().consistent);
    }
    assert_eq!(summaries[0], summaries[1]);
}

#[test]
fn real_same_material_wrong_to_right_updates_posterior_without_transfer_trend() {
    let (dir, conn) = open_db();
    submit_trend_attempt(dir.path(), &conn, "repeat", "wrong", 12, &[false; 8], false);
    let first = state(&conn);
    for (attempt, day) in [("right", 13), ("right-again", 14)] {
        submit_trend_attempt(dir.path(), &conn, "repeat", attempt, day, &[true; 8], false);
    }
    let snapshot = state(&conn);
    let row = &snapshot.states[0];
    assert_eq!(row.trend, ielts_domain::TrendDirection::InsufficientEvidence);
    assert_eq!(row.explanation["trendOutcomes"], json!([0.0]));
    assert_eq!(row.evidence_count, 24);
    assert_eq!(row.distinct_asset_count, 1);
    assert!(row.mastery_mean > first.states[0].mastery_mean);
    assert_rebuild_matches(&conn, &snapshot);
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn real_independent_future_material_establishes_direction_and_repairs_old_trend() {
    for improving in [true, false] {
        let (dir, conn) = open_db();
        for ordinal in 0..4 {
            let correct = if ordinal < 2 { !improving } else { improving };
            submit_trend_attempt(dir.path(), &conn, &format!("material-{ordinal}"),
                &format!("attempt-{ordinal}"), 12 + ordinal, &[correct; 8], false);
        }
        let snapshot = state(&conn);
        assert_eq!(snapshot.states[0].trend, if improving {
            ielts_domain::TrendDirection::Improving
        } else {
            ielts_domain::TrendDirection::Declining
        });
        assert_eq!(snapshot.states[0].evidence_count, 32);
        assert_eq!(snapshot.states[0].distinct_asset_count, 4);
        conn.execute_batch("UPDATE learner_skill_state SET explanation_json=json_remove(json_set(explanation_json, '$.trend', 'stable'), '$.trendOutcomes')").unwrap();
        invalidate_learner_marker(&conn);
        assert!(!learner_model_verify(&conn).unwrap().consistent);
        assert_eq!(state(&conn), snapshot);
        assert_rebuild_matches(&conn, &snapshot);
        assert!(learner_model_verify(&conn).unwrap().consistent);
    }
}

#[test]
fn real_equal_time_material_does_not_gain_direction_from_attempt_ids() {
    let (dir, conn) = open_db();
    for ordinal in 0..4 {
        submit_trend_attempt(dir.path(), &conn, &format!("tied-{ordinal}"),
            &format!("tied-attempt-{ordinal}"), 12, &[ordinal >= 2; 8], false);
    }
    let snapshot = state(&conn);
    assert_eq!(snapshot.states[0].trend, ielts_domain::TrendDirection::InsufficientEvidence);
    assert_eq!(snapshot.states[0].explanation["trendOutcomes"], json!([0.5]));
    assert_rebuild_matches(&conn, &snapshot);
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn real_first_attempt_weights_all_questions_equally_and_id_swap_preserves_skills() {
    let mut first_posteriors = Vec::new();
    for (tfng_id, mcq_id) in [("q1", "q2"), ("q2", "q1")] {
        let (dir, conn) = open_db();
        let payload = json!({
            "examId": "m4-first", "meta": {"title": "First", "category": "P1"},
            "questionCount": 2, "questionOrder": ["q1", "q2"],
            "answerKey": {(tfng_id): "TRUE", (mcq_id): "B"},
            "questionGroups": [{"kind": "tfng", "questionIds": [tfng_id]},
                               {"kind": "mcq", "questionIds": [mcq_id]}]
        });
        let answers = json!({(tfng_id): "FALSE", (mcq_id): "B"});
        submit_payload(dir.path(), &conn, payload.clone(), "first", answers.clone());
        let first = state(&conn);
        first_posteriors.push(
            first
                .states
                .iter()
                .map(|row| (row.skill_key.clone(), row.mastery_mean, row.uncertainty))
                .collect::<Vec<_>>(),
        );
        for row in &first.states {
            assert_eq!(observation_weights(&conn, &row.skill_key), vec![(1.0, 1.0)]);
            assert_eq!(row.explanation["novelEvidenceCount"], 1);
            assert_eq!(row.explanation["repeatedEvidenceCount"], 0);
        }
        submit_payload(dir.path(), &conn, payload, "second", answers);
        let second = state(&conn);
        for row in &second.states {
            assert_eq!(
                observation_weights(&conn, &row.skill_key),
                vec![(1.0, 1.0), (0.1, 0.25)]
            );
            assert_eq!(row.explanation["novelEvidenceCount"], 1);
            assert_eq!(row.explanation["repeatedEvidenceCount"], 1);
        }
        assert!(learner_model_verify(&conn).unwrap().consistent);
        assert_rebuild_matches(&conn, &second);
    }
    assert_eq!(first_posteriors[0], first_posteriors[1]);
}

#[test]
fn tied_first_attempts_of_same_asset_are_averaged_independent_of_ids() {
    let mut results = Vec::new();
    for swap in [false, true] {
        let (dir, conn) = open_db();
        for ordinal in 0..4 {
            let asset = format!("tie-material-{ordinal}");
            if ordinal < 2 {
                for (suffix, correct) in [("a", swap), ("z", !swap)] {
                    submit_trend_attempt(dir.path(), &conn, &asset,
                        &format!("tie-{ordinal}-{suffix}"), 12 + ordinal, &[correct; 8], false);
                }
            } else {
                submit_trend_attempt(dir.path(), &conn, &asset,
                    &format!("tie-{ordinal}"), 12 + ordinal, &[true; 8], false);
            }
        }
        let snapshot = state(&conn);
        let row = &snapshot.states[0];
        assert_eq!(row.explanation["trendOutcomes"], json!([0.5, 0.5, 1.0, 1.0]));
        results.push((row.trend.clone(), row.explanation["trendOutcomes"].clone()));
        assert_rebuild_matches(&conn, &snapshot);
        assert!(learner_model_verify(&conn).unwrap().consistent);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn real_reimport_preserves_each_submitted_kind_and_active_curated_priority() {
    let (dir, conn) = open_db();
    let payload = |kind: &str, answer: &str| {
        json!({
            "examId": "m4-reimport", "meta": {"title": "Reimport", "category": "P1"},
            "questionCount": 1, "questionOrder": ["q1"], "answerKey": {"q1": answer},
            "questionGroups": [{"kind": kind, "questionIds": ["q1"]}]
        })
    };
    let old_fingerprint = submit_payload(
        dir.path(),
        &conn,
        payload("tfng", "TRUE"),
        "old",
        json!({"q1": "FALSE"}),
    );
    let old = state(&conn);
    assert_eq!(old.states[0].skill_key, "reading.tfng");
    let new_fingerprint = submit_payload(
        dir.path(),
        &conn,
        payload("mcq", "B"),
        "new",
        json!({"q1": "B"}),
    );
    assert_ne!(old_fingerprint, new_fingerprint);
    let new = state(&conn);
    assert_eq!(new.states.len(), 2);
    let mut statement = conn
        .prepare(
            "SELECT json_extract(o.context_json, '$.attemptId'), o.skill_key, json_extract(e.payload_json, '$.questionKind'),
                a.submitted_asset_fingerprint
         FROM learner_skill_observations o JOIN learning_events e ON e.id=o.event_id
         JOIN attempts a ON a.id=json_extract(o.context_json, '$.attemptId') ORDER BY json_extract(o.context_json, '$.attemptId')",
        )
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "new".into(),
                "reading.multi_choice".into(),
                "mcq".into(),
                new_fingerprint
            ),
            (
                "old".into(),
                "reading.tfng".into(),
                "tfng".into(),
                old_fingerprint
            ),
        ]
    );
    assert!(learner_model_verify(&conn).unwrap().consistent);
    assert_rebuild_matches(&conn, &new);
    assert!(learner_model_verify(&conn).unwrap().consistent);
    // Manual and content-pack rows are curated decisions, even with cached builtins.
    for (source, skill, version) in [
        ("manual", "reading.matching_headings", 7),
        ("content_pack", "reading.short_answer", 8),
    ] {
        conn.execute(
            "INSERT INTO question_skill_map
            (asset_id, question_id, skill_key, weight, mapping_source, mapping_version, active)
            VALUES ('m4-reimport', 'q1', ?1, 0.8, ?2, ?3, 1)",
            params![skill, source, version],
        )
        .unwrap();
        invalidate_learner_marker(&conn);
        let curated = state(&conn);
        assert_eq!(curated.states.len(), 1);
        assert_eq!(curated.states[0].skill_key, skill);
        assert_eq!(curated.states[0].evidence_count, 2);
        let mut stmt = conn
            .prepare("SELECT mapping_weight, context_json FROM learner_skill_observations")
            .unwrap();
        for row in stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))
            .unwrap()
        {
            let (weight, context) = row.unwrap();
            let context: serde_json::Value = serde_json::from_str(&context).unwrap();
            assert_eq!(weight, 0.8);
            assert_eq!(context["mappingSource"], source);
            assert_eq!(context["mappingVersion"], version);
        }
        assert!(learner_model_verify(&conn).unwrap().consistent);
    }
}

#[test]
fn real_idle_review_uses_read_clock_without_mutating_evidence_or_replay_hash() {
    let (dir, conn) = open_db();
    submit_fixture(dir.path(), &conn, 1);
    let initial = state(&conn);
    let reference = chrono::DateTime::parse_from_rfc3339(&initial.generated_at)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let query = SkillReviewNeedsQuery::default();
    let before = ielts_db::skill_review_needs_snapshot_as_of(&conn, &query, reference).unwrap();
    assert!(before
        .needs
        .iter()
        .all(|need| !need.reason_codes.iter().any(|r| r == "review_due")));
    let baseline = learner_model_verify(&conn).unwrap();
    let changes = conn.total_changes();
    let later = reference + chrono::Duration::days(60);
    let after = ielts_db::skill_review_needs_snapshot_as_of(&conn, &query, later).unwrap();
    assert_eq!(after.generated_at, later.to_rfc3339());
    for need in &after.needs {
        let earlier = before
            .needs
            .iter()
            .find(|row| row.skill_key == need.skill_key)
            .unwrap();
        // One observation per skill on one article: below the minimum-evidence
        // rule, so staleness reports review_due but never escalates priority.
        assert_eq!(need.evidence_count, 1);
        assert_eq!(need.priority, 0.0);
        assert_eq!(earlier.priority, 0.0);
        assert_eq!(need.priority_band, "watch");
        assert!(need.reason_codes.iter().any(|r| r == "insufficient_evidence"));
        assert!(need.reason_codes.iter().any(|r| r == "review_due"));
        assert_eq!(need.due_at, earlier.due_at);
        assert_eq!(
            need.supporting_observation_ids,
            earlier.supporting_observation_ids
        );
    }
    assert_eq!(
        ielts_db::skill_review_needs_snapshot_as_of(&conn, &query, later).unwrap(),
        after
    );
    let combined =
        ielts_db::learner_skill_snapshot_as_of(&conn, &LearnerStateQuery::default(), later)
            .unwrap();
    assert_eq!(combined.state, initial);
    assert_eq!(combined.needs, after.needs);
    let clock_before = chrono::Utc::now();
    let default = ielts_db::skill_review_needs_snapshot(&conn, &query).unwrap();
    let clock_after = chrono::Utc::now();
    let generated = chrono::DateTime::parse_from_rfc3339(&default.generated_at).unwrap();
    assert!(generated >= clock_before && generated <= clock_after);
    assert_eq!(
        conn.total_changes(),
        changes,
        "time projection must not write any rows"
    );
    assert_eq!(learner_model_verify(&conn).unwrap(), baseline);
    assert_rebuild_matches(&conn, &initial);
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

fn needs_as_of(conn: &Connection, as_of: &str) -> Vec<ielts_domain::SkillReviewNeed> {
    let as_of = chrono::DateTime::parse_from_rfc3339(as_of)
        .unwrap()
        .with_timezone(&chrono::Utc);
    ielts_db::skill_review_needs_snapshot_as_of(&conn, &SkillReviewNeedsQuery::default(), as_of)
        .unwrap()
        .needs
}

#[test]
fn single_wrong_answer_is_insufficient_evidence_even_after_twenty_stale_days() {
    let (_dir, conn) = open_db();
    insert_question(&conn, "one-wrong", "asset-new", "q1", "tfng",
        "2026-08-12T00:00:00Z", false, None);
    for as_of in ["2026-08-12T00:00:00Z", "2026-09-01T00:00:00Z"] {
        let needs = needs_as_of(&conn, as_of);
        assert_eq!(needs.len(), 1);
        let need = &needs[0];
        assert_eq!(need.skill_key, "reading.tfng");
        assert_eq!(need.evidence_count, 1);
        assert_eq!(need.priority, 0.0, "as_of={as_of}");
        assert_eq!(need.priority_band, "watch", "as_of={as_of}");
        assert_eq!(need.reason_codes[0], "insufficient_evidence");
    }
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn sufficient_evidence_keeps_weakness_priority_and_staleness_escalation() {
    let (_dir, conn) = open_db();
    for (index, asset) in ["asset-a", "asset-b", "asset-b"].into_iter().enumerate() {
        insert_question(&conn, &format!("wrong-{index}"), asset, &format!("q{index}"), "tfng",
            &format!("2026-08-12T0{index}:00:00Z"), false, None);
    }
    let fresh = needs_as_of(&conn, "2026-08-12T02:00:00Z");
    let stale = needs_as_of(&conn, "2026-09-25T02:00:00Z");
    assert_eq!(fresh[0].evidence_count, 3);
    assert_eq!(fresh[0].distinct_asset_count, 2);
    assert!(fresh[0].priority > 0.0);
    assert!(!fresh[0].reason_codes.iter().any(|r| r == "insufficient_evidence"));
    assert!(stale[0].priority > fresh[0].priority);
    assert_eq!(stale[0].priority_band, "urgent");
    assert!(stale[0].reason_codes.iter().any(|r| r == "review_due"));
}

fn skill_rows(conn: &Connection, sql: &str) -> Vec<(String, String, Option<String>)> {
    let mut statement = conn.prepare(sql).unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn matching_groups_feed_their_own_sub_type_skill_and_unknown_matching_is_not_headings() {
    let (dir, conn) = open_db();
    let group = |id: &str, html: &str| json!({"kind": "matching", "questionIds": [id], "bodyHtml": html});
    let path = dir.path().join("matching-asset.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "examId": "matching-asset", "meta": {"title": "Matching", "category": "P2"},
            "questionCount": 5, "questionOrder": ["q1", "q2", "q3", "q4", "q5"],
            "answerKey": {"q1": "iv", "q2": "C", "q3": "B", "q4": "D", "q5": "A"},
            "questionGroups": [
                group("q1", "<p>Choose the correct heading for each paragraph from the list of headings below.</p>"),
                group("q2", "<p>Reading Passage 2 has six paragraphs, <strong>A-F</strong>. Which paragraph contains the following information?</p>"),
                group("q3", "<p>Look at the following statements and the list of people below.</p><p>Match each statement with the correct person, A-E.</p>"),
                group("q4", "<p>Complete each sentence with the correct ending, A-G, below.</p>"),
                group("q5", "<p>Questions 27-30</p>")
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    let asset = import_asset_payload_file(&conn, &path).unwrap();
    submit_reading_attempt(
        &conn,
        &ReadingSubmitCommand {
            attempt_id: "matching-attempt".into(),
            asset_id: "matching-asset".into(),
            asset_revision: Some(asset.schema_version),
            asset_fingerprint: Some(asset.fingerprint),
            answers: json!({"q1": "ii", "q2": "A", "q3": "A", "q4": "A", "q5": "B"}),
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: Some(900),
            title_snapshot: Some("Matching".into()),
            idempotency_key: "matching-submit".into(),
        },
    )
    .unwrap();
    // A read refreshes the projection.
    assert_eq!(state(&conn).states.len(), 5);

    let rows = skill_rows(
        &conn,
        "SELECT json_extract(context_json, '$.questionId') AS question_id, skill_key, error_type FROM learner_skill_observations ORDER BY question_id",
    );
    let keys: Vec<(&str, &str)> = rows.iter().map(|row| (row.0.as_str(), row.1.as_str())).collect();
    assert_eq!(
        keys,
        vec![
            ("q1", "reading.matching_headings"),
            ("q2", "reading.matching_information"),
            ("q3", "reading.matching_features"),
            ("q4", "reading.matching_sentence_endings"),
            ("q5", "reading.matching"),
        ]
    );
    assert_eq!(rows[2].2.as_deref(), Some("reading.matching_features.evidence_selection"));
}

#[test]
fn tfng_aliases_resolve_to_one_skill_and_one_error_naming() {
    let (_dir, conn) = open_db();
    let kinds = ["tfng", "true_false_not_given", "True-False-Not-Given", "reading.tfng", "matching"];
    for (index, kind) in kinds.iter().enumerate() {
        insert_question(
            &conn,
            &format!("event-alias-{index}"),
            &format!("asset-alias-{index}"),
            "q1",
            kind,
            &format!("2026-08-1{index}T00:00:00Z"),
            false,
            None,
        );
    }
    learning_observations_rebuild(&conn).unwrap();
    learner_model_rebuild(&conn).unwrap();
    let rows = skill_rows(
        &conn,
        "SELECT DISTINCT skill_key, error_type, NULL FROM learner_skill_observations ORDER BY skill_key",
    );
    let pairs: Vec<(&str, &str)> = rows.iter().map(|row| (row.0.as_str(), row.1.as_str())).collect();
    // A generic matching event that carries no sub-type is not a headings miss.
    assert_eq!(
        pairs,
        vec![
            ("reading.matching", "reading.matching.evidence_selection"),
            ("reading.tfng", "reading.tfng.boundary"),
        ]
    );
    assert_eq!(ielts_db::canonical_reading_skill_key("yes_no_not_given"), "reading.yng");
    assert_eq!(ielts_db::canonical_reading_skill_key("multiple_choice"), "reading.multi_choice");
}

/// Simulates a projector version bump: the next read must rebuild M4.
fn invalidate_learner_marker(conn: &Connection) {
    conn.execute(
        "DELETE FROM learning_projection_runs WHERE projector_key = 'learner_model_v1'",
        [],
    )
    .unwrap();
}

/// `(source_epoch, finished_at)` of one projection's freshness marker.
fn marker(conn: &Connection, key: &str) -> (i64, String) {
    conn.query_row(
        "SELECT source_epoch, finished_at FROM learning_projection_runs WHERE projector_key = ?1",
        [key],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

#[test]
fn a_second_learner_read_does_not_rebuild_either_projection() {
    let (dir, conn) = open_db();
    submit_fixture(dir.path(), &conn, 1);
    state(&conn);
    let m2 = marker(&conn, "learning_observation_v1");
    let m4 = marker(&conn, "learner_model_v1");
    assert_eq!(m4.0, m2.0, "M4 is stamped with the M2 epoch it was built from");
    state(&conn);
    ielts_db::skill_review_needs_snapshot(&conn, &SkillReviewNeedsQuery::default()).unwrap();
    assert_eq!(marker(&conn, "learning_observation_v1"), m2);
    assert_eq!(marker(&conn, "learner_model_v1"), m4);
}

#[test]
fn a_new_attempt_makes_the_next_read_rebuild_with_correct_results() {
    let (dir, conn) = open_db();
    submit_fixture(dir.path(), &conn, 1);
    let first = state(&conn);
    let m4 = marker(&conn, "learner_model_v1");
    submit_fixture(dir.path(), &conn, 2);
    let second = state(&conn);
    assert_ne!(marker(&conn, "learner_model_v1"), m4);
    assert!(first.states.iter().all(|row| row.evidence_count == 1));
    assert!(second.states.iter().all(|row| row.evidence_count == 2));
    assert!(learner_model_verify(&conn).unwrap().consistent);
}

#[test]
fn m4_is_stale_when_m2_changes_after_it_was_built() {
    let (dir, conn) = open_db();
    submit_fixture(dir.path(), &conn, 1);
    state(&conn);
    let built_from = marker(&conn, "learner_model_v1").0;
    // The ledger changes and M2 alone catches up.
    conn.execute("UPDATE learning_events SET occurred_at = occurred_at", []).unwrap();
    ielts_db::learning_observations_rebuild(&conn).unwrap();
    let m2_epoch = marker(&conn, "learning_observation_v1").0;
    assert_ne!(m2_epoch, built_from);
    assert_eq!(marker(&conn, "learner_model_v1").0, built_from);
    // The next read must not treat the old M4 as current.
    state(&conn);
    assert_eq!(marker(&conn, "learner_model_v1").0, m2_epoch);
}
