//! What a model name means: which program answers, and what each one is called.
use crate::state::Agent;

/// Claude that decides and reviews, with DeepSeek for the cheap work once the week is short.
pub const ORCHESTRATOR: &str = "orchestrator";
pub const ORCHESTRATOR_OPUS: &str = "orchestrator-opus";
/// Session ids of Grok carry this prefix, so Claude never tries to resume one.
pub const GROK_PREFIX: &str = "grok:";

pub fn is_orchestrator(model: &str) -> bool {
    matches!(model, ORCHESTRATOR | ORCHESTRATOR_OPUS)
}

pub fn is_grok(model: &str) -> bool {
    model == "grok" || model.starts_with("grok:") || model.starts_with("grok-")
}

pub fn is_free(model: &str) -> bool {
    model == "free" || model.starts_with("free:")
}

fn deepseek_id(model: &str) -> String {
    model.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

pub fn is_deepseek(model: &str) -> bool {
    let id = deepseek_id(model);
    matches!(id.as_str(), "deepclaude-pro" | "deepclaude-flash" | "deepseek") || id.starts_with("deepseek-")
}

/// The id kept on the tab: takes the spaced form (`deepclaude pro`) and DeepSeek's own names.
pub fn normalize(model: &str) -> String {
    match deepseek_id(model).as_str() {
        "deepclaude-pro" | "deepseek-v4-pro" => "deepclaude-pro".into(),
        "deepclaude-flash" | "deepseek" | "deepseek-flash" => "deepclaude-flash".into(),
        _ => model.trim().into(),
    }
}

/// A name a tab may run on, from the picker or typed.
pub fn is_known(model: &str) -> bool {
    let claude = matches!(model, "sonnet" | "opus" | "haiku") || model.starts_with("claude-");
    claude || is_orchestrator(model) || is_grok(model) || is_free(model) || is_deepseek(model)
}

/// Who answers in this session, when it is not Claude. DeepSeek runs inside Claude Code, so only the name the session
/// reported tells it apart (the free one reports `deepseek/…`).
pub fn agent_of(session_id: Option<&str>, reported: Option<&str>) -> Option<Agent> {
    if session_id.is_some_and(|id| id.starts_with(GROK_PREFIX)) || reported.is_some_and(is_grok) {
        return Some(Agent::Grok);
    }
    reported.is_some_and(|m| is_deepseek(m) || m.starts_with("deepseek/")).then_some(Agent::Deepseek)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(normalize("DeepClaude  Pro"), "deepclaude-pro");
        assert_eq!(normalize("deepseek"), "deepclaude-flash");
        assert_eq!(normalize("deepclaude"), "deepclaude");
        for known in ["orchestrator", "opus", "claude-x", "grok-4.7", "free:a/b", "deepseek-v4-pro"] {
            assert!(is_known(known), "{known}");
        }
        assert!(!is_known("copilot") && !is_known(""));
    }

    #[test]
    fn each_answer_is_signed_by_who_gave_it() {
        assert_eq!(agent_of(Some("s"), Some("claude-opus")), None);
        assert_eq!(agent_of(Some("s"), Some("deepseek-v4-flash")), Some(Agent::Deepseek));
        assert_eq!(agent_of(Some("s"), Some("deepseek/deepseek-v4-flash")), Some(Agent::Deepseek));
        assert_eq!(agent_of(Some("grok:1"), None), Some(Agent::Grok));
    }
}
