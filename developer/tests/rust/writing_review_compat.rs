#[test]
fn coach_evidence_keeps_canonical_issue_notes_and_strengths() {
    let (_dir, conn, thread) = fixture();
    let mut value = evaluation_value("completed", true);
    value["schemaVersion"] = 5.into();
    value["feedback"] = json!({
        "strengths": "具体回应了题目",
        "annotations": [
            {"id": 1, "quote": "Some people", "start": 0, "end": 11, "polarity": "issue",
             "kind": "word_choice", "severity": "better", "fix": "Some employees", "note": "用词应具体"},
            {"id": 2, "quote": "remote work", "start": 23, "end": 34, "polarity": "good",
             "kind": "collocation", "note": "搭配准确"}
        ]
    });
    conn.execute(
        "UPDATE writing_evaluations SET result_json=?1 WHERE id='evaluation-1'",
        params![value.to_string()],
    )
    .unwrap();
    let resolved =
        resolve_coach_context(&conn, &thread.id, Some(&json!({"activity": "writing"}))).unwrap();
    let feedback = &resolved.evidence["result"]["feedback"];
    assert_eq!(feedback["strengths"], "具体回应了题目");
    assert_eq!(
        feedback["annotations"],
        json!([{"quote": "Some people", "fix": "Some employees",
                "kind": "word_choice", "note": "用词应具体"}])
    );
}

#[test]
fn deterministic_review_writes_modern_summary_only() {
    let provider = DeterministicProvider;
    let score = provider.score(ESSAY, None, None).unwrap();
    let feedback = provider.review(ESSAY, &score).unwrap();
    let wire = serde_json::to_value(feedback).unwrap();
    assert!(wire["strengths"]
        .as_str()
        .unwrap()
        .contains("Deterministic review"));
    for legacy in ["overall", "sentences", "rewrites"] {
        assert!(wire.get(legacy).is_none());
    }
}

#[test]
fn coach_caps_canonical_issues_with_errors_first_and_stable_order() {
    let (_dir, conn, thread) = fixture();
    let mut value = evaluation_value("completed", true);
    let annotation = |id, polarity, severity| {
        json!({"id": id, "quote": format!("note {id}"), "start": 0, "end": 1,
               "polarity": polarity, "kind": "word_choice", "severity": severity, "note": "Review note"})
    };
    let mut annotations = (1..=12)
        .map(|id| annotation(id, "issue", "better"))
        .collect::<Vec<_>>();
    annotations.push(annotation(13, "good", "better"));
    annotations.push(annotation(14, "issue", "error"));
    annotations.push(annotation(15, "issue", "error"));
    value["feedback"] = json!({"priority": "Improve precision", "annotations": annotations});
    conn.execute(
        "UPDATE writing_evaluations SET result_json=?1 WHERE id='evaluation-1'",
        params![value.to_string()],
    )
    .unwrap();
    let resolved =
        resolve_coach_context(&conn, &thread.id, Some(&json!({"activity": "writing"}))).unwrap();
    let feedback = &resolved.evidence["result"]["feedback"];
    assert_eq!(feedback["priority"], "Improve precision");
    assert!(feedback.get("sentences").is_none());
    let notes = feedback["annotations"].as_array().unwrap();
    let expected = [14, 15].into_iter().chain(1..=10)
        .map(|id| format!("note {id}")).collect::<Vec<_>>();
    assert_eq!(
        notes.iter().map(|note| note["quote"].as_str().unwrap()).collect::<Vec<_>>(),
        expected,
    );
}
