//! What a front-end asks, a slash command or a button, turned into what the engine does.
use crate::overlay::{Back, Open, Purpose};
use crate::settings::{EFFORTS, Place};
use crate::wire::Ask;
use crate::{Engine, Refused, plan, saved_conversations};
use chrono::Local;
use phx_base::{format, jsonl, paths, shell};
use phx_domain::rules::{self, Scope};
use phx_domain::state::{Mode, Picture, Queued};
use phx_domain::{flows, model, notes, redact, work};
use phx_models::{deepseek, grok, keys::Key};
use phx_usage::trace;
use regex::Regex;
use std::sync::LazyLock;
use std::time::Duration;
use uuid::Uuid;

/// phx's own: they never reach the model.
pub(crate) const OWN: &[(&str, &str)] = &[
    ("new", "starts a new conversation"),
    ("spending", "usage and cost per day and model (e.g. /spending 30)"),
    ("trace", "latest calls: request, model, tokens, cost, time and result (e.g. /trace 50)"),
    ("learning", "is phx getting better? fixed tasks, models and books · /learning mark <what changed>"),
    ("work", "marks this project as work: its code does not go to DeepSeek (delegate_code off) · /work on|off"),
    (
        "filter",
        "turns the mask for secrets and personal data (LGPD) on/off; /filter terms: the names of your own to hide",
    ),
    ("logs", "logs panel: /logs <container> or /logs <command>"),
    (
        "test",
        "tests in watch mode with a score and a fix button; without a `test` task, the agent finds the safe tests · /test <command> · /test new",
    ),
    ("chat", "CHAT mode: conversation only, no tools"),
    ("agent", "AGENT mode: reads, edits and runs commands"),
    ("agents", "picks the agent (focus, analytical, tutor…) or edits its .md"),
    ("tickets", "demand tickets: open, finish, cancel · /tickets on|off"),
    ("economy", "prunes old tool outputs on the free model (no cache): /economy on|off"),
    (
        "delivery",
        "checks each work when the model says it is done, and sends back what is not finished: /delivery on|off",
    ),
    (
        "isolation",
        "where the commands that check a project run: apart from your files and without network (on), with network (net), or as any other (off) · /isolation on|net|off",
    ),
    ("autoapprove", "a reviewer (another model) judges what agents ask leave for, instead of you: /autoapprove on|off"),
    ("resume", "goes on with the agents of this conversation that were cut short · /resume drop forgets them"),
    ("flows", "rules and flows for every agent (e.g. when done → tests → commit → push)"),
    ("rules", "what you taught phx about how to work, for every model · /rules forget <number>"),
    ("notes", "notes: read, write and fix the text"),
    ("model", "switches this tab's model; each tab has its own (e.g. /model sonnet, /model free)"),
    ("deepclaude pro", "DeepClaude Pro in this tab (V4 Pro · pay-per-use API)"),
    ("deepclaude flash", "DeepClaude Flash in this tab (pay-per-use API)"),
    ("deepseek", "enter the DeepSeek API key in a popup (then: /deepclaude pro or /deepclaude flash)"),
    ("sandbase", "enter the SandBase key in a popup (then: /model free)"),
    ("secret", "enter a password/token in a popup, without going through the chat (e.g. /secret DB_PASSWORD)"),
    ("effort", "reasoning level: low (cheap), medium, high"),
    ("details", "shows/folds the processing steps"),
    ("theme", "switches the colour theme"),
    ("tab", "opens a tab in another folder"),
    ("close", "closes the current tab"),
    ("sidebar", "shows/hides the side panel"),
    ("balance", "DeepSeek: balance, conversation cost and peak hours"),
    ("library", "book reader: /library lists the books · /library ddia 42 opens a page"),
    ("nvim", "opens Neovim inside phx; :q comes back · /nvim file.ts puts the last answer beside it"),
    ("update", "installs the latest version of phx and starts it again"),
    ("help", "keyboard shortcuts"),
    ("quit", "closes phx"),
];

