use crate::dto::{
    AnnotationPolarity, ChunkOrigin, Criterion, IssueSeverity, LexicalSource, WritingEvaluationV4,
    WritingIssueKind,
};
use serde_json::json;

#[test]
fn issue_kinds_are_snake_case_and_have_one_criterion() {
    use WritingIssueKind::*;

    let cases = [
        (Article, "article", Some(Criterion::Grammar)),
        (
            SubjectVerbAgreement,
            "subject_verb_agreement",
            Some(Criterion::Grammar),
        ),
        (Tense, "tense", Some(Criterion::Grammar)),
        (Plural, "plural", Some(Criterion::Grammar)),
        (CommaSplice, "comma_splice", Some(Criterion::Grammar)),
        (WordForm, "word_form", Some(Criterion::Grammar)),
        (Punctuation, "punctuation", Some(Criterion::Grammar)),
        (
            SentenceStructure,
            "sentence_structure",
            Some(Criterion::Grammar),
        ),
        (Collocation, "collocation", Some(Criterion::Lexical)),
        (Spelling, "spelling", Some(Criterion::Lexical)),
        (Register, "register", Some(Criterion::Lexical)),
        (WordChoice, "word_choice", Some(Criterion::Lexical)),
        (Referencing, "referencing", Some(Criterion::Coherence)),
        (Linking, "linking", Some(Criterion::Coherence)),
        (TopicSentence, "topic_sentence", Some(Criterion::Coherence)),
        (Paragraphing, "paragraphing", Some(Criterion::Coherence)),
        (PositionClarity, "position_clarity", Some(Criterion::Task)),
        (Development, "development", Some(Criterion::Task)),
        (Relevance, "relevance", Some(Criterion::Task)),
        (Overview, "overview", Some(Criterion::Task)),
        (DataAccuracy, "data_accuracy", Some(Criterion::Task)),
        (Other, "other", None),
    ];
    for (kind, wire, criterion) in cases {
        assert_eq!(serde_json::to_value(kind).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<WritingIssueKind>(json!(wire)).unwrap(),
            kind
        );
        assert_eq!(kind.criterion(), criterion);
    }

    for (legacy, kind) in [
        ("grammar", SentenceStructure),
        ("word_choice", WordChoice),
        ("coherence", Linking),
        ("spelling", Spelling),
        ("sentence_structure", SentenceStructure),
    ] {
        assert_eq!(WritingIssueKind::from_legacy_kind(legacy), Some(kind));
    }
    assert_eq!(WritingIssueKind::from_legacy_kind("observation"), None);
    assert!(serde_json::from_value::<WritingIssueKind>(json!("grammar")).is_err());
}

#[test]
fn v5_round_trip_preserves_annotation_and_lexical_utf16_ranges() {
    let essay: Vec<_> = "中😀urban travel became common.".encode_utf16().collect();
    let value = json!({
        "schemaVersion": 5, "id": "modern", "status": "completed", "stage": "finalizing",
        "feedback": {
            "strengths": "概述清楚", "priority": "选择更准确的词", "plan": ["练习准确用词"],
            "practice": "练习十分钟",
            "criteria": {"task": [], "coherence": [], "lexical": ["核对搭配"], "grammar": []},
            "paragraphs": [{"paragraphIndex": 0, "summary": "介绍主题", "issues": []}],
            "annotations": [
                {"id": 1, "quote": "😀", "start": 1, "end": 3, "polarity": "good", "kind": "other", "note": "原文片段"},
                {"id": 2, "quote": "urban", "start": 3, "end": 8, "polarity": "issue", "kind": "word_choice", "severity": "better", "fix": "city", "note": "语境中可用更明确的词"}
            ]
        },
        "lexical": {
            "source": "ai",
            "synonyms": [{"term": "urban", "start": 3, "end": 8, "pos": "adj.", "gloss": "城市的", "alternatives": ["metropolitan"]}],
            "upgrades": [{"source": "urban", "start": 3, "end": 8, "target": "metropolitan", "sentence": "中😀urban travel became common.", "example": "Metropolitan travel became common.", "reason": "明确城市范围", "collocations": ["metropolitan area"]}],
            "topics": [{"key": "city_travel", "labelZh": "城市交通", "labelEn": "City travel", "chunks": [
                {"text": "urban", "gloss": "城市的", "example": "Urban travel became common.", "exampleZh": "城市出行变得普遍。", "used": [3, 8], "origin": "bank"},
                {"text": "public transport", "gloss": "公共交通", "example": "Public transport connects suburbs.", "exampleZh": "公共交通连接郊区。", "origin": "ai"}
            ]}]
        }
    });
    assert_eq!(WritingEvaluationV4::SCHEMA_VERSION, 5);
    let evaluation: WritingEvaluationV4 = serde_json::from_value(value.clone()).unwrap();
    let summary = crate::view::writing_result_from_evaluation("attempt", "Prompt", &evaluation);
    assert_eq!(summary.overall_feedback.as_deref(), Some("概述清楚"));
    assert_eq!(summary.sentence_count, 2);
    let annotations = &evaluation.feedback.as_ref().unwrap().annotations;
    assert_eq!(annotations[0].polarity, AnnotationPolarity::Good);
    assert_eq!(annotations[0].severity, None);
    assert_eq!(annotations[1].severity, Some(IssueSeverity::Better));
    for annotation in annotations {
        assert_eq!(
            String::from_utf16(&essay[annotation.start as usize..annotation.end as usize]).unwrap(),
            annotation.quote
        );
    }
    let lexical = evaluation.lexical.as_ref().unwrap();
    assert_eq!(lexical.source, LexicalSource::Ai);
    let synonym = &lexical.synonyms[0];
    assert_eq!(
        String::from_utf16(&essay[synonym.start as usize..synonym.end as usize]).unwrap(),
        synonym.term
    );
    assert_eq!((lexical.upgrades[0].start, lexical.upgrades[0].end), (3, 8));
    assert_eq!(lexical.topics[0].chunks[0].origin, ChunkOrigin::Bank);
    assert_eq!(lexical.topics[0].chunks[0].used, Some((3, 8)));
    assert_eq!(lexical.topics[0].chunks[1].used, None);
    assert_eq!(serde_json::to_value(evaluation).unwrap(), value);
    assert_eq!(
        serde_json::to_value(LexicalSource::BankOnly).unwrap(),
        "bank_only"
    );
}

#[test]
fn legacy_feedback_round_trips_without_adapting_old_fields() {
    let value = json!({
        "schemaVersion": 4, "id": "legacy", "status": "completed", "stage": "finalizing",
        "feedback": {
            "overall": "Clear overview",
            "plan": ["Compare both periods"],
            "paragraphs": [],
            "sentences": [{"sentence": "The rate rise.", "correction": "The rate rises.", "kind": "grammar"}],
            "rewrites": ["The rate rises in both periods."]
        }
    });
    let evaluation: WritingEvaluationV4 = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(evaluation.schema_version, 4);
    let summary = crate::view::writing_result_from_evaluation("attempt", "Prompt", &evaluation);
    assert_eq!(summary.overall_feedback.as_deref(), Some("Clear overview"));
    assert_eq!(summary.sentence_count, 1);
    assert!(evaluation.lexical.is_none());
    let feedback = evaluation.feedback.as_ref().unwrap();
    assert_eq!(feedback.strengths, None);
    assert!(feedback.annotations.is_empty());
    assert_eq!(feedback.sentences[0].kind.as_deref(), Some("grammar"));
    assert_eq!(serde_json::to_value(evaluation).unwrap(), value);
}
