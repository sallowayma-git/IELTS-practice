use super::*;

#[test]
fn local_passages_keep_native_answer_scoring() {
    let payload = json!({"answerKey":{"q1":"True", "q2":"wood"}});
    let answers = json!({"Q1":"TRUE"}).as_object().unwrap().clone();
    let result = score_local(&payload, &answers);
    assert_eq!(score_field(&result, "correct"), Ok(1));
    assert_eq!(score_field(&result, "total"), Ok(2));
    assert_eq!(result["comparisons"][0]["isCorrect"], true);
    assert_eq!(result["comparisons"][1]["isCorrect"], false);
}

#[test]
fn loading_and_submitting_are_deduplicated_independently() {
    let work = OnlineSuiteWork::default();
    let load = work.claim("suite", Job::Load).unwrap();
    assert!(work.claim("suite", Job::Load).is_none());
    let submit = work.claim("suite", Job::Submit).unwrap();
    assert!(work.claim("suite", Job::Submit).is_none());
    assert!(work.claim("another-suite", Job::Load).is_some());
    drop(load);
    assert!(work.claim("suite", Job::Load).is_some());
    assert!(work.claim("suite", Job::Submit).is_none());
    drop(submit);
    assert!(work.claim("suite", Job::Submit).is_some());
}

#[test]
fn practice_wire_only_exposes_scoring_material_after_a_receipt_is_saved() {
    let mut suite = RemoteSuite {
        summary: RemoteSuiteSummary {
            id: "suite".into(),
            created_at: String::new(),
            completed_at: None,
            status: "active".into(),
            correct_count: None,
            total_count: None,
            titles: vec!["题目".into()],
        },
        parts: vec![RemoteSuitePart {
            selection: RemoteSuiteSelection {
                part: 1,
                provider: RemoteSuiteProvider::Local,
                unit_id: "local-asset".into(),
                title: "题目".into(),
            },
            submission_id: "private-to-host".into(),
            answers: json!({}),
            duration_ms: 0,
            load_error: None,
            submitting: false,
            result: None,
            snapshot: Some(RemoteSuiteSnapshot {
                asset_id: "local-asset".into(),
                fingerprint: "fingerprint".into(),
                asset: None,
                payload: json!({
                    "answerKey":{"q1":"wood"}, "reviewExplanations": [],
                    "questionGroups":[{"bodyHtml":"<input name=q1 data-answer=wood>"}]
                }),
            }),
        }],
    };
    let wire = suite_wire(suite.clone());
    let slot = &wire["slots"][0];
    assert_eq!(slot["part"], "P1");
    assert_eq!(slot["status"], "ready");
    assert!(slot["review"].is_null());
    assert!(slot.get("submissionId").is_none());
    assert!(slot["payload"].get("answerKey").is_none());
    assert!(slot["payload"].get("reviewExplanations").is_none());
    assert_eq!(
        slot["payload"]["questionGroups"][0]["bodyHtml"],
        "<input name=q1>"
    );

    suite.parts[0].result = Some(RemoteSuiteResult {
        receipt_id: None,
        correct_count: 1,
        total_count: 1,
        review: json!({"answerKey":{"q1":"wood"}}),
    });
    let wire = suite_wire(suite);
    assert_eq!(wire["slots"][0]["status"], "completed");
    assert_eq!(wire["slots"][0]["review"]["answerKey"]["q1"], "wood");
}