/// Those of Claude Code that work here, described.
pub(crate) const CLAUDE: &[(&str, &str)] = &[
    ("usage", "plan usage and limits, in a popup"),
    ("context", "how much of the context is in use"),
    ("compact", "summarizes the conversation to free context"),
    ("cost", "session cost and tokens"),
    ("init", "creates a CLAUDE.md for the project"),
    ("review", "reviews a pull request"),
    ("security-review", "security review of the changes"),
];

/// Only of the terminal's screen.
const TERMINAL: [&str; 4] = ["theme", "sidebar", "quit", "nvim"];
/// Claude Code lists these too, but they answer "not available" outside its own screen, or change only that screen.
const NOT_IN_CLAUDE: [&str; 7] =
    ["fast", "focus", "release-notes", "color", "heapdump", "auto-mode-setup", "workflow-launch-exec"];
/// The front-ends answer these by themselves.
const FRONT: [&str; 10] =
    ["update", "theme", "sidebar", "quit", "exit", "nvim", "help", "library", "books", "learning"];

const SHELL_LIMIT: Duration = Duration::from_secs(600);

impl Engine {
    fn rules(&mut self, arg: &str) {
        let known = rules::all();
        if let Some(number) = arg.strip_prefix("forget") {
            let chosen = number.trim().parse::<usize>().ok().and_then(|n| known.get(n.checked_sub(1)?));
            return match chosen.map(|r| (rules::forget(&r.id), &r.text)) {
                None => self.error("which one? /rules lists them with their numbers"),
                Some((Ok(_), text)) => self.info(format!("forgotten: {text}")),
                Some((Err(e), _)) => self.error(format!("could not forget it: {e}")),
            };
        }
        if known.is_empty() {
            return self
                .info("no rules yet: say how you want the work done (\"always…\", \"never…\") and phx learns it");
        }
        let of = |scope: &Scope| match scope {
            Scope::All => "all projects".to_string(),
            Scope::Language(name) => name.clone(),
            Scope::Project(folder) => paths::base_name(folder),
        };
        let lines: Vec<String> =
            known.iter().enumerate().map(|(i, r)| format!("{}. {} · {}", i + 1, r.text, of(&r.scope))).collect();
        self.info(lines.join("\n"));
    }

    /// Why a command does nothing in this tab. The menu leaves these out, and typing one says why.
    pub(crate) fn no_use(&self, name: &str) -> Option<String> {
        let model = self.tab().model_name();
        if self.place == Place::Window && TERMINAL.contains(&name) {
            return Some(format!("/{name} is only for the terminal"));
        }
        if name == "balance" && !model::is_deepseek(model) {
            return Some("/balance is only for a tab with a DeepSeek model".into());
        }
        if OWN.iter().any(|(own, _)| *own == name) || matches!(name, "clear" | "usage") {
            return None;
        }
        if NOT_IN_CLAUDE.contains(&name) || name.starts_with("__") {
            return Some(format!("/{name} does not work outside Claude Code's own screen"));
        }
        let of_claude = CLAUDE.iter().any(|(c, _)| *c == name) || self.commands.iter().any(|c| c == name);
        (model::is_grok(model) && of_claude).then(|| format!("/{name} is Claude Code's: this tab is on Grok"))
    }

