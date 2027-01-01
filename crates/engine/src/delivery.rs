//! What happens when a model says it is done. phx compares its plan, has the tools of the project tell whether it works, and
//! another model compare it with what was asked. What is not done goes back, a few times; then the user is told what is left.
//!
//! A piece of work begins with a message of the user and goes on until it is checked: what they write meanwhile joins it.
use crate::Engine;
use crate::review::{self, Reviewed, Work};
use phx_base::{format, paths, shell, text};
use phx_domain::conversations::{Carried, carried_over};
use phx_domain::session::{Content, Input};
use phx_domain::state::{
    Block, DeliveryBlock, DeliveryLine, DeliveryState, Mark, Mode, Queued, SENT_BACK, Task, Tone, ToolStatus, next_id,
};
use phx_domain::{edits, model, rules, tasks, work};
use phx_models::choices;
use phx_trust::{
    Asked, By, Changes, Check, Finding, Isolation, ItemState, Plan, Stage, StageId, Start, State, Verdict, consent,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};
use tokio::sync::watch;
use uuid::Uuid;

/// How many times a work goes back before the user decides.
pub(crate) const ROUNDS: u32 = 3;
/// Of a command, how many words are looked at for the folders it names.
const MOST_WORDS: usize = 300;
/// What phx sends in the name of the check begins with this.
pub(crate) const FROM_CHECK: &str = "[phx · delivery check";

/// A folder as it was, once it is read.
type Began = watch::Receiver<Option<Arc<Start>>>;

struct Delivery {
    id: String,
    /// Grows at each message and each check: what was asked before it answers to nobody.
    serial: u64,
    /// The folder of the tab, unless it is the home folder, and every other project the agent went to.
    places: Vec<(PathBuf, Began)>,
    /// Where the last `cd` of the agent went.
    at: PathBuf,
    /// Files it edited that are in no project.
    loose: Vec<PathBuf>,
    /// The project being checked, those that changed, and what is still to be checked of them.
    cwd: PathBuf,
    changed: Vec<PathBuf>,
    next: Vec<(PathBuf, Changes)>,
    began_at: i64,
    before: String,
    requests: Vec<String>,
    /// The tasks as they were at the beginning, and as they were last seen.
    had: Vec<Task>,
    seen: Vec<Task>,
    dropped: Vec<String>,
    /// Times it went back.
    round: u32,
    /// By the user, in the middle of an answer.
    stopped: bool,
    stop: watch::Sender<bool>,
    /// The card in the chat of the check that runs.
    card: Option<String>,
    last: Option<(PathBuf, Reviewed)>,
    /// Waits for the user to allow the commands.
    asking: Option<Seen>,
}

/// What a check knows so far.
#[derive(Clone)]
struct Seen {
    changes: Changes,
    plan: Plan,
    when: (i64, Instant),
}

#[derive(Default)]
pub(crate) struct Deliveries(HashMap<String, Delivery>);

async fn told(mut stop: watch::Receiver<bool>) {
    if stop.wait_for(|s| *s).await.is_err() {
        std::future::pending::<()>().await;
    }
}

fn begin(cwd: &Path, start: impl Future<Output = Start> + Send + 'static) -> (PathBuf, Began) {
    let (tx, rx) = watch::channel(None);
    tokio::spawn(async move { tx.send(Some(Arc::new(start.await))) });
    (cwd.into(), rx)
}

/// The files and folders a call names. `at` follows its `cd`.
fn named(input: &Input, at: &mut PathBuf) -> Vec<PathBuf> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).filter(|t| !t.is_empty());
    let resolve = |at: &Path, name: &str| paths::resolve(at, &paths::expand_home(name));
    let keys = ["file_path", "notebook_path", "path", "directory", "cwd"];
    let mut all: Vec<PathBuf> = keys.into_iter().filter_map(text).map(|name| resolve(at, name)).collect();
    let command = text("command").unwrap_or_default().replace("${HOME}", "~").replace("$HOME", "~");
    let words = command.split(|c: char| c.is_whitespace() || ";|&()<>\"'`=".contains(c)).filter(|w| !w.is_empty());
    let mut before = "";
    for word in words.take(MOST_WORDS) {
        let path = resolve(at, word);
        if path.exists() {
            if before == "cd" && path.is_dir() {
                at.clone_from(&path);
            }
            all.push(path);
        }
        before = word;
    }
    all
}

