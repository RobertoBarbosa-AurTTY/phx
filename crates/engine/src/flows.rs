//! Flows: what runs when a ticket changes, or by hand. A card asks first, unless the user started a flow of their own; then
//! `$` steps run here, and the others go to the model, one turn at a time. What fails goes to the model to be fixed, and the flow can go on from there.
use crate::Engine;
use phx_base::{shell, text};
use phx_domain::flows::{self, Flow, Trigger};
use phx_domain::state::{Block, FlowBlock, FlowState, FlowStep, Queued, StepStatus, next_id};
use phx_domain::tickets::{self, Status};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const STEP_LIMIT: Duration = Duration::from_secs(600);

/// Who waits for the turn of a tab to end.
pub(crate) enum Waiter {
    /// Steps `from..to` of a flow.
    Flow { id: String, from: usize, to: usize },
    /// The model was asked how to test the project.
    Tests,
}

#[derive(Default)]
pub(crate) struct Running {
    /// Cards that wait for the turn to end, by tab.
    waiting: HashMap<String, Vec<FlowBlock>>,
    pub waiters: HashMap<String, Waiter>,
    /// Tabs with one running: what happens there fires no other, or a flow could fire itself.
    tabs: HashSet<String>,
}

fn card(flow: &Flow, reason: String, ticket: Option<(u32, String)>) -> FlowBlock {
    let step =
        |s: &flows::Step| FlowStep { text: s.text.clone(), shell: s.shell, status: StepStatus::Pending, output: None };
    FlowBlock {
        id: next_id("b"),
        name: flow.name.clone(),
        reason: if flow.project { format!("{reason} · from the files of this project") } else { reason },
        ticket,
        state: FlowState::Ask,
        steps: flow.steps.iter().map(step).collect(),
    }
}

impl Engine {
    pub(crate) fn forget_flows(&mut self, tab: &str) {
        self.running_flows.waiting.remove(tab);
        self.running_flows.waiters.remove(tab);
        self.running_flows.tabs.remove(tab);
    }

    /// What the tickets server answered: `ticket #3 opened`, `ticket #3 → done`.
    pub(crate) fn ticket_event(&mut self, i: usize, answer: &str) {
        let Some((number, what)) = answer.strip_prefix("ticket #").and_then(|rest| rest.split_once(' ')) else {
            return;
        };
        let Ok(id) = number.parse::<u32>() else { return };
        let status = match what {
            w if w.starts_with("opened") => Status::Open,
            w if w.starts_with("→ done") => Status::Done,
            w if w.starts_with("→ cancelled") => Status::Cancelled,
            _ => return,
        };
        let title = tickets::list(&tickets::folder(), None).into_iter().find(|t| t.id == id).map(|t| t.title);
        self.raise_flows(i, status, (id, title.unwrap_or_default()));
    }

    /// Asks about every flow of this change of a ticket.
    pub(crate) fn raise_flows(&mut self, i: usize, status: Status, ticket: (u32, String)) {
        let tab = &self.tabs[i];
        if self.running_flows.tabs.contains(&tab.id) {
            return;
        }
        let (trigger, what) = match status {
            Status::Open => (Trigger::TicketOpened, "opened"),
            Status::Done => (Trigger::TicketDone, "done"),
            Status::Cancelled => (Trigger::TicketCancelled, "cancelled"),
        };
        let all = flows::load(&tab.cwd);
        let mine = all.iter().filter(|f| f.trigger == trigger && f.runnable());
        let cards: Vec<FlowBlock> =
            mine.map(|f| card(f, format!("ticket #{} {what}", ticket.0), Some(ticket.clone()))).collect();
        if !cards.is_empty() {
            self.running_flows.waiting.entry(tab.id.clone()).or_default().extend(cards);
        }
        if !self.tabs[i].busy {
            self.show_cards(i);
        }
    }

    pub(crate) fn show_cards(&mut self, i: usize) {
        let Some(cards) = self.running_flows.waiting.remove(&self.tabs[i].id) else { return };
        let names: Vec<&str> = cards.iter().map(|c| c.name.as_str()).collect();
        shell::notify(&format!("phx · {}", self.tabs[i].name), &format!("Flow waiting: {}", names.join(", ")), false);
        for card in cards {
            self.tabs[i].push(Block::Flow(card));
        }
    }

    /// The turn of a tab is over: whoever waited for it goes on.
    pub(crate) fn turn_ended(&mut self, i: usize, ok: bool) {
        match self.running_flows.waiters.remove(&self.tabs[i].id) {
            Some(Waiter::Flow { id, from, to }) => {
                let status = if ok { StepStatus::Ok } else { StepStatus::Fail };
                self.tabs[i].change_flow(&id, |f| f.steps[from..to].iter_mut().for_each(|s| s.status = status));
                if ok { self.next_step(i, &id) } else { self.end_flow(i, &id, FlowState::Failed) }
            }
            Some(Waiter::Tests) => self.tests_found(i, ok),
            None => {
                if !self.delivery_ended(i, ok) {
                    self.show_cards(i);
                }
            }
        }
    }

    fn flow(&self, i: usize, id: &str) -> Option<&FlowBlock> {
        self.tabs[i].blocks.iter().find_map(|b| match &**b {
            Block::Flow(f) if f.id == id => Some(f),
            _ => None,
        })
    }

