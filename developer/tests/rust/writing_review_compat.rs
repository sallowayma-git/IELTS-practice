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
    assert_eq!(feedback["overall"], "具体回应了题目");
    assert_eq!(
        feedback["sentences"],
        json!([{"sentence": "Some people", "correction": "Some employees",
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
