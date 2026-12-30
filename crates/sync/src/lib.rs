//! The user's computers kept the same, through a Postgres database: the settings (each with its own time), the agents, flows
//! and study notes, the tickets, the API keys (encrypted) and the usage history. Conversations and tabs stay local.
//!
//! What both sides had at the last sync tells who changed what. One side changed: it wins. Both did: the newer wins, and
//! for notes the other is kept as `<name> (conflict <computer>).md`. A deletion stays in the database as such.
pub mod secrets;
pub mod store;
mod tickets;

use anyhow::Context;
use chrono::{DateTime, Utc};
use phx_base::{files, paths, shell};
use phx_domain::{agents, flows};
use phx_models::free::{Quota, utc_day};
use phx_models::keys::Key;
use phx_usage::Row;
use secrets::Cipher;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use store::{File, Postgres, Secret, Setting, Store};
use tokio::sync::Mutex;

/// The settings that follow the user, by their names in the database.
pub const SETTINGS: [&str; 8] = ["theme", "defaultModel", "effort", "details", "agent", "redact", "tickets", "prune"];
pub type Settings = Map<String, Value>;

/// The folders of notes, and how deep each one goes.
const FOLDERS: [(&str, usize); 3] = [("agents", 1), ("flows", 1), ("study", 3)];
const MAX_NOTE: u64 = 512 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SettingState {
    /// What both sides had at the last sync.
    #[serde(skip_serializing_if = "Option::is_none")]
    synced: Option<String>,
    /// What this computer has, and since when.
    #[serde(skip_serializing_if = "Option::is_none")]
    local: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peer {
    pub machine: String,
    pub at: DateTime<Utc>,
}

/// What this computer remembers of its last sync.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    machine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_sync: Option<DateTime<Utc>>,
    /// The other computer that last wrote something.
    #[serde(skip_serializing_if = "Option::is_none")]
    peer: Option<Peer>,
    /// `agents/tutor.md` → its hash; none: known to be deleted.
    files: BTreeMap<String, Option<String>>,
    /// uid → the hash of the note.
    tickets: BTreeMap<String, String>,
    settings: BTreeMap<String, SettingState>,
    usage_sent: usize,
    secrets: BTreeMap<String, String>,
}

/// What a sync did here.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Came from another computer: to be applied.
    pub settings: Settings,
    /// Notes written or removed, by folder (`agents`, `flows`, `study`, `tickets`).
    pub pulled: BTreeMap<&'static str, usize>,
    pub keys: usize,
    /// Keys that did not open: the other computers use another `neon.url`.
    pub closed_keys: Vec<&'static str>,
    pub pushed: usize,
    /// The copies made of the notes that lost.
    pub conflicts: Vec<String>,
}

pub struct Info {
    pub machine: String,
    /// The user gave it a name.
    pub named: bool,
    pub last_sync: Option<DateTime<Utc>>,
    pub peer: Option<Peer>,
}

/// Where this computer keeps everything.
pub struct Places {
    /// The folder that has `agents`, and so on.
    pub folders: BTreeMap<&'static str, PathBuf>,
    pub tickets: PathBuf,
    pub state: PathBuf,
    pub usage: PathBuf,
    pub keys: PathBuf,
    pub quota: Quota,
    /// Removed notes go to the desktop's trash.
    pub trash: bool,
    pub now: Box<dyn Fn() -> DateTime<Utc> + Send + Sync>,
}

pub struct Syncer {
    places: Places,
    /// One at a time.
    running: Mutex<()>,
}

