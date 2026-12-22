//! Multiple choice in listening papers the learner wrote: create, publish, submit.

use std::fs;

use rusqlite::Connection;
use serde_json::{json, Value};
use tempfile::TempDir;

use ielts_db::authoring::{apply, Action};
use ielts_db::{
    migrate, open_connection, submit_listening_attempt, DbOpenOptions, ListeningSubmitCommand,
    ListeningSubmitResult,
};
use ielts_domain::authored::AuthoredPaper;

/// q1-q2: A and C. q3-q4: B and D. q5-q7: A, C and E.
fn paper(file: &str) -> AuthoredPaper {
    let options: Vec<Value> = ["A", "B", "C", "D", "E"]
        .iter()
        .map(|label| json!({"label": label, "text": format!("option {label}")}))
        .collect();
    let group = |id: &str, points: u32, answer: &[&str]| {
        json!({"id": id, "section": 1, "taskType": "multiple_choice", "options": options,
            "questions": [{"id": format!("{id}-q"), "prompt": "Choose", "points": points,
                "answer": answer}]})
    };
    serde_json::from_value(json!({
        "schemaVersion": 1,
        "activity": "listening",
        "title": "My recording",
        "audio": {"file": file, "name": "talk.mp3"},
        "groups": [
            group("first", 2, &["C", "A"]),
            group("second", 2, &["B", "D"]),
            group("third", 3, &["E", "A", "C"]),
        ]
    }))
    .unwrap()
}

fn published() -> (TempDir, Connection, String) {
    let temp = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(temp.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    let dir = temp.path().join("authored");
    let file = format!("{}.mp3", "a".repeat(64));
    fs::create_dir_all(dir.join("audio")).unwrap();
    fs::write(dir.join("audio").join(&file), b"dummy").unwrap();

    let created = apply(&conn, &dir, Action::Create { paper: Box::new(paper(&file)) }).unwrap();
    let publish = Action::Publish {
        id: created["id"].as_str().unwrap().to_owned(),
        revision: created["revision"].as_i64().unwrap(),
    };
    let view = apply(&conn, &dir, publish).unwrap();
    let asset_id = view["latestAssetId"].as_str().unwrap().to_owned();
    (temp, conn, asset_id)
}

/// The listening page sends one letter per question id, "" for an unused slot.
fn submit(answers: Value) -> ListeningSubmitResult {
    let (_temp, conn, asset_id) = published();
    submit_listening_attempt(
        &conn,
        &ListeningSubmitCommand {
            attempt_id: "authored-attempt".into(),
            asset_id,
            asset_revision: None,
            asset_fingerprint: None,
            answers,
            marked_questions: vec![],
            question_timeline: vec![],
            duration_ms: None,
            title_snapshot: None,
            idempotency_key: "authored-submit".into(),
        },
    )
    .unwrap()
}

/// Verdicts for q1..q7, in order.
fn verdicts(result: &ListeningSubmitResult) -> Vec<bool> {
    (1..=7)
        .map(|n| {
            let id = format!("q{n}");
            let answer = result.attempt.answers.iter().find(|a| a.question_id == id).unwrap();
            answer.is_correct == Some(true)
        })
        .collect()
}

fn assert_scored(answers: Value, expected: [u8; 7]) {
    let result = submit(answers.clone());
    let expected: Vec<bool> = expected.iter().map(|mark| *mark == 1).collect();
    let correct = expected.iter().filter(|mark| **mark).count() as f64;
    assert_eq!(verdicts(&result), expected, "{answers}");
    assert_eq!(result.correct_count, correct, "{answers}");
    assert_eq!(result.question_count, 7, "{answers}");
}

#[test]
fn ticked_letters_score_in_either_order() {
    assert_scored(json!({"q1": "A", "q2": "C"}), [1, 1, 0, 0, 0, 0, 0]);
    assert_scored(json!({"q1": "C", "q2": "A"}), [1, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn each_correct_letter_marks_its_own_question() {
    assert_scored(json!({"q1": "A", "q2": "B"}), [1, 0, 0, 0, 0, 0, 0]);
    assert_scored(json!({"q1": "B", "q2": "C"}), [0, 1, 0, 0, 0, 0, 0]);
    // The page sorts ticks, so a lone "C" arrives in the first slot.
    assert_scored(json!({"q1": "C", "q2": ""}), [0, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn the_same_letter_twice_counts_once() {
    assert_scored(json!({"q1": "A", "q2": "A"}), [1, 0, 0, 0, 0, 0, 0]);
    assert_scored(json!({"q1": "C", "q2": "C"}), [0, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn nothing_chosen_scores_nothing() {
    assert_scored(json!({}), [0; 7]);
    assert_scored(json!({"q1": "", "q2": ""}), [0; 7]);
}

#[test]
fn a_group_never_borrows_another_groups_letters() {
    assert_scored(json!({"q1": "B", "q2": "D", "q3": "A", "q4": "C"}), [0; 7]);
    assert_scored(json!({"q3": "D", "q4": "B"}), [0, 0, 1, 1, 0, 0, 0]);
}

#[test]
fn choose_three_scores_per_letter_in_any_order() {
    assert_scored(json!({"q5": "E", "q6": "C", "q7": "A"}), [0, 0, 0, 0, 1, 1, 1]);
    assert_scored(json!({"q5": "B", "q6": "C", "q7": "E"}), [0, 0, 0, 0, 0, 1, 1]);
}
