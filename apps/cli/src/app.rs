//! The state of the terminal and what each action does. The conversation is the engine's; here is only what is of this
//! screen: what has the keyboard, what is being written, what is open and how far it was scrolled.
use crate::clipboard;
use crate::editor::{Editor, Token};
use crate::images::{Attachment, Preview, Previews, Thumb};
use crate::learning::{Data, bench};
use crate::overlays::learning::{Learning, PANELS, Panel};
use crate::overlays::{self, Entry, HistoryTab, Own, reader};
use crate::screen::Screen;
use crate::state::State;
use crate::text::one_line;
use crate::theme::Theme;
use crate::view::chat::{Cache, sent_code};
use crate::view::code::{Code, CodeEdit, Target, lang_of};
use crate::view::logs::{Detail, LogsView, printed};
use crate::view::select::{Point, Selection};
use crate::view::sidebar::Conversation;
use phx_base::{paths, shell};
use phx_domain::state::{Block, Mode, Quote};
use phx_domain::tickets::{self, Ticket};
use phx_domain::{edits, fences, reply};
use phx_engine::settings::{self, EFFORTS};
use phx_engine::wire::{Ask, Choice, FileDo, Overlay, Patch, TicketTo};
use phx_engine::{AgentFile, Handle};
use phx_pages::library::{self, Book};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// What to do with the result of work that ran apart.
pub type Later = Box<dyn FnOnce(&mut App) + Send>;

/// What has the keyboard when nothing is open over the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Input,
    Sidebar,
    Chat,
    Logs,
}

/// The next message of a tab.
#[derive(Default)]
pub struct Compose {
    pub editor: Editor,
    pub pictures: Vec<Attachment>,
    pub reply: Option<Quote>,
    /// The sent message this one replaces.
    pub editing: Option<String>,
    pub aside: bool,
}

#[derive(Default)]
pub struct Suggest {
    pub token: Option<Token>,
    pub items: Vec<(String, String)>,
    pub index: usize,
    /// The word where it was closed.
    dismissed: Option<usize>,
}

/// How long the second esc has to stop the answer.
const ESC_AGAIN: Duration = Duration::from_secs(3);

pub struct App {
    pub engine: Handle,
    later: UnboundedSender<Later>,
    pub state: State,
    pub theme: Theme,
    pub size: (usize, usize),
    /// As last drawn.
    pub screen: Screen,
    pub focus: Focus,
    pub tick: usize,
    pub quit: bool,
    /// When esc was pressed during an answer, and in which tab.
    esc_at: Option<(Instant, String)>,
    /// Starts again after leaving.
    pub restart: bool,
    /// Neovim, with this file (or none), is to be opened.
    pub nvim: Option<String>,
    /// Why focus mode has phx covered.
    pub lock: Option<String>,

    composes: HashMap<String, Compose>,
    nothing: Compose,
    /// Long texts pasted, by the mark that stands for them.
    pastes: Vec<(String, String)>,
    /// What was sent, the last first, and where the arrows are in it.
    sent: Vec<String>,
    pub sent_at: Option<usize>,
    pub suggest: Suggest,

    pub own: Option<Own>,
    pub index: usize,
    pub answer: Editor,
    pub file: Option<Code>,
    entries: OnceCell<Vec<Entry>>,
    /// The last line of a measurement, which goes on with its panel closed.
    pub measuring: Option<String>,
    /// The ticket to mark when the list opens.
    wanted_ticket: Option<u32>,

    pub scroll: usize,
    pub selected: Option<String>,
    pub copied: Option<String>,
    pub expanded: HashSet<String>,
    pub edit: Option<CodeEdit>,
    pub follow_cursor: bool,
    pub selection: Option<Selection>,
    pub anchor: Option<Point>,
    pub cache: Cache,
    pub previews: Previews,
    pub logs: LogsView,

    pub sidebar: bool,
    pub conversations: Vec<Conversation>,
    pub confirm: Option<String>,
    pub agents: Vec<AgentFile>,
    pub tickets: Vec<Ticket>,
    pub books: Vec<Book>,
    containers: Vec<String>,
}

impl App {
    pub fn new(engine: Handle, later: UnboundedSender<Later>, state: State, size: (usize, usize)) -> Self {
        let mut app = Self {
            engine,
            later,
            theme: Theme::named(&state.app.theme),
            state,
            size,
            screen: Screen::default(),
            focus: Focus::Input,
            tick: 0,
            quit: false,
            esc_at: None,
            restart: false,
            nvim: None,
            lock: None,
            composes: HashMap::new(),
            nothing: Compose::default(),
            pastes: vec![],
            sent: vec![],
            sent_at: None,
            suggest: Suggest::default(),
            own: None,
            index: 0,
            answer: Editor::default(),
            file: None,
            entries: OnceCell::new(),
            measuring: None,
            wanted_ticket: None,
            scroll: 0,
            selected: None,
            copied: None,
            expanded: HashSet::new(),
            edit: None,
            follow_cursor: false,
            selection: None,
            anchor: None,
            cache: Cache::default(),
            previews: Previews::default(),
            logs: LogsView::default(),
            sidebar: settings::sidebar(),
            conversations: vec![],
            confirm: None,
            agents: vec![],
            tickets: vec![],
            books: vec![],
            containers: vec![],
        };
        app.reload_tickets();
        app.reload_conversations();
        app.after(tokio::task::spawn_blocking(library::books), |app, books| {
            if let Ok(Ok(books)) = books {
                app.books = books;
            }
        });
        app.after(phx_engine::logs::containers(), |app, found| app.containers = found);
        app
    }

