//! Embedded QiCut system prompt and task skills shared by the CLI and MCP resources.

pub const QICUT_SYSTEM_PROMPT: &str = include_str!("../../../QiCut-SYSTEM-PROMPT.md");
pub const QICUT_SKILL_INDEX: &str = include_str!("../../../QiCut-Skills/QiCut-Skills-Index.md");

pub const QICUT_SKILLS: &[(&str, &str)] = &[
    (
        "editing",
        include_str!("../../../QiCut-Skills/QiCut-Editing-Skill.md"),
    ),
    (
        "animation",
        include_str!("../../../QiCut-Skills/QiCut-Animation-Skill.md"),
    ),
    (
        "review",
        include_str!("../../../QiCut-Skills/QiCut-Review-Skill.md"),
    ),
    (
        "media-render",
        include_str!("../../../QiCut-Skills/QiCut-Media-Render-Skill.md"),
    ),
    (
        "color",
        include_str!("../../../QiCut-Skills/QiCut-Color-Skill.md"),
    ),
];

pub fn qicut_skill(name: &str) -> Option<&'static str> {
    QICUT_SKILLS
        .iter()
        .find_map(|(skill_name, content)| (*skill_name == name).then_some(*content))
}
