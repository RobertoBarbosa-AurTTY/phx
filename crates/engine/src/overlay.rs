//! What opens over the chat: questions, files, and the lists.
use crate::wire::{FileDo, TicketTo};
use crate::{Engine, Refused};
use anyhow::{Context, bail};
use phx_base::{files, paths, shell};
use phx_domain::notes::{self, Note};
use phx_domain::tickets::{self, Change, Status};
use phx_domain::{agents, flows, model};
use phx_models::choices::CHOICES;
use phx_models::keys::Key;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// What the answer to a question is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Purpose {
    /// The folder that does not exist and was already asked about.
    NewTab(Option<String>),
    Secret(String),
    /// And the model to switch to once the key is good.
    Key(Key, Option<String>),
    NewFlow,
    NewTicket,
    NewNote,
    NewAgent,
    TicketResult(u32, Status),
    Model,
}

impl Purpose {
    pub fn name(&self) -> &'static str {
        match self {
            Self::NewTab(_) => "new tab",
            Self::Secret(_) => "secret",
            Self::Key(Key::Deepseek, _) => "DeepSeek",
            Self::Key(..) => "SandBase",
            Self::NewFlow => "new flow",
            Self::NewTicket => "new ticket",
            Self::NewNote => "new note",
            Self::NewAgent => "new agent",
            Self::TicketResult(..) => "ticket",
            Self::Model => "model",
        }
    }
}

/// Where a file was opened from, which is where closing it goes back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Back {
    Chat,
    Agents,
    Tickets,
    Flows,
    Notes,
}

#[derive(Clone, Debug)]
pub(crate) struct File {
    path: PathBuf,
    back: Back,
    pub label: String,
    pub text: String,
    pub error: Option<String>,
    pub busy: bool,
    /// The text before Claude corrected it.
    pub before: Option<String>,
}

