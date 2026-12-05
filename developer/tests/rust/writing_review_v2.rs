use ielts_domain::dto::{AnnotationPolarity, IssueSeverity, WritingIssueKind};
use serde_json::{json, Value};

fn review_issue(quote: &str, kind: &str, severity: &str) -> Value {
    json!({
        "quote": quote, "kind": kind, "polarity": "issue", "severity": severity,
        "fix": format!("Revised {quote}"), "note": "解释"
    })
}

fn review_good(quote: &str) -> Value {
    json!({
        "quote": quote, "kind": "collocation", "polarity": "good", "note": "自然搭配",
        "fix": "Ignored for a good point", "severity": "error"
    })
}

fn scripted_review(annotations: Vec<Value>) -> ScriptedModel {
    let score = score_json(7.0, 7.0, 7.0, 7.0);
    let feedback = json!({
        "feedback": {
            "strengths": "优点", "priority": "重点", "plan": ["计划"],
            "practice": "练习", "criteria": {"grammar": ["校对时态"]},
            "paragraphs": [{"paragraphIndex": 0, "summary": "主题清楚"}],
            "annotations": annotations,
            "overall": "obsolete", "sentences": [{"sentence": "obsolete"}],
            "rewrites": ["obsolete"]
        }
    });
    ScriptedModel::new(vec![Ok(score.clone()), Ok(score), Ok(feedback.to_string())])
}

#[test]
fn review_keeps_punctuation_and_spacing_edits_and_rejects_exact_noops() {
    for (essay, model_quote, fix, expected_quote) in [
        (
            "😀 In conclusion the plan works.",
            "In conclusion",
            "In conclusion,",
            Some("In conclusion"),
        ),
        (
            "😀 In conclusion, the plan works.",
            "In conclusion,",
            "In conclusion",
            Some("In conclusion,"),
        ),
        (
            "😀 (A clear result followed.",
            "(A clear result",
            "A clear result",
            Some("(A clear result"),
        ),
        (
            "😀 A  clear result followed.",
            "A clear result",
            "A clear result",
            Some("A  clear result"),
        ),
        ("😀 The plan works.Next comes the review.", "works.", "works. ", Some("works.")),
        ("😀 In conclusion, the plan works.", "In conclusion,", "In conclusion,", None),
        ("😀 A clear result followed.", "A clear result", "A clear result", None),
    ] {
        let mut prepared = prepared_evaluation(None);
        prepared.essay = essay.into();
        let mut annotation = review_issue(model_quote, "punctuation", "error");
        annotation["fix"] = fix.into();
        let feedback = parse_review(&json!({"feedback": {"annotations": [annotation]}}).to_string())
            .unwrap()
            .into_feedback(&prepared, 8);
        if let Some(expected_quote) = expected_quote {
            let [item] = feedback.annotations.as_slice() else {
                panic!("expected an annotation for {model_quote:?} → {fix:?}");
            };
            let utf16: Vec<_> = essay.encode_utf16().collect();
            assert_eq!(item.quote, expected_quote);
            assert_eq!(item.fix.as_deref(), Some(fix));
            assert_eq!(
                String::from_utf16(&utf16[item.start as usize..item.end as usize]).unwrap(),
                expected_quote
            );
        } else {
            assert!(feedback.annotations.is_empty(), "exact no-op: {fix:?}");
        }
    }
}

#[test]
fn review_keeps_grounded_strengths_with_few_issues_and_caps_dense_feedback() {
    for (issues, goods, limit, expected_issues, expected_goods) in
        [(0, 3, 8, 0, 2), (2, 3, 8, 2, 2), (30, 10, 25, 18, 7)]
    {
        let mut prepared = prepared_evaluation(None);
        let mut annotations = Vec::new();
        for index in 0..issues {
            let quote = format!("Issue {index}.");
            prepared.essay.push_str(&format!(" {quote}"));
            annotations.push(review_issue(&quote, "tense", "error"));
        }
        for index in 0..goods {
            let quote = format!("Strength {index}.");
            prepared.essay.push_str(&format!(" {quote}"));
            annotations.push(review_good(&quote));
        }
        let feedback = parse_review(&json!({"feedback": {"annotations": annotations}}).to_string())
            .unwrap()
            .into_feedback(&prepared, limit);
        let good_count = feedback
            .annotations
            .iter()
            .filter(|annotation| annotation.polarity == AnnotationPolarity::Good)
            .count();
        assert_eq!(good_count, expected_goods, "issues={issues}, goods={goods}");
        assert_eq!(feedback.annotations.len() - good_count, expected_issues);
    }
}