    pub(crate) fn ask(&mut self, ask: Ask) -> Result<(), Refused> {
        if let Ask::Submit { tab, .. }
        | Ask::Resume { tab }
        | Ask::Interrupt { tab }
        | Ask::Permit { tab, .. }
        | Ask::Unqueue { tab, .. }
        | Ask::Rewrite { tab, .. } = &ask
            && *tab != self.tab().id
        {
            return Err("Another tab is open now. Try again.".into());
        }
        let i = self.active;
        match ask {
            Ask::Submit { text, images, reply_to, aside, edit_of, display, .. } => {
                let keep = |image| {
                    let picture = Picture { id: Uuid::new_v4().to_string(), image };
                    self.pictures.keep(picture.id.clone(), picture.image.clone());
                    picture
                };
                let images = images.into_iter().map(keep).collect();
                let reply = reply_to.and_then(|id| self.quoted(&id));
                self.submit(Queued { text, images, reply, aside, display, ..Default::default() }, edit_of)?;
            }
            Ask::Resume { .. } => self.tab_mut().hold(false),
            Ask::Interrupt { .. } => self.interrupt(i),
            Ask::StopAgent { id } => self.stop_agent(&id)?,
            Ask::ResumeAgents { ids } => self.resume_agents(&ids)?,
            Ask::DropAgents { ids } => self.drop_agents(&ids),
            Ask::Permit { request_id, choice, edited, answers, .. } => {
                self.permit(&request_id, choice, edited, answers)?;
            }
            Ask::Unqueue { index, .. } => {
                // The front-end does not see those already being removed.
                let mut shown = self.tab().queue.iter().enumerate().filter(|(_, q)| !q.dropped);
                if let Some((index, _)) = shown.nth(index) {
                    self.unqueue(i, index);
                }
            }
            Ask::Rewrite { id, n, text, .. } => self.rewrite(&id, n, &text)?,
            Ask::Action { id } => self.action(&id)?,
            Ask::Open { id } => self.open_any(&id)?,
            Ask::Agent { id } => {
                self.close_overlay();
                self.set_agent(Some(id.as_str()).filter(|id| !id.is_empty()));
            }
            Ask::Model { index } => self.pick_model(index),
            Ask::Effort { level } => self.set_effort(&level),
            Ask::Theme { name } => self.settings.theme = name,
            Ask::Ticket { id, to } => self.ticket(id, to)?,
            Ask::Answer { text } => self.answer(text)?,
            Ask::File { what, text } => self.file(what, text)?,
            Ask::Note { index } => {
                let Some(Open::Notes(list)) = &self.overlay else { return Err("The notes are not open.".into()) };
                match usize::try_from(index) {
                    Ok(at) => {
                        let path = list.get(at).map(|n| n.path.clone()).ok_or("This note is gone.")?;
                        self.edit(path, Back::Notes);
                    }
                    Err(_) => self.question(Purpose::NewNote, "Note title", ""),
                }
            }
            Ask::Close => self.close_overlay(),
            Ask::Investigate { line } => {
                let at = self.logs.as_ref().and_then(|l| l.lines.iter().position(|l| l.id == line));
                self.investigate(Some(at.ok_or("This line is no longer in the log.")?));
            }
            Ask::Focus { client, on } => {
                if let Some(client) = self.clients.get_mut(&client) {
                    client.focused = on;
                }
                self.tab_mut().unread &= !on;
            }
        }
        Ok(())
    }

    // ---- the message box

    pub(crate) fn submit(&mut self, message: Queued, replaces: Option<String>) -> Result<(), Refused> {
        let i = self.active;
        if message.text.trim().is_empty() && message.images.is_empty() {
            self.tab_mut().hold(false);
            return Ok(());
        }
        if let Some(line) = message.text.strip_prefix('!') {
            self.run_shell(line.trim().into());
            return Ok(());
        }
        if let Some(line) = message.text.strip_prefix('/') {
            let (name, arg) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if let Some(why) = self.no_use(name) {
                self.info(why);
                return Ok(());
            }
            if self.command(name, arg.trim()) {
                return Ok(());
            }
        } else {
            self.follow_references(&message.text);
        }
        if replaces.is_some() && self.tab().busy {
            return Err("Stop the answer (or wait) before sending an edited message.".into());
        }
        if self.tab().busy || (self.tab().held && replaces.is_none()) {
            // A queue that was stopped goes first: what is written now joins its end.
            let tab = self.tab_mut();
            tab.queue.push(message);
            if !tab.busy {
                tab.hold(false);
            }
            return Ok(());
        }
        self.send(i, message, replaces);
        Ok(())
    }