    /// Runs a card from its first step not done.
    pub(crate) fn run_flow(&mut self, id: &str) {
        let i = self.active;
        if self.flow(i, id).is_none() {
            return;
        }
        if self.tab().busy {
            return self.info("wait for the answer to finish before running the flow");
        }
        if !self.running_flows.tabs.insert(self.tab().id.clone()) {
            return self.info("a flow is already running in this tab");
        }
        self.tab_mut().change_flow(id, |f| {
            f.state = FlowState::Running;
            for step in f.steps.iter_mut().filter(|s| s.status != StepStatus::Ok) {
                (step.status, step.output) = (StepStatus::Pending, None);
            }
        });
        self.next_step(i, id);
    }

    fn end_flow(&mut self, i: usize, id: &str, state: FlowState) {
        self.running_flows.tabs.remove(&self.tabs[i].id);
        self.tabs[i].change_flow(id, |f| f.state = state);
    }

    fn next_step(&mut self, i: usize, id: &str) {
        let Some(flow) = self.flow(i, id) else { return self.end_flow(i, id, FlowState::Failed) };
        let (name, steps) = (flow.name.clone(), flow.steps.clone());
        let ticket = flow.ticket.as_ref().map(|(n, title)| format!(" · ticket #{n} {title}").trim_end().to_string());
        let tag = format!("flow \"{name}\"{}", ticket.unwrap_or_default());
        let Some(from) = steps.iter().position(|s| s.status != StepStatus::Ok) else {
            self.end_flow(i, id, FlowState::Done);
            return self.tabs[i].notice(format!("flow \"{name}\" finished"), phx_domain::state::Tone::Info);
        };
        if steps[from].shell {
            self.tabs[i].change_flow(id, |f| f.steps[from].status = StepStatus::Running);
            return self.run_step(i, id.into(), from, steps[from].text.clone(), tag);
        }
        // Instructions in a row go together, as one turn.
        let to = from + steps[from..].iter().take_while(|s| !s.shell).count();
        self.tabs[i].change_flow(id, |f| f.steps[from..to].iter_mut().for_each(|s| s.status = StepStatus::Running));
        let list: Vec<String> = (from..to).map(|n| format!("{}. {}", n + 1, steps[n].text)).collect();
        let which = if to - from > 1 { format!("steps {}–{to}", from + 1) } else { format!("step {}", from + 1) };
        let text = format!(
            "[{tag} · {which} of {}]\n{}\nDo only that and answer in one line. If it is not possible, say why.",
            steps.len(),
            list.join("\n")
        );
        self.send_and_wait(i, text, Waiter::Flow { id: id.into(), from, to });
    }

    /// `false`: it did not go out, and nobody waits.
    pub(crate) fn send_and_wait(&mut self, i: usize, text: String, waiter: Waiter) {
        let tab = self.tabs[i].id.clone();
        self.running_flows.waiters.insert(tab, waiter);
        self.send(i, Queued { text, ..Default::default() }, None);
        // Refused for lack of a key: the message waits in the queue, but the flow does not.
        if self.tabs[i].held && !self.tabs[i].busy {
            self.tabs[i].queue_remove(0);
            self.turn_ended(i, false);
        }
    }

    fn run_step(&mut self, i: usize, id: String, at: usize, line: String, tag: String) {
        let (tab, cwd) = (self.tabs[i].id.clone(), self.tabs[i].cwd.clone());
        let command = line.clone();
        self.after(async move { shell::run(&command, &cwd, STEP_LIMIT).await }, move |e, out| {
            let Some(i) = e.at(&tab) else { return };
            let ok = out.code == 0;
            let end = text::tail(&out.text, 4000).to_string();
            e.tabs[i].change_flow(&id, |f| {
                f.steps[at].status = if ok { StepStatus::Ok } else { StepStatus::Fail };
                f.steps[at].output = Some(end.clone());
            });
            if ok {
                return e.next_step(i, &id);
            }
            e.end_flow(i, &id, FlowState::Failed);
            let end = text::tail(&end, 3000);
            let code = out.code;
            let text = format!("[{tag}] step `$ {line}` failed (exit code {code}). Fix the cause and do not run the next steps; I will run the flow again afterwards.\n```\n{end}\n```");
            e.send(i, Queued { text, ..Default::default() }, None);
        });
    }

    pub(crate) fn skip_flow(&mut self, id: &str) {
        self.tab_mut().change_flow(id, |f| {
            if f.state == FlowState::Running {
                return;
            }
            f.state = FlowState::Skipped;
            f.steps.iter_mut().filter(|s| s.status != StepStatus::Ok).for_each(|s| s.status = StepStatus::Skipped);
        });
    }

    /// By hand: one of the user starts right away. One that came with the project waits on its card, with its steps in sight:
    /// it may have the name of another, and nothing of the folder runs before the user saw it.
    pub(crate) fn run_flow_now(&mut self, flow: &Flow) {
        if !flow.runnable() {
            let why = if flow.trigger == Trigger::Always {
                ": it is an always-on rule, it goes in every agent's prompt"
            } else {
                ""
            };
            return self.info(format!("\"{}\" has no steps{why}", flow.name));
        }
        if self.tab().busy {
            return self.info("wait for the answer to finish before running the flow");
        }
        let card = card(flow, "manual".into(), None);
        let id = card.id.clone();
        self.tab_mut().push(Block::Flow(card));
        if !flow.project {
            self.run_flow(&id);
        }
    }
}
