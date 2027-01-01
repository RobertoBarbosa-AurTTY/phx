//! The program behind each tab: started at the first message, fed while it works, listened to, and started again (going on
//! with the same conversation) when the settings change.
use crate::claude::{self, Through};
use crate::prompts::Scene;
use crate::settings::Place;
use crate::wire::Choice;
use crate::{Engine, Refused, mcp};
use chrono::Utc;
use phx_base::{format, format::now_ms, paths, shell};
use phx_domain::aside::{self, has_asides, with_aside};
use phx_domain::conversations::Carried;
use phx_domain::history::{self, Rewind};
use phx_domain::memory::{Memory, Turn as Remembered};
use phx_domain::reply::with_reply;
use phx_domain::session::*;
use phx_domain::state::{Agent, Block, Mode, Queued, SENT_BACK, Snapshot, Tab, Tone};
use phx_domain::tab::{Gathered, STOPPED, Sent};
use phx_domain::{conversations, edits, model, redact, roll, team, work};
use phx_models::choices::{self, claude_name};
use phx_models::{deepseek, free, grok, keys::Key};
use phx_pages::library;
use phx_usage::trace;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use tokio::sync::oneshot;
use uuid::Uuid;

struct Running {
    session: Session,
    /// Tells its events from those of the one before it.
    serial: u64,
    /// Only Claude Code takes messages in during a turn.
    claude: bool,
    /// Started with the economy on.
    economy: bool,
    /// The agents it was started with.
    team: Option<Value>,
}

/// The turn a tab is in, for the history and the memory.
pub(crate) struct Turn {
    started: i64,
    pub prompt: String,
    pub uuid: String,
    pub tools: u64,
}

#[derive(Default)]
pub(crate) struct Sessions {
    all: HashMap<String, Running>,
    last_serial: u64,
    pub turns: HashMap<String, Turn>,
    /// Tabs whose message waits for the old process to end.
    preparing: HashSet<String>,
    /// Session and number of messages, as last saved.
    saved: HashMap<String, (String, usize, bool)>,
    pub closed: bool,
}

fn uuid() -> String {
    Uuid::new_v4().to_string()
}

fn of_grok(session: &str) -> bool {
    model::agent_of(Some(session), None) == Some(Agent::Grok)
}

/// Whether the tab's model can resume `session`: its program still has it, and it is not the other program's.
fn goes_on(tab: &Tab, session: &str) -> bool {
    of_grok(session) == model::is_grok(tab.model_name()) && history::can_resume(&tab.cwd, session)
}

impl Engine {
    // ---- starting and stopping