/// The tasks of the agent, as a stage. `None` when it kept none.
fn plan_stage(open: &[Task], all: &[Task], dropped: &[String]) -> Stage {
    let mut stage = Stage { how: "the list of tasks of the agent".into(), ..Stage::new(StageId::Plan) };
    let done = all.iter().filter(|t| !open.contains(t)).count();
    stage.state = match (open.is_empty(), dropped.is_empty(), all.is_empty()) {
        (false, ..) => State::Failed,
        (_, false, _) => State::Warnings,
        (.., true) => State::NotApplicable,
        _ => State::Verified,
    };
    let mut seen =
        if all.is_empty() { "no list of tasks".into() } else { format!("{done} of {} tasks done", all.len()) };
    if !open.is_empty() {
        seen += &format!(" · open: {}", open.iter().map(|t| t.content.as_str()).collect::<Vec<_>>().join("; "));
    }
    if !dropped.is_empty() {
        seen += &format!(" · taken out without being done: {}", dropped.join("; "));
    }
    stage.seen = seen;
    stage
}

fn review_stage(reviewed: &Result<Reviewed, String>, ms: u64) -> Stage {
    let mut stage = Stage { ms, ..Stage::new(StageId::Review) };
    match reviewed {
        Err(why) => stage.seen = format!("the reviewer could not work: {why}"),
        Ok(r) => {
            let count = |s: ItemState| r.items.iter().filter(|i| i.state == s).count();
            stage.how = format!("{}, which did not do the work and only read it", r.model);
            stage.seen = format!("{} of {} asked for were delivered", count(ItemState::Delivered), r.items.len());
            for (state, word) in [
                (ItemState::Partial, "half done"),
                (ItemState::Missing, "missing"),
                (ItemState::NotVerified, "not verified"),
            ] {
                if count(state) > 0 {
                    stage.seen += &format!(", {} {word}", count(state));
                }
            }
            let problems = r.findings.iter().filter(|f| f.blocks).count();
            if problems > 0 {
                stage.seen += &format!(" · {problems} problem{}", if problems == 1 { "" } else { "s" });
            }
            stage.state = if r.sends_back() {
                State::Failed
            } else if count(ItemState::NotVerified) > 0 {
                State::NotVerified
            } else {
                State::Verified
            };
        }
    }
    stage
}

/// The check as the card in the chat shows it: what phx saw, what was asked for, and what is wrong.
fn lines(check: &Check) -> Vec<DeliveryLine> {
    let stages = check.stages.iter().filter(|s| !matches!(s.id, StageId::Changes) && s.state != State::NotApplicable);
    let mut all: Vec<DeliveryLine> = stages
        .map(|s| DeliveryLine {
            mark: match s.state {
                State::Verified | State::NotApplicable => Mark::Ok,
                State::Warnings => Mark::Warn,
                State::NotVerified => Mark::Unknown,
                State::Failed => Mark::Fail,
            },
            text: format!(
                "{:?}: {}{}",
                s.id,
                s.seen,
                s.isolation.map_or(String::new(), |i| format!(" · {}", i.words()))
            ),
            detail: String::new(),
        })
        .collect();
    all.extend(check.delivery.iter().flat_map(|d| &d.items).map(|i| DeliveryLine {
        mark: match i.state {
            ItemState::Delivered => Mark::Ok,
            ItemState::Partial => Mark::Warn,
            ItemState::Missing => Mark::Fail,
            ItemState::NotVerified => Mark::Unknown,
        },
        text: i.text.clone(),
        detail: if i.state == ItemState::Delivered { String::new() } else { i.proof.clone() },
    }));
    let place = |f: &Finding| match (&f.file, f.line) {
        (Some(file), Some(line)) => format!(" · {file}:{line}"),
        (Some(file), None) => format!(" · {file}"),
        _ => String::new(),
    };
    all.extend(check.findings.iter().filter(|f| f.blocks).map(|f| DeliveryLine {
        mark: Mark::Fail,
        text: format!("{}{}", f.title, place(f)),
        detail: text::head(&f.evidence, 600).into(),
    }));
    all.extend(check.findings.iter().filter(|f| !f.blocks).map(|f| DeliveryLine {
        mark: Mark::Note,
        text: format!("{}{}", f.title, place(f)),
        detail: String::new(),
    }));
    all
}

