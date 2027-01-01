//! What runs phx: one task owns all of its state, and the terminal and the window are two ways to look at it.
//!
//! Everything reaches that task as a job (`Handle::run`): what a front-end asks, what a model's program reports, what a timer
//! or a finished request brings. So nothing needs a lock, and each job sees what the one before it left.
pub mod mcp;
pub mod review;
pub mod settings;
pub mod wire;

mod agentops;
mod claude;
mod commands;
mod delivery;
mod flows;
pub mod judge;
pub mod logs;
mod overlay;
mod panel;
mod plan;
mod prompts;
pub mod refs;
mod sessions;
mod stream;
mod unfinished;
pub mod update;
mod view;
mod workspace;

pub use agentops::{AgentEvents, Current};
use logs::Logs;
use overlay::Open;
use phx_base::{format::now_ms, paths, shell};
use phx_domain::session::{Image, PlanLimits};
use phx_domain::state::{Said, Tab, Tone};
use phx_domain::tickets::Ticket;
use phx_domain::{agents, conversations, flows as flow_files, history, model, tickets};
use phx_models::{choices, deepseek, free, grok};
use serde::Serialize;
use settings::{Left, Place, Settings};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};
use wire::{Ask, Patch, View};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// At most 25 patches a second, however fast an answer streams.
const PATCH_EVERY: Duration = Duration::from_millis(40);
const CHECK_EVERY: Duration = Duration::from_secs(20);
const MAX_TABS: usize = 9;

type Job = Box<dyn FnOnce(&mut Engine) + Send>;

/// Why something asked was not done, as the user reads it.
pub type Refused = String;

struct Client {
    to: mpsc::UnboundedSender<Patch>,
    sent: Option<View>,
    focused: bool,
}

pub struct Engine {
    me: Handle,
    place: Place,
    tabs: Vec<Tab>,
    active: usize,
    settings: Settings,
    /// As they are in the file.
    saved: Settings,
    left: Left,
    limits: Option<PlanLimits>,
    grok_limits: Option<PlanLimits>,
    balance: Option<f64>,
    commands: Vec<String>,
    // Read from the files of the folder in use.
    agents: Vec<agents::Agent>,
    flows: Vec<flow_files::Flow>,
    tickets: Vec<Ticket>,
    sessions: sessions::Sessions,
    running_flows: flows::Running,
    deliveries: delivery::Deliveries,
    watched: agentops::Watched,
    logs: Option<Logs>,
    overlay: Option<Open>,
    /// Tells one opening from another: an answer that comes late must not fill what was opened after.
    opened: u64,
    /// The version that is out, when it is newer than this one.
    update: Option<String>,
    clients: HashMap<String, Client>,
    pictures: Pictures,
    models: (Option<Instant>, Vec<wire::ModelInfo>),
    warned: Warned,
}

/// What the user was already told.
#[derive(Default)]
struct Warned {
    peak: Option<chrono::DateTime<chrono::Utc>>,
    low_balance: bool,
    economy: Option<bool>,
    free_used: u32,
    /// The model of the tab in use, when its numbers were last asked for.
    model: Option<String>,
    not_saved: HashSet<String>,
}

/// The pictures sent, for the chat to show; the oldest leave first.
#[derive(Default)]
struct Pictures {
    all: VecDeque<(String, Arc<Image>)>,
}

impl Pictures {
    const MAX_BYTES: usize = 100_000_000;

    fn keep(&mut self, id: String, image: Image) {
        self.all.push_back((id, Arc::new(image)));
        let mut size: usize = self.all.iter().map(|(_, i)| i.data.len()).sum();
        while size > Self::MAX_BYTES && self.all.len() > 1 {
            size -= self.all.pop_front().map_or(0, |(_, i)| i.data.len());
        }
    }
}

/// The way in: a front-end keeps one.
#[derive(Clone)]
pub struct Handle(mpsc::UnboundedSender<Job>);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedConversation {
    pub id: String,
    pub agent: &'static str,
    pub model: String,
    pub title: String,
    pub mtime: i64,
    pub cwd: PathBuf,
    /// The text around what was searched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Conversations {
    /// The folder in use.
    pub cwd: PathBuf,
    /// The conversation in use.
    pub open: Option<String>,
    pub list: Vec<SavedConversation>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentFile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub prompt: String,
    pub path: String,
    pub project: bool,
}