    /// A link to a conversation tells the model where to read it.
    fn follow_references(&mut self, text: &str) {
        static LINK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"phx://conversation/((?:grok:)?[0-9a-f-]{36})").expect("a constant pattern"));
        let mut ids: Vec<&str> = LINK.captures_iter(text).filter_map(|c| c.get(1)).map(|m| m.as_str()).collect();
        ids.dedup();
        if ids.is_empty() {
            return;
        }
        let all = saved_conversations(true);
        for id in ids {
            if let Some(c) = all.iter().find(|c| c.head.id == id) {
                let file = c.file.display();
                self.tab_mut().pending_context.push(format!("[phx://conversation/{id} is an earlier conversation of the user. Its transcript is {file} (JSON lines, it can be long): read the part you need.]"));
            }
        }
    }

    /// `!command`: runs in the folder, and the output goes with the next message.
    fn run_shell(&mut self, command: String) {
        if command.is_empty() {
            return;
        }
        let (tab, cwd, line) = (self.tab().id.clone(), self.tab().cwd.clone(), command.clone());
        self.after(async move { shell::run(&line, &cwd, SHELL_LIMIT).await }, move |e, out| {
            if let Some(i) = e.at(&tab) {
                e.tabs[i].shell(command, out.text, out.code);
            }
        });
    }

    // ---- commands

    /// False for one that is not phx's: it goes to the model as a message.
    fn command(&mut self, name: &str, arg: &str) -> bool {
        // `on`, `off`, or the opposite of now.
        let switch = |now: bool| match arg {
            "on" => true,
            "off" => false,
            _ => !now,
        };
        match name {
            "new" | "clear" => self.new_conversation(),
            "chat" => self.set_mode(Mode::Chat),
            "agent" => self.set_mode(Mode::Agent),
            "agents" if arg.is_empty() => self.open_agents(),
            "agents" => self.set_agent(Some(arg).filter(|a| *a != "default")),
            "flows" if arg.is_empty() => self.open_flows(),
            "flows" => {
                let all = flows::load(&self.tab().cwd);
                match all.iter().find(|f| f.id == arg || f.name.eq_ignore_ascii_case(arg)) {
                    Some(flow) => self.run_flow_now(flow),
                    None => self.error(format!("flow \"{arg}\" not found · /flows lists the available ones")),
                }
            }
            "tickets" if matches!(arg, "on" | "off") => self.set_tickets(arg == "on"),
            "tickets" => self.open_tickets(arg == "all"),
            "notes" => drop(self.show(Open::Notes(notes::list(&notes::folder())))),
            "resume" => self.resume_command(arg),
            "delivery" => self.set_delivery(switch(self.settings.delivery)),
            "isolation" => self.set_isolation(arg),
            "autoapprove" => self.set_autoapprove(switch(self.settings.autoapprove)),
            "economy" => self.set_prune(switch(self.settings.prune)),
            "model" if arg.is_empty() => drop(self.show(Open::Models)),
            "model" => self.set_model(arg),
            "deepclaude" => match arg.to_lowercase().as_str() {
                tier @ ("pro" | "flash") => self.set_model(&format!("deepclaude {tier}")),
                _ => self.error("use /deepclaude pro or /deepclaude flash"),
            },
            "deepseek" => self.ask_key(Key::Deepseek, None),
            "sandbase" => self.ask_key(Key::Sandbase, None),
            "secret" => self.ask_secret(arg),
            "effort" if arg.is_empty() => self.next_effort(),
            "effort" => self.set_effort(arg),
            "details" => self.settings.details = !self.settings.details,
            "tab" if arg.is_empty() => self.ask_folder(),
            "tab" => {
                if let Err(why) = self.open_tab(arg, false) {
                    self.error(why);
                }
            }
            "close" => self.close_tab(self.active),
            "logs" => self.open_logs(arg.into()),
            "test" => self.open_tests(arg),
            "work" => self.set_work(switch(work::is_work(&self.tab().cwd))),
            "filter" if arg == "terms" => match redact::open_terms_file() {
                Ok(path) => self.edit(path, Back::Chat),
                Err(e) => self.error(format!("could not open the terms: {e}")),
            },
            "filter" => self.set_redact(switch(self.settings.redact)),
            "rules" => self.rules(arg),
            "spending" => self.spending(arg),
            "trace" => self.trace(arg),
            "learning" if arg.split_whitespace().next() == Some("mark") => self.mark_learning(arg),
            "usage" => self.usage(),
            "balance" | "cost" if model::is_deepseek(self.tab().model_name()) => self.deepseek_report(),
            _ => return FRONT.contains(&name),
        }
        true
    }

    /// `/learning mark <text>`: what changed, on the curve of the learning panel.
    fn mark_learning(&mut self, arg: &str) {
        let text = arg.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return self.error("use: /learning mark <what changed> (e.g. /learning mark new book on RAG)");
        }
        let row = serde_json::json!({"at": chrono::Utc::now().to_rfc3339(), "text": text});
        match jsonl::append(&paths::state().join("learning-events.jsonl"), &row) {
            Ok(()) => self.info(format!("marked on the learning curve: {text}")),
            Err(e) => self.error(format!("could not mark it: {e}")),
        }
    }

    fn open_agents(&mut self) {
        self.reload_agents();
        self.show(Open::Agents);
    }

    fn open_flows(&mut self) {
        self.reload_flows();
        self.show(Open::Flows);
    }

    fn open_tickets(&mut self, all: bool) {
        self.reload_tickets();
        self.show(Open::Tickets { all });
    }

    fn ask_folder(&mut self) {
        let here = format!("{}/", self.tab().cwd.display());
        self.question(Purpose::NewTab(None), "Directory for the new tab", here);
    }

    fn ask_secret(&mut self, name: &str) {
        let good = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if self.tab().busy {
            return self.info("wait for the answer to finish before entering the secret");
        }
        if !good {
            return self.error("usage: /secret NAME (letters, digits and _)");
        }
        self.question(Purpose::Secret(name.into()), format!("Value of ${name} (never goes through the chat)"), "");
    }

    fn next_effort(&mut self) {
        let now = EFFORTS.iter().position(|e| *e == self.settings.effort).unwrap_or(0);
        self.set_effort(EFFORTS[(now + 1) % EFFORTS.len()]);
    }

    // ---- reports

    /// A table for the user alone: the window opens it in a box, the terminal shows it in the chat.
    fn report(&mut self, title: &str, text: String) {
        match self.place {
            Place::Window => drop(self.show(Open::Report { title: title.into(), text: Some(text) })),
            Place::Terminal => self.tab_mut().report(text),
        }
    }

    fn trace(&mut self, arg: &str) {
        match if arg.is_empty() { Ok(20) } else { arg.parse::<usize>() } {
            Ok(limit @ 1..=100) => self.report("trace", trace::report(&trace::last(limit), limit)),
            _ => self.error("use: /trace (20 calls) or /trace <1–100>"),
        }
    }

    fn spending(&mut self, arg: &str) {
        let days = match if arg.is_empty() { Ok(7) } else { arg.parse::<u32>() } {
            Ok(days @ 1..=90) => days,
            _ => return self.error("use: /spending (7 days) or /spending <1–90>"),
        };
        let rows = phx_usage::read(&phx_usage::file());
        self.report("spending", phx_usage::report(&phx_usage::summarize(&rows, days, Local::now())));
    }

    /// What the plan of the tab's model has left.
    fn usage(&mut self) {
        let model = self.tab().model_name();
        if model::is_deepseek(model) {
            return self.deepseek_report();
        }
        if model::is_grok(model) {
            return self.after(grok::usage(), |e, limits| {
                let Some(week) = limits.as_ref().and_then(|l| l.week) else {
                    return e.error("Grok did not report its plan usage now");
                };
                let resets = limits.as_ref().and_then(|l| l.week_resets);
                let resets = resets.map(|at| format!(", resets {}", format::local(at * 1000).format("%d/%m %H:%M")));
                e.grok_limits = limits;
                e.info(format!("Grok: {:.0}% of the weekly quota used{}", week * 100.0, resets.unwrap_or_default()));
            });
        }
        let opened = self.show(Open::Usage { text: None, error: None });
        self.after(plan::fetch_report(), move |e, report| {
            if let Ok(report) = &report {
                e.take_report(report);
            }
            if let Some(Open::Usage { text, error }) = e.still(opened) {
                match report {
                    Ok(report) => *text = Some(report),
                    Err(why) => *error = Some(format!("{why:#}")),
                }
            }
        });
    }

    fn deepseek_report(&mut self) {
        let (tab, name) = (self.tab().id.clone(), self.tab().model_name().to_string());
        self.after(deepseek::balance(), move |e, balance| {
            let Some(i) = e.at(&tab) else { return };
            e.balance = balance.or(e.balance);
            let now = chrono::Utc::now();
            let (peak, until) = deepseek::peak(now);
            let price = deepseek::price(&deepseek::api_name(&name), now);
            let balance = balance.map_or("unavailable".into(), |b| format!("${b:.2}"));
            let spent = format::usd(e.tabs[i].cost_usd.unwrap_or(0.0));
            let now = if peak { "peak (full price)" } else { "off-peak (half price)" };
            let until = format::local(until.timestamp_millis()).format("%a %H:%M");
            for line in [
                format!("DeepSeek · balance {balance} · this conversation ≈ {spent}"),
                format!(
                    "{now} until {until} · now: input ${:.3}/M (cache ${:.4}/M) · output ${:.2}/M",
                    price.miss, price.hit, price.out
                ),
                format!("peak: Mon–Fri {} (weekends are always off-peak)", deepseek::peak_hours_local()),
            ] {
                e.tabs[i].notice(line, phx_domain::state::Tone::Info);
            }
        });
    }

    // ---- buttons

    fn action(&mut self, id: &str) -> Result<(), Refused> {
        let (kind, rest) = id.split_once(':').unwrap_or((id, ""));
        // The lists start at 1 where the first entry is the default one.
        let number = rest.parse::<usize>().ok();
        match (kind, number) {
            ("tab", Some(i)) => self.switch_tab(i),
            ("tabclose", Some(i)) => self.close_tab(i),
            ("newtab", _) => self.ask_folder(),
            ("mode", _) => self.set_mode(if self.tab().mode == Mode::Agent { Mode::Chat } else { Mode::Agent }),
            ("conv", Some(0)) => self.new_conversation(),
            ("conv", _) => return self.open_conversation(rest),
            ("undo", _) => self.undo_turn(rest),
            ("flow", _) => match rest.split_once(':') {
                Some(("run", id)) => self.run_flow(id),
                Some(("skip", id)) => self.skip_flow(id),
                _ => return Err("Unknown action.".into()),
            },
            ("delivery", _) => {
                let (what, card) = rest.split_once(':').ok_or("Unknown action.")?;
                self.delivery_button(what, card)?;
            }
            ("flowrun" | "flowedit", Some(i)) => {
                let flow = self.flows.get(i).cloned().ok_or("This flow is gone.")?;
                if kind == "flowedit" {
                    self.edit(flow.path, Back::Flows);
                } else {
                    self.close_overlay();
                    self.run_flow_now(&flow);
                }
            }
            ("flownew", _) => self.question(Purpose::NewFlow, "Flow name (e.g. Delivery)", ""),
            ("agents", _) => self.open_agents(),
            ("agentnew", _) => self.question(Purpose::NewAgent, "New agent name (e.g. Reviewer)", ""),
            ("agentedit", Some(n)) => {
                let agent =
                    n.checked_sub(1).and_then(|i| self.agents.get(i)).ok_or("The default agent has no file.")?;
                self.edit(agent.path.clone(), Back::Agents);
            }
            ("models", _) => drop(self.show(Open::Models)),
            ("tickets", _) => self.open_tickets(rest == "all"),
            ("usage", _) => self.usage(),
            ("logs", _) => match rest {
                "clear" => self.logs.iter_mut().for_each(crate::logs::Logs::clear),
                "close" => self.logs = None,
                "fix" => self.fix_tests(),
                "investigate" => self.investigate(None),
                _ => return Err("Unknown action.".into()),
            },
            _ => return Err("Unknown action.".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_of_phx_is_answered_by_someone() {
        // The names the match above or a front-end takes: a new command without an answer would go to the model.
        let source = include_str!("commands.rs");
        for (name, _) in OWN {
            let first = name.split(' ').next().unwrap();
            let taken = FRONT.contains(&first) || source.contains(&format!("\"{first}\" "));
            assert!(taken, "/{name}");
        }
    }
}