/// What the agent is told to finish.
fn back(check: &Check, open: &[Task], round: u32) -> String {
    let mut parts = vec![format!(
        "{FROM_CHECK} · {round} of {ROUNDS}] The work is not finished. phx compared it with what the user asked, with your own plan, and with what the tools of the project and an independent reviewer saw."
    )];
    let mut list = |title: &str, all: Vec<String>| {
        if !all.is_empty() {
            parts.push(format!("{title}\n{}", all.join("\n")));
        }
    };
    list("Tasks of your plan that are still open:", open.iter().map(|t| format!("- {}", t.content)).collect());
    let items = check.delivery.iter().flat_map(|d| &d.items);
    let undone = items.filter(|i| matches!(i.state, ItemState::Partial | ItemState::Missing));
    list(
        "Asked for by the user, and not delivered:",
        undone.map(|i| format!("- [{}] {}: {}", review::state(i.state), i.text, i.proof)).collect(),
    );
    let wrong = check.findings.iter().filter(|f| f.blocks).map(|f| {
        let place = f
            .file
            .as_ref()
            .map_or(String::new(), |p| format!(" ({p}{})", f.line.map_or(String::new(), |l| format!(":{l}"))));
        let evidence: String = f.evidence.lines().map(|l| format!("\n  {l}")).collect();
        format!("- {}{place}{evidence}", f.title)
    });
    list("What is wrong:", wrong.collect());
    parts.push("Finish all of it now, whole and connected from end to end: nothing for later, nothing that only looks done. Correct the cause, and never weaken a test, a setting or the list of tasks to pass. Do not try again what the user denied. Then verify it yourself, bring your tasks up to date, and say in a few lines what you did.\nIf a point is wrong, show it with the code, and leave it. What failed before your work and has nothing to do with the request is not yours to change: say so. If something needs a decision or an approval that only the user can give, do the rest and end with one line that begins with `BLOCKED:`.".into());
    parts.join("\n\n")
}

/// The words of the card, above what was seen.
fn title(check: &Check) -> String {
    let items = check.delivery.as_ref().map(|d| d.items.as_slice()).unwrap_or_default();
    let done = items.iter().filter(|i| i.state == ItemState::Delivered).count();
    if items.is_empty() { String::new() } else { format!("{done} of {} delivered", items.len()) }
}

impl Engine {
    /// A message of the user goes to the model: a piece of work begins, or goes on with it.
    pub(crate) fn delivery_asked(&mut self, i: usize, text: &str, edited: bool) {
        let tab = &self.tabs[i];
        let id = tab.id.clone();
        if text.starts_with(FROM_CHECK) || self.running_flows.waiters.contains_key(&id) {
            return;
        }
        let off = !self.settings.delivery || tab.mode != Mode::Agent;
        if edited || off {
            self.forget_delivery(&id);
        }
        if off {
            return;
        }
        let tab = &self.tabs[i];
        if self.deliveries.0.contains_key(&id) {
            self.stop_check(i, "you wrote meanwhile: it is checked after the next answer");
            if let Some(d) = self.deliveries.0.get_mut(&id) {
                if std::mem::take(&mut d.stopped) {
                    d.requests.push("(the user stopped the answer here)".into());
                }
                d.requests.push(text.into());
                d.round = 0;
            }
            return;
        }
        let cwd = tab.cwd.clone();
        let own = phx_trust::checks(&cwd).then(|| begin(&tab.cwd, async move { phx_trust::start(&cwd).await }));
        let said = tab.conversation().unwrap_or_default();
        let delivery = Delivery {
            id: Uuid::new_v4().to_string(),
            serial: 0,
            places: own.into_iter().collect(),
            at: tab.cwd.clone(),
            loose: vec![],
            cwd: tab.cwd.clone(),
            changed: vec![],
            next: vec![],
            began_at: format::now_ms(),
            before: if said.is_empty() { String::new() } else { carried_over(&said, Carried::Previous) },
            requests: vec![text.into()],
            had: tab.tasks.clone(),
            seen: tab.tasks.clone(),
            dropped: vec![],
            round: 0,
            stopped: false,
            stop: watch::channel(false).0,
            card: None,
            last: None,
            asking: None,
        };
        self.deliveries.0.insert(id, delivery);
    }