impl Handle {
    fn run(&self, job: impl FnOnce(&mut Engine) + Send + 'static) {
        // Once the engine ended there is nobody to tell.
        let _ = self.0.send(Box::new(job));
    }

    /// Asked at once, and answered when awaited.
    fn get<T: Send + 'static>(&self, job: impl FnOnce(&mut Engine) -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (tx, rx) = oneshot::channel();
        self.run(move |e| drop(tx.send(job(e))));
        rx
    }

    /// Goes out in the order of the calls, not of the awaits.
    pub fn ask(&self, ask: Ask) -> impl Future<Output = Result<(), Refused>> + Send + use<> {
        let answer = self.get(|e| e.ask(ask));
        async { answer.await.unwrap_or_else(|_| Err("phx is closing".into())) }
    }

    /// Asks, and lets the chat say why when it is refused.
    pub fn tell(&self, ask: Ask) {
        self.run(|e| {
            if let Err(why) = e.ask(ask) {
                e.error(why);
            }
        });
    }

    /// A line of the front-end in the chat.
    pub fn notice(&self, text: impl Into<String>, error: bool) {
        let text = text.into();
        self.run(move |e| if error { e.error(text) } else { e.info(text) });
    }

    /// Starts sending patches to a front-end; the first has everything.
    pub fn connect(&self, client: String) -> mpsc::UnboundedReceiver<Patch> {
        let (to, patches) = mpsc::unbounded_channel();
        self.run(move |e| drop(e.clients.insert(client, Client { to, sent: None, focused: false })));
        patches
    }

    pub fn leave(&self, client: String) {
        self.run(move |e| drop(e.clients.remove(&client)));
    }

    /// An answer, agents or a log would be cut by closing now.
    pub async fn busy(&self) -> bool {
        self.get(|e| e.tabs.iter().any(Tab::working) || e.logs.as_ref().is_some_and(|l| l.live)).await.unwrap_or(false)
    }

    /// Ends the programs and the engine.
    pub async fn close(&self) {
        let Ok(gone) = self.get(Engine::stop_all).await else { return };
        let _ = tokio::time::timeout(Duration::from_secs(3), gone).await;
    }

    /// The folders of the open tabs: the only ones a page may read from.
    pub async fn folders(&self) -> Vec<PathBuf> {
        self.get(|e| e.tabs.iter().map(|t| t.cwd.clone()).collect()).await.unwrap_or_default()
    }

    /// The folder in use.
    pub async fn folder(&self) -> PathBuf {
        self.get(|e| e.tab().cwd.clone()).await.unwrap_or_default()
    }

    pub fn open_folder(&self, folder: PathBuf) {
        self.run(move |e| {
            if let Err(why) = e.open_tab(&folder.to_string_lossy(), false) {
                e.error(why);
            }
        });
    }

    /// Files of the folder in use, for `@`: names that start with it first, then the shorter ones.
    pub async fn files(&self, query: &str) -> Vec<String> {
        let Ok(cwd) = self.get(|e| e.tab().cwd.clone()).await else { return vec![] };
        let wanted = query.to_lowercase();
        let mut found = shell::project_files(&cwd).await;
        found.retain(|f| f.to_lowercase().contains(&wanted));
        found.sort_by_cached_key(|f| {
            (!paths::base_name(Path::new(f)).to_lowercase().starts_with(&wanted), f.chars().count())
        });
        found.truncate(6);
        found
    }

    /// Every conversation phx keeps, or those with `query` in them.
    pub async fn conversations(&self, query: String) -> Conversations {
        let (cwd, open) = self.get(|e| (e.tab().cwd.clone(), e.tab().session_id.clone())).await.unwrap_or_default();
        let read = move || {
            let all = saved_conversations(false);
            if query.is_empty() {
                return all.iter().map(|c| listed(c, None)).collect();
            }
            conversations::search(&all, &query).iter().map(|(c, snippet)| listed(c, Some(snippet.clone()))).collect()
        };
        Conversations { cwd, open, list: tokio::task::spawn_blocking(read).await.unwrap_or_default() }
    }

    /// The entry of a line of the log, whole.
    pub async fn log_entry(&self, line: u64) -> Option<String> {
        let read = move |e: &mut Engine| {
            let log = e.logs.as_ref()?;
            Some(log.excerpt(log.lines.iter().position(|l| l.id == line)?))
        };
        self.get(read).await.ok()?
    }

    pub async fn agents(&self) -> Vec<AgentFile> {
        let file = |a: &agents::Agent| AgentFile {
            id: a.id.clone(),
            name: a.name.clone(),
            description: a.description.clone(),
            model: a.model.clone(),
            effort: a.effort.clone(),
            prompt: a.prompt.clone(),
            path: paths::tilde(&a.path),
            project: a.project,
        };
        let read = move |e: &mut Engine| {
            e.reload_agents();
            e.agents.iter().map(file).collect()
        };
        self.get(read).await.unwrap_or_default()
    }

    /// What agents did, for the AgentOps tab.
    pub async fn agent_events(&self) -> AgentEvents {
        let now = self.get(|e| (e.watched.current(), e.watched.unfinished.clone())).await;
        let (current, unfinished) = now.unwrap_or_default();
        let events = tokio::task::spawn_blocking(|| phx_domain::agentops::read(&phx_domain::agentops::file())).await;
        AgentEvents { events: events.unwrap_or_default(), current, unfinished, team: phx_domain::team::load() }
    }

    /// Writes an agent of the team; the tab reads them again.
    pub async fn save_role(&self, draft: phx_domain::team::Draft) -> Result<(), String> {
        let saved = tokio::task::spawn_blocking(move || phx_domain::team::save(&draft)).await;
        saved.map_err(|e| e.to_string())??;
        self.run(|e| e.watched.count += 1);
        Ok(())
    }

    /// A picture sent in the chat.
    pub async fn picture(&self, id: String) -> Option<Arc<Image>> {
        self.get(move |e| e.pictures.all.iter().find(|(i, _)| *i == id).map(|(_, image)| image.clone())).await.ok()?
    }

    /// The image file an answer shows, relative to the folder in use or to the session's own.
    pub async fn image_file(&self, src: String) -> Option<PathBuf> {
        self.get(move |e| workspace::image_file(&src, e.tab())).await.ok()?
    }

    /// Sends a saved conversation to the trash, with all that is kept of it.
    pub async fn trash_conversation(&self, id: String) -> Result<(), Refused> {
        let gone = "phx is closing".to_string();
        let (tx, rx) = oneshot::channel();
        self.run(move |e| e.trash_conversation(id, tx));
        rx.await.unwrap_or(Err(gone))
    }
}

