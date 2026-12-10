use super::*;
use serde_json::json;

fn answered(value: &Value) -> bool {
    !value.is_null() && value != ""
}

/// `given == ""` is a blank.
fn answer(id: &str, kind: &str, given: &str, correct: &str, changes: u64, ms: u64) -> Value {
    json!({"questionId": id, "questionKind": kind, "answer": if given.is_empty() { Value::Null } else { json!(given) },
        "correctAnswer": correct, "isCorrect": given == correct, "elapsedMs": ms, "changeCount": changes,
        "visitCount": 1, "marked": false})
}

fn display(count: u32, offset: u32) -> Value {
    (1..=count).map(|n| (format!("q{n}"), json!((n + offset).to_string()))).collect::<serde_json::Map<_, _>>().into()
}

fn tfng(id: &str, given: &str, correct: &str, changes: u64, ms: u64) -> Value {
    answer(id, "true_false_not_given", given, correct, changes, ms)
}

fn run(parts: &[(&Vec<Value>, &Value)]) -> SuiteReview {
    let parts: Vec<PartAnswers> = parts.iter().map(|(answers, display)| PartAnswers { answers, display }).collect();
    analyse(&parts, answered)
}

#[test]
fn the_confusion_matrix_counts_chosen_against_correct_and_leads_the_patterns() {
    let (d1, d2) = (display(3, 0), display(3, 3));
    let one = vec![tfng("q1", "FALSE", "NOT GIVEN", 0, 10_000), tfng("q2", "FALSE", "NOT GIVEN", 0, 10_000), tfng("q3", "TRUE", "TRUE", 0, 10_000)];
    let two = vec![tfng("q1", "FALSE", "NOT GIVEN", 0, 10_000), tfng("q2", "NO", "YES", 0, 10_000), tfng("q3", "TRUE", "TRUE", 0, 10_000)];
    let review = run(&[(&one, &d1), (&two, &d2)]);
    let kind = &review.signals["byKind"]["true_false_not_given"];
    assert_eq!(kind["confusions"]["FALSE→NOT GIVEN"], 3);
    assert_eq!(kind["confusions"]["NO→YES"], 1);
    assert_eq!((kind["correct"].as_u64(), kind["wrong"].as_u64()), (Some(2), Some(4)));
    let top = &review.signals["patterns"][0];
    assert_eq!((top["measure"].as_str(), top["detail"].as_str()), (Some("confusedAs"), Some("FALSE→NOT GIVEN")));
    assert_eq!(top["parts"], json!([1, 2]));
    assert_eq!(top["labels"], json!(["1", "2", "4"]));
}

#[test]
fn focus_takes_the_strongest_pattern_across_parts_first_and_names_the_part() {
    let (d1, d2) = (display(3, 0), display(3, 3));
    let one = vec![tfng("q1", "FALSE", "NOT GIVEN", 0, 10_000), tfng("q2", "FALSE", "NOT GIVEN", 0, 10_000)];
    let two = vec![tfng("q1", "FALSE", "NOT GIVEN", 0, 10_000)];
    let review = run(&[(&one, &d1), (&two, &d2)]);
    assert_eq!(review.focus.len(), 3);
    assert!(review.focus.iter().any(|f| f.part == 0) && review.focus.iter().any(|f| f.part == 1));
    assert_eq!(review.signals["focus"][0]["part"], 1);
    assert!(review.signals["focus"][0]["label"].is_string(), "a whole-suite label, not a raw id");
}

#[test]
fn answers_changed_and_still_wrong_are_counted_against_changed_and_right() {
    let d = display(4, 0);
    let part = vec![
        tfng("q1", "TRUE", "FALSE", 1, 10_000),
        tfng("q2", "TRUE", "FALSE", 2, 10_000),
        tfng("q3", "TRUE", "TRUE", 1, 10_000),
        tfng("q4", "TRUE", "TRUE", 0, 10_000),
    ];
    let review = run(&[(&part, &d)]);
    let kind = &review.signals["byKind"]["true_false_not_given"];
    assert_eq!((kind["wrongAfterChange"].as_u64(), kind["correctAfterChange"].as_u64()), (Some(2), Some(1)));
    assert!(review.signals["patterns"].as_array().unwrap().iter().any(|p| p["measure"] == "changedThenWrong" && p["count"] == 2));
}