    /// Runs apart, and comes back with the result.
    pub fn after<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        let later = self.later.clone();
        tokio::spawn(async move {
            let done = work.await;
            // Nobody waits for it when phx is closing.
            let _ = later.send(Box::new(move |app| then(app, done)));
        });
    }

    pub fn error(&self, text: impl Into<String>) {
        self.engine.notice(text, true);
    }

    /// Something moves by itself on the screen.
    pub fn animated(&self) -> bool {
        self.lock.is_none()
            && (self.state.blocks.is_empty()
                || self.measuring.is_some()
                || self.state.app.tabs.iter().any(|t| t.busy)
                || self.working())
    }

    /// The tab, or an agent it started.
    pub fn working(&self) -> bool {
        let agents = |b: &Block| matches!(b, Block::Team(t) if t.agents.iter().any(|a| a.status == phx_domain::state::RunStatus::Running));
        self.state.tab.busy || self.state.blocks.iter().any(|b| agents(b))
    }

    /// Draws again, and starts the pictures that were missing.
    pub fn layout(&mut self) {
        self.screen = Screen::build(self);
        self.scroll = self.screen.scroll;
        self.follow_cursor = false;
        for key in self.previews.take_wanted() {
            let engine = self.engine.clone();
            let source = key.clone();
            let made = async move {
                let found = match source.split_once(':') {
                    Some(("sent", id)) => {
                        let image = engine.picture(id.into()).await?;
                        tokio::task::spawn_blocking(move || Thumb::of_message(&image)).await.ok()?
                    }
                    _ => {
                        let path = engine.image_file(source.splitn(3, ':').nth(2)?.into()).await?;
                        tokio::task::spawn_blocking(|| Thumb::of_answer(&std::fs::read(path).ok()?)).await.ok()?
                    }
                };
                Some(found.map_or(Preview::Unreadable, Preview::Ready))
            };
            self.after(made, move |app, made| app.previews.ready(key, made.unwrap_or(Preview::Missing)));
        }
    }

    // ---- what the engine says

    pub fn patch(&mut self, patch: Patch) {
        let before = (
            self.state.tab.id.clone(),
            self.state.tab.session_id.clone(),
            self.state.tab.busy,
            self.state.tab.cwd.clone(),
        );
        let (tickets, overlay) = (patch.tickets.is_some(), patch.overlay.is_some());
        let old = if overlay { self.state.overlay.clone() } else { None };
        self.state.apply(patch);
        self.entries.take();
        self.theme = Theme::named(&self.state.app.theme);
        let tab = &self.state.tab;
        let (other, folder) = (tab.id != before.0, tab.cwd != before.3);
        if other || tab.session_id != before.1 || (before.2 && !tab.busy) {
            self.reload_conversations();
        }
        if other {
            (self.scroll, self.selected, self.selection, self.edit) = (0, None, None, None);
            self.suggest = Suggest::default();
        }
        if tickets || folder {
            self.reload_tickets();
        }
        if overlay {
            self.overlay_changed(old.as_ref());
        }
        if self.state.logs.is_none() {
            self.logs = LogsView::default();
            if self.focus == Focus::Logs {
                self.focus = Focus::Input;
            }
        }
        // The request was answered, or its turn ended.
        let asks = self.state.tab.permission.as_ref().map(|p| p.tool_id.as_str());
        if matches!(&self.edit, Some(CodeEdit { target: Target::Permission { tool }, .. }) if asks != Some(tool)) {
            self.edit = None;
        }
    }

    fn overlay_changed(&mut self, old: Option<&Overlay>) {
        let new = self.state.overlay.clone();
        if new.is_some() {
            self.own = None;
        }
        let same = old.zip(new.as_ref()).is_some_and(|(a, b)| std::mem::discriminant(a) == std::mem::discriminant(b));
        if !same {
            self.index = 0;
            self.file = None;
        }
        match new {
            Some(Overlay::Models) if !same => {
                let model = &self.state.tab.model;
                let models = &self.state.app.models;
                self.index = models.iter().position(|m| m.id == model).unwrap_or(models.len());
            }
            Some(Overlay::Agents) => {
                let engine = self.engine.clone();
                self.after(async move { engine.agents().await }, move |app, agents| {
                    app.agents = agents;
                    if !same {
                        let used = &app.state.app.agent.id;
                        app.index = app.agents.iter().position(|a| a.id == *used).map_or(0, |i| i + 1);
                    }
                });
            }
            Some(Overlay::Tickets { all }) => {
                if !matches!(old, Some(Overlay::Tickets { all: before }) if *before == all) {
                    self.index = 0;
                }
                if let Some(id) = self.wanted_ticket.take() {
                    let shown = overlays::shown_tickets(&self.tickets, all);
                    self.index = shown.iter().position(|t| t.id == id).unwrap_or(0);
                }
            }
            Some(Overlay::Prompt { title, value, .. }) => {
                let kept = matches!(old, Some(Overlay::Prompt { title: t, .. }) if *t == title);
                if !kept {
                    self.answer = Editor::at_end(value);
                }
            }
            Some(Overlay::File { label, text, .. }) => {
                let kept = matches!(old, Some(Overlay::File { label: l, .. }) if *l == label);
                match &mut self.file {
                    // Saved, or given to be corrected: what is written now may be ahead.
                    Some(file) if kept => {
                        let before = if let Some(Overlay::File { text, .. }) = old { text.as_str() } else { "" };
                        if text != before && text != file.editor.value {
                            file.editor = Editor::at_start(text.clone());
                        }
                        file.original = text;
                    }
                    _ => self.file = Some(Code::new(text, "md", label)),
                }
            }
            _ => {}
        }
    }

    fn reload_tickets(&mut self) {
        let project = paths::base_name(self.state.tab.cwd.as_ref());
        self.tickets = tickets::list(&tickets::folder(), Some(&project));
        let last = self.tickets.len().saturating_sub(1);
        if matches!(self.state.overlay, Some(Overlay::Tickets { .. })) {
            self.index = self.index.min(last);
        }
    }

    fn reload_conversations(&self) {
        let engine = self.engine.clone();
        self.after(async move { engine.conversations(String::new()).await }, |app, all| {
            let here = all.list.into_iter().filter(|c| c.cwd == all.cwd);
            app.conversations = here.map(|c| Conversation { id: c.id, title: c.title, at: c.mtime }).collect();
        });
    }

    // ---- the message box

    pub fn compose(&self) -> &Compose {
        self.composes.get(&self.state.tab.id).unwrap_or(&self.nothing)
    }

    pub fn compose_mut(&mut self) -> &mut Compose {
        self.composes.entry(self.state.tab.id.clone()).or_default()
    }

    /// The message being edited, while it is on the screen.
    pub fn editing(&self) -> Option<&str> {
        self.compose().editing.as_deref().filter(|id| self.state.block(id).is_some())
    }

    /// The box changed: the word being typed may have suggestions.
    pub fn typed(&mut self) {
        let token = self.compose().editor.token();
        if token == self.suggest.token {
            return;
        }
        self.suggest.index = 0;
        self.suggest.token = token.clone();
        let Some(token) = token else {
            self.suggest = Suggest::default();
            return;
        };
        if self.suggest.dismissed == Some(token.start) {
            return;
        }
        if token.kind == '@' {
            let (engine, query) = (self.engine.clone(), token.query.clone());
            return self.after(async move { engine.files(&query).await }, move |app, files| {
                if app.suggest.token.as_ref() == Some(&token) {
                    app.suggest.items = files.into_iter().map(|f| (format!("@{f}"), String::new())).collect();
                }
            });
        }
        let query = token.query.to_lowercase();
        let mut found: Vec<_> = self.state.commands.iter().filter(|c| c.name.to_lowercase().contains(&query)).collect();
        found.sort_by_key(|c| !c.name.starts_with(&query));
        self.suggest.items = found.iter().take(8).map(|c| (format!("/{}", c.name), c.description.clone())).collect();
    }

    pub fn dismiss_suggestions(&mut self) {
        let start = self.suggest.token.take().map(|t| t.start);
        self.suggest = Suggest { dismissed: start, ..Suggest::default() };
        self.suggest.token = self.compose().editor.token();
    }

    /// False when the word already is what was suggested.
    pub fn accept_suggestion(&mut self) -> bool {
        let (Some(token), Some((label, _))) = (&self.suggest.token, self.suggest.items.get(self.suggest.index)) else {
            return false;
        };
        if format!("{}{}", token.kind, token.query) == *label {
            return false;
        }
        let (start, text) = (token.start, format!("{label} "));
        self.compose_mut().editor.replace_token(start, &text);
        self.typed();
        true
    }

    /// A long text becomes a mark, and goes whole when the message is sent.
    pub fn paste(&mut self, text: &str) {
        let lines = text.split('\n').count();
        let mut text = text.to_string();
        if lines > 10 || text.chars().count() > 1000 {
            let mark = format!("[pasted #{} · {lines} lines]", self.pastes.len() + 1);
            self.pastes.push((mark.clone(), std::mem::replace(&mut text, mark)));
        }
        self.focus = Focus::Input;
        self.compose_mut().editor.insert(&text);
        self.typed();
    }

    /// A picture in the clipboard goes with the message; a text is pasted.
    pub fn paste_clipboard(&self) {
        let tab = self.state.tab.id.clone();
        let read = async {
            match clipboard::picture().await {
                Some(picture) => (Some(picture), None),
                None => (None, clipboard::text().await),
            }
        };
        self.after(read, move |app, (picture, text)| match (picture, text) {
            (Some(picture), _) => {
                app.composes.entry(tab).or_default().pictures.push(picture);
                app.focus = Focus::Input;
            }
            (_, Some(text)) => app.paste(&text.replace("\r\n", "\n").replace('\r', "\n")),
            _ => app.error("clipboard empty or unavailable · install wl-clipboard (Wayland) or xclip (X11)"),
        });
    }

    /// Up and down in what was sent before.
    pub fn recall(&mut self, older: bool) {
        self.sent_at = match (self.sent_at, older) {
            (None, true) => (!self.sent.is_empty()).then_some(0),
            (Some(i), true) => Some((i + 1).min(self.sent.len() - 1)),
            (None | Some(0), false) => None,
            (Some(i), false) => Some(i - 1),
        };
        let text = self.sent_at.map(|i| self.sent[i].clone()).unwrap_or_default();
        self.compose_mut().editor = Editor::at_end(text);
        self.suggest = Suggest::default();
    }

    pub fn submit(&mut self) {
        let tab = self.state.tab.id.clone();
        let shown = self.compose().editor.value.clone();
        let text = self.pastes.iter().fold(shown.clone(), |t, (mark, whole)| t.replace(mark, whole));
        if text.trim().is_empty() && self.compose().pictures.is_empty() {
            if self.state.tab.held {
                self.engine.tell(Ask::Resume { tab });
            }
            return;
        }
        let edit_of = self.editing().map(str::to_string);
        if edit_of.is_some() && self.state.tab.busy {
            return self.error("stop the answer (or wait) before sending an edited message");
        }
        self.sent.retain(|s| *s != shown);
        self.sent.insert(0, shown.clone());
        self.sent.truncate(100);
        self.sent_at = None;
        self.suggest = Suggest::default();
        self.scroll = 0;
        if let Some(line) = text.strip_prefix('/') {
            let (name, arg) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if self.command(name, arg.trim()) {
                self.compose_mut().editor = Editor::default();
                return;
            }
        }
        let compose = self.compose_mut();
        let sent = std::mem::replace(compose, Compose { aside: compose.aside, ..Compose::default() });
        let ask = Ask::Submit {
            tab: tab.clone(),
            images: sent.pictures.iter().map(|p| p.image.clone()).collect(),
            reply_to: sent.reply.as_ref().map(|q| q.block_id.clone()),
            aside: sent.aside,
            edit_of,
            display: (shown != text).then_some(shown),
            text,
        };
        // One that was refused comes back to the box, unless something else is being written there.
        self.after(self.engine.ask(ask), move |app, answer| {
            let Err(why) = answer else { return };
            app.error(why);
            let compose = app.composes.entry(tab).or_default();
            if compose.editor.value.is_empty() {
                *compose = sent;
            }
        });
    }

    /// The commands of this screen; the others are the engine's.
    fn command(&mut self, name: &str, arg: &str) -> bool {
        match name {
            "quit" | "exit" => self.quit = true,
            "help" => self.own = Some(Own::Help),
            "update" => self.update(),
            "theme" => self.next_theme(),
            "sidebar" => self.toggle_sidebar(),
            "nvim" => self.nvim = Some(arg.into()),
            "library" | "books" => self.open_library(arg),
            // The mark is the engine's.
            "learning" if arg.split_whitespace().next() != Some("mark") => self.open_learning(arg),
            _ => return false,
        }
        true
    }

    fn update(&self) {
        let engine = self.engine.clone();
        self.engine.notice("looking for a new version…", false);
        self.after(phx_engine::update::run(), move |app, done| match done {
            Ok(None) => engine.notice(format!("phx {} is the latest", phx_engine::VERSION), false),
            // Starting again would lose what is being written.
            Ok(Some(new))
                if app.state.app.tabs.iter().any(|t| t.busy)
                    || app.composes.values().any(|c| !c.editor.value.is_empty()) =>
            {
                engine.notice(format!("phx {new} is installed: it starts the next time you open phx"), false);
            }
            Ok(Some(_)) => (app.quit, app.restart) = (true, true),
            Err(why) => app.error(format!("could not update: {why:#}")),
        });
    }

    fn next_theme(&self) {
        self.engine.tell(Ask::Theme { name: self.theme.next().into() });
    }

    fn toggle_sidebar(&mut self) {
        self.sidebar = !self.sidebar;
        if self.focus == Focus::Sidebar {
            self.focus = Focus::Input;
        }
        if let Err(e) = settings::save_sidebar(self.sidebar) {
            self.error(format!("could not save it: {e}"));
        }
    }

    pub fn open(&mut self, own: Own) {
        self.engine.tell(Ask::Close);
        (self.own, self.index) = (Some(own), 0);
        self.entries.take();
    }

    pub fn close(&mut self) {
        if self.own.take().is_none() {
            self.engine.tell(Ask::Close);
        }
    }

    pub fn open_dashboard(&self) {
        let read = tokio::task::spawn_blocking(phx_usage::dashboard::read);
        self.after(read, |app, read| app.open_read(read, |d| Own::Dashboard(Box::new(d))));
    }

    pub fn open_history(&self) {
        let read = tokio::task::spawn_blocking(phx_usage::today::read);
        self.after(read, |app, read| {
            app.open_read(read, |day| Own::History { day, tab: HistoryTab::Requests, scroll: 0 })
        });
    }

    fn open_read<T>(&mut self, read: Result<T, tokio::task::JoinError>, own: impl FnOnce(T) -> Own) {
        if let Ok(read) = read {
            self.open(own(read));
        }
    }

    // ---- the palette

    /// What the palette offers for what was typed in it.
    pub fn entries(&self) -> &[Entry] {
        self.entries.get_or_init(|| self.find_entries())
    }

    fn find_entries(&self) -> Vec<Entry> {
        let Some(Own::Palette { query }) = &self.own else { return vec![] };
        let (app, tab) = (&self.state.app, &self.state.tab);
        let entry =
            |label: String, detail: &str, action: &str| Entry { label, detail: detail.into(), action: action.into() };
        let effort = EFFORTS.iter().position(|e| *e == app.effort).unwrap_or(0);
        let open = overlays::shown_tickets(&self.tickets, false).len();
        let agent = if app.agent.id.is_empty() { "default" } else { &app.agent.name };
        let either = |on: bool, yes: &str, no: &str| if on { yes.to_string() } else { no.to_string() };
        let mut all = vec![entry("New conversation".into(), "^n", "conv:0")];
        all.extend(
            self.containers.iter().map(|c| entry(format!("Container logs: {c}"), "/logs", &format!("run:logs {c}"))),
        );
        if self.state.logs.is_some() {
            all.push(entry("Close logs panel".into(), "x", "logs:close"));
        }
        all.extend([
            entry(
                either(app.redact, "Turn off sensitive data filter", "Turn on sensitive data filter"),
                "/filter",
                "run:filter",
            ),
            entry("New tab (another directory)…".into(), "/tab", "newtab"),
            entry("Close tab".into(), "/close", "run:close"),
            entry(either(tab.mode == Mode::Agent, "CHAT mode (no tools)", "AGENT mode"), "⇧tab", "mode"),
            entry("Flows".into(), "/flows", "run:flows"),
            entry("Notes".into(), "^p", "run:notes"),
            entry(format!("Tickets ({open} open)"), "/tickets", "tickets"),
            entry(format!("Switch agent… (current: {agent})"), "^g", "agents"),
            entry(format!("Switch model… (this tab: {})", tab.model_label), "/model", "models"),
            entry(format!("Effort: {} → {}", app.effort, EFFORTS[(effort + 1) % EFFORTS.len()]), "/effort", "effort"),
            entry(either(app.details, "Collapse processing steps", "Show processing steps"), "/details", "run:details"),
            entry(format!("Switch theme (current: {})", app.theme), "^t", "theme"),
            entry(either(self.sidebar, "Hide sidebar", "Show sidebar"), "^b", "sidebar"),
        ]);
        let tabs = app.tabs.iter().enumerate();
        all.extend(tabs.map(|(i, x)| {
            entry(format!("Go to tab {}: {}", i + 1, one_line(&x.name)), &format!("alt+{}", i + 1), &format!("tab:{i}"))
        }));
        all.extend([
            entry("Today's usage and savings".into(), "^d", "dashboard"),
            entry("Today's history".into(), "^h", "history"),
            entry("Library".into(), "/library", "run:library"),
            entry("Help".into(), "F1", "help"),
            entry("Quit".into(), "^q", "quit"),
        ]);
        let query = query.to_lowercase();
        all.retain(|e| e.label.to_lowercase().contains(&query));
        all
    }

    /// After a change in what the palette or a list searches.
    pub fn query_changed(&mut self) {
        self.index = 0;
        self.entries.take();
    }

    // ---- books

    /// `/library`, `/library <name or part of the title> [page]`.
    fn open_library(&mut self, arg: &str) {
        let (query, page) = match arg.rsplit_once(char::is_whitespace) {
            Some((query, page)) if page.parse::<u32>().is_ok() => (query.trim(), page.parse().unwrap_or(1)),
            _ => (arg, 1),
        };
        self.open_book(&query.to_lowercase(), page);
    }

    fn open_book(&mut self, query: &str, page: u32) {
        // Read again: one may have been added since.
        match library::books() {
            Ok(books) => self.books = books,
            Err(why) => return self.error(why.to_string()),
        }
        let exact = self.books.iter().find(|b| b.slug == query);
        let near = || self.books.iter().find(|b| b.slug.contains(query) || b.title.to_lowercase().contains(query));
        let found = if query.is_empty() { None } else { exact.or_else(near).cloned() };
        if found.is_none() && !query.is_empty() {
            self.engine.notice(format!("\"{query}\" is not in the library"), false);
        }
        self.open(Own::Reader(reader::Reader { open: found.map(|b| reader::Open::at(b, page)) }));
    }

    pub fn layout_of_book(&self) -> reader::Layout {
        reader::Layout::new(self.screen.chat_cols, self.screen.chat_h)
    }

    fn mention(&mut self, text: &str) {
        (self.own, self.focus) = (None, Focus::Input);
        let editor = &mut self.compose_mut().editor;
        let gap = if editor.before().is_empty() || editor.before().ends_with(char::is_whitespace) { "" } else { " " };
        editor.insert(&format!("{gap}{text} "));
        self.typed();
    }

    // ---- the learning panel

    fn open_learning(&self, model: &str) {
        let model = Some(model.to_string()).filter(|m| !m.is_empty());
        self.after(tokio::task::spawn_blocking(Data::read), move |app, data| {
            let Ok(data) = data else { return };
            let panel = Learning::new(data, model.as_deref());
            if model.is_some() && panel.summary.model != model {
                let measured = panel.summary.models.join(", ");
                let measured = if measured.is_empty() { "none" } else { &measured };
                return app.error(format!("{} was not measured yet · measured: {measured}", model.unwrap_or_default()));
            }
            app.open(Own::Learning(Box::new(panel)));
        });
    }

    /// Clicks in it. One on the stretch already marked opens its page.
    fn learning_click(&mut self, kind: &str, rest: &str) {
        let mut numbers = rest.split(':').map(|n| n.parse().unwrap_or(0));
        let (a, b) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        let Some(Own::Learning(o)) = &mut self.own else { return };
        o.confirm = false;
        match kind {
            "learnpanel" => o.panel = PANELS[a],
            "learnweek" => (o.panel, o.week) = (Panel::Curve, a),
            "learncell" => (o.panel, o.model, o.kind) = (Panel::Models, a, b),
            "learndot" if (o.panel, o.book, o.dot) == (Panel::Map, a, b) => self.open_place(),
            _ => (o.panel, o.book, o.dot) = (Panel::Map, a, b),
        }
    }

    pub fn open_place(&mut self) {
        let Some(Own::Learning(o)) = &self.own else { return };
        if let Some((book, page)) = o.place() {
            self.open_book(&book, page);
        }
    }

    /// The fixed tasks on Sonnet. It spends the plan, so it asks first.
    pub fn measure(&mut self) {
        let Some(Own::Learning(o)) = &mut self.own else { return };
        if self.measuring.is_some() {
            return;
        }
        if !std::mem::take(&mut o.confirm) {
            o.confirm = true;
            return;
        }
        self.measuring = Some("começando…".into());
        let later = self.later.clone();
        let show = move |line: String| {
            let _ = later.send(Box::new(|app| app.measured(Some(line))));
        };
        self.after(async move { bench::run(&bench::Options::default(), show).await }, |app, done| {
            app.measured(None);
            match done {
                Ok(result) => app.engine.notice(format!("measurement done: {result} · /learning"), false),
                Err(why) => app.error(format!("measurement with failures: {why:#}")),
            }
        });
    }

    fn measured(&mut self, line: Option<String>) {
        self.measuring = line;
        if let Some(Own::Learning(o)) = &mut self.own {
            o.measured(self.measuring.is_none());
        }
    }

    // ---- code in the chat

    fn start_edit(&mut self, what: &str) {
        let (kind, rest) = what.split_once(':').unwrap_or((what, ""));
        let short = |path: &str| paths::relative_to(self.state.tab.cwd.as_ref(), path.as_ref());
        let made = match kind {
            "perm" => self.state.tab.permission.as_ref().map(|p| {
                let file = p.input.get("file_path").and_then(|v| v.as_str()).unwrap_or_default();
                let (lang, label) = match (p.tool_name.as_str(), file) {
                    ("Bash", _) => ("sh".into(), "command".into()),
                    (name, "") => ("json".into(), name.into()),
                    (_, file) => (lang_of(file), short(file)),
                };
                (Target::Permission { tool: p.tool_id.clone() }, p.editable.clone(), lang, label)
            }),
            "tool" => match self.state.block(rest) {
                Some(Block::Tool(b)) => {
                    let file = b.input.get("file_path").and_then(|v| v.as_str()).unwrap_or_default();
                    let text = edits::editable_field(&b.input, &b.name);
                    Some((Target::Applied { tool: b.id.clone() }, text, lang_of(file), short(file)))
                }
                _ => None,
            },
            _ => rest.rsplit_once(':').and_then(|(id, n)| {
                let n = n.parse().ok()?;
                let Some(Block::Text(b)) = self.state.block(id) else { return None };
                let fences::Code { lang, text } = fences::code_at(&b.text, n)?;
                let label = format!("{} block", if lang.is_empty() { "code" } else { &lang });
                Some((Target::Block { id: id.into(), n }, text, lang, label))
            }),
        };
        if let Some((target, text, lang, label)) = made {
            self.edit = Some(CodeEdit { target, code: Code::new(text, lang, label) });
            self.follow_cursor = true;
        }
    }

    pub fn save_edit(&mut self) {
        let Some(edit) = &self.edit else { return };
        let (tab, text) = (self.state.tab.id.clone(), edit.code.editor.value.clone());
        let ask = match &edit.target {
            Target::Permission { .. } => {
                let Some(p) = &self.state.tab.permission else { return self.edit = None };
                let edited = edit.code.changed().then_some(text);
                Ask::Permit { tab, request_id: p.request_id.clone(), choice: Choice::Allow, edited, answers: None }
            }
            _ if !edit.code.changed() => return self.edit = None,
            Target::Applied { tool } => Ask::Rewrite { tab, id: tool.clone(), n: None, text },
            Target::Block { id, n } => Ask::Rewrite { tab, id: id.clone(), n: Some(*n), text },
        };
        // It stays open when it was refused, so that nothing written is lost.
        self.after(self.engine.ask(ask), |app, answer| match answer {
            Ok(()) => app.edit = None,
            Err(why) => app.error(why),
        });
    }

    pub fn save_file(&self, what: FileDo) {
        if let Some(file) = &self.file {
            self.engine.tell(Ask::File { what, text: file.editor.value.clone() });
        }
    }

    /// The code that has the keyboard: a file over the chat, or a block in it.
    pub fn code(&mut self) -> Option<&mut Code> {
        self.file.as_mut().or(self.edit.as_mut().map(|e| &mut e.code))
    }

    // ---- actions

    pub fn permit(&self, choice: Choice) {
        if let Some(p) = &self.state.tab.permission {
            let (tab, request_id) = (self.state.tab.id.clone(), p.request_id.clone());
            self.engine.tell(Ask::Permit { tab, request_id, choice, edited: None, answers: None });
        }
    }

    /// The first esc only asks: one pressed by accident must not cost the answer.
    pub fn esc_stops(&mut self) {
        if self.stopping() {
            self.esc_at = None;
            self.interrupt();
        } else {
            self.esc_at = Some((Instant::now(), self.state.tab.id.clone()));
        }
    }

    /// Esc was just pressed in this tab, and the next one stops the answer.
    pub fn stopping(&self) -> bool {
        self.working()
            && self.esc_at.as_ref().is_some_and(|(at, tab)| at.elapsed() < ESC_AGAIN && *tab == self.state.tab.id)
    }

    pub fn interrupt(&self) {
        self.engine.tell(Ask::Interrupt { tab: self.state.tab.id.clone() });
    }

    pub fn copy(&self, text: String) {
        tokio::spawn(clipboard::copy(text));
    }

    /// The text behind a copy button.
    fn text_of(&self, what: &str) -> Option<String> {
        let (kind, rest) = what.split_once(':')?;
        match kind {
            "cmd" => match self.state.block(rest)? {
                Block::Tool(b) => Some(b.input.get("command")?.as_str()?.into()),
                Block::Shell(b) => Some(b.command.clone()),
                _ => None,
            },
            "sent" => {
                let (id, n) = rest.rsplit_once(':')?;
                let Block::User(b) = self.state.block(id)? else { return None };
                sent_code(&b.text, n.parse().ok()?)
            }
            _ => {
                let (id, n) = what.rsplit_once(':')?;
                let Block::Text(b) = self.state.block(id)? else { return None };
                fences::code_at(&b.text, n.parse().ok()?).map(|c| c.text)
            }
        }
    }

    fn quote(&mut self, id: &str) {
        match self.state.block(id).and_then(reply::quote_of) {
            Some(quote) => {
                self.compose_mut().reply = Some(quote);
                self.selected = Some(format!("msg:{id}"));
                self.focus = Focus::Input;
            }
            None => self.engine.notice("that message has no text to reply to", false),
        }
    }

    fn edit_message(&mut self, id: &str) {
        let Some(Block::User(b)) = self.state.block(id) else { return };
        if b.uuid.is_none() {
            return self.error("this message cannot be edited: copy it and send it again");
        }
        if self.state.tab.busy {
            return self.error("stop the answer (or wait) before editing a message");
        }
        // The quote it was sent with goes again.
        let new = Compose {
            editor: Editor::at_end(b.text.clone()),
            reply: b.reply.clone(),
            editing: Some(id.into()),
            ..Compose::default()
        };
        *self.compose_mut() = new;
        self.focus = Focus::Input;
    }

    /// The old text does not stay to be sent again by accident.
    pub fn cancel_edit(&mut self) {
        let compose = self.compose_mut();
        (compose.editing, compose.reply, compose.editor) = (None, None, Editor::default());
    }

    fn edit_queued(&mut self, index: usize) {
        let Some(waiting) = self.state.tab.queue.get(index).cloned() else { return };
        self.engine.tell(Ask::Unqueue { tab: self.state.tab.id.clone(), index });
        let compose = self.compose_mut();
        (compose.editor, compose.aside, compose.editing) = (Editor::at_end(waiting.text), waiting.aside, None);
        self.focus = Focus::Input;
    }

    /// Scrolls to a tool or a message.
    pub fn show(&mut self, action: &str) {
        let s = &self.screen;
        let Some((_, line)) = s.chat.targets.iter().find(|(a, _)| &**a == action) else { return };
        let total = s.chat.rows.len();
        if *line < s.start {
            self.scroll = total.saturating_sub(s.chat_h + line).min(s.max_scroll);
        } else if *line >= s.start + s.chat_h {
            self.scroll = total - line - 1;
        }
    }

    pub fn select(&mut self, action: &str) {
        self.focus = Focus::Chat;
        self.selected = Some(action.into());
        self.show(action);
    }

    pub fn trash_conversation(&mut self, id: &str) {
        self.confirm = None;
        let engine = self.engine.clone();
        let id = id.to_string();
        self.after(async move { engine.trash_conversation(id).await }, |app, done| {
            if let Err(why) = done {
                app.error(why);
            }
            app.reload_conversations();
        });
    }

    pub fn investigate(&self) {
        let line = self.logs.detail.as_ref().map(|d| d.line).or(self.logs.selected);
        self.engine.tell(line.map_or(Ask::Action { id: "logs:investigate".into() }, |line| Ask::Investigate { line }));
    }

    pub fn open_log(&mut self, line: u64) {
        self.logs.selected = Some(line);
        let engine = self.engine.clone();
        self.after(async move { engine.log_entry(line).await }, move |app, text| {
            app.logs.detail = text.map(|text| Detail { line, text, scroll: 0 });
        });
    }

    /// Marks an entry of the log, `by` from the one marked, and keeps it on the screen.
    pub fn move_in_logs(&mut self, by: isize) {
        let shown = printed(&self.state.lines, self.logs.errors_only);
        let mut starts: Vec<u64> = shown.iter().map(|p| p.start).collect();
        starts.dedup();
        let at = self.logs.selected.and_then(|s| starts.iter().position(|x| *x == s));
        let last = starts.len().saturating_sub(1);
        let to = at.map_or(last, |at| at.saturating_add_signed(by).min(last));
        let Some(start) = starts.get(to).copied() else { return };
        let row = shown.iter().position(|p| p.start == start).unwrap_or(0);
        let (below, room) = (shown.len() - 1 - row, self.screen.logs_h.saturating_sub(2));
        self.logs.scroll = self.logs.scroll.clamp(below.saturating_sub(room), below);
        self.logs.selected = Some(start);
    }

    fn open_picture(&self, src: String) {
        const VIEWERS: [&str; 8] = ["xdg-open", "imv", "feh", "nsxiv", "sxiv", "gwenview", "eog", "loupe"];
        let engine = self.engine.clone();
        let asked = src.clone();
        self.after(async move { engine.image_file(asked).await }, move |app, path| match path {
            None => app.error(format!("image not found: {src}")),
            Some(path) => {
                let path = path.to_string_lossy();
                if !VIEWERS.iter().any(|v| shell::detach(v, &[&path])) {
                    app.error(format!("no image viewer installed · file: {path}"));
                }
            }
        });
    }

    fn ticket(&mut self, to: TicketTo) {
        let Some(Overlay::Tickets { all }) = self.state.overlay else { return };
        let id = overlays::shown_tickets(&self.tickets, all).get(self.index).map(|t| t.id);
        if let Some(id) = id {
            self.engine.tell(Ask::Ticket { id, to });
        } else if to == TicketTo::New {
            self.engine.tell(Ask::Ticket { id: 0, to });
        }
    }

    /// ⏎ or a click on the entry already marked of a list.
    pub fn choose(&mut self) {
        let index = self.index;
        let ask = match (&self.own, &self.state.overlay) {
            (Some(Own::Palette { .. }), _) => {
                let action = self.entries().get(index).map(|e| e.action.clone());
                self.own = None;
                return action.into_iter().for_each(|a| self.act(&a));
            }
            (Some(Own::Reader(reader::Reader { open: None })), _) => {
                let book = self.books.get(index).cloned();
                let open = book.map(|b| reader::Open::at(b, 1));
                return self.own = Some(Own::Reader(reader::Reader { open }));
            }
            (Some(_), _) => return,
            (_, Some(Overlay::Models)) => Ask::Model { index },
            (_, Some(Overlay::Agents)) => {
                let id = index.checked_sub(1).and_then(|i| self.agents.get(i)).map(|a| a.id.clone());
                Ask::Agent { id: id.unwrap_or_default() }
            }
            (_, Some(Overlay::Flows { list })) => {
                let Some(flow) = list.get(index) else { return };
                Ask::Action { id: format!("{}:{index}", if flow.runs { "flowrun" } else { "flowedit" }) }
            }
            (_, Some(Overlay::Notes { list })) if index < list.len() => Ask::Note { index: index as i64 },
            (_, Some(Overlay::Tickets { .. })) => return self.ticket(TicketTo::Edit),
            _ => return,
        };
        self.engine.tell(ask);
    }

    /// The first click marks; one on what is marked uses it.
    fn pick(&mut self, index: usize) {
        if std::mem::replace(&mut self.index, index) == index {
            self.choose();
        }
    }

    pub fn act(&mut self, action: &str) {
        let (kind, rest) = action.split_once(':').unwrap_or((action, ""));
        let number = rest.parse::<usize>().ok();
        match (kind, number) {
            ("run", _) => {
                let (name, arg) = rest.split_once(' ').unwrap_or((rest, ""));
                if !self.command(name, arg) {
                    let text = format!("/{rest}");
                    let tab = self.state.tab.id.clone();
                    let (images, reply_to, edit_of, display) = (vec![], None, None, None);
                    self.engine.tell(Ask::Submit { tab, text, images, reply_to, aside: false, edit_of, display });
                }
            }
            ("help", _) => self.open(Own::Help),
            ("theme", _) => self.next_theme(),
            ("sidebar", _) => self.toggle_sidebar(),
            ("quit", _) => self.quit = true,
            ("dashboard", _) => self.open_dashboard(),
            ("history", _) => self.open_history(),
            ("bottom", _) => self.scroll = 0,
            ("focus", _) => self.focus = Focus::Input,
            ("effort", _) => {
                let at = EFFORTS.iter().position(|e| *e == self.state.app.effort).unwrap_or(0);
                self.engine.tell(Ask::Effort { level: EFFORTS[(at + 1) % EFFORTS.len()].into() });
            }
            ("palette", Some(i)) => {
                self.index = i;
                self.choose();
            }
            ("palette", _) => self.open(Own::Palette { query: String::new() }),

            ("conv", _) => {
                self.confirm = None;
                self.selected = None;
                self.engine.tell(Ask::Action { id: action.into() });
            }
            ("convdel", _) => (self.focus, self.confirm) = (Focus::Sidebar, Some(rest.into())),
            ("convdel-yes", _) => self.trash_conversation(rest),
            ("convdel-no", _) => self.confirm = None,

            ("tool" | "group", _) => {
                (self.focus, self.selected) = (Focus::Chat, Some(action.into()));
                if !self.expanded.remove(action) {
                    self.expanded.insert(action.into());
                }
            }
            ("seeteam", _) => self.select(&format!("group:agent:{rest}")),
            ("msg", _) if self.focus == Focus::Chat && self.selected.as_deref() == Some(action) => self.quote(rest),
            ("msg", _) => self.select(action),
            ("reply", _) => self.quote(rest),
            ("unreply", _) => self.compose_mut().reply = None,
            ("edit", _) => self.edit_message(rest),
            ("unedit", _) => self.cancel_edit(),
            ("queue-edit", Some(i)) => self.edit_queued(i),
            ("queue-rm", Some(index)) => self.engine.tell(Ask::Unqueue { tab: self.state.tab.id.clone(), index }),
            ("queue-resume", _) => self.engine.tell(Ask::Resume { tab: self.state.tab.id.clone() }),
            ("aside", _) => {
                let compose = self.compose_mut();
                compose.aside = !compose.aside;
            }
            ("perm", _) => match rest {
                "y" => self.permit(Choice::Allow),
                "Y" => self.permit(Choice::Always),
                "n" => self.permit(Choice::Deny),
                _ => self.start_edit("perm"),
            },
            ("img", _) => self.open_picture(rest.into()),
            ("copy", _) => {
                let Some(text) = self.text_of(rest) else { return };
                self.copy(text);
                self.copied = Some(action.into());
                let action = action.to_string();
                self.after(tokio::time::sleep(Duration::from_millis(1500)), move |app, ()| {
                    app.copied.take_if(|c| *c == action);
                });
            }
            ("suggest", Some(i)) => {
                self.suggest.index = i;
                self.focus = Focus::Input;
                self.use_suggestion();
            }
            ("rmimg", Some(i)) if i < self.compose().pictures.len() => drop(self.compose_mut().pictures.remove(i)),

            ("cedit", _) => self.start_edit(rest),
            ("ce", _) => match (rest, self.file.is_some()) {
                ("save", true) => self.save_file(FileDo::Save),
                ("save", false) => self.save_edit(),
                (_, true) => self.save_file(FileDo::Close),
                (_, false) => self.edit = None,
            },

            ("logs", _) => match rest {
                "errors" => {
                    self.logs = LogsView { errors_only: !self.logs.errors_only, ..LogsView::default() };
                }
                "back" => self.logs.detail = None,
                "copy" => {
                    if let Some(detail) = &self.logs.detail {
                        self.copy(detail.text.clone());
                        self.engine.notice("log copied", false);
                    }
                }
                "investigate" => self.investigate(),
                _ => match rest.strip_prefix("sel:").and_then(|n| n.parse().ok()) {
                    Some(line) => {
                        self.focus = Focus::Logs;
                        self.open_log(line);
                    }
                    None => self.engine.tell(Ask::Action { id: action.into() }),
                },
            },
            ("src", _) => {
                if let Some((line, path)) = rest.split_once(':') {
                    let (line, path) = (line.parse().unwrap_or(1), PathBuf::from(path));
                    self.open(Own::Source { path, line });
                }
            }
            ("srcmention", _) => {
                if let Some(Own::Source { path, line }) = &self.own {
                    let text = format!("@{}:{line}", paths::relative_to(self.state.tab.cwd.as_ref(), path));
                    self.mention(&text);
                }
            }

            ("book", _) => {
                if let Some((page, slug)) = rest.split_once(':') {
                    self.open_book(slug, page.parse().unwrap_or(1));
                }
            }
            ("readerprev" | "readernext", _) => {
                let pages = i64::from(self.layout_of_book().pages);
                if let Some(Own::Reader(reader::Reader { open: Some(open) })) = &mut self.own {
                    open.turn(if kind == "readerprev" { -pages } else { pages });
                }
            }
            ("readermention", _) => {
                let layout = self.layout_of_book();
                if let Some(Own::Reader(reader::Reader { open: Some(open) })) = &self.own {
                    let text = open.citation(&layout);
                    self.mention(&text);
                }
            }

            ("learnbench", _) => self.measure(),
            ("learnpanel" | "learnweek" | "learncell" | "learnbook" | "learndot", _) => self.learning_click(kind, rest),
            ("modelpick" | "agentpick" | "flowpick" | "notepick" | "readerbook", Some(i)) => self.pick(i),
            ("histtab", _) => {
                if let Some(Own::History { tab, scroll, .. }) = &mut self.own {
                    (*tab, *scroll) = (if rest == "tickets" { HistoryTab::Tickets } else { HistoryTab::Requests }, 0);
                }
            }
            ("ticketpick", Some(i)) => self.index = i,
            ("ticketopen", _) => {
                let Some(t) = self.tickets.iter().find(|t| t.id.to_string() == rest) else { return };
                let all = if t.status == tickets::Status::Open { "tickets" } else { "tickets:all" };
                self.wanted_ticket = Some(t.id);
                self.own = None;
                self.engine.tell(Ask::Close);
                self.engine.tell(Ask::Action { id: all.into() });
            }
            ("ticketfilter", _) => {
                let id = if rest == "1" { "tickets:all" } else { "tickets" };
                self.engine.tell(Ask::Action { id: id.into() });
            }
            ("ticketset", _) => self.ticket(match rest {
                "done" => TicketTo::Done,
                "cancelled" => TicketTo::Cancelled,
                _ => TicketTo::Open,
            }),
            ("ticketedit", _) => self.ticket(TicketTo::Edit),
            ("ticketnew", _) => self.engine.tell(Ask::Ticket { id: 0, to: TicketTo::New }),

            // The rest is the engine's: tabs, models, agents, flows, tickets, usage, sync, undo.
            _ => {
                self.own = None;
                self.engine.tell(Ask::Action { id: action.into() });
            }
        }
    }

    /// ⏎ or a click on a suggestion: a command runs at once.
    pub fn use_suggestion(&mut self) -> bool {
        let command = self.suggest.token.as_ref().is_some_and(|t| t.kind == '/');
        match self.suggest.items.get(self.suggest.index) {
            Some((label, _)) if command => {
                let editor = &self.compose().editor;
                let rest = editor.after().trim_start_matches(|c: char| !c.is_whitespace());
                let text = format!("{label}{rest}");
                self.compose_mut().editor = Editor::at_end(text);
                self.submit();
                true
            }
            _ => self.accept_suggestion(),
        }
    }
}