/// Throwaway work is not a conversation to come back to.
fn saved_conversations(scratch: bool) -> Vec<Arc<conversations::Stored>> {
    let mut all = conversations::all(None);
    let temp = std::env::temp_dir();
    all.retain(|c| scratch || !(c.head.cwd.starts_with(&temp) || c.head.cwd.starts_with("/tmp")));
    all
}

fn listed(c: &conversations::Stored, snippet: Option<String>) -> SavedConversation {
    let agent = if c.head.id.starts_with(model::GROK_PREFIX) {
        "grok"
    } else if c.head.model.starts_with("deepseek") {
        "deepseek"
    } else {
        "claude"
    };
    let since = c.modified.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    SavedConversation {
        id: c.head.id.clone(),
        agent,
        model: c.head.model.clone(),
        title: c.title(),
        mtime: i64::try_from(since.as_millis()).unwrap_or(0),
        cwd: c.head.cwd.clone(),
        snippet,
    }
}

/// Starts the engine on what was open last time, or on `folder`.
pub fn start(place: Place, folder: Option<PathBuf>) -> Handle {
    let (tx, jobs) = mpsc::unbounded_channel();
    let me = Handle(tx);
    let engine = Engine::new(me.clone(), place, folder);
    tokio::spawn(engine.live(jobs));
    me
}