pub(crate) fn hash_of(text: &str) -> String {
    Sha256::digest(text)[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn changed_at(file: &Path) -> DateTime<Utc> {
    file.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH).into()
}

struct Note {
    content: String,
    hash: String,
    at: DateTime<Utc>,
}

pub fn configured() -> bool {
    paths::config().join("neon.url").exists()
}

impl Default for Syncer {
    fn default() -> Self {
        let study = phx_base::env::var("CTUI_STUDY").map_or_else(|| paths::data().join("study"), PathBuf::from);
        Self::new(Places {
            folders: [("agents", agents::folder()), ("flows", flows::folder()), ("study", study)].into(),
            tickets: phx_domain::tickets::folder(),
            state: paths::state().join("sync.json"),
            usage: phx_usage::file(),
            keys: paths::config(),
            quota: Quota::default(),
            trash: true,
            now: Box::new(Utc::now),
        })
    }
}

impl Syncer {
    pub fn new(places: Places) -> Self {
        Self { places, running: Mutex::new(()) }
    }

    fn load(&self) -> State {
        // Lost or broken, it is made again: at worst the newer side of each thing wins.
        files::read_json(&self.places.state).and_then(|v| State::deserialize(v).ok()).unwrap_or_default()
    }

    fn save(&self, state: &State) -> anyhow::Result<()> {
        Ok(files::write(&self.places.state, serde_json::to_vec_pretty(state)?)?)
    }

    pub fn info(&self) -> Info {
        let State { machine, last_sync, peer, .. } = self.load();
        let named = machine.is_some();
        let host = || std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|h| h.trim().to_string());
        let machine = machine.or_else(host).filter(|m| !m.is_empty()).unwrap_or_else(|| "this-pc".into());
        Info { machine, named, last_sync, peer }
    }

    /// How this computer is called in the database.
    pub fn set_machine(&self, name: &str) -> Result<String, String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase();
        let good =
            (1..=32).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        if !good {
            return Err("use only letters, digits, dot, hyphen or _ (up to 32)".into());
        }
        let state = State { machine: Some(name.clone()), ..self.load() };
        self.save(&state).map_err(|e| e.to_string())?;
        Ok(name)
    }

    /// Notes when each setting changed here, which decides who wins. True when there is something to send.
    pub fn note_settings(&self, values: &Settings) -> bool {
        let mut state = self.load();
        let (mut changed, mut dirty) = (false, false);
        for key in SETTINGS {
            let value = values.get(key).unwrap_or(&Value::Null).to_string();
            let s = state.settings.entry(key.into()).or_default();
            if s.local.as_ref() != Some(&value) {
                dirty |= s.synced.as_ref().is_some_and(|synced| *synced != value);
                (s.local, s.local_at, changed) = (Some(value), Some((self.places.now)()), true);
            }
        }
        if changed {
            let _ = self.save(&state);
        }
        dirty
    }

    /// Something here was not sent yet. It uses no network.
    pub fn local_changed(&self) -> bool {
        let state = self.load();
        let notes = self.notes();
        let unlike = |path: &str, hash: Option<&String>| state.files.get(path).and_then(Option::as_ref) != hash;
        notes.iter().any(|(path, note)| unlike(path, Some(&note.hash)))
            || state
                .files
                .iter()
                .any(|(path, hash)| hash.is_some() && !notes.contains_key(path) && self.file(path).is_some())
            || phx_usage::read(&self.places.usage).len() > state.usage_sent
    }

    fn notes(&self) -> BTreeMap<String, Note> {
        fn walk(folder: &Path, prefix: &str, depth: usize, out: &mut BTreeMap<String, Note>) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let (path, file) = (format!("{prefix}/{name}"), entry.path());
                let Ok(meta) = file.metadata() else { continue };
                if name.starts_with('.') {
                    continue;
                }
                if meta.is_dir() && depth > 1 {
                    walk(&file, &path, depth - 1, out);
                } else if meta.is_file() && name.ends_with(".md") && meta.len() <= MAX_NOTE {
                    let Ok(content) = std::fs::read_to_string(&file) else { continue };
                    out.insert(path, Note { hash: hash_of(&content), content, at: changed_at(&file) });
                }
            }
        }
        let mut out = BTreeMap::new();
        for (name, depth) in FOLDERS {
            if let Some(folder) = self.places.folders.get(name) {
                walk(folder, name, depth, &mut out);
            }
        }
        out
    }

    /// The file of a path of the database: a note inside its folder, or nothing.
    fn file(&self, path: &str) -> Option<PathBuf> {
        let (root, rest) = path.split_once('/')?;
        let (name, depth) = FOLDERS.iter().find(|(name, _)| *name == root)?;
        let parts: Vec<&str> = rest.split('/').collect();
        let plain = |p: &&str| !p.is_empty() && !p.starts_with('.') && !p.contains(['\\', '\0']);
        let good = parts.len() <= *depth && parts.iter().all(plain) && rest.ends_with(".md");
        good.then(|| self.places.folders.get(name).map(|folder| folder.join(rest)))?
    }

    async fn remove(&self, file: &Path) -> anyhow::Result<()> {
        if !file.exists() || (self.places.trash && shell::trash(&[file.into()]).await) {
            return Ok(());
        }
        // Without a trash it is set aside, never thrown away.
        let kept = self.places.state.with_file_name("removed");
        std::fs::create_dir_all(&kept)?;
        let name = format!("{}-{}", (self.places.now)().timestamp_millis(), paths::base_name(file));
        Ok(std::fs::copy(file, kept.join(name)).and_then(|_| std::fs::remove_file(file))?)
    }

    /// One whole sync. When it fails, the files here stay as they are.
    pub async fn sync(&self, db: &impl Store, cipher: &Cipher, settings: &Settings) -> anyhow::Result<Outcome> {
        let _one = self.running.lock().await;
        let before = self.load();
        let mut state = before.clone();
        let me = self.info().machine;
        let mut out = Outcome::default();
        let mut peer = None;
        self.sync_settings(db, &me, settings, &mut state, &mut out, &mut peer).await?;
        self.sync_notes(db, &me, &mut state, &mut out, &mut peer).await?;
        out.pushed += self.push_usage(db, &mut state).await?;
        let day = utc_day();
        db.raise_free_usage(&day, &me, self.places.quota.own()).await?;
        let (mine, others): (Vec<_>, Vec<_>) =
            db.free_usage(&day).await?.into_iter().partition(|(machine, _)| *machine == me);
        let sum = |rows: Vec<(String, u32)>| rows.iter().map(|(_, used)| used).sum();
        self.places.quota.synced(&day, sum(mine), sum(others));
        self.sync_keys(db, &me, cipher, &mut state, &mut out).await?;
        let (pushed, pulled) =
            tickets::sync(db, &self.places.tickets, &me, &mut state.tickets, (self.places.now)()).await?;
        out.pushed += pushed;
        *out.pulled.entry("tickets").or_default() += pulled;
        db.touch_machine(&me).await?;
        state.last_sync = Some((self.places.now)());
        state.peer = peer.or(state.peer);
        // What the user changed while it ran stays theirs.
        let now = self.load();
        state.machine = now.machine;
        for (key, latest) in now.settings {
            if latest.local_at != before.settings.get(&key).and_then(|s| s.local_at) {
                let s = state.settings.entry(key).or_default();
                (s.local, s.local_at) = (latest.local, latest.local_at);
            }
        }
        self.save(&state)?;
        Ok(out)
    }

    async fn sync_settings(
        &self,
        db: &impl Store,
        me: &str,
        settings: &Settings,
        state: &mut State,
        out: &mut Outcome,
        peer: &mut Option<Peer>,
    ) -> anyhow::Result<()> {
        let mut there: BTreeMap<String, Setting> =
            db.settings().await?.into_iter().map(|s| (s.key.clone(), s)).collect();
        for key in SETTINGS {
            let s = state.settings.entry(key.into()).or_default();
            let local = settings.get(key).unwrap_or(&Value::Null).to_string();
            let remote = there.remove(key);
            if let Some(r) = &remote {
                see(peer, me, &r.machine, r.updated_at);
            }
            if remote.as_ref().is_some_and(|r| r.value == local) {
                s.synced = Some(local);
                continue;
            }
            // The first sync of a computer takes what the others already chose.
            let mine = if s.synced.is_none() { remote.is_none() } else { s.synced.as_ref() != Some(&local) };
            let theirs = remote.filter(|r| s.synced.as_ref() != Some(&r.value));
            let since = s.local_at.unwrap_or_default();
            match theirs {
                Some(r) if !mine || since <= r.updated_at => {
                    out.settings.insert(key.into(), serde_json::from_str(&r.value).unwrap_or(Value::Null));
                    (s.synced, s.local) = (Some(r.value.clone()), Some(r.value));
                }
                _ if mine => {
                    let updated_at = s.local_at.unwrap_or_else(|| (self.places.now)());
                    db.put_setting(Setting { key: key.into(), value: local.clone(), updated_at, machine: me.into() })
                        .await?;
                    s.synced = Some(local);
                    out.pushed += 1;
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn sync_notes(
        &self,
        db: &impl Store,
        me: &str,
        state: &mut State,
        out: &mut Outcome,
        peer: &mut Option<Peer>,
    ) -> anyhow::Result<()> {
        // Tickets have a table of their own now.
        state.files.retain(|path, _| !path.starts_with("tickets/"));
        let there: BTreeMap<String, File> = db.files().await?.into_iter().map(|f| (f.path.clone(), f)).collect();
        let here = self.notes();
        let all: BTreeSet<&String> = here.keys().chain(there.keys()).collect();
        let known: Vec<String> = state.files.keys().cloned().collect();
        let all: BTreeSet<String> = all.into_iter().cloned().chain(known).collect();
        for path in all {
            let Some(file) = self.file(&path) else { continue };
            let (l, r) = (here.get(&path), there.get(&path));
            let (mine, theirs) = (l.map(|l| &l.hash), r.and_then(|r| r.hash.as_ref()));
            if let Some(r) = r {
                see(peer, me, &r.machine, r.updated_at);
            }
            if mine == theirs {
                if mine.is_none() && r.is_none() {
                    state.files.remove(&path);
                } else {
                    state.files.insert(path, mine.cloned());
                }
                continue;
            }
            let base = state.files.get(&path).cloned().flatten();
            let (i_changed, they_changed) = (mine != base.as_ref(), theirs != base.as_ref());
            let now = (self.places.now)();
            let push = match (l, r) {
                _ if i_changed != they_changed => i_changed,
                // Both changed, and one deleted it: the edit wins, so nothing is lost.
                (None, _) => false,
                (Some(l), Some(r)) if theirs.is_some() => {
                    let newer = l.at > r.updated_at;
                    let (loser, content) =
                        if newer { (r.machine.as_str(), r.content.as_deref()) } else { (me, Some(l.content.as_str())) };
                    let content = content.unwrap_or_default();
                    let copy = format!("{} (conflict {loser}).md", path.trim_end_matches(".md"));
                    if let Some(place) = self.file(&copy) {
                        files::write(&place, content)?;
                        let expected = there.get(&copy).and_then(|f| f.hash.as_deref());
                        self.push(db, me, &copy, Some(content), expected, now, state, out).await?;
                        out.conflicts.push(copy);
                    }
                    newer
                }
                _ => true,
            };
            if push {
                let at = if they_changed { l.map_or(now, |l| l.at) } else { now };
                let expected = theirs.map(String::as_str);
                self.push(db, me, &path, l.map(|l| l.content.as_str()), expected, at, state, out).await?;
                continue;
            }
            match r.and_then(|r| r.content.as_ref()) {
                Some(content) => files::write(&file, content)?,
                None => self.remove(&file).await?,
            }
            state.files.insert(path.clone(), theirs.cloned());
            let folder = FOLDERS.iter().find(|(name, _)| path.starts_with(name)).map_or("study", |(name, _)| name);
            *out.pulled.entry(folder).or_default() += 1;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn push(
        &self,
        db: &impl Store,
        me: &str,
        path: &str,
        content: Option<&str>,
        expected: Option<&str>,
        updated_at: DateTime<Utc>,
        state: &mut State,
        out: &mut Outcome,
    ) -> anyhow::Result<()> {
        let hash = content.map(hash_of);
        let file = File {
            path: path.into(),
            content: content.map(Into::into),
            hash: hash.clone(),
            updated_at,
            machine: me.into(),
        };
        // Refused: another computer wrote it a moment ago, and the next sync sorts it out.
        if db.put_file(file, expected).await? {
            state.files.insert(path.into(), hash);
            out.pushed += 1;
        }
        Ok(())
    }

    async fn push_usage(&self, db: &impl Store, state: &mut State) -> anyhow::Result<usize> {
        let rows = phx_usage::read(&self.places.usage);
        let new = &rows[state.usage_sent.min(rows.len())..];
        db.put_usage(new).await?;
        state.usage_sent = rows.len();
        Ok(new.len())
    }

    /// The usage of every computer.
    pub async fn usage(&self, db: &impl Store, since: DateTime<Utc>) -> anyhow::Result<Vec<Row>> {
        let _one = self.running.lock().await;
        let mut state = self.load();
        self.push_usage(db, &mut state).await?;
        let sent = state.usage_sent;
        self.save(&State { usage_sent: sent, ..self.load() })?;
        db.usage(since).await
    }

    /// A key missing on one side is copied from the other: a deletion does not travel, because losing one is worse.
    async fn sync_keys(
        &self,
        db: &impl Store,
        me: &str,
        cipher: &Cipher,
        state: &mut State,
        out: &mut Outcome,
    ) -> anyhow::Result<()> {
        let mut there: BTreeMap<String, Secret> =
            db.secrets().await?.into_iter().map(|s| (s.name.clone(), s)).collect();
        for name in [Key::Deepseek, Key::Sandbase, Key::SandbaseB].map(Key::file_name) {
            let file = self.places.keys.join(name);
            let text = std::fs::read_to_string(&file).ok().filter(|t| !t.trim().is_empty());
            let mine = text.as_ref().map(|t| cipher.hash(t));
            let base = state.secrets.get(name).cloned();
            let theirs = there.remove(name).filter(|r| mine.as_ref() != Some(&r.hash));
            let pull = |r: &Secret| {
                mine.is_none() || mine == base || (base.as_ref() != Some(&r.hash) && r.updated_at > changed_at(&file))
            };
            match (theirs.filter(pull), &text, &mine) {
                (Some(r), ..) => {
                    let Ok(clear) = cipher.decrypt(&r.cipher) else {
                        out.closed_keys.push(name);
                        continue;
                    };
                    files::write_private(&file, clear)?;
                    state.secrets.insert(name.into(), r.hash);
                    out.keys += 1;
                }
                (None, Some(text), Some(hash)) if base.as_ref() != Some(hash) => {
                    let (cipher, updated_at) = (cipher.encrypt(text)?, changed_at(&file));
                    let secret =
                        Secret { name: name.into(), cipher, hash: hash.clone(), updated_at, machine: me.into() };
                    db.put_secret(secret).await?;
                    state.secrets.insert(name.into(), hash.clone());
                    out.pushed += 1;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Remembers the other computer that wrote last.
fn see(peer: &mut Option<Peer>, me: &str, machine: &str, at: DateTime<Utc>) {
    if machine != me && peer.as_ref().is_none_or(|p| at > p.at) {
        *peer = Some(Peer { machine: machine.into(), at });
    }
}

async fn within<T>(seconds: u64, work: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::time::timeout(Duration::from_secs(seconds), work).await.context("the database took too long")?
}

/// This computer with the real database.
pub async fn sync_now(syncer: &Syncer, settings: &Settings) -> anyhow::Result<Outcome> {
    let url = store::url()?;
    let cipher = Cipher::new(&url)?;
    within(60, async { syncer.sync(&Postgres::connect(&url).await?, &cipher, settings).await }).await
}

pub async fn usage_of_all(syncer: &Syncer, since: DateTime<Utc>) -> anyhow::Result<Vec<Row>> {
    let url = store::url()?;
    within(60, async { syncer.usage(&Postgres::connect(&url).await?, since).await }).await
}

/// Sends one ticket right away. Its note is already written: when this fails, the next sync sends it.
pub async fn push_ticket(note: &Path) {
    let send = async {
        let content = std::fs::read_to_string(note)?;
        let ticket = phx_domain::tickets::parse(&content, note).context("not a ticket")?;
        let row = tickets::row(&ticket, content, &Syncer::default().info().machine, Utc::now());
        Postgres::connect(&store::url()?).await?.put_ticket(row).await
    };
    if configured() {
        let _ = within(20, send).await;
    }
}

#[cfg(test)]
mod tests;