    /// The agent calls tools: the projects they name, besides that of the tab, are checked too.
    pub(crate) fn delivery_meets(&mut self, i: usize, content: &[Content]) {
        let tab = &self.tabs[i];
        let Some(d) = self.deliveries.0.get_mut(&tab.id) else { return };
        for part in content {
            let Content::ToolUse { name, input, .. } = part else { continue };
            for path in named(input, &mut d.at) {
                let within = |place: &Path| path.starts_with(place);
                let project = phx_trust::project_of(&path);
                let own = phx_trust::checks(&tab.cwd) && within(&tab.cwd);
                match project {
                    // A folder inside the tab's may be a repository of its own.
                    Some(root) if !own || phx_trust::project_of(&tab.cwd).as_ref() != Some(&root) => {
                        if !d.places.iter().any(|(p, _)| *p == root) {
                            let (cwd, at) =
                                (root.clone(), UNIX_EPOCH + Duration::from_millis(d.began_at.max(0) as u64));
                            d.places.push(begin(&root, async move { phx_trust::started(&cwd, at).await }));
                        }
                    }
                    None if !own && edits::edited_path(&tab.cwd, name, input).is_some() => {
                        // What Claude Code keeps for itself, and what is outside the home folder, is no work of the user.
                        let home = paths::home();
                        if within(&home) && !within(&home.join(".claude")) && !d.loose.contains(&path) {
                            d.loose.push(path);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Something the user wrote during the answer was taken in.
    pub(crate) fn delivery_joined(&mut self, i: usize, text: String) {
        if let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id) {
            d.requests.push(text);
        }
    }

    pub(crate) fn delivery_interrupted(&mut self, i: usize) {
        if self.tabs[i].busy {
            if let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id) {
                d.stopped = true;
            }
        } else {
            self.stop_check(i, "you stopped the check");
        }
    }

    /// The list of tasks may have changed.
    pub(crate) fn watch_plan(&mut self, i: usize) {
        let tab = &self.tabs[i];
        let Some(d) = self.deliveries.0.get_mut(&tab.id).filter(|d| d.seen != tab.tasks) else { return };
        d.dropped.extend(tasks::dropped(&d.seen, &tab.tasks));
        d.dropped.retain(|gone| !tab.tasks.iter().any(|t| t.content == *gone));
        d.seen = tab.tasks.clone();
    }

    pub(crate) fn forget_delivery(&mut self, tab: &str) {
        if let Some(d) = self.deliveries.0.remove(tab) {
            d.stop.send_replace(true);
        }
    }

    /// Ends the check that runs, if one does; the work waits for the next answer.
    fn stop_check(&mut self, i: usize, why: &str) {
        let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id) else { return };
        d.serial += 1;
        d.stop.send_replace(true);
        d.asking = None;
        if let Some(card) = d.card.take() {
            self.tabs[i].change_delivery(&card, |b| {
                if matches!(b.state, DeliveryState::Checking | DeliveryState::Ask) {
                    (b.state, b.title) = (DeliveryState::Stopped, why.into());
                }
            });
        }
    }

    /// An answer is over. True: it is being checked, and who waits for the end of the work goes on waiting.
    pub(crate) fn delivery_ended(&mut self, i: usize, ok: bool) -> bool {
        let tab = &self.tabs[i];
        // More was written, or agents still work: there will be another end.
        let more = tab.queue.iter().any(|q| !q.dropped) || tab.running_agents().next().is_some();
        let Some(d) = self.deliveries.0.get_mut(&tab.id) else { return false };
        if !ok || d.stopped || more {
            return false;
        }
        d.stop.send_replace(true);
        d.serial += 1;
        d.stop = watch::channel(false).0;
        let (id, own, serial, places) = (tab.id.clone(), tab.cwd.clone(), d.serial, d.places.clone());
        let look = async move {
            let (mut changed, mut failed) = (vec![], vec![]);
            for (cwd, mut began) in places {
                let start = began.wait_for(Option::is_some).await.ok().and_then(|s| s.clone());
                let changes = match start {
                    Some(start) => phx_trust::delivered(&cwd, &start).await,
                    None => Err("the folder could not be read when the work began".into()),
                };
                match changes {
                    Ok(changes) if changes.files.is_empty() => {}
                    Ok(changes) => changed.push((cwd, changes)),
                    Err(why) => failed.push(format!("{}: {why}", paths::tilde(&cwd))),
                }
            }
            // The folder of the tab may hold the other projects, or be inside one: nothing is checked twice.
            let real = own.canonicalize().unwrap_or_else(|_| own.clone());
            let others: Vec<PathBuf> = changed.iter().map(|(p, _)| p.clone()).filter(|p| *p != own).collect();
            let elsewhere =
                |c: &Changes| c.files.iter().all(|f| others.iter().any(|p| real.join(&f.path).starts_with(p)));
            changed.retain(|(p, c)| *p != own || !elsewhere(c));
            (changed, failed)
        };
        self.after(look, move |e, (changed, failed)| e.delivery_changed(&id, serial, changed, failed));
        true
    }

    /// The tab, while the check that asked is still the one that counts.
    fn checking(&self, tab: &str, serial: u64) -> Option<usize> {
        let i = self.at(tab)?;
        self.deliveries.0.get(tab).filter(|d| d.serial == serial && !self.tabs[i].busy).map(|_| i)
    }

    fn left(&self, i: usize) -> Vec<Task> {
        let tab = &self.tabs[i];
        let had = self.deliveries.0.get(&tab.id).map(|d| d.had.as_slice()).unwrap_or_default();
        tasks::left(had, &tab.tasks)
    }

    /// What was edited in no project, or could not be read, is said: silence would look like a yes.
    fn delivery_unseen(&mut self, i: usize, failed: &[String]) {
        let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id) else { return };
        let since = UNIX_EPOCH + Duration::from_millis(d.began_at.max(0) as u64);
        let written = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= since);
        let loose = std::mem::take(&mut d.loose).into_iter().filter(written);
        let mut all: Vec<String> = loose.map(|p| format!("{}: it is in no git project", paths::tilde(&p))).collect();
        all.extend_from_slice(failed);
        if !all.is_empty() {
            self.tabs[i].notice(format!("not verified · {}", all.join(" · ")), Tone::Error);
        }
    }

    fn delivery_changed(&mut self, tab: &str, serial: u64, mut changed: Vec<(PathBuf, Changes)>, failed: Vec<String>) {
        let Some(i) = self.checking(tab, serial) else { return };
        let open = self.left(i);
        let answer = self.last_answer(i);
        let blocked = tasks::blocked(&answer);
        let when = (format::now_ms(), Instant::now());
        self.delivery_unseen(i, &failed);
        if changed.is_empty() && !failed.is_empty() {
            return self.delivery_over(i);
        }
        let all = changed.iter().map(|(p, _)| p.clone()).collect();
        let own = self.tabs[i].cwd.clone();
        let (cwd, changes) = if changed.is_empty() { (own, Changes::default()) } else { changed.remove(0) };
        if let Some(d) = self.deliveries.0.get_mut(tab) {
            (d.cwd, d.changed, d.next) = (cwd, all, changed);
        }
        let quiet = changes.files.is_empty();
        // A question, or a plan that waits for a yes.
        if quiet && blocked.is_none() && (open.is_empty() || answer.trim_end().ends_with('?')) {
            return self.delivery_over(i);
        }
        if let Some(why) = blocked {
            let card = self.card(i, DeliveryState::Waiting, format!("waiting for you: {why}"));
            let left = |t: &Task| DeliveryLine { mark: Mark::Unknown, text: t.content.clone(), detail: String::new() };
            self.tabs[i].change_delivery(&card, |b| b.lines = open.iter().map(left).collect());
            if let Some(d) = self.deliveries.0.get_mut(tab) {
                d.card = None;
            }
            self.notify_delivery(i, "Waiting for you");
            // The answer of the user goes on with this work.
            return self.show_cards(i);
        }
        let again = self.deliveries.0.get(tab).is_some_and(|d| d.round < ROUNDS);
        // What is not done yet needs no test to be told so.
        if quiet || !open.is_empty() && again {
            let seen = Seen { changes, plan: Plan::default(), when };
            return self.delivery_told(i, seen, (vec![], vec![]), None, 0, false);
        }
        self.delivery_check(i, changes);
    }

    /// Checks one of the projects that changed.
    fn delivery_check(&mut self, i: usize, changes: Changes) {
        self.card(i, DeliveryState::Checking, "reading what changed".into());
        let id = self.tabs[i].id.clone();
        let Some(d) = self.deliveries.0.get(&id) else { return };
        let (cwd, serial, when) = (d.cwd.clone(), d.serial, (format::now_ms(), Instant::now()));
        let project = cwd.clone();
        let look = async move {
            let plan = phx_trust::commands(&cwd, &changes).await.unwrap_or_default();
            let changed = phx_trust::command_changed(&cwd, &changes).await;
            let may = plan.commands.is_empty() || !changed && consent::given(&cwd, &plan);
            (Seen { changes, plan, when }, may, changed)
        };
        self.after(look, move |e, (seen, may, changed)| {
            let Some(i) = e.checking(&id, serial) else { return };
            if may {
                return e.delivery_run(i, seen, true);
            }
            let why = if changed {
                "the command that checks the project was changed in this work: run it?"
            } else {
                "may phx run these commands of the project at the end of each work?"
            };
            let why = format!("{why} They run {}.", e.settings.isolation.words());
            if !e.judges("Bash") {
                return e.delivery_ask(i, seen, &why);
            }
            // The commands come from files of the project, which nobody vouched for: never judged as ordinary.
            e.card(i, DeliveryState::Checking, "the reviewer is judging the commands of the check".into());
            let commands: Vec<String> = seen.plan.commands.iter().map(phx_trust::Planned::shown).collect();
            let input = serde_json::json!({ "command": commands.join("\n") });
            let mut case = e.case(i, "Bash", input.as_object().unwrap_or(&Default::default()), None);
            case.work |= work::is_work(&project);
            case.cwd = project;
            case.description = Some("phx checks the finished work with the types and the tests of the project".into());
            case.danger =
                Some(if changed { "the command was changed in this same work" } else { "code of the project" }.into());
            e.judge(case, move |e, judged| {
                let Some(i) = e.checking(&id, serial) else { return };
                match judged {
                    Ok(judged) => {
                        let what = if judged.allowed { "allowed" } else { "refused" };
                        let line = format!("{} {what} the commands of the check: {}", judged.by, judged.why);
                        e.tabs[i].notice(line, Tone::Info);
                        e.delivery_run(i, seen, judged.allowed);
                    }
                    Err(_) => e.delivery_ask(i, seen, &why),
                }
            });
        });
    }

    fn delivery_ask(&mut self, i: usize, seen: Seen, why: &str) {
        let card = self.card(i, DeliveryState::Ask, why.into());
        let commands = seen.plan.commands.iter().map(phx_trust::Planned::shown).collect();
        self.tabs[i].change_delivery(&card, |b| b.commands = commands);
        let id = self.tabs[i].id.clone();
        if let Some(d) = self.deliveries.0.get_mut(&id) {
            d.asking = Some(seen);
        }
        self.notify_delivery(i, "May phx check the work?");
    }

    /// `run`, `always`, `skip` and `stop`, the buttons of a card.
    pub(crate) fn delivery_button(&mut self, what: &str, card: &str) -> Result<(), crate::Refused> {
        let i = self.active;
        let tab = &self.tabs[i];
        let mine = self.deliveries.0.get_mut(&tab.id).filter(|d| d.card.as_deref() == Some(card));
        let Some(d) = mine else { return Err("This check is over.".into()) };
        if what == "stop" {
            self.stop_check(i, "you stopped the check");
            self.show_cards(i);
            return Ok(());
        }
        let Some(seen) = d.asking.take() else { return Err("This was already answered.".into()) };
        if what == "always"
            && let Err(e) = consent::give(&d.cwd, &seen.plan)
        {
            self.error(format!("could not keep your answer: {e}"));
        }
        self.delivery_run(i, seen, what != "skip");
        Ok(())
    }

    fn delivery_run(&mut self, i: usize, seen: Seen, may: bool) {
        let tab = &self.tabs[i];
        let id = tab.id.clone();
        let Some(d) = self.deliveries.0.get(&id) else { return };
        let cwd = d.cwd.clone();
        let (serial, stop, again) = (d.serial, d.stop.subscribe(), d.round < ROUNDS);
        self.card(i, DeliveryState::Checking, "checking the types".into());
        let (me, of) = (self.me.clone(), id.clone());
        let how = may.then_some(self.settings.isolation);
        let mut tell = move |stage: &Stage| {
            if stage.id == StageId::Types {
                let of = of.clone();
                me.run(move |e| {
                    if let Some(i) = e.checking(&of, serial) {
                        e.card(i, DeliveryState::Checking, "running the tests".into());
                    }
                });
            }
        };
        let work = async move {
            let ran = phx_trust::verify(&cwd, &seen.changes, &seen.plan, how, &stop, &mut tell).await;
            (seen, ran)
        };
        self.after(work, move |e, (seen, ran)| {
            let Some(i) = e.checking(&id, serial) else { return };
            // What does not run yet is not worth a reviewer; at the end the user gets the whole picture.
            if again && ran.0.iter().any(|s| s.state == State::Failed) {
                return e.delivery_told(i, seen, ran, None, 0, false);
            }
            e.delivery_review(i, seen, ran);
        });
    }

    fn delivery_review(&mut self, i: usize, seen: Seen, ran: (Vec<Stage>, Vec<Finding>)) {
        let answer = self.last_answer(i);
        let tab = &self.tabs[i];
        let Some(d) = self.deliveries.0.get(&tab.id) else { return };
        let builder = tab.model_name().to_string();
        let of_stage = |s: &Stage| {
            let ran = s.isolation.map_or(String::new(), |i| format!(" · {}", i.words()));
            format!("{:?}: {:?}. {} [{}{ran}]", s.id, s.state, s.seen, s.how)
        };
        let mut facts: Vec<String> = ran.0.iter().map(of_stage).collect();
        facts.extend(tab.blocks.iter().filter_map(|b| match &**b {
            Block::Tool(t) if t.status == ToolStatus::Denied && t.started_at >= d.began_at => {
                let what = serde_json::to_string(&t.input).unwrap_or_default();
                let who = if t.judged.is_some() { "reviewer of permissions" } else { "user" };
                Some(format!("The {who} denied: {} {}", t.name, text::head(&what, 300)))
            }
            _ => None,
        }));
        let others: Vec<String> = d.changed.iter().filter(|p| **p != d.cwd).map(|p| paths::tilde(p)).collect();
        if !others.is_empty() {
            facts.push(format!(
                "This work also changed other projects, and each is checked by itself: {}. Leave out what was asked for them: it is not missing here.",
                others.join(", ")
            ));
        }
        let last = d.last.clone().filter(|(of, _)| *of == d.cwd).map(|(_, last)| last);
        let lines: u32 = seen.changes.files.iter().map(|f| f.added + f.removed).sum();
        let work = Work {
            cwd: d.cwd.clone(),
            model: builder,
            before: d.before.clone(),
            requests: d.requests.clone(),
            plan: tab.tasks.iter().map(|t| t.content.clone()).collect(),
            dropped: d.dropped.clone(),
            rules: rules::prompt(&d.cwd, false, false).unwrap_or_default(),
            files: seen.changes.files.iter().map(|f| format!("{} ({:?})", f.path, f.what)).collect(),
            small: seen.changes.files.len() <= 2 && lines <= 30 && tab.tasks.is_empty() && last.is_none(),
            last: last.map(|last| (last, answer)),
            ..Work::default()
        };
        let began = d.places.iter().find(|(p, _)| *p == d.cwd).map(|(_, began)| began.clone());
        let (id, serial, stop) = (tab.id.clone(), d.serial, d.stop.subscribe());
        let who = choices::label(review::reviewer(&work.model)).to_string();
        self.card(i, DeliveryState::Checking, format!("{who} is comparing it with what you asked"));
        let look = async move {
            let started = Instant::now();
            let (diff, commits) = phx_trust::shown(&work.cwd, &seen.changes).await;
            if !commits.trim().is_empty() {
                facts.push(format!("Commits made in this work:\n{}", commits.trim()));
            }
            let work = Work { diff, facts: facts.join("\n"), ..work };
            let reviewed = tokio::select! {
                done = review::review(&work) => done.map_err(|e| format!("{e:#}")),
                () = told(stop) => Err("stopped".into()),
            };
            let start = began.and_then(|b| b.borrow().clone());
            let moved = match &start {
                Some(start) => phx_trust::moved(&work.cwd, start, &seen.changes).await,
                None => false,
            };
            (seen, ran, reviewed, started.elapsed().as_millis() as u64, moved)
        };
        self.after(look, move |e, (seen, ran, reviewed, ms, moved)| {
            // It was paid for, also when nobody waits for it any more.
            if let Ok(r) = &reviewed {
                e.review_used(&id, r, ms);
            }
            if let Some(i) = e.checking(&id, serial) {
                e.delivery_told(i, seen, ran, Some(reviewed), ms, moved);
            }
        });
    }

    fn review_used(&self, tab: &str, reviewed: &Reviewed, ms: u64) {
        let project = self.at(tab).map(|i| self.tabs[i].name.clone()).unwrap_or_default();
        let row = phx_usage::Row {
            project,
            model: reviewed.model.clone(),
            provider: "claude".into(),
            tokens_in: reviewed.used.tokens_in,
            tokens_out: reviewed.used.tokens_out,
            cache_read: reviewed.used.cache_read,
            duration_ms: ms,
            ok: true,
            ..Default::default()
        };
        phx_usage::record(&phx_usage::file(), row);
    }

    /// Everything that will be known is known: it goes back, or it is over.
    fn delivery_told(
        &mut self,
        i: usize,
        seen: Seen,
        (mut stages, mut findings): (Vec<Stage>, Vec<Finding>),
        reviewed: Option<Result<Reviewed, String>>,
        ms: u64,
        moved: bool,
    ) {
        let (open, said) = (self.left(i), self.last_answer(i));
        let tab = &self.tabs[i];
        let Some(d) = self.deliveries.0.get_mut(&tab.id) else { return };
        stages.push(plan_stage(&open, &tab.tasks, &d.dropped));
        let mut items = vec![];
        let mut reviewer = None;
        if let Some(reviewed) = reviewed {
            stages.push(review_stage(&reviewed, ms));
            if let Ok(r) = reviewed {
                (items, reviewer) = (r.items.clone(), Some(r.model.clone()));
                findings.extend(r.findings.clone());
                d.last = Some((d.cwd.clone(), r));
            }
        }
        let asked = Asked { by: By::Phx, request: d.requests.join(" · "), said };
        let told = phx_trust::Delivery {
            id: d.id.clone(),
            round: d.round + 1,
            model: model_shown(tab.model_name()),
            reviewer,
            items,
        };
        let check = phx_trust::conclude(&d.cwd, asked, seen.changes, (stages, findings), moved, seen.when, Some(told));
        let kept = phx_trust::keep(&check);
        let failed = check.verdict == Verdict::Rejected;
        let again = failed && d.round < ROUNDS;
        let state = match (again, failed) {
            (true, _) => DeliveryState::Back,
            (_, true) => DeliveryState::Failed,
            _ => DeliveryState::Done,
        };
        let card = self.card(i, state, title(&check));
        self.tabs[i].change_delivery(&card, |b| {
            b.lines = lines(&check);
            b.unsure = check.verdict == Verdict::Incomplete;
            b.check = kept.is_ok().then(|| check.id.clone());
        });
        self.told("the check", kept.map_err(std::io::Error::other));
        if !again {
            if let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id)
                && !d.next.is_empty()
            {
                let (cwd, changes) = d.next.remove(0);
                (d.cwd, d.card) = (cwd, None);
                return self.delivery_check(i, changes);
            }
            let words = if failed { "Not finished: see what is left" } else { "The work was checked" };
            self.notify_delivery(i, words);
            return self.delivery_over(i);
        }
        let Some(d) = self.deliveries.0.get_mut(&self.tabs[i].id) else { return };
        d.card = None;
        d.round += 1;
        let round = d.round;
        let display = format!("{SENT_BACK} ({round} of {ROUNDS})");
        self.send(i, Queued { text: back(&check, &open, round), display: Some(display), ..Default::default() }, None);
    }