impl Engine {
    fn new(me: Handle, place: Place, folder: Option<PathBuf>) -> Self {
        let _ = agents::seed().and_then(|()| flow_files::seed()).and_then(|()| phx_domain::team::seed());
        let settings = Settings::load();
        let left = Left::load(place);
        let mut folders: Vec<PathBuf> = vec![];
        for dir in folder.iter().chain(&left.tabs) {
            if dir.is_dir() && !folders.contains(dir) && folders.len() < MAX_TABS {
                folders.push(dir.clone());
            }
        }
        if folders.is_empty() {
            folders.push(paths::home());
        }
        let open = |cwd: PathBuf| {
            let key = cwd.to_string_lossy().into_owned();
            let picked = left.models.get(&key).filter(|m| model::is_known(m)).unwrap_or(&settings.model);
            let mut tab = Tab::new(cwd, Some(picked.clone()));
            if let Some(id) = left.sessions.get(&key) {
                let messages: Vec<Said> = history::messages(&tab.cwd, id);
                if !messages.is_empty() {
                    let usage = history::saved_usage(&tab.cwd, id);
                    tab.open_conversation(id.clone(), messages, usage);
                }
            }
            tab
        };
        let tabs = folders.into_iter().map(open).collect();
        let mut engine = Self {
            me,
            place,
            tabs,
            active: 0,
            saved: settings.clone(),
            settings,
            limits: left.limits.clone(),
            commands: left.commands.clone(),
            left,
            grok_limits: None,
            balance: None,
            agents: vec![],
            flows: vec![],
            tickets: vec![],
            sessions: Default::default(),
            running_flows: Default::default(),
            deliveries: Default::default(),
            watched: Default::default(),
            logs: None,
            overlay: None,
            opened: 0,
            update: None,
            clients: HashMap::new(),
            pictures: Pictures::default(),
            models: (None, vec![]),
            warned: Warned { free_used: free::Quota::default().used(), ..Warned::default() },
        };
        engine.reload();
        engine
    }

    async fn live(mut self, mut jobs: mpsc::UnboundedReceiver<Job>) {
        for i in 0..self.tabs.len() {
            self.refresh_tab(i);
        }
        self.look_for_unfinished();
        self.settle();
        let mut check = tokio::time::interval(CHECK_EVERY);
        // After the computer slept, the rounds it missed are not made up: agents would seem to have worked all night.
        check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut rounds: u32 = 0;
        let mut patch_at: Option<Instant> = None;
        loop {
            let due = patch_at.unwrap_or_else(|| Instant::now() + CHECK_EVERY);
            tokio::select! {
                job = jobs.recv() => {
                    let Some(job) = job else { return };
                    job(&mut self);
                    // Together, up to a point: an answer that streams must not hold the screen.
                    for _ in 0..200 {
                        let Ok(job) = jobs.try_recv() else { break };
                        job(&mut self);
                    }
                    if self.sessions.closed {
                        return;
                    }
                    self.settle();
                    patch_at.get_or_insert_with(|| Instant::now() + PATCH_EVERY);
                }
                _ = sleep_until(due), if patch_at.is_some() => {
                    patch_at = None;
                    self.publish();
                }
                _ = check.tick() => {
                    // Every five minutes: the plan, so that the bar is right without a click.
                    if rounds.is_multiple_of(15) {
                        self.refresh_plan();
                    }
                    // Every hour.
                    if rounds.is_multiple_of(180) {
                        self.look_for_update();
                    }
                    if rounds > 0 {
                        self.stop_late_agents(CHECK_EVERY);
                        self.save_agents();
                        // A round is no job, and it may have changed what is shown.
                        patch_at.get_or_insert_with(|| Instant::now() + PATCH_EVERY);
                    }
                    rounds = rounds.wrapping_add(1);
                }
            }
        }
    }

