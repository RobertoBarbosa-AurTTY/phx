//! When the computers are synced: at the start, a moment after a setting changes, when a file here changed (looked at
//! every 20 s, without network), and every ten minutes while someone is at the window. The database sleeps the rest.
use crate::Engine;
use crate::wire::SyncStatus;
use phx_base::format;
use phx_sync::{Outcome, Syncer};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

const REMOTE_EVERY: Duration = Duration::from_secs(600);
/// Changes made together go together.
const PAUSE: Duration = Duration::from_secs(3);

pub(crate) struct State {
    syncer: Arc<Syncer>,
    pub status: SyncStatus,
    again: bool,
    last: Option<Instant>,
    changes: u64,
}

impl State {
    pub fn new(syncer: Syncer) -> Self {
        let status = if phx_sync::configured() { SyncStatus::Idle } else { SyncStatus::Off };
        Self { syncer: Arc::new(syncer), status, again: false, last: None, changes: 0 }
    }

    pub fn machine(&self) -> String {
        self.syncer.info().machine
    }

    pub fn syncer(&self) -> Arc<Syncer> {
        self.syncer.clone()
    }
}

fn label(setting: &str) -> &str {
    match setting {
        "defaultModel" => "default model",
        "redact" => "filter",
        "prune" => "economy",
        other => other,
    }
}

impl Engine {
    /// `manual`: asked with `/sync`, so it always says how it went.
    pub(crate) fn start_sync(&mut self, manual: bool) {
        if !phx_sync::configured() {
            self.sync.status = SyncStatus::Off;
            if manual {
                self.error("sync off: missing ~/.config/phoenix-a/neon.url with the Neon connection string");
            }
            return;
        }
        if self.sync.status == SyncStatus::Running {
            self.sync.again = true;
            return;
        }
        self.sync.status = SyncStatus::Running;
        let (syncer, settings) = (self.sync.syncer(), self.settings.synced());
        syncer.note_settings(&settings);
        self.after(async move { phx_sync::sync_now(&syncer, &settings).await }, move |e, done| {
            match done {
                Ok(outcome) => {
                    e.sync.status = SyncStatus::Idle;
                    e.sync.last = Some(Instant::now());
                    let pushed = outcome.pushed;
                    e.synced(outcome);
                    if manual {
                        e.info(e.sync_text(pushed));
                    }
                }
                Err(why) => {
                    e.sync.status = SyncStatus::Error;
                    if manual {
                        e.error(format!("could not sync: {why:#} (keeping the local files)"));
                    }
                }
            }
            if std::mem::take(&mut e.sync.again) {
                e.start_sync(false);
            }
        });
    }

    fn synced(&mut self, done: Outcome) {
        let mut what: Vec<String> = vec![];
        if !done.settings.is_empty() {
            let names: Vec<&str> = done.settings.keys().map(|k| label(k)).collect();
            what.push(format!("settings ({})", names.join(", ")));
            self.settings.apply(&done.settings);
            self.restart_idle_sessions();
        }
        for (folder, name) in [("agents", "agent"), ("flows", "flow"), ("tickets", "ticket"), ("study", "study note")] {
            let n = done.pulled.get(folder).copied().unwrap_or(0);
            if n > 0 {
                what.push(format!("{n} {name}(s)"));
            }
        }
        if done.keys > 0 {
            what.push(format!("{} API key(s)", done.keys));
            self.models.0 = None;
        }
        if !what.is_empty() {
            self.reload();
            let from = self.sync.syncer.info().peer.map(|p| format!(" from {}", p.machine)).unwrap_or_default();
            self.info(format!("⟳ received{from}: {}", what.join(", ")));
        }
        if !done.closed_keys.is_empty() {
            let keys = done.closed_keys.join(", ");
            self.error(format!(
                "⟳ could not open {keys} from the database: use the same neon.url as your other computers"
            ));
        }
        for copy in done.conflicts {
            self.error(format!("⟳ conflict: both versions were kept; the other one is in {copy}"));
        }
    }

    fn sync_text(&self, pushed: usize) -> String {
        let info = self.sync.syncer.info();
        let ago = |at: chrono::DateTime<chrono::Utc>| match format::relative_time(at.timestamp_millis()) {
            t if t.ends_with("min") => format!("{t} ago"),
            t => t,
        };
        let hint = if info.named { "" } else { " (system name; /sync name work changes it)" };
        let mut parts = vec![format!("⟳ this computer: {}{hint}", info.machine)];
        if pushed > 0 {
            parts.push(format!("{pushed} change(s) sent"));
        }
        parts.extend(info.last_sync.map(|at| format!("last sync {}", ago(at))));
        parts.extend(info.peer.map(|p| format!("last change from another PC: {} {}", p.machine, ago(p.at))));
        parts.join(" · ")
    }

    /// `/sync`, `/sync name <x>`
    pub(crate) fn sync_command(&mut self, arg: &str) {
        match arg.split_once(char::is_whitespace) {
            Some(("name", name)) => match self.sync.syncer.set_machine(name) {
                Ok(name) => {
                    self.info(format!("⟳ this computer is now called \"{name}\" in sync"));
                    self.start_sync(false);
                }
                Err(why) => self.error(format!("invalid name: {why}")),
            },
            None if arg.is_empty() => self.start_sync(true),
            _ => self.error("usage: /sync (sync now) · /sync name <work|personal|school>"),
        }
    }

    pub(crate) fn settings_changed(&mut self) {
        if !phx_sync::configured() || !self.sync.syncer.note_settings(&self.settings.synced()) {
            return;
        }
        self.sync.changes += 1;
        let mine = self.sync.changes;
        self.after(tokio::time::sleep(PAUSE), move |e, ()| {
            if e.sync.changes == mine {
                e.start_sync(false);
            }
        });
    }

    pub(crate) fn check_sync(&mut self) {
        if !phx_sync::configured() || self.sync.status == SyncStatus::Running {
            return;
        }
        let looked_at = self.clients.values().any(|c| c.focused);
        let old = self.sync.last.is_none_or(|at| at.elapsed() > REMOTE_EVERY);
        // After an error it waits too: without network each check would try again.
        if looked_at && old {
            self.sync.last = Some(Instant::now());
            return self.start_sync(false);
        }
        if self.sync.status == SyncStatus::Error {
            return;
        }
        let syncer = self.sync.syncer();
        let look = async move { tokio::task::spawn_blocking(move || syncer.local_changed()).await.unwrap_or(false) };
        self.after(look, |e, changed| {
            if changed {
                e.start_sync(false);
            }
        });
    }
}
