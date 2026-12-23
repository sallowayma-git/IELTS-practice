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
    assert!(work.running("suite", Job::Load));
    assert!(work.claim("suite", Job::Load).is_none());
    let submit = work.claim("suite", Job::Submit).unwrap();
    assert!(work.claim("suite", Job::Submit).is_none());
    assert!(work.claim("another-suite", Job::Load).is_some());
    drop(load);
    assert!(!work.running("suite", Job::Load));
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
                    "answerKey":{"q1":"wood"}, "reviewExplanations": [], "studyMaterial":{"analysis":"wood"},
                    "questionGroups":[{"bodyHtml":"<input name=q1 data-answer=wood>"}]
                }),
            }),
        }],
    };
    let wire = suite_wire(suite.clone(), "revision".into());
    let slot = &wire["slots"][0];
    assert_eq!(wire["updatedAt"], "revision");
    assert_eq!(slot["fingerprint"], "fingerprint");
    assert_eq!(slot["part"], "P1");
    assert_eq!(slot["status"], "ready");
    assert!(slot["review"].is_null());
    assert!(slot.get("submissionId").is_none());
    assert!(slot["payload"].get("answerKey").is_none());
    assert!(slot["payload"].get("reviewExplanations").is_none());
    assert!(slot["payload"].get("studyMaterial").is_none());
    assert_eq!(
        slot["payload"]["questionGroups"][0]["bodyHtml"],
        "<input name=q1>"
    );

    let mut mixed = suite.clone();
    let mut next = mixed.parts[0].clone();
    next.selection.part = 2;
    next.snapshot.as_mut().unwrap().payload["questionOrder"] = json!(["q1"]);
    mixed.parts.push(next);
    mixed.parts[0].snapshot.as_mut().unwrap().payload = json!({
        "questionOrder":["Q1","q2"], "questionDisplayMap":{"Q1":"1","q2":"2"},
        "answerKey":{"q1":["wood","timber"],"q2":["A","C","D"]},
        "questionGroups":[{"kind":"multi_choice","questionIds":["q2"]}]
    });
    let numbered = suite_wire(mixed, "revision".into());
    assert_eq!(numbered["slots"][0]["displayMap"], json!({"Q1":"1","q2":"2–4"}));
    assert_eq!(numbered["slots"][1]["displayMap"]["q1"], "5");
    assert!(numbered["slots"][0]["payload"].get("answerKey").is_none());

    suite.parts[0].result = Some(RemoteSuiteResult {
        receipt_id: None,
        correct_count: 1,
        total_count: 1,
        review: json!({"answerKey":{"q1":"wood"}}),
    });
    let wire = suite_wire(suite, "revision".into());
    assert_eq!(wire["slots"][0]["status"], "completed");
    assert_eq!(wire["slots"][0]["review"]["answerKey"]["q1"], "wood");
}

#[test]
fn only_the_first_missing_passage_reports_the_interruption() {
    let mut suite = RemoteSuite {
        summary: RemoteSuiteSummary {
            id: "suite".into(), created_at: String::new(), completed_at: None,
            status: "active".into(), correct_count: None, total_count: None, titles: vec![],
        },
        parts: (1..=3).map(|part| RemoteSuitePart {
            selection: RemoteSuiteSelection {
                part, provider: RemoteSuiteProvider::Jiufen,
                unit_id: format!("unit-{part}"), title: format!("Title {part}"),
            },
            submission_id: format!("submit-{part}"),
            answers: json!({}), duration_ms: 0, submitting: false, result: None,
            load_error: (part == 2).then(|| "timeout".into()),
            snapshot: (part == 1).then(|| RemoteSuiteSnapshot {
                asset_id: "asset".into(), fingerprint: "first".into(), asset: None, payload: json!({}),
            }),
        }).collect(),
    };
    let wire = suite_wire(suite.clone(), "revision".into());
    assert_eq!(wire["slots"][0]["status"], "ready");
    assert_eq!(wire["slots"][1]["status"], "failed");
    assert_eq!(wire["slots"][2]["status"], "waiting");
    suite.parts[1].load_error = None;
    assert_eq!(suite_wire(suite.clone(), "revision".into())["slots"][1]["status"], "interrupted");
}