    /// Runs `work` apart and brings what it gave back to the engine.
    fn after<T: Send + 'static>(
        &self,
        work: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        let me = self.me.clone();
        tokio::spawn(async move {
            let done = work.await;
            me.run(move |e| then(e, done));
        });
    }

    // ---- tabs, by position or by id

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn at(&self, id: &str) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn info(&mut self, text: impl Into<String>) {
        self.tab_mut().notice(text, Tone::Info);
    }

    fn error(&mut self, text: impl Into<String>) {
        self.tab_mut().notice(text, Tone::Error);
    }

    fn reload_agents(&mut self) {
        self.agents = agents::load(&self.tab().cwd);
    }

    fn reload_flows(&mut self) {
        self.flows = flow_files::load(&self.tab().cwd);
    }

    fn reload_tickets(&mut self) {
        self.tickets = tickets::list(&tickets::folder(), Some(&paths::base_name(&self.tab().cwd)));
    }

    /// What is read from files, for the folder in use.
    fn reload(&mut self) {
        self.reload_agents();
        self.reload_flows();
        self.reload_tickets();
    }

    fn agent(&self) -> Option<&agents::Agent> {
        let id = self.settings.agent.as_ref()?;
        self.agents.iter().find(|a| a.id == *id)
    }

    fn economy(&self) -> bool {
        choices::economy(self.limits.as_ref(), now_ms())
    }

    // ---- after each job

    /// What follows from the state as it is now, whatever changed it.
    fn settle(&mut self) {
        self.end_lost_agents();
        self.forget_asked();
        self.move_queues();
        self.save_conversations();
        self.warn_economy();
        self.warn_free();
        self.watch_model();
        self.save_settings();
    }

    /// Says when DeepClaude starts and stops handing work over. The sessions follow at their next message.
    fn warn_economy(&mut self) {
        let now = self.economy();
        if self.warned.economy.replace(now).is_none_or(|was| was == now) {
            return;
        }
        let pct = (self.limits.as_ref().and_then(|l| l.week).unwrap_or(0.0) * 100.0).round();
        self.info(if now {
            format!("Claude week at {pct}%: DeepClaude economy on, DeepSeek takes the cheap work from the next message")
        } else {
            format!("Claude week at {pct}%: DeepClaude economy off, plain Claude from the next message")
        });
    }

    fn warn_free(&mut self) {
        if !self.tabs.iter().any(|t| model::is_free(t.model_name())) {
            return;
        }
        let (used, limit) = (free::Quota::default().used(), free::Quota::limit());
        let before = std::mem::replace(&mut self.warned.free_used, used);
        let crossed = |mark: u32| before < mark && used >= mark;
        if crossed(free::KEY_LIMIT) && limit > free::KEY_LIMIT {
            let spent = free::KEY_LIMIT;
            self.info(format!("free: key A used its {spent} requests; key B takes over ({limit} today in all)."));
        }
        if crossed(free::Quota::warn_at()) {
            self.info(format!("free: {used} of {limit} requests today. Resets at {}.", free::resets_at()));
        }
    }

    /// DeepSeek needs its balance, and Grok its week, as soon as a tab with it is in use.
    fn watch_model(&mut self) {
        let model = self.tab().model_name().to_string();
        if self.warned.model.as_ref() == Some(&model) {
            return;
        }
        if model::is_deepseek(&model) {
            self.refresh_balance();
        }
        if model::is_grok(&model) {
            self.after(grok::usage(), |e, limits| e.grok_limits = limits.or(e.grok_limits.take()));
        }
        self.warned.model = Some(model);
    }

    fn refresh_balance(&self) {
        self.after(deepseek::balance(), |e, usd| {
            let Some(usd) = usd else { return };
            e.balance = Some(usd);
            if usd < 0.5 && !std::mem::replace(&mut e.warned.low_balance, true) {
                e.error(format!("DeepSeek balance low: ${usd:.2}. Top up at platform.deepseek.com/top_up"));
            }
        });
    }

    fn refresh_plan(&self) {
        // No claude, not logged in, offline: the bar keeps what it had.
        self.after(plan::fetch_report(), |e, report| {
            if let Ok(report) = report {
                e.take_report(&report);
            }
        });
    }

    fn look_for_update(&self) {
        if phx_base::env::var("PHX_NO_UPDATE_CHECK").is_some() {
            return;
        }
        self.after(update::available(), |e, found| {
            // Without network the bar keeps what it had.
            if let Ok(found) = found {
                e.update = found;
            }
        });
    }

    fn take_report(&mut self, report: &str) {
        if let Some(read) = plan::read_report(report, chrono::Local::now()) {
            self.limits = Some(plan::after_report(self.limits.as_ref(), &read));
        }
    }

    pub(crate) fn save_settings(&mut self) {
        if self.settings != self.saved {
            let done = self.settings.save(&self.saved);
            self.told("the settings", done);
            self.saved = self.settings.clone();
        }
        let of = |value: fn(&Tab) -> Option<String>| {
            let pair = move |t: &Tab| Some((t.cwd.to_string_lossy().into_owned(), value(t)?));
            self.tabs.iter().filter_map(pair).collect()
        };
        let now = Left {
            tabs: self.tabs.iter().map(|t| t.cwd.clone()).collect(),
            models: of(|t| t.picked.clone()),
            sessions: of(|t| t.session_id.clone()),
            commands: self.commands.clone(),
            limits: self.limits.clone(),
        };
        if now != self.left {
            let done = now.save(self.place);
            self.told("the open tabs", done);
            self.left = now;
        }
    }

    /// Says once that something could not be saved, not at every change.
    fn told(&mut self, what: &str, done: std::io::Result<()>) {
        match done {
            Ok(()) => drop(self.warned.not_saved.remove(what)),
            Err(e) if self.warned.not_saved.insert(what.into()) => self.error(format!("could not save {what}: {e}")),
            Err(_) => {}
        }
    }
}
