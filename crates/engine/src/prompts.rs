//! What phx adds to the system prompt of Claude Code.
use crate::settings::Settings;
use phx_domain::memory::Memory;
use phx_domain::state::{Mode, Tab};
use phx_domain::tickets::TICKETS_PROMPT;
use phx_domain::{agents::Agent, flows, model, rules, team, work};
use phx_models::{choices, deepseek, free};
use phx_pages::{architecture, library};

const CONCISE: &str = include_str!("../prompts/concise.md");
const DELIVERY: &str = include_str!("../prompts/delivery.md");
const UI: &str = include_str!("../prompts/ui.md");
/// Only the window plays a video.
const VIDEO: &str = include_str!("../prompts/video.md");

pub struct Scene<'a> {
    pub tab: &'a Tab,
    pub settings: &'a Settings,
    pub agent: Option<&'a Agent>,
    /// DeepSeek's helpers are on.
    pub orchestrated: bool,
    pub window: bool,
}

impl Scene<'_> {
    /// A work project's memory may describe its code, which DeepSeek and the free model must not get.
    pub fn memory(&self) -> bool {
        self.tab.mode == Mode::Agent && !self.private()
    }

    fn private(&self) -> bool {
        let model = self.tab.model_name();
        (model::is_deepseek(model) || model::is_free(model)) && work::is_work(&self.tab.cwd)
    }

    /// The same for every model.
    fn rules(&self) -> Option<String> {
        rules::prompt(&self.tab.cwd, self.private(), self.memory())
    }

    /// The same for every model: how its work is checked at the end.
    fn delivery(&self) -> Option<String> {
        (self.settings.delivery && self.tab.mode == Mode::Agent).then(|| DELIVERY.trim_end().into())
    }

    fn remembered(&self) -> Option<String> {
        self.memory().then(|| Memory::of(&self.tab.cwd).prompt())
    }

    pub fn claude(&self) -> String {
        let (tab, model) = (self.tab, self.tab.model_name());
        let free = model::is_free(model);
        // Claude Code's own prompt says the model is Claude; here that is not true.
        let name = if free {
            Some(format!("{} (through SandBase)", free::api_name(model)))
        } else {
            model::is_deepseek(model).then(|| format!("DeepSeek {}", deepseek::api_name(model)))
        };
        let who = name.map(|name| {
            format!("The model answering here is {name}, not Claude. Claude Code is only the program you run in: never introduce yourself as Claude or Claude Code. If you say who you are, or are asked, name this model.")
        });
        let on = |yes: bool, text: &str| yes.then(|| text.trim_end().to_string());
        join([
            Some(
                self.agent.map_or_else(|| CONCISE.trim_end().into(), |a| format!("{}\n\n{}", UI.trim_end(), a.prompt)),
            ),
            self.delivery(),
            on(self.settings.tickets, TICKETS_PROMPT),
            self.rules(),
            self.remembered(),
            who,
            on(free, "Subagents are off on this model: do not call Agent or Task. Do the work in this session."),
            on(self.orchestrated, choices::ORCHESTRATOR_PROMPT),
            (tab.mode == Mode::Agent && !free)
                .then(|| team::team_prompt(&team::load(), model::is_deepseek(tab.model_name())))
                .flatten(),
            on(self.orchestrated && work::is_work(&tab.cwd), choices::WORK_PROMPT),
            on(library::mcp_server().is_some(), &format!("{}\n{}", library::PROMPT, library::LOAD)),
            on(self.window, VIDEO),
            architecture::prompt(&tab.cwd),
            Some(flows::prompt(&flows::load(&tab.cwd))),
        ])
    }

    pub fn grok(&self) -> String {
        join([
            self.agent.map(|a| a.prompt.clone()),
            self.delivery(),
            self.rules(),
            self.remembered(),
            self.window.then(|| VIDEO.trim_end().into()),
            library::mcp_server().is_some().then(|| library::PROMPT.into()),
            architecture::prompt(&self.tab.cwd),
        ])
    }
}

fn join(parts: impl IntoIterator<Item = Option<String>>) -> String {
    parts.into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}