impl File {
    pub fn is_note(&self) -> bool {
        self.back == Back::Notes
    }
    pub fn is_agent(&self) -> bool {
        self.back == Back::Agents
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Open {
    Prompt { purpose: Purpose, title: String, value: String, error: Option<String> },
    File(File),
    Models,
    Agents,
    Tickets { all: bool },
    Flows,
    Notes(Vec<Note>),
    Usage { text: Option<String>, error: Option<String> },
    Report { title: String, text: Option<String> },
}

impl Engine {
    /// Gives a number to this opening, for [`Engine::still`].
    pub(crate) fn show(&mut self, what: Open) -> u64 {
        self.opened += 1;
        self.overlay = Some(what);
        self.opened
    }

    /// What is open, when it is still that one.
    pub(crate) fn still(&mut self, opened: u64) -> Option<&mut Open> {
        if self.opened == opened { self.overlay.as_mut() } else { None }
    }

    pub(crate) fn close_overlay(&mut self) {
        self.opened += 1;
        self.overlay = None;
    }

    pub(crate) fn question(&mut self, purpose: Purpose, title: impl Into<String>, value: impl Into<String>) {
        self.show(Open::Prompt { purpose, title: title.into(), value: value.into(), error: None });
    }

    pub(crate) fn ask_key(&mut self, key: Key, then: Option<String>) {
        let name = if key == Key::Deepseek { "DeepSeek" } else { "SandBase" };
        self.question(Purpose::Key(key, then), format!("{name} API key (stays on this computer, out of the chat)"), "");
    }

    /// Entry `index` of the models; past the last one, a name is asked for.
    pub(crate) fn pick_model(&mut self, index: usize) {
        let Some(choice) = CHOICES.get(index) else {
            return self.question(Purpose::Model, "Model name for this tab (empty = default)", "");
        };
        let key = match choice.id {
            id if model::is_deepseek(id) => Some(Key::Deepseek),
            id if model::is_free(id) => Some(Key::Sandbase),
            _ => None,
        };
        if let Some(key) = key.filter(|k| k.read().is_none()) {
            return self.ask_key(key, Some(choice.id.into()));
        }
        self.close_overlay();
        self.set_model(choice.id);
    }

    // ---- questions

    pub(crate) fn answer(&mut self, text: String) -> Result<(), Refused> {
        let Some(Open::Prompt { purpose, value, error, .. }) = &mut self.overlay else {
            return Err("There is no question open.".into());
        };
        let wrong = |e: String| Some(e);
        let trimmed = text.trim().to_string();
        match purpose.clone() {
            Purpose::NewTab(asked) => {
                // Made only when the same folder is confirmed.
                let done = self.open_tab(&text, asked.as_ref() == Some(&text));
                if let Err(why) = done {
                    let missing = why.starts_with("directory does not exist");
                    let hint = if missing { " · confirm again to create it" } else { "" };
                    self.wrong(format!("{why}{hint}"), Some(text.clone()));
                    if let Some(Open::Prompt { purpose, .. }) = &mut self.overlay {
                        *purpose = Purpose::NewTab(missing.then_some(text));
                    }
                    return Ok(());
                }
                self.close_overlay();
            }
            Purpose::Secret(name) => {
                self.close_overlay();
                self.set_secret(&name, &text);
            }
            Purpose::Key(key, then) => {
                *error = wrong("checking the key…".into());
                let opened = self.opened;
                let checked = trimmed.clone();
                self.after(async move { key.problem(&checked).await }, move |e, problem| {
                    if e.still(opened).is_none() {
                        return;
                    }
                    match problem {
                        Some(problem) => e.wrong(problem.into(), None),
                        None => e.save_key(key, &trimmed, then),
                    }
                });
            }
            Purpose::NewFlow => self.made(flows::create(&trimmed), Back::Flows, text),
            Purpose::NewAgent => self.made(agents::create(&trimmed), Back::Agents, text),
            Purpose::NewNote => self.made(notes::create(&notes::folder(), &trimmed), Back::Notes, text),
            Purpose::NewTicket => {
                if trimmed.is_empty() {
                    *value = text;
                    *error = wrong("give the ticket a title".into());
                    return Ok(());
                }
                let project = paths::base_name(&self.tab().cwd);
                match tickets::open(&tickets::folder(), &trimmed, "", &project) {
                    Ok(ticket) => {
                        tokio::spawn({
                            let path = ticket.path.clone();
                            async move { phx_sync::push_ticket(&path).await }
                        });
                        self.reload_tickets();
                        self.edit(ticket.path, Back::Tickets);
                    }
                    Err(e) => self.wrong(format!("could not open the ticket: {e}"), Some(text)),
                }
            }
            Purpose::TicketResult(id, status) => {
                self.set_ticket(id, status, Some(trimmed).filter(|t| !t.is_empty()));
                self.show(Open::Tickets { all: false });
            }
            Purpose::Model => {
                self.close_overlay();
                self.set_model(&trimmed);
            }
        }
        Ok(())
    }

    fn wrong(&mut self, why: String, typed: Option<String>) {
        if let Some(Open::Prompt { value, error, .. }) = &mut self.overlay {
            *error = Some(why);
            *value = typed.unwrap_or(std::mem::take(value));
        }
    }

    /// A new file opens for its text to be written.
    fn made(&mut self, made: std::io::Result<PathBuf>, back: Back, typed: String) {
        match made {
            Ok(path) => {
                self.reload();
                self.edit(path, back);
            }
            Err(e) => self.wrong(e.to_string(), Some(typed)),
        }
    }

    fn save_key(&mut self, key: Key, text: &str, then: Option<String>) {
        if let Err(e) = key.save(text) {
            return self.wrong(format!("could not save the key: {e}"), None);
        }
        self.close_overlay();
        self.models.0 = None;
        self.info(format!("key saved to {} (only you can read it)", paths::tilde(&key.file())));
        // The next key check happens at the next message: what was refused for lack of a key may go now.
        match then {
            Some(model) => self.set_model(&model),
            None if key == Key::Deepseek => self.info("use /deepclaude pro or /deepclaude flash in this tab"),
            None => self.info("pick DeepSeek free in /model to use it in this tab"),
        }
    }

    // ---- files

    pub(crate) fn edit(&mut self, path: PathBuf, back: Back) {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let name = paths::base_name(&path);
                let label = if back == Back::Notes { name.trim_end_matches(".md").into() } else { name };
                self.show(Open::File(File { path, back, label, text, error: None, busy: false, before: None }));
            }
            Err(e) => self.error(format!("could not read {}: {e}", paths::tilde(&path))),
        }
    }

    pub(crate) fn file(&mut self, what: FileDo, text: String) -> Result<(), Refused> {
        let Some(Open::File(file)) = &mut self.overlay else { return Err("There is no file open.".into()) };
        match what {
            FileDo::Close => {
                let back = file.back;
                self.go_back(back);
            }
            FileDo::Save => {
                file.text = text;
                if let Err(e) = files::write(&file.path, &file.text) {
                    file.error = Some(format!("could not save: {e}"));
                    return Ok(());
                }
                file.error = None;
                let (path, back) = (file.path.clone(), file.back);
                self.saved_file(path, back);
            }
            FileDo::Restore => {
                if let Some(before) = file.before.take() {
                    (file.text, file.error) = (before, None);
                }
            }
            FileDo::Fix if file.busy || !file.is_note() => {}
            FileDo::Fix => {
                (file.text, file.busy, file.error) = (text.clone(), true, None);
                let opened = self.opened;
                self.after(correct(text), move |e, corrected| {
                    let Some(Open::File(file)) = e.still(opened) else { return };
                    file.busy = false;
                    match corrected {
                        Ok(text) => file.before = Some(std::mem::replace(&mut file.text, text)),
                        Err(why) => file.error = Some(why.to_string()),
                    }
                });
            }
        }
        Ok(())
    }

