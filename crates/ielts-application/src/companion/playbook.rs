//! Step-by-step teaching guides Nina opens on demand. The prompt carries only
//! the index (name and when to use); the body costs tokens only in the turn
//! that opens it.

pub struct Playbook {
    pub name: &'static str,
    /// When to open it, in the learner's terms.
    pub when: &'static str,
    pub body: &'static str,
}

pub const PLAYBOOKS: &[Playbook] = &[Playbook {
    name: "onboarding_kickoff",
    when: "刚入门、不知从哪开始、问软件怎么用、需要帮助确定目标或整体计划时",
    body: include_str!("playbooks/onboarding_kickoff.md"),
}];

pub fn find_playbook(name: &str) -> Option<&'static Playbook> {
    PLAYBOOKS.iter().find(|playbook| playbook.name == name)
}

/// The fixed block in the system prompt that tells Nina which playbooks exist.
pub(super) fn index() -> String {
    let entries: Vec<_> = PLAYBOOKS
        .iter()
        .map(|playbook| format!("{}——{}", playbook.name, playbook.when))
        .collect();
    format!(
        "带练手册（需要时用 open_playbook 打开，遵守上文规则带练）：{}。",
        entries.join("；")
    )
}