    /// The work is over, whatever came of it: the next message begins another.
    fn delivery_over(&mut self, i: usize) {
        let id = self.tabs[i].id.clone();
        self.forget_delivery(&id);
        self.show_cards(i);
    }

    /// The card of the check that runs, made at its first word.
    fn card(&mut self, i: usize, state: DeliveryState, title: String) -> String {
        let tab = &mut self.tabs[i];
        let Some(d) = self.deliveries.0.get_mut(&tab.id) else { return String::new() };
        let title = match (d.cwd == tab.cwd, title.is_empty()) {
            (true, _) => title,
            (_, true) => paths::tilde(&d.cwd),
            _ => format!("{} · {title}", paths::tilde(&d.cwd)),
        };
        let id = d.card.get_or_insert_with(|| next_id("b")).clone();
        let known = tab.blocks.iter().any(|b| b.id() == id);
        if !known {
            let round = d.round + 1;
            tab.push(Block::Delivery(DeliveryBlock { id: id.clone(), round, ..DeliveryBlock::default() }));
        }
        tab.change_delivery(&id, |b| {
            (b.state, b.title) = (state, title);
            b.commands.clear();
        });
        id
    }

    fn last_answer(&self, i: usize) -> String {
        let blocks = self.tabs[i].blocks.iter().rev().take_while(|b| !matches!(&***b, Block::User(_)));
        let mut texts = blocks.filter_map(|b| match &**b {
            Block::Text(t) if !t.text.trim().is_empty() => Some(t.text.clone()),
            _ => None,
        });
        texts.next().unwrap_or_default()
    }

