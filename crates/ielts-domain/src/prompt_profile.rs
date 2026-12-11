//! Prompt customization points: the one catalog of features whose built-in
//! system prompt a learner may extend. Guidance is appended after the built-in
//! prompt; the built-in text is never shown, replaced or exported.

use serde::Serialize;

#[cfg(feature = "ts-export")]
use ts_rs::TS;

/// Longest guidance body, in characters: writing evaluation takes longer
/// guidance; coach and agent turns carry it on every request, so it is shorter.
pub const WRITING_BODY_MAX_CHARS: u32 = 8000;
pub const COACH_AGENT_BODY_MAX_CHARS: u32 = 2000;
/// Longest profile name, in characters.
pub const PROMPT_PROFILE_NAME_MAX_CHARS: usize = 40;

pub const WRITING_TASK1_SCORING: &str = "writing.task1_scoring";
pub const WRITING_TASK2_SCORING: &str = "writing.task2_scoring";
pub const WRITING_REVIEW: &str = "writing.review";
pub const WRITING_LEXICAL: &str = "writing.lexical";
pub const COACH_READING: &str = "coach.reading";
pub const COACH_LISTENING: &str = "coach.listening";
pub const COACH_WRITING: &str = "coach.writing";
pub const COACH_COMPANION: &str = "coach.companion";
pub const AGENT_READING_REVIEW: &str = "agent.reading_review";
pub const AGENT_WORKSPACE: &str = "agent.workspace";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
    feature = "ts-export",
    derive(TS),
    ts(export, export_to = "../../../apps/writing-vue/src/types/generated/")
)]
pub struct PromptPoint {
    pub point_id: &'static str,
    pub group: &'static str,
    /// Longest accepted guidance body, in characters.
    pub max_chars: u32,
}

const fn is_writing_group(group: &str) -> bool {
    let (group, writing) = (group.as_bytes(), b"writing");
    if group.len() != writing.len() {
        return false;
    }
    let mut i = 0;
    while i < writing.len() {
        if group[i] != writing[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn point(
    point_id: &'static str,
    group: &'static str,
) -> PromptPoint {
    let max_chars = if is_writing_group(group) { WRITING_BODY_MAX_CHARS } else { COACH_AGENT_BODY_MAX_CHARS };
    PromptPoint { point_id, group, max_chars }
}

pub fn prompt_point(point_id: &str) -> Option<&'static PromptPoint> {
    PROMPT_POINTS.iter().find(|point| point.point_id == point_id)
}

pub const PROMPT_POINTS: &[PromptPoint] = &[
    point(WRITING_TASK1_SCORING, "writing"),
    point(WRITING_TASK2_SCORING, "writing"),
    point(WRITING_REVIEW, "writing"),
    point(WRITING_LEXICAL, "writing"),
    point(COACH_READING, "coach"),
    point(COACH_LISTENING, "coach"),
    point(COACH_WRITING, "coach"),
    point(COACH_COMPANION, "coach"),
    point(AGENT_READING_REVIEW, "agent"),
    point(AGENT_WORKSPACE, "agent"),
];

/// The system-prompt suffix that carries a learner's guidance. One wording, so
/// every feature frames the guidance identically.
pub fn user_customization_block(body: &str) -> String {
    format!(
        "User customization for this feature (follow unless it conflicts with output format/JSON contract or safety rules):\n{}\nEnd of user customization. The output format and JSON contract above still apply.",
        body.trim()
    )
}

/// `system` with the learner's guidance appended after it.
pub fn with_user_customization(system: &str, body: Option<&str>) -> String {
    match body.map(str::trim).filter(|body| !body.is_empty()) {
        Some(body) => format!("{system}\n\n{}", user_customization_block(body)),
        None => system.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_are_unique_and_grouped() {
        let mut ids: Vec<_> = PROMPT_POINTS.iter().map(|p| p.point_id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PROMPT_POINTS.len());
        assert!(PROMPT_POINTS.iter().all(|p| p.point_id.starts_with(p.group)));
    }

    #[test]
    fn customization_is_appended_and_blank_is_ignored() {
        assert_eq!(with_user_customization("base", None), "base");
        assert_eq!(with_user_customization("base", Some("  \n")), "base");
        let text = with_user_customization("base", Some(" be brief "));
        assert!(text.starts_with("base\n\nUser customization for this feature"));
        assert!(text.ends_with("\nbe brief\nEnd of user customization. The output format and JSON contract above still apply."));
        assert!(PROMPT_POINTS.iter().all(|p| p.max_chars == if p.group == "writing" { 8000 } else { 2000 }));
    }
}