#[tokio::test]
async fn review_v2_finalizes_task2_annotations_and_writes_only_modern_fields() {
    let mut prepared = prepared_evaluation(None);
    prepared.task_type = Some(WritingTaskType::Task2);
    prepared.essay = concat!(
        "😀 Bright bus station. One kind. Two kinds. Three roads. Four lanes. ",
        "Five turns. Six trains. Seven tracks. Eight routes. Data rose. Plain  phrase. ",
        "Good alpha. Good bravo. Good charlie. Good delta. "
    )
    .into();
    let mut noop = review_issue("Plain phrase", "word_choice", "error");
    noop["fix"] = "Plain  phrase".into();
    let model = scripted_review(vec![
        review_good("Good delta"),
        review_issue("Eight routes", "linking", "better"),
        review_issue("Bright bus station", "article", "error"),
        review_issue("bus station", "article", "better"),
        review_good("Bright bus"),
        review_issue("Bright bus", "article", "error"),
        review_issue("One kind", "overview", "error"),
        review_issue("Two kinds", "fictional_kind", "error"),
        review_issue("Three roads", "tense", "error"),
        review_issue("Four lanes", "tense", "error"),
        review_issue("Five turns", "tense", "error"),
        review_issue("Six trains", "tense", "better"),
        review_issue("Seven tracks", "tense", "better"),
        review_issue("Data rose", "data_accuracy", "error"),
        review_issue("Missing quote", "word_choice", "error"),
        noop,
        review_good("Good charlie"),
        review_good("Good bravo"),
        review_good("Good alpha"),
        json!({"quote": "One kind", "polarity": "invalid"}),
    ]);
    let output = evaluate_language_model(&model, &prepared, &|| false)
        .await
        .unwrap();
    let feedback = output.feedback.unwrap();
    assert_eq!(feedback.strengths.as_deref(), Some("优点"));
    assert_eq!(feedback.priority.as_deref(), Some("重点"));
    assert_eq!(feedback.plan, ["计划"]);
    assert_eq!(feedback.practice.as_deref(), Some("练习"));
    assert_eq!(feedback.criteria.grammar, ["校对时态"]);
    assert_eq!(feedback.paragraphs[0].summary.as_deref(), Some("主题清楚"));
    let json = serde_json::to_value(&feedback).unwrap();
    assert!(json.get("overall").is_none());
    assert!(json.get("sentences").is_none());
    assert!(json.get("rewrites").is_none());

    let items = feedback.annotations;
    assert_eq!(items.len(), 8);
    assert_eq!(
        items.iter().map(|a| a.id).collect::<Vec<_>>(),
        (1..=8).collect::<Vec<_>>()
    );
    assert!(items.windows(2).all(|pair| pair[0].end <= pair[1].start));
    let quotes = items.iter().map(|a| a.quote.as_str()).collect::<Vec<_>>();
    assert_eq!(
        quotes,
        [
            "Bright bus",
            "One kind",
            "Two kinds",
            "Three roads",
            "Four lanes",
            "Five turns",
            "Good alpha",
            "Good bravo"
        ]
    );
    assert_eq!((items[0].start, items[0].end), (3, 13));
    assert_eq!(items[1].kind, WritingIssueKind::Other);
    assert_eq!(items[2].kind, WritingIssueKind::Other);
    assert!(items[..6]
        .iter()
        .all(|a| a.severity == Some(IssueSeverity::Error)));
    assert!(items[6..]
        .iter()
        .all(|a| a.polarity == AnnotationPolarity::Good
            && a.severity.is_none()
            && a.fix.is_none()));
    let utf16: Vec<_> = prepared.essay.encode_utf16().collect();
    for item in items {
        assert_eq!(
            item.quote,
            String::from_utf16(&utf16[item.start as usize..item.end as usize]).unwrap()
        );
    }
}

#[tokio::test]
async fn task1_review_requires_chart_facts_for_accuracy_and_honors_occurrence() {
    for chart_facts in [None, Some("Rail use rose from 10% to 20%.".into())] {
        let mut prepared = prepared_evaluation(None);
        prepared.task_type = Some(WritingTaskType::Task1);
        prepared.chart_facts = chart_facts;
        prepared.essay =
            "Rail rose. Rail rose. Coach fell. Car usage grew. Bus stayed flat. Trend noted."
                .into();
        let mut data = review_issue("Rail rose", "data_accuracy", "error");
        data["occurrence"] = 2.into();
        let mut missing_occurrence = review_issue("Coach fell", "overview", "error");
        missing_occurrence["occurrence"] = 3.into();
        let model = scripted_review(vec![
            data,
            missing_occurrence,
            review_issue("Car usage grew", "position_clarity", "better"),
            review_issue("Bus stayed flat", "overview", "error"),
            review_good("Trend noted"),
        ]);
        let feedback = evaluate_language_model(&model, &prepared, &|| false)
            .await
            .unwrap()
            .feedback
            .unwrap();
        assert!(feedback.annotations.iter().all(|a| a.quote != "Coach fell"));
        if prepared.chart_facts.is_some() {
            let item = &feedback.annotations[0];
            assert_eq!(item.kind, WritingIssueKind::DataAccuracy);
            assert_eq!((item.start, item.end), (11, 20));
            assert_eq!(
                feedback.annotations.last().unwrap().polarity,
                AnnotationPolarity::Good
            );
        } else {
            assert_eq!(feedback.annotations.len(), 3);
            assert_eq!(feedback.annotations[0].kind, WritingIssueKind::Other);
            assert_eq!(feedback.annotations[1].kind, WritingIssueKind::Overview);
            assert_eq!(feedback.annotations[2].polarity, AnnotationPolarity::Good);
        }
    }
}

