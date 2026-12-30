//! The models of the picker, and DeepClaude: Claude that decides and reviews, with DeepSeek for the cheap work.
use crate::keys::Key;
use phx_domain::model::{ORCHESTRATOR, ORCHESTRATOR_OPUS};
use phx_domain::session::PlanLimits;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Group {
    Claude,
    Grok,
    DeepSeek,
    Free,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
    pub group: Group,
    pub detail: &'static str,
}

const fn choice(id: &'static str, label: &'static str, group: Group, detail: &'static str) -> Choice {
    Choice { id, label, group, detail }
}

/// Any other known name still works typed: `/model <name>`.
pub const CHOICES: [Choice; 10] = [
    choice(ORCHESTRATOR, "DeepClaude", Group::Claude, "Sonnet · DeepSeek helps from 70% of the week"),
    choice(ORCHESTRATOR_OPUS, "DeepClaude Opus", Group::Claude, "the same with Opus · for hard tasks"),
    choice("sonnet", "Sonnet", Group::Claude, "plain Claude, never routed to DeepSeek"),
    choice("opus", "Opus", Group::Claude, "the most capable · uses more of the plan"),
    choice("haiku", "Haiku", Group::Claude, "fast and light"),
    choice("grok", "Grok", Group::Grok, "Grok 4.7 through the grok CLI"),
    choice("grok:grok-4.7-build-fast", "Grok Fast", Group::Grok, "grok-4.7-build-fast · quicker, lighter"),
    choice("deepclaude-pro", "DeepSeek Pro", Group::DeepSeek, "V4 Pro inside Claude Code"),
    choice("deepclaude-flash", "DeepSeek Flash", Group::DeepSeek, "Flash inside Claude Code · cheap and fast"),
    choice("free", "DeepSeek free", Group::Free, "SandBase · key A, then key B"),
];

pub fn label(model: &str) -> &str {
    let known = CHOICES.iter().find(|c| c.id == model).map(|c| c.label);
    known.unwrap_or_else(|| model.trim_start_matches("claude-").trim_start_matches("free:"))
}

/// What `claude --model` gets.
pub fn claude_name(model: &str) -> &str {
    match model {
        ORCHESTRATOR => "sonnet",
        ORCHESTRATOR_OPUS => "opus",
        other => other,
    }
}

pub fn installed(program: &str) -> bool {
    #[cfg(unix)]
    let runs =
        |m: std::fs::Metadata| m.is_file() && std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = |m: std::fs::Metadata| m.is_file();
    let file = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(phx_base::shell::path()).any(|dir| dir.join(&file).metadata().is_ok_and(runs))
}

/// Why it cannot be used now; `None`: it can.
pub fn unavailable(group: Group) -> Option<&'static str> {
    let keyed = |key: Key| match (installed("claude"), key.read()) {
        (false, _) => Some("needs claude installed"),
        (_, None) => Some("no key: ⏎ asks for it"),
        _ => None,
    };
    match group {
        Group::Claude => (!installed("claude")).then_some("claude not installed"),
        Group::Grok => (!installed("grok")).then_some("grok not installed"),
        Group::DeepSeek => keyed(Key::Deepseek),
        Group::Free => keyed(Key::Sandbase),
    }
}

/// Share of the week from which DeepClaude hands work to DeepSeek, so that the rest of the week lasts longer.
pub const ECONOMY_AT: f64 = 0.7;

pub fn economy(limits: Option<&PlanLimits>, now_ms: i64) -> bool {
    let live = limits.filter(|l| l.week_resets.is_none_or(|at| at * 1000 > now_ms));
    live.and_then(|l| l.week).is_some_and(|week| week >= ECONOMY_AT)
}

pub const ORCHESTRATOR_PROMPT: &str = include_str!("../prompts/orchestrator.md");

/// Added in a work project, where handing over code is denied.
pub const WORK_PROMPT: &str = "This is a work project: its code must not leave the machine unmasked, so delegate_code is turned off here (the user marked it with /work). Do code work yourself. summarize_document and extract still work: they mask secrets and personal data before sending.";

#[cfg(test)]
mod tests {
    use super::*;
    use phx_domain::model;

    #[test]
    fn every_choice_is_a_known_model() {
        assert!(CHOICES.iter().all(|c| model::is_known(c.id)));
        assert_eq!(
            (claude_name(ORCHESTRATOR), claude_name(ORCHESTRATOR_OPUS), claude_name("haiku")),
            ("sonnet", "opus", "haiku")
        );
        assert_eq!((label("grok"), label("claude-opus-5")), ("Grok", "opus-5"));
    }

    #[test]
    fn economy_starts_late_in_the_week_and_ends_with_it() {
        let l = |week, resets| PlanLimits { week: Some(week), week_resets: Some(resets), ..PlanLimits::default() };
        assert!(economy(Some(&l(0.7, 100)), 99_000));
        assert!(!economy(Some(&l(0.7, 100)), 101_000) && !economy(Some(&l(0.6, 100)), 0) && !economy(None, 0));
    }
}