    fn start_session(&mut self, i: usize) {
        self.stop_session(i);
        let tab = &self.tabs[i];
        let (settings, model) = (&self.settings, tab.model_name().to_string());
        // Read now, so that what was edited since the last start applies.
        let agents = phx_domain::agents::load(&tab.cwd);
        let agent = settings.agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id));
        let roles = team::team_agents(&team::load(), model::is_deepseek(&model));
        let is_grok = model::is_grok(&model);
        let economy = self.economy();
        let orchestrated = model::is_orchestrator(&model) && economy;
        // One it cannot go on with was sent with the message (`carried`).
        let resume = tab.session_id.clone().filter(|id| goes_on(tab, id));
        let scene = Scene { tab, settings, agent, orchestrated, window: self.place == Place::Window };
        self.sessions.last_serial += 1;
        let serial = self.sessions.last_serial;
        let (me, id) = (self.me.clone(), tab.id.clone());
        let emit = move |event| {
            let id = id.clone();
            me.run(move |e| e.on_event(&id, serial, event));
        };
        let free = model::is_free(&model);
        let session = if is_grok {
            let memory = scene.memory().then(|| (mcp::Server::Memory.name(), mcp::Server::Memory.config(&tab.cwd)));
            let books = library::mcp_server().map(|config| ("library", config));
            grok::start(
                grok::Options {
                    cwd: tab.cwd.clone(),
                    effort: settings.effort.clone(),
                    resume,
                    instructions: scene.grok(),
                    mcp: memory.into_iter().chain(books).map(|(name, config)| grok_server(name, &config)).collect(),
                    model,
                },
                emit,
            )
        } else {
            let (name, through) = if model::is_deepseek(&model) {
                (deepseek::api_name(&model), Through::Deepseek(model.clone()))
            } else if free {
                (free::api_name(&model).into(), Through::Free { model: model.clone(), prune: settings.prune })
            } else {
                (claude_name(&model).into(), Through::Claude)
            };
            let options = claude::Options {
                cwd: tab.cwd.clone(),
                resume,
                resume_at: tab.rewind_to.clone(),
                model: name,
                effort: settings.effort.clone(),
                chat: tab.mode == Mode::Chat,
                system_prompt: scene.claude(),
                through,
                protect_secrets: settings.redact,
                tickets: settings.tickets,
                memory: scene.memory(),
                radar: choices::installed("grok"),
                deepseek: orchestrated,
                codegraph: tab.mode != Mode::Chat && phx_codegraph::applies(&tab.cwd),
                codetrust: tab.mode != Mode::Chat && phx_trust::applies(&tab.cwd),
                no_code_delegation: work::is_work(&tab.cwd),
                library: library::mcp_server(),
                agents: !free,
                team: roles.clone(),
            };
            claude::start(options, emit)
        };
        let running = Running { session, serial, claude: !is_grok, economy, team: roles };
        self.sessions.all.insert(self.tabs[i].id.clone(), running);
    }

    /// Ends its program; the conversation goes on in the next one.
    pub(crate) fn stop_session(&mut self, i: usize) -> Option<Session> {
        let running = self.sessions.all.remove(&self.tabs[i].id)?;
        running.session.tell(ToSession::Stop);
        self.tabs[i].process_gone();
        Some(running.session)
    }

    /// The settings changed: the sessions at rest start again, with them, at their next message.
    pub(crate) fn restart_idle_sessions(&mut self) {
        for i in 0..self.tabs.len() {
            if !self.tabs[i].working() {
                self.stop_session(i);
            }
        }
    }

    pub(crate) fn stop_all(&mut self) -> oneshot::Receiver<()> {
        self.settle();
        self.logs = None;
        let gone: Vec<Session> = (0..self.tabs.len()).filter_map(|i| self.stop_session(i)).collect();
        for i in 0..self.tabs.len() {
            self.answer_ended(i, AgentEnd::Stopped, None);
        }
        self.end_lost_agents();
        self.sessions.closed = true;
        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            for session in gone {
                session.ended().await;
            }
            let _ = tx.send(());
        });
        rx
    }

    fn tell(&mut self, i: usize, order: ToSession) {
        // An agent the user added or changed is there from the next message.
        let paid = model::is_deepseek(self.tabs[i].model_name());
        let (economy, team, id) = (self.economy(), team::team_agents(&team::load(), paid), &self.tabs[i].id);
        let good = self.sessions.all.get(id).is_some_and(|r| {
            // Not while it works: agents live in that process.
            r.session.running() && (self.tabs[i].working() || r.economy == economy && r.team == team)
        });
        if !good {
            self.start_session(i);
        }
        if let Some(running) = self.sessions.all.get(&self.tabs[i].id) {
            running.session.tell(order);
        }
    }

    /// To the program that runs, if one does.
    pub(crate) fn order(&self, i: usize, order: ToSession) {
        if let Some(running) = self.sessions.all.get(&self.tabs[i].id) {
            running.session.tell(order);
        }
    }

    // ---- sending

    /// The conversation the session about to start does not have, whichever model it was with.
    fn carried(&self, i: usize) -> Option<String> {
        let (tab, model) = (&self.tabs[i], self.tabs[i].model_name());
        let session = tab.session_id.as_ref();
        if session.is_some_and(|id| goes_on(tab, id)) || !tab.pending_context.is_empty() && model::is_free(model) {
            return None;
        }
        let was_grok = session.is_some_and(|id| of_grok(id));
        let outside = model::is_deepseek(model) || model::is_free(model) || model::is_grok(model) && !was_grok;
        if outside && work::is_work(&tab.cwd) {
            return None;
        }
        match session {
            Some(id) => {
                let said = conversations::load(&tab.cwd, id)?;
                Some(conversations::carried_over(&said.messages, Carried::Same))
            }
            // An edited first message, or one after others on screen, is not a conversation that begins.
            None if tab.mode == Mode::Agent && !tab.blocks.iter().any(|b| matches!(&**b, Block::User(_))) => {
                let last = conversations::all(Some(&tab.cwd)).into_iter().next()?;
                Some(conversations::carried_over(&last.messages, Carried::Previous))
            }
            None => None,
        }
    }

    /// What the model gets: the notes, the quote and the text, masked.
    fn content(&mut self, i: usize, body: &str, images: Vec<Image>, notes: &[String]) -> UserContent {
        let mut text = notes.iter().map(String::as_str).chain([body]).collect::<Vec<_>>().join("\n\n");
        if self.settings.redact {
            let masked = redact::redact(&text, &self.tabs[i].cwd, true);
            if masked.count > 0 {
                let n = masked.count;
                self.tabs[i]
                    .notice(format!("{n} sensitive item(s) masked before sending · /filter to turn off"), Tone::Info);
            }
            text = masked.text;
        }
        UserContent { text, images }
    }

    /// Why the tab's model cannot answer now.
    fn cannot_send(&self, i: usize) -> Option<String> {
        let model = self.tabs[i].model_name();
        if model::is_deepseek(model) && Key::Deepseek.read().is_none() {
            return Some("DeepSeek needs your API key: /deepseek asks for it (it does not go through the chat)".into());
        }
        if !model::is_free(model) {
            return None;
        }
        if Key::Sandbase.read().is_none() {
            return Some(
                "the free model needs the SandBase key: /sandbase asks for it (it does not go through the chat)".into(),
            );
        }
        (free::Quota::default().used() >= free::Quota::limit()).then(free::limit_reached)
    }

    /// Sends a message, or queues it when it cannot go now. `replaces`: the sent prompt it takes the place of.
    pub(crate) fn send(&mut self, i: usize, message: Queued, replaces: Option<String>) {
        if let Some(why) = self.cannot_send(i) {
            self.tabs[i].notice(why, Tone::Error);
            // It waits in the queue: what was written is not lost.
            self.tabs[i].queue.insert(0, message);
            return self.tabs[i].hold(true);
        }
        let tab = &self.tabs[i];
        if self.sessions.preparing.contains(&tab.id) {
            return self.tabs[i].queue.push(message);
        }
        if model::is_deepseek(tab.model_name()) {
            self.warn_peak(i);
        }
        let tab = &self.tabs[i];
        if message.aside && model::is_grok(tab.model_name()) {
            return self.tabs[i]
                .notice("side questions need a Claude session: on Grok send it as a normal message", Tone::Error);
        }
        if message.aside || !has_asides(&tab.blocks) {
            return self.deliver(i, message, replaces);
        }
        if tab.permission.is_some() {
            return self.tabs[i].queue.push(message);
        }
        // The side questions leave first, from the screen and from the session's file, which only an ended process lets go.
        let (id, cwd, session_id) = (tab.id.clone(), tab.cwd.clone(), tab.session_id.clone());
        let old = self.stop_session(i);
        self.sessions.preparing.insert(id.clone());
        let work = async move {
            if let Some(old) = old {
                old.ended().await;
            }
            let file = session_id.as_ref().and_then(|s| history::claude_file(&cwd, s).zip(Some(aside::backup_path(s))));
            file.map(|(file, backup)| aside::restore(&file, &backup)).transpose()
        };
        self.after(work, move |e, restored| {
            e.sessions.preparing.remove(&id);
            let Some(i) = e.at(&id) else { return };
            match restored {
                Ok(kept) => {
                    e.tabs[i].drop_asides(kept.unwrap_or(true), kept.is_some());
                    e.deliver(i, message, replaces);
                }
                Err(why) => {
                    e.tabs[i].notice(format!("could not take the side questions out: {why}"), Tone::Error);
                    e.tabs[i].queue.insert(0, message);
                    e.tabs[i].hold(true);
                }
            }
        });
    }

    fn deliver(&mut self, i: usize, message: Queued, replaces: Option<String>) {
        let edited = replaces.is_some();
        if let Some(block) = replaces
            && let Err(why) = self.rewind(i, &block)
        {
            return self.tabs[i].notice(why, Tone::Error);
        }
        let tab = &self.tabs[i];
        // Only the free model starts over from a brief: without a cache, every token is paid again at each request. The
        // others keep the session, which Claude Code compacts by itself with a far fuller summary.
        if !message.aside && model::is_free(tab.model_name()) {
            if let Some(roll) = roll::plan(tab) {
                self.stop_session(i);
                self.tabs[i].roll(roll.brief.clone(), roll.notice);
                self.tabs[i].pending_context.insert(0, roll.brief);
            }
        } else if let Some(id) = &tab.session_id
            && let Some(file) = history::claude_file(&tab.cwd, id)
            && let Err(e) = aside::snapshot(&file, &aside::backup_path(id))
            && message.aside
        {
            return self.tabs[i].notice(format!("could not set the conversation aside: {e}"), Tone::Error);
        }
        let Queued { text, images, reply, aside, display, .. } = message;
        let asked = with_reply(&text, reply.as_ref());
        if !aside {
            self.delivery_asked(i, &asked, edited);
        }
        let body = if aside { with_aside(&asked) } else { asked };
        // The notes belong to the next message of the work: a side question leaves them.
        let mut notes = if aside { vec![] } else { self.tabs[i].pending_context.clone() };
        if !aside {
            notes.splice(0..0, self.carried(i));
        }
        let (ids, pictures) = images.into_iter().map(|p| (p.id, p.image)).unzip();
        let content = self.content(i, &body, pictures, &notes);
        let (uuid, shown) = (uuid(), display.unwrap_or(text));
        let turn = Turn { started: now_ms(), prompt: shown.clone(), uuid: uuid.clone(), tools: 0 };
        let tab = &mut self.tabs[i];
        self.sessions.turns.insert(tab.id.clone(), turn);
        // Before it is on screen: starting looks at the conversation as it was.
        self.tell(i, ToSession::Send { content, uuid: uuid.clone() });
        self.tabs[i].send(Sent { text: shown, images: ids, reply, aside, uuid: Some(uuid) });
    }

    /// Takes the conversation back to before a sent prompt.
    fn rewind(&mut self, i: usize, block_id: &str) -> Result<(), Refused> {
        let tab = &self.tabs[i];
        if tab.running_agents().next().is_some() {
            return Err("agents are still working: wait for them before editing a message".into());
        }
        let uuid = tab.blocks.iter().find_map(|b| match &**b {
            Block::User(u) if u.id == block_id => u.uuid.clone(),
            _ => None,
        });
        let point = match (uuid, &tab.session_id, model::is_grok(tab.model_name())) {
            (Some(uuid), Some(session), false) => history::rewind_point(&tab.cwd, session, &uuid),
            _ => Rewind::Unknown,
        };
        let to = match point {
            Rewind::To(id) => Some(id),
            Rewind::Start => None,
            Rewind::Unknown => return Err("this message cannot be edited: copy it and send it again".into()),
        };
        self.stop_session(i);
        self.tabs[i].rewind(block_id, to);
        Ok(())
    }

    /// Gives the queued messages to the turn that runs, and sends the next one where nothing does.
    pub(crate) fn move_queues(&mut self) {
        for i in 0..self.tabs.len() {
            let tab = &self.tabs[i];
            if tab.held || tab.queue.is_empty() || self.sessions.preparing.contains(&tab.id) {
                continue;
            }
            if tab.busy {
                self.feed(i);
            } else if tab.queue[0].sent.is_none()
                && let Some(next) = self.tabs[i].dequeue()
            {
                self.send(i, next, None);
            }
        }
    }

    /// Claude takes it in between two steps, and it stays in the queue until it says so. Side questions and commands wait
    /// for the end of the turn.
    fn feed(&mut self, i: usize) {
        let tab = &self.tabs[i];
        let takes = self.sessions.all.get(&tab.id).is_some_and(|r| r.claude && r.session.running());
        let Some(at) = tab.queue.iter().position(|q| q.sent.is_none()) else { return };
        let q = tab.queue[at].clone();
        if !takes || has_asides(&tab.blocks) || q.aside || q.text.starts_with('/') {
            return;
        }
        let notes = tab.pending_context.clone();
        let images = q.images.into_iter().map(|p| p.image).collect();
        let content = self.content(i, &with_reply(&q.text, q.reply.as_ref()), images, &notes);
        let uuid = uuid();
        self.tell(i, ToSession::Send { content, uuid: uuid.clone() });
        self.tabs[i].queue_sent(at, uuid);
    }

    // ---- while it answers

    /// Stops the turn. The queue waits, and what Claude had not taken in is taken back.
    pub(crate) fn interrupt(&mut self, i: usize) {
        self.delivery_interrupted(i);
        self.answer_ended(i, AgentEnd::Stopped, None);
        // Said in the conversation: an answer that only ends looks like one that broke.
        if self.tabs[i].busy && !self.tabs[i].said_stopped() {
            self.tabs[i].notice(STOPPED, Tone::Info);
        }
        self.tabs[i].hold(true);
        if self.tabs[i].running_agents().next().is_some() {
            // Agents ignore an interrupt and would go on spending: ending the process is what stops them at once.
            self.remember(i, false, None);
            self.sessions.turns.remove(&self.tabs[i].id);
            self.stop_session(i);
            self.tabs[i].apply(SessionEvent::Exit { error: None }, Gathered::default());
            return self.turn_ended(i, false);
        }
        let Some(running) = self.sessions.all.get(&self.tabs[i].id) else { return };
        running.session.tell(ToSession::Interrupt);
        for uuid in self.tabs[i].queue.iter().filter_map(|q| q.sent.clone()) {
            running.session.tell(ToSession::Cancel { uuid });
        }
    }

    pub(crate) fn unqueue(&mut self, i: usize, index: usize) {
        let sent = self.tabs[i].queue.get(index).and_then(|q| q.sent.clone());
        self.tabs[i].queue_remove(index);
        if let (Some(uuid), Some(running)) = (sent, self.sessions.all.get(&self.tabs[i].id)) {
            running.session.tell(ToSession::Cancel { uuid });
        }
    }

    pub(crate) fn permit(
        &mut self,
        request_id: &str,
        choice: Choice,
        edited: Option<String>,
        answers: Option<BTreeMap<String, String>>,
    ) -> Result<(), Refused> {
        let i = self.active;
        let asked = self.tabs[i].permission.clone().filter(|p| p.request_id == request_id);
        let Some(p) = asked else { return Err("This request was already answered.".into()) };
        let mut input = p.input.clone();
        if let Some(answers) = answers {
            input.insert("answers".into(), json!(answers));
        }
        let edited = edited.filter(|text| choice != Choice::Deny && *text != edits::editable_field(&p.input, &p.tool));
        if let Some(text) = &edited {
            input = edits::with_edited_field(&input, &p.tool, text).ok_or("Invalid JSON.")?;
        }
        let Some(running) = self.sessions.all.get(&self.tabs[i].id) else { return Ok(()) };
        let decision = match choice {
            Choice::Deny => Decision::Deny { message: "The user denied this action.".into() },
            _ => Decision::Allow { input: input.clone() },
        };
        running.session.tell(ToSession::Respond { request_id: request_id.into(), decision });
        let tab = &mut self.tabs[i];
        if let Some(text) = edited {
            let file = input.get("file_path").and_then(Value::as_str);
            let on = file.map(|f| format!(" on {}", paths::relative_to(&tab.cwd, f.as_ref()))).unwrap_or_default();
            tab.pending_context.push(format!(
                "[The user manually adjusted your {} action{on} before allowing it. Applied version:\n```\n{text}\n```]",
                p.tool
            ));
            let diff = edits::diff_of(&tab.cwd, &p.tool, &input);
            tab.change_tool(&p.tool_id, |b| {
                b.input = input;
                b.diff = diff.or(b.diff.take());
            });
        }
        if choice != Choice::Deny {
            self.agent_resumed(i, &p.tool_id);
        }
        let tab = &mut self.tabs[i];
        let always = (choice == Choice::Always && p.danger.is_none()).then_some(p.tool);
        tab.permission_done(choice != Choice::Deny, always);
        Ok(())
    }

    // ---- what it reports

    fn on_event(&mut self, id: &str, serial: u64, event: SessionEvent) {
        let Some(i) = self.at(id) else { return };
        if self.sessions.all.get(id).is_none_or(|r| r.serial != serial) {
            return;
        }
        // Before the user is asked: what must wait is not theirs to decide.
        if let SessionEvent::Permission { request_id, tool, input, .. } = &event
            && let Some(message) = self.hold_agent(i, tool, input)
        {
            let decision = Decision::Deny { message };
            return self.order(i, ToSession::Respond { request_id: request_id.clone(), decision });
        }
        if let SessionEvent::Permission { request_id, tool, input, .. } = &event
            && tool == crate::unfinished::SEND
            && self.may_go_on(i, input)
        {
            let decision = Decision::Allow { input: input.clone() };
            return self.order(i, ToSession::Respond { request_id: request_id.clone(), decision });
        }
        let Some(running) = self.sessions.all.get(id) else { return };
        let tab = &self.tabs[i];
        let mut gathered = Gathered::default();
        match &event {
            SessionEvent::Permission { request_id, tool, input, .. } => {
                gathered.danger = phx_domain::always_ask::always_ask(tool, input, &tab.cwd);
                // An edit that phx can undo needs no reviewer.
                let plain = self.judges(tool) && edits::is_plain_edit(&tab.cwd, tool, input);
                if gathered.danger.is_none() && (plain || tab.always_allow.contains(tool)) {
                    let decision = Decision::Allow { input: input.clone() };
                    return running.session.tell(ToSession::Respond { request_id: request_id.clone(), decision });
                }
            }
            // Before the edit happens, so that it can be undone.
            SessionEvent::Assistant { content, .. } => {
                for part in content {
                    let Content::ToolUse { id, name, input } = part else { continue };
                    if let Some(diff) = edits::diff_of(&tab.cwd, name, input) {
                        gathered.diffs.insert(id.clone(), diff);
                    }
                    if let Some(path) = edits::edited_path(&tab.cwd, name, input)
                        && let Ok(before) = edits::content_of(&path)
                    {
                        gathered.snapshots.insert(id.clone(), Snapshot { path, before, after: None });
                    }
                }
            }
            SessionEvent::ToolStart { .. } => {
                if let Some(turn) = self.sessions.turns.get_mut(id) {
                    turn.tools += 1;
                }
            }
            SessionEvent::ToolResult { id: tool, is_error: false, .. } => {
                if let Some(Snapshot { path, .. }) = tab.tool(tool).and_then(|t| t.snapshot.as_ref())
                    && let Ok(after) = edits::content_of(path)
                {
                    gathered.after.insert(tool.clone(), after);
                }
            }
            SessionEvent::Limits(limits) if running.claude => self.limits = Some(limits.clone()),
            SessionEvent::Limits(limits) => self.grok_limits = Some(limits.clone()),
            SessionEvent::LimitsReport(report) => {
                self.limits = Some(crate::plan::after_report(self.limits.as_ref(), report));
            }
            // An empty list must not lose what Claude reported before.
            SessionEvent::Init { commands, .. } if !commands.is_empty() => self.commands = commands.clone(),
            _ => {}
        }
        if let SessionEvent::Delivered { id } = &event
            && let Some(q) = self.tabs[i].queue.iter().find(|q| q.sent.as_ref() == Some(id))
        {
            let text = with_reply(&q.text, q.reply.as_ref());
            self.delivery_joined(i, text);
        }
        if let SessionEvent::Assistant { content, .. } = &event {
            self.delivery_meets(i, content);
        }
        self.attention(i, &event);
        self.watch_agents(i, &event);
        self.tabs[i].apply(event.clone(), gathered);
        self.watch_tasks(i);
        self.watch_plan(i);
        match event {
            SessionEvent::Permission { request_id, tool, .. } if self.judges(&tool) => {
                self.judge_request(i, &request_id)
            }
            SessionEvent::ToolResult { id, text, is_error: false } => {
                if self.tabs[i].tool(&id).is_some_and(|t| t.name.starts_with("mcp__tickets__")) {
                    self.reload_tickets();
                    self.ticket_event(i, &text);
                }
            }
            SessionEvent::Result { is_error, text, usage, turn_tokens, .. } => {
                self.remember(i, !is_error, text.clone());
                self.log_usage(i, is_error, text.unwrap_or_default(), usage, &turn_tokens);
                self.reload_tickets();
                self.refresh_tab(i);
                self.turn_ended(i, !is_error);
            }
            SessionEvent::Exit { error } => {
                self.sessions.all.remove(id);
                if error.is_some() {
                    self.sessions.turns.remove(id);
                }
                self.turn_ended(i, false);
            }
            _ => {}
        }
    }

    /// On the desktop, when nobody is looking at the tab.
    fn attention(&mut self, i: usize, event: &SessionEvent) {
        if self.active == i && self.clients.values().any(|c| c.focused) {
            return;
        }
        if matches!(event, SessionEvent::Permission { tool, .. } if self.judges(tool)) {
            return;
        }
        let tab = &mut self.tabs[i];
        let title = format!("phx · {}", tab.name);
        match event {
            SessionEvent::Permission { tool, input, description, .. } => {
                let file = input.get("file_path").and_then(Value::as_str).map(|f| paths::base_name(f.as_ref()));
                let what = file.or_else(|| description.clone()).unwrap_or_default();
                shell::notify(&title, format!("Asking permission: {tool} {what}").trim(), true);
                tab.unread = true;
            }
            SessionEvent::Result { is_error, .. } => {
                let said = tab.blocks.iter().rev().find_map(|b| match &**b {
                    Block::Text(t) => Some(t.text.replace(['#', '*', '`', '>', '|'], "")),
                    _ => None,
                });
                let line = said.as_deref().and_then(|t| t.trim().lines().next()).filter(|l| !l.is_empty());
                shell::notify(
                    &title,
                    if *is_error { "Finished with an error" } else { line.unwrap_or("Answer ready") },
                    false,
                );
                tab.unread = true;
            }
            SessionEvent::Exit { error: Some(error) } => shell::notify(&title, &format!("Error: {error}"), true),
            _ => {}
        }
    }

    /// Adds the turn that ended to phx's memory. Side questions stay out, as they do from the context.
    fn remember(&mut self, i: usize, ok: bool, answer: Option<String>) {
        let tab = &self.tabs[i];
        let (Some(turn), Some(session_id)) = (self.sessions.turns.get(&tab.id), &tab.session_id) else { return };
        let mine = |b: &Block| matches!(b, Block::User(u) if u.uuid.as_ref() == Some(&turn.uuid));
        let blocks = || tab.blocks.iter().map(|b| &**b).skip_while(|b| !mine(b));
        let mut requests: Vec<String> = vec![];
        let mut files: Vec<String> = vec![];
        for block in blocks() {
            match block {
                Block::User(u) if u.aside => return,
                // What phx itself sent is not a request of the user.
                Block::User(u) if u.text.starts_with(SENT_BACK) => {}
                Block::User(u) => requests.push(u.text.clone()),
                Block::Tool(t) => {
                    let done = t.snapshot.as_ref().filter(|s| s.after.is_some()).map(|s| s.path.display().to_string());
                    files.extend(done.filter(|f| !files.contains(f)));
                }
                _ => {}
            }
        }
        if requests.is_empty() && !turn.prompt.starts_with(SENT_BACK) {
            requests.push(turn.prompt.clone());
        }
        let saved = Memory::of(&tab.cwd).record(&Remembered {
            session_id,
            model: tab.model_name(),
            requests: &requests,
            answer: answer.as_deref().filter(|_| !work::is_work(&tab.cwd)),
            files: &files,
            failed: !ok,
        });
        if let Err(e) = saved {
            self.tabs[i].notice(format!("could not save this turn to memory: {e}"), Tone::Error);
        }
    }

    /// One line per answer, for `/spending` and `/trace`.
    fn log_usage(
        &mut self,
        i: usize,
        is_error: bool,
        answer: String,
        usage: Usage,
        by_model: &BTreeMap<String, ModelTokens>,
    ) {
        let turn = self.sessions.turns.remove(&self.tabs[i].id);
        let tab = &mut self.tabs[i];
        let name = tab.model_name().to_string();
        let (provider, cost) = if model::is_deepseek(&name) {
            ("deepseek", (!by_model.is_empty()).then(|| deepseek::cost(by_model, Utc::now())))
        } else if model::is_free(&name) {
            ("free", Some(0.0))
        } else {
            (if model::is_grok(&name) { "grok" } else { "claude" }, None)
        };
        if provider == "deepseek" {
            *tab.cost_usd.get_or_insert(0.0) += cost.unwrap_or(0.0);
        }
        let used = crate::agentops::uses(provider, &name, usage, by_model);
        let sum = |of: fn(&ModelTokens) -> u64, alone: u64| {
            if by_model.is_empty() { alone } else { by_model.values().map(of).sum() }
        };
        let row = phx_usage::Row {
            project: tab.name.clone(),
            model: if provider == "claude" { claude_name(&name).into() } else { name },
            provider: provider.into(),
            tokens_in: sum(|t| t.input_tokens, usage.input_tokens),
            tokens_out: sum(|t| t.output_tokens, usage.output_tokens),
            cache_read: sum(|t| t.cache_read_input_tokens, usage.cache_read_input_tokens),
            cost_usd: cost,
            duration_ms: turn.as_ref().map_or(0, |t| u64::try_from(now_ms() - t.started).unwrap_or(0)),
            ok: !is_error,
            ..Default::default()
        };
        if let Some(turn) = turn {
            let call = trace::Call {
                project: row.project.clone(),
                model: row.model.clone(),
                provider: row.provider.clone(),
                prompt: turn.prompt,
                answer,
                tokens_in: row.tokens_in,
                tokens_out: row.tokens_out,
                cache_read: row.cache_read,
                cost_usd: row.cost_usd,
                duration_ms: row.duration_ms,
                ok: row.ok,
                tools: Some(turn.tools),
                ..Default::default()
            };
            trace::record(&trace::file(), call, &tab.cwd);
        }
        phx_usage::record(&phx_usage::file(), row);
        self.answer_used(i, used);
        if provider == "deepseek" {
            self.refresh_balance();
        }
    }

    /// Once in each peak: until it ends, a message costs the double.
    fn warn_peak(&mut self, i: usize) {
        let (peak, until) = deepseek::peak(Utc::now());
        if peak && self.warned.peak.replace(until) != Some(until) {
            let end = format::local(until.timestamp_millis()).format("%a %H:%M");
            self.tabs[i].notice(format!("DeepSeek peak hours: prices are doubled until {end}"), Tone::Info);
        }
    }

    /// phx keeps its own copy of what is said: at the question, when the session gets its id, and at the end of the answer.
    pub(crate) fn save_conversations(&mut self) {
        for i in 0..self.tabs.len() {
            let tab = &self.tabs[i];
            // An edited prompt has no session of its own yet.
            let (Some(session), None) = (&tab.session_id, &tab.rewind_to) else { continue };
            let asked = tab.blocks.iter().filter(|b| matches!(&***b, Block::User(_))).count();
            let now = (session.clone(), asked, tab.busy);
            if self.sessions.saved.get(&tab.id) == Some(&now) {
                continue;
            }
            let Some(said) = tab.conversation() else { continue };
            let model = tab.model_name();
            let model = if model::is_deepseek(model) {
                deepseek::api_name(model)
            } else if model::is_free(model) {
                free::api_name(model).into()
            } else {
                model.into()
            };
            let head = conversations::Head { id: session.clone(), cwd: tab.cwd.clone(), model };
            let before = self.sessions.saved.insert(tab.id.clone(), now).map(|(id, ..)| id);
            let saved = conversations::save(&head, &said).and_then(|()| match before {
                Some(old) if old != head.id => conversations::supersede(&head.cwd, &old, &head.id),
                _ => Ok(()),
            });
            self.told("the conversation", saved);
        }
    }

    /// What the side of a tab shows of its folder.
    pub(crate) fn refresh_tab(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        if tab.cwd.join("CLAUDE.md").exists() && !tab.context_files.iter().any(|f| f == "CLAUDE.md") {
            tab.context_files.insert(0, "CLAUDE.md".into());
        }
        let (id, cwd) = (tab.id.clone(), tab.cwd.clone());
        self.after(async move { shell::git_branch(&cwd).await }, move |e, branch| {
            if let Some(i) = e.at(&id) {
                e.tabs[i].branch = branch;
            }
        });
    }

    pub(crate) fn forget_tab(&mut self, tab: &Tab) {
        self.forget_delivery(&tab.id);
        self.sessions.turns.remove(&tab.id);
        self.sessions.saved.remove(&tab.id);
        self.sessions.preparing.remove(&tab.id);
    }

    /// The conversation of a tab was changed for another: the next copy does not replace this one.
    pub(crate) fn forget_copy(&mut self, i: usize) {
        let id = self.tabs[i].id.clone();
        self.forget_delivery(&id);
        self.sessions.saved.remove(&self.tabs[i].id);
        self.sessions.turns.remove(&self.tabs[i].id);
    }
}

fn grok_server(name: &str, config: &Value) -> grok::Mcp {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    grok::Mcp {
        name: name.into(),
        command: text(&config["command"]),
        args: config["args"].as_array().into_iter().flatten().map(text).collect(),
        env: config["env"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), text(v))).collect(),
    }
}