#[test]
fn without_recorded_timing_no_behaviour_is_aggregated() {
    let d = display(2, 0);
    let part = vec![tfng("q1", "TRUE", "FALSE", 3, 0), tfng("q2", "TRUE", "FALSE", 3, 0)];
    let review = run(&[(&part, &d)]);
    assert_eq!(review.signals["behaviorRecorded"], false);
    assert_eq!(review.signals["byKind"]["true_false_not_given"]["wrongAfterChange"], 0);
}

#[test]
fn rushed_and_slow_wrong_answers_are_relative_to_the_learners_own_median() {
    let d = display(5, 0);
    let part = vec![
        tfng("q1", "TRUE", "FALSE", 0, 1_000),
        tfng("q2", "TRUE", "FALSE", 0, 60_000),
        tfng("q3", "TRUE", "TRUE", 0, 10_000),
        tfng("q4", "TRUE", "TRUE", 0, 10_000),
        tfng("q5", "TRUE", "TRUE", 0, 10_000),
    ];
    let kind = run(&[(&part, &d)]).signals["byKind"]["true_false_not_given"].clone();
    assert_eq!((kind["rushedWrong"].as_u64(), kind["slowWrong"].as_u64()), (Some(1), Some(1)));
}

#[test]
fn blanks_report_where_in_the_passage_they_sit() {
    let d = display(9, 0);
    let mut tail: Vec<Value> = (1..=7).map(|n| answer(&format!("q{n}"), "short", "x", "x", 0, 10_000)).collect();
    tail.extend([answer("q8", "short", "", "x", 0, 0), answer("q9", "short", "", "x", 0, 0)]);
    let mut scattered: Vec<Value> = (1..=9).map(|n| answer(&format!("q{n}"), "short", "x", "x", 0, 10_000)).collect();
    scattered[0] = answer("q1", "short", "", "x", 0, 0);
    scattered[4] = answer("q5", "short", "", "x", 0, 0);
    let review = run(&[(&tail, &d), (&scattered, &d)]);
    let blanks = review.signals["blanksByPart"].as_array().unwrap();
    assert_eq!((blanks[0]["part"].as_u64(), blanks[0]["inLastThird"].as_u64(), blanks[0]["clusteredAtEnd"].as_bool()), (Some(1), Some(2), Some(true)));
    assert_eq!((blanks[1]["blank"].as_u64(), blanks[1]["clusteredAtEnd"].as_bool()), (Some(2), Some(false)));
    assert!(review.focus.is_empty(), "blanks are never a wrong answer");
}

#[test]
fn with_no_pattern_the_focus_still_covers_other_wrong_answers() {
    let d = display(2, 0);
    let part = vec![answer("q1", "short", "a", "b", 0, 10_000), answer("q2", "matching", "a", "b", 0, 10_000)];
    let review = run(&[(&part, &d)]);
    assert!(review.signals["patterns"].as_array().unwrap().is_empty());
    assert_eq!(review.focus.len(), 2);
}

#[test]
fn the_suite_contract_asks_for_habits_with_tools_and_keeps_the_privacy_rules_of_the_single_review() {
    assert!(SUITE_CONTRACT.contains("recurring HABITS"));
    assert!(SUITE_CONTRACT.contains("at most 800 Chinese characters or 380 English words"));
    assert!(SUITE_CONTRACT.contains("You MUST fetch"));
    assert!(SUITE_CONTRACT.contains("never mention missing material"));
    assert!(SUITE_CONTRACT.contains("ONE prioritized training plan"));
    assert!(SUITE_CONTRACT.contains("10-second yes/no self-check"));
    assert!(SUITE_CONTRACT.contains("Output no confidence label"));
    assert!(SUITE_CONTRACT.contains("private inputs") && SUITE_CONTRACT.contains("Never quote a number"));
    assert!(SUITE_CONTRACT.contains(signal_privacy!()) && super::super::review::CONTRACT.contains(signal_privacy!()));
}
