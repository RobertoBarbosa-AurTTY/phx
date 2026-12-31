//! Tabs, conversations and the settings a click changes.
use crate::settings::EFFORTS;
use crate::{Engine, MAX_TABS, Refused, saved_conversations};
use phx_base::{env, paths, shell};
use phx_domain::state::{Agent, Block, Mode, Tab};
use phx_domain::{edits, fences, history, model, tickets, work};
use phx_models::choices;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::oneshot;

const WAIT: &str = "wait for the answer to finish (or stop it) first";
const AGENTS_WORK: &str = "agents are still working: wait for them, or /new to drop them";

impl Engine {
    // ---- conversations

    pub(crate) fn new_conversation(&mut self) {
        if self.tab().busy {
            return self.info(WAIT);
        }
        let i = self.active;
        self.stop_session(i);
        self.forget_copy(i);
        self.tab_mut().new_conversation();
        self.refresh_tab(i);
    }

    /// Shows a saved conversation of the folder in use; the next message goes on with it.
    pub(crate) fn open_conversation(&mut self, id: &str) -> Result<(), Refused> {
        if self.tab().session_id.as_deref() == Some(id) {
            return Ok(());
        }
        if self.tab().busy {
            return Err(WAIT.into());
        }
        let cwd = self.tab().cwd.clone();
        let messages = history::messages(&cwd, id);
        if messages.is_empty() {
            return Err("This conversation is no longer saved on this computer.".into());
        }
        let i = self.active;
        self.stop_session(i);
        self.forget_copy(i);
        let usage = history::saved_usage(&cwd, id);
        self.tab_mut().open_conversation(id.into(), messages, usage);
        self.refresh_tab(i);
        Ok(())
    }

    /// One of any folder: it opens in that folder's tab, on a model that can go on with it.
    pub(crate) fn open_any(&mut self, id: &str) -> Result<(), Refused> {
        let found = saved_conversations(true).into_iter().find(|c| c.head.id == id);
        let found = found.ok_or("This conversation is no longer saved on this computer.")?;
        if found.head.cwd != self.tab().cwd {
            self.open_tab(&found.head.cwd.to_string_lossy(), false)?;
        }
        self.open_conversation(id)?;
        let now = self.tab().model_name().to_string();
        let is_grok = model::agent_of(Some(id), None) == Some(Agent::Grok);
        let wanted = if found.head.model.contains('/') {
            Some("free".to_string())
        } else if found.head.model.starts_with("deepseek") {
            Some(model::normalize(&found.head.model))
        } else if is_grok != model::is_grok(&now) {
            Some(if is_grok { "grok" } else { model::ORCHESTRATOR }.to_string())
        } else {
            None
        };
        if let Some(wanted) = wanted.filter(|w| *w != now) {
            self.set_model(&wanted);
        }
        Ok(())
    }

    /// phx's copy, its note in the memory, and what Claude Code or Grok still keep.
    pub(crate) fn trash_conversation(&mut self, id: String, done: oneshot::Sender<Result<(), Refused>>) {
        let open = self.tabs.iter().position(|t| t.session_id.as_deref() == Some(&id));
        if open.is_some_and(|i| self.tabs[i].working()) {
            return drop(done.send(Err(WAIT.into())));
        }
        let mut files: Vec<PathBuf> = vec![];
        if let Some(c) = saved_conversations(true).iter().find(|c| c.head.id == id) {
            files.push(c.file.clone());
            files.extend(c.notes());
            files.extend(history::session_files(&c.head.cwd, &id));
        }
        // Before the files go: its program could write them again.
        if let Some(i) = open {
            self.stop_session(i);
        }
        self.after(async move { files.is_empty() || shell::trash(&files).await }, move |e, moved| {
            if !moved {
                return drop(done.send(Err("Could not move the conversation to the trash (gio trash).".into())));
            }
            if let Some(i) = e.tabs.iter().position(|t| t.session_id.as_deref() == Some(&id)) {
                e.forget_copy(i);
                e.tabs[i].new_conversation();
            }
            let _ = done.send(Ok(()));
        });
    }

    /// Puts back the files changed in the turn that starts at `first`, and tells the model.
    pub(crate) fn undo_turn(&mut self, first: &str) {
        if self.tab().busy {
            return self.info(WAIT);
        }
        let done = edits::restore_turn(&self.tab().blocks, first, &self.tab().cwd);
        let tab = self.tab_mut();
        if !done.undone.is_empty() {
            for id in &done.undone {
                tab.change_tool(id, |b| b.undone = true);
            }
            let files = done.files.join(", ");
            tab.pending_context.push(format!(
                "[The user undid your last changes; these files went back to their previous state: {files}]"
            ));
            self.info(format!("undone: {files}"));
        }
        if !done.skipped.is_empty() {
            self.error(format!("not undone (the file changed since): {}", done.skipped.join(", ")));
        }
    }