    fn notify_delivery(&mut self, i: usize, words: &str) {
        if self.active == i && self.clients.values().any(|c| c.focused) {
            return;
        }
        self.tabs[i].unread = true;
        shell::notify(&format!("phx · {}", self.tabs[i].name), words, false);
    }

    pub(crate) fn set_isolation(&mut self, how: &str) {
        self.settings.isolation = match how {
            "on" => Isolation::On,
            "net" => Isolation::Net,
            "off" => Isolation::Off,
            "" => {
                let now = self.settings.isolation.words();
                return self.info(format!("the commands that check a project run {now} · /isolation on|net|off"));
            }
            _ => return self.error("use /isolation on, /isolation net or /isolation off"),
        };
        // The page of CodeTrust and the servers of the agents read it from the file, and may be about to.
        self.save_settings();
        self.info(match self.settings.isolation {
            Isolation::On => "the commands that check a project run isolated: no network, and they write only in the project",
            Isolation::Net => "the commands that check a project run isolated, and may use the network · /isolation on takes it away",
            Isolation::Off => "the commands that check a project run without isolation: they reach your files and the network · /isolation on turns it on",
        });
    }

    pub(crate) fn set_delivery(&mut self, on: bool) {
        self.settings.delivery = on;
        if !on {
            for i in 0..self.tabs.len() {
                self.stop_check(i, "the check was turned off");
                let id = self.tabs[i].id.clone();
                self.forget_delivery(&id);
            }
        }
        self.restart_idle_sessions();
        self.info(if on {
            "delivery check on: what is not finished goes back to the model, and you see what was delivered"
        } else {
            "delivery check off: phx takes the model's word that it is done"
        });
    }
}

/// The builder, as the page of CodeTrust names it.
fn model_shown(name: &str) -> String {
    if model::is_grok(name) || model::is_deepseek(name) || model::is_free(name) {
        choices::label(name).into()
    } else {
        choices::label(choices::claude_name(name)).into()
    }
}