#[tokio::test]
async fn review_system_cache_is_stable_and_targets_and_paragraphs_are_user_facts() {
    let mut task_prompts = Vec::new();
    for (task, short_limit, long_limit) in [
        (WritingTaskType::Task1, 6, 18),
        (WritingTaskType::Task2, 8, 25),
    ] {
        let mut task_requests = Vec::new();
        for (words, limit) in [
            (0, short_limit),
            (
                120,
                if task == WritingTaskType::Task1 {
                    10
                } else {
                    12
                },
            ),
            (340, long_limit),
        ] {
            let mut prepared = prepared_evaluation(None);
            prepared.task_type = Some(task);
            prepared.essay = format!(
                "Paragraph one.\nA wrapped line.\n\nParagraph two. {}",
                "term ".repeat(words)
            );
            let model = scripted_review(Vec::new());
            evaluate_language_model(&model, &prepared, &|| false)
                .await
                .unwrap();
            let request = model.requests.lock().unwrap().last().unwrap().clone();
            let system = &request.messages[0].content;
            let user = &request.messages[1].content;
            assert!(system.contains("Give the number of annotations requested in the user message"));
            assert!(!system.contains("Annotation target:"));
            assert!(user.contains(&format!("Annotation target: {limit}")));
            assert!(user.contains("2 paragraphs."));
            assert!(user.contains("[P0] Paragraph one.\nA wrapped line.\n[P1] Paragraph two."));
            assert_eq!(user.matches("Paragraph one.").count(), 1);
            task_requests.push((system.clone(), request.cache_key));
        }
        assert!(task_requests.windows(2).all(|pair| pair[0] == pair[1]));
        task_prompts.push(task_requests.remove(0));
    }
    assert!(task_prompts[0].0.contains(REVIEW_TASK1_BLOCK));
    assert!(task_prompts[1].0.contains(REVIEW_TASK2_BLOCK));
    assert_ne!(task_prompts[0].1, task_prompts[1].1);
}

#[tokio::test]
async fn position_checks_cap_task2_and_send_final_evidence_to_review() {
    for (task_type, shift, expected_band, conclusion) in [
        (
            Some(WritingTaskType::Task2),
            "unclear",
            6.0,
            "结论使原有立场变得模糊。",
        ),
        (
            Some(WritingTaskType::Task2),
            "reversed",
            6.0,
            "结论改为支持相反的立场。",
        ),
        (Some(WritingTaskType::Task2), "none", 7.0, ""),
        (Some(WritingTaskType::Task1), "reversed", 7.0, ""),
        (None, "reversed", 6.0, "结论改为支持相反的立场。"),
    ] {
        let mut prepared = long_essay();
        prepared.task_type = task_type;
        let score = json!({
            "score": {"taskResponse": 7, "coherence": 7, "lexical": 7, "grammar": 7},
            "checks": {"positionShift": shift}
        })
        .to_string();
        let model = ScriptedModel::new(vec![Ok(score.clone()), Ok(score), Ok(review_json())]);
        let output = evaluate_language_model(&model, &prepared, &|| false)
            .await
            .unwrap();
        assert_eq!(criteria(&output.score), [expected_band, 7.0, 7.0, 7.0]);
        let diagnosis = output.diagnosis.unwrap();
        let requests = model.requests.lock().unwrap();
        let message = &requests.last().unwrap().messages[1].content;
        assert!(message.contains(&format!("Final bands: Task {expected_band:.1}")));
        if expected_band == 6.0 {
            assert_eq!(diagnosis.ceilings, [POSITION_UNCLEAR.reason]);
            let rationale = diagnosis.rationale.unwrap();
            assert!(rationale["task_achievement"]
                .as_str()
                .unwrap()
                .contains(conclusion));
            assert!(message.contains(&format!("Examiner rationale: {rationale}")));
        } else {
            assert!(diagnosis.ceilings.is_empty());
            assert!(!message.contains(POSITION_UNCLEAR.reason));
        }
    }
}