    /// The user's version of code in the chat; the model hears of it with the next message.
    pub(crate) fn rewrite(&mut self, id: &str, n: Option<usize>, text: &str) -> Result<(), Refused> {
        let tab = self.tab_mut();
        let cwd = tab.cwd.clone();
        let block = tab.blocks.iter_mut().find(|b| b.id() == id).ok_or("This message is gone.")?;
        let what = match (Arc::make_mut(block), n) {
            (Block::Text(answer), Some(n)) => {
                answer.text = fences::replace_code(&answer.text, n, text).ok_or("This code is gone.")?;
                "adjusted a code block of your answer. Their version:".to_string()
            }
            (Block::Tool(tool), None) => {
                edits::rewrite_edit(tool, &cwd, text)?;
                let file = tool.input.get("file_path").and_then(|f| f.as_str()).unwrap_or_default();
                format!("edited {} after your change. The snippet is now:", paths::relative_to(&cwd, file.as_ref()))
            }
            _ => return Err("This cannot be edited.".into()),
        };
        tab.pending_context.push(format!("[The user manually {what}\n```\n{text}\n```]"));
        Ok(())
    }

    // ---- tabs

    pub(crate) fn switch_tab(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.active = i;
            self.tabs[i].unread = false;
            self.reload();
        }
    }

    /// Opens a folder, seen from the one in use; one already open is only shown.
    pub(crate) fn open_tab(&mut self, folder: &str, create: bool) -> Result<(), Refused> {
        let typed = Some(folder.trim()).filter(|f| !f.is_empty()).unwrap_or(".");
        let dir = paths::resolve(&self.tab().cwd, &paths::expand_home(typed));
        if !dir.exists() {
            if !create {
                return Err(format!("directory does not exist: {}", dir.display()));
            }
            std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        }
        if !dir.is_dir() {
            return Err(format!("not a directory: {}", dir.display()));
        }
        if let Some(i) = self.tabs.iter().position(|t| t.cwd == dir) {
            self.switch_tab(i);
            return Ok(());
        }
        if self.tabs.len() >= MAX_TABS {
            return Err(format!("{MAX_TABS} tabs are open: close one first"));
        }
        self.tabs.push(Tab::new(dir, Some(self.settings.model.clone())));
        let i = self.tabs.len() - 1;
        self.refresh_tab(i);
        self.switch_tab(i);
        Ok(())
    }

    pub(crate) fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            return self.info("this is the only open tab");
        }
        self.save_conversations();
        self.stop_session(i);
        let tab = self.tabs.remove(i);
        self.forget_tab(&tab);
        self.forget_flows(&tab.id);
        if self.active > i || self.active == self.tabs.len() {
            self.active -= 1;
        }
        self.switch_tab(self.active);
    }

    // ---- settings

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        let tab = self.tab();
        if tab.mode == mode {
            return;
        }
        if tab.busy {
            return self.info(WAIT);
        }
        if tab.working() {
            return self.info(AGENTS_WORK);
        }
        self.stop_session(self.active);
        self.tab_mut().mode = mode;
    }

    /// Of this tab only. Empty: what new tabs open on.
    pub(crate) fn set_model(&mut self, name: &str) {
        let tab = self.tab();
        if tab.busy {
            return self.info(WAIT);
        }
        if tab.working() {
            return self.info(AGENTS_WORK);
        }
        let next = if name.trim().is_empty() { self.settings.model.clone() } else { model::normalize(name) };
        if next.eq_ignore_ascii_case("deepclaude") {
            return self.error("use /deepclaude pro or /deepclaude flash");
        }
        if !model::is_known(&next) {
            return self.error(format!("unknown model: {next} (use Claude, DeepClaude, Grok, DeepSeek or free)"));
        }
        let was_grok = model::agent_of(tab.session_id.as_deref(), None) == Some(Agent::Grok);
        if tab.session_id.is_some() && was_grok != model::is_grok(&next) {
            let outside = model::is_grok(&next) || model::is_deepseek(&next) || model::is_free(&next);
            self.info(if outside && work::is_work(&self.tab().cwd) {
                "this is a work project (/work): the conversation above is not sent to this model"
            } else {
                "the next message takes this conversation along: it goes on from where it stopped"
            });
        }
        self.stop_session(self.active);
        self.info(format!("model for this tab: {} (applies from the next message)", choices::label(&next)));
        self.tab_mut().pick_model(Some(next));
    }

    /// `None`: the default style.
    pub(crate) fn set_agent(&mut self, id: Option<&str>) {
        if self.tab().busy {
            return self.info(WAIT);
        }
        self.reload_agents();
        let agent = id.and_then(|id| self.agents.iter().find(|a| a.id == id)).cloned();
        if let (Some(id), None) = (id, &agent) {
            return self.error(format!("agent \"{id}\" not found · /agents lists the available ones"));
        }
        let (name, model, effort) = match agent {
            Some(a) => (a.name, a.model, a.effort),
            None => ("default (concise)".into(), None, None),
        };
        self.settings.agent = id.map(Into::into);
        // What it names comes with it; both can be changed afterwards.
        if let Some(model) = model.filter(|m| model::is_known(m)) {
            self.tab_mut().pick_model(Some(model));
        }
        if let Some(effort) = effort.filter(|e| EFFORTS.contains(&e.as_str())) {
            self.settings.effort = effort;
        }
        // The prompt is fixed when a conversation starts: changing it halfway would lose what the provider has in cache.
        let applies = if self.tab().blocks.is_empty() {
            self.restart_idle_sessions();
            "applies from the next message"
        } else {
            "applies from a new conversation (/new)"
        };
        self.info(format!("agent: {name} · {applies}"));
    }

    pub(crate) fn set_effort(&mut self, level: &str) {
        if !EFFORTS.contains(&level) {
            return self.error("usage: /effort low | medium | high");
        }
        self.settings.effort = level.into();
        self.restart_idle_sessions();
        self.info(format!("effort: {level}{}", if level == "low" { " (economical)" } else { "" }));
    }

    pub(crate) fn set_redact(&mut self, on: bool) {
        self.settings.redact = on;
        self.restart_idle_sessions();
        if on {
            self.info("filter on: secrets, .env values and personal data are masked; Claude does not read .env");
        } else {
            self.error("filter off: text goes as is (careful with production logs)");
        }
    }

    pub(crate) fn set_tickets(&mut self, on: bool) {
        self.settings.tickets = on;
        self.restart_idle_sessions();
        self.info(if on {
            format!("tickets on: Claude records requests in {}", paths::tilde(&tickets::folder()))
        } else {
            "tickets off: Claude does not record requests".into()
        });
    }

    pub(crate) fn set_prune(&mut self, on: bool) {
        self.settings.prune = on;
        self.restart_idle_sessions();
        self.info(if on {
            "economy on: on the free model, old tool outputs become one line before each request"
        } else {
            "economy off: the free model gets the full history again"
        });
    }

    /// Goes to the environment of the model's commands and nowhere else: the chat gets only its name.
    pub(crate) fn set_secret(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        env::set_secret(name, value);
        self.restart_idle_sessions();
        self.tab_mut().pending_context.push(format!(
            "[The user provided a secret in the environment variable ${name}. Use ${name} in commands, without printing, reading or showing its value.]"
        ));
        self.info(format!("${name} available to Claude, without the value going through the chat"));
    }

    /// Marks the folder as work: its code does not go to DeepSeek.
    pub(crate) fn set_work(&mut self, on: bool) {
        let cwd = self.tab().cwd.clone();
        if let Err(e) = phx_domain::work::set_work(&cwd, on) {
            return self.error(format!("could not mark the project: {e}"));
        }
        for i in 0..self.tabs.len() {
            // Even one that works now: until it starts again it could still hand code over.
            if self.tabs[i].cwd.starts_with(&cwd) && !self.tabs[i].working() {
                self.stop_session(i);
            } else if self.tabs[i].cwd.starts_with(&cwd) && on {
                self.interrupt(i);
                self.stop_session(i);
                self.tabs[i].apply(phx_domain::session::SessionEvent::Exit { error: None }, Default::default());
            }
        }
        self.info(if on {
            "work project: code from here does not go to DeepSeek (delegate_code off) · /work off undoes it"
        } else {
            "personal project: the orchestrator may delegate code to DeepSeek again"
        });
    }

    /// The message a reply quotes.
    pub(crate) fn quoted(&self, block_id: &str) -> Option<phx_domain::state::Quote> {
        let block: &Block = self.tab().blocks.iter().find(|b| b.id() == block_id)?;
        phx_domain::reply::quote_of(block)
    }
}

/// The image an answer points to: a whole path, `~/…`, `file://…`, or one inside the folder or the session of the tab.
pub(crate) fn image_file(src: &str, tab: &Tab) -> Option<PathBuf> {
    let src = src.trim().trim_start_matches('<').trim_end_matches('>');
    let src = src.strip_prefix("file://").unwrap_or(src);
    let known = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
    let extension = Path::new(src).extension()?.to_string_lossy().to_lowercase();
    if src.contains("://") || !known.contains(&extension.as_str()) {
        return None;
    }
    let session =
        tab.session_id.as_deref().and_then(|id| id.strip_prefix(model::GROK_PREFIX)).and_then(history::grok_folder);
    let mut places = std::iter::once(tab.cwd.clone()).chain(session);
    places.find_map(|root| Some(paths::resolve(&root, &paths::expand_home(src))).filter(|p| p.is_file()))
}
