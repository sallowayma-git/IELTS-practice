use ielts_db::PreparedEvaluation;
use ielts_domain::domain::WritingTaskType;
use ielts_domain::dto::{
    AnnotationPolarity, CriterionAdvice, IssueSeverity, ParagraphFeedback, WritingAnnotation,
    WritingFeedbackV4, WritingIssueKind,
};
use serde::Deserialize;
use serde_json::Value;

use crate::writing_anchor;

/// Model output before the host locates, filters and numbers annotations.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct ReviewDraft {
    strengths: Option<String>,
    priority: Option<String>,
    plan: Vec<String>,
    practice: Option<String>,
    criteria: CriterionAdvice,
    paragraphs: Vec<ParagraphFeedback>,
    annotations: Vec<Value>,
}

impl ReviewDraft {
    pub(super) fn into_feedback(
        self,
        prepared: &PreparedEvaluation,
        limit: usize,
    ) -> WritingFeedbackV4 {
        WritingFeedbackV4 {
            strengths: self.strengths,
            priority: self.priority,
            plan: self.plan,
            practice: self.practice,
            criteria: self.criteria,
            paragraphs: self.paragraphs,
            annotations: finalize_annotations(self.annotations, prepared, limit),
            ..WritingFeedbackV4::default()
        }
    }
}

#[derive(Deserialize)]
struct AnnotationDraft {
    quote: String,
    #[serde(default)]
    occurrence: Option<usize>,
    polarity: AnnotationPolarity,
    kind: String,
    severity: Option<IssueSeverity>,
    fix: Option<String>,
    note: String,
}

fn finalize_annotations(
    drafts: Vec<Value>,
    prepared: &PreparedEvaluation,
    limit: usize,
) -> Vec<WritingAnnotation> {
    let essay: Vec<u16> = prepared.essay.encode_utf16().collect();
    let (mut issues, mut good): (Vec<_>, Vec<_>) = drafts
        .into_iter()
        .filter_map(|draft| serde_json::from_value::<AnnotationDraft>(draft).ok())
        .filter_map(|draft| anchor_annotation(draft, prepared, &essay))
        .partition(|annotation| annotation.polarity == AnnotationPolarity::Issue);

    issues.sort_by_key(|annotation| {
        (
            annotation.severity != Some(IssueSeverity::Error),
            annotation.end - annotation.start,
            annotation.start,
        )
    });
    let mut retained = Vec::new();
    for issue in issues {
        if !retained.iter().any(|other| overlaps(&issue, other)) {
            retained.push(issue);
        }
    }
    good.retain(|point| !retained.iter().any(|issue| overlaps(point, issue)));
    good.sort_by_key(|point| (point.start, point.end));

    // The first bound protects the absolute cap, the second protects the
    // ratio even when fewer issue annotations survived than requested.
    let good_count = good.len().min(limit * 3 / 10).min(retained.len() * 3 / 7);
    retained.truncate(limit - good_count);
    retained.extend(good.into_iter().take(good_count));
    retained.sort_by_key(|annotation| (annotation.start, annotation.end));
    for (index, annotation) in retained.iter_mut().enumerate() {
        annotation.id = index as u32 + 1;
    }
    retained
}

fn anchor_annotation(
    draft: AnnotationDraft,
    prepared: &PreparedEvaluation,
    essay_utf16: &[u16],
) -> Option<WritingAnnotation> {
    let (start, end) =
        writing_anchor::locate(&prepared.essay, &draft.quote, draft.occurrence.unwrap_or(1))?;
    let quote = String::from_utf16(&essay_utf16[start as usize..end as usize]).ok()?;
    let kind = serde_json::from_value::<WritingIssueKind>(Value::String(draft.kind))
        .unwrap_or(WritingIssueKind::Other);
    if kind == WritingIssueKind::DataAccuracy && prepared.chart_facts.is_none() {
        return None;
    }
    let kind = task_kind(kind, prepared.task_type);
    let is_issue = draft.polarity == AnnotationPolarity::Issue;
    let fix = draft.fix.filter(|fix| is_issue && !fix.trim().is_empty());
    if fix
        .as_deref()
        .is_some_and(|fix| writing_anchor::equivalent(&quote, fix))
    {
        return None;
    }
    Some(WritingAnnotation {
        id: 0,
        quote,
        start,
        end,
        polarity: draft.polarity,
        kind,
        severity: draft.severity.filter(|_| is_issue),
        fix,
        note: draft.note,
    })
}

fn task_kind(kind: WritingIssueKind, task_type: Option<WritingTaskType>) -> WritingIssueKind {
    use WritingIssueKind::*;

    match (task_type, kind) {
        (Some(WritingTaskType::Task1), PositionClarity | Development | Relevance)
        | (Some(WritingTaskType::Task2) | None, Overview | DataAccuracy) => Other,
        _ => kind,
    }
}

fn overlaps(left: &WritingAnnotation, right: &WritingAnnotation) -> bool {
    left.start < right.end && right.start < left.end
}