    fn go_back(&mut self, back: Back) {
        self.reload();
        match back {
            Back::Chat => self.close_overlay(),
            Back::Agents => drop(self.show(Open::Agents)),
            Back::Tickets => drop(self.show(Open::Tickets { all: false })),
            Back::Flows => drop(self.show(Open::Flows)),
            Back::Notes => drop(self.show(Open::Notes(notes::list(&notes::folder())))),
        }
    }

    fn saved_file(&mut self, path: PathBuf, back: Back) {
        // A note stays open: it is written little by little.
        if back == Back::Notes {
            return;
        }
        let in_use = self.agent().is_some_and(|a| a.path == path);
        self.go_back(back);
        let applies = back == Back::Chat || back == Back::Flows || in_use;
        if back == Back::Tickets {
            let path = path.clone();
            tokio::spawn(async move { phx_sync::push_ticket(&path).await });
        } else if applies {
            self.restart_idle_sessions();
        }
        let when = if applies { " · applies from the next message" } else { "" };
        self.info(format!("{} saved{when}", paths::tilde(&path)));
    }

    // ---- tickets

    pub(crate) fn ticket(&mut self, id: u32, to: TicketTo) -> Result<(), Refused> {
        if to == TicketTo::New {
            self.question(Purpose::NewTicket, "Ticket title", "");
            return Ok(());
        }
        let ticket = tickets::list(&tickets::folder(), None).into_iter().find(|t| t.id == id);
        let ticket = ticket.ok_or("Ticket not found.")?;
        let status = match to {
            TicketTo::Done => Status::Done,
            TicketTo::Cancelled => Status::Cancelled,
            TicketTo::Open => {
                self.set_ticket(id, Status::Open, None);
                self.show(Open::Tickets { all: false });
                return Ok(());
            }
            TicketTo::Edit | TicketTo::New => {
                self.edit(ticket.path, Back::Tickets);
                return Ok(());
            }
        };
        let what = if status == Status::Done { "solution" } else { "reason for cancelling" };
        let title = format!("#{id} {what} in one sentence (empty = none)");
        self.question(Purpose::TicketResult(id, status), title, ticket.result);
        Ok(())
    }

    fn set_ticket(&mut self, id: u32, status: Status, result: Option<String>) {
        let change = Change { status: Some(status), result: result.clone(), ..Default::default() };
        let ticket = match tickets::update(&tickets::folder(), id, change) {
            Ok(Some(ticket)) => ticket,
            Ok(None) => return self.error(format!("ticket #{id} is gone")),
            Err(e) => return self.error(format!("could not update ticket #{id}: {e}")),
        };
        let path = ticket.path.clone();
        tokio::spawn(async move { phx_sync::push_ticket(&path).await });
        self.reload_tickets();
        self.info(format!("#{id} {} → {}", ticket.title, status.name()));
        // With the next message, so that Claude does not open or do it again.
        let result = result.map(|r| format!(": {r}")).unwrap_or_default();
        self.tab_mut().pending_context.push(format!(
            "[The user marked ticket #{id} \"{}\" as {}{result}.]",
            ticket.title,
            status.name()
        ));
        self.raise_flows(self.active, status, (id, ticket.title));
    }
}

/// Claude as a proofreader, in a process of its own: no tools, and nothing kept.
async fn correct(text: String) -> anyhow::Result<String> {
    let mut command = shell::command("claude");
    command.args(["-p", "--model", "sonnet", "--no-session-persistence", "--safe-mode", "--tools", ""]);
    command.args(["--system-prompt", notes::PROOFREADER]).current_dir(std::env::temp_dir());
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("could not run claude")?;
    let mut stdin = child.stdin.take().context("claude takes no text")?;
    let work = async {
        let write = async move {
            let _ = stdin.write_all(text.as_bytes()).await;
        };
        tokio::join!(write, child.wait_with_output()).1
    };
    let out =
        tokio::time::timeout(Duration::from_secs(120), work).await.context("Claude took too long to answer")??;
    let fixed = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || fixed.is_empty() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("{}", if why.is_empty() { "Claude returned no text" } else { phx_base::text::head(&why, 200) });
    }
    Ok(fixed)
}
