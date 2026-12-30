//! Two computers that share a database in memory, each with its own folders. `PHX_TEST_DB` runs the SQL too, on an empty
//! Postgres made for it.
use super::*;
use phx_domain::tickets as notes;
use serde_json::json;
use std::fs;
use std::sync::Mutex as Lock;
use std::sync::{Arc, MutexGuard};
use store::Ticket;

#[derive(Default)]
struct Tables {
    settings: BTreeMap<String, Setting>,
    files: BTreeMap<String, File>,
    tickets: BTreeMap<String, Ticket>,
    secrets: BTreeMap<String, Secret>,
    usage: BTreeMap<String, Row>,
    free: BTreeMap<(String, String), u32>,
}

#[derive(Default)]
struct Memory(Lock<Tables>);

impl Memory {
    fn t(&self) -> MutexGuard<'_, Tables> {
        self.0.lock().unwrap()
    }
}

impl Store for Memory {
    async fn settings(&self) -> anyhow::Result<Vec<Setting>> {
        Ok(self.t().settings.values().cloned().collect())
    }
    async fn put_setting(&self, s: Setting) -> anyhow::Result<()> {
        self.t().settings.insert(s.key.clone(), s);
        Ok(())
    }
    async fn files(&self) -> anyhow::Result<Vec<File>> {
        Ok(self.t().files.values().cloned().collect())
    }
    async fn put_file(&self, f: File, expected: Option<&str>) -> anyhow::Result<bool> {
        let mut t = self.t();
        let good = t.files.get(&f.path).is_none_or(|old| old.hash.as_deref() == expected);
        if good {
            t.files.insert(f.path.clone(), f);
        }
        Ok(good)
    }
    async fn tickets(&self) -> anyhow::Result<Vec<Ticket>> {
        Ok(self.t().tickets.values().cloned().collect())
    }
    async fn put_ticket(&self, t: Ticket) -> anyhow::Result<()> {
        self.t().tickets.insert(t.uid.clone(), t);
        Ok(())
    }
    async fn secrets(&self) -> anyhow::Result<Vec<Secret>> {
        Ok(self.t().secrets.values().cloned().collect())
    }
    async fn put_secret(&self, s: Secret) -> anyhow::Result<()> {
        self.t().secrets.insert(s.name.clone(), s);
        Ok(())
    }
    async fn put_usage(&self, rows: &[Row]) -> anyhow::Result<()> {
        let mut t = self.t();
        for r in rows {
            t.usage.entry(r.id.clone()).or_insert_with(|| r.clone());
        }
        Ok(())
    }
    async fn usage(&self, since: DateTime<Utc>) -> anyhow::Result<Vec<Row>> {
        let all = self.t().usage.values().cloned().collect::<Vec<_>>();
        Ok(all.into_iter().filter(|r| r.at.parse::<DateTime<Utc>>().is_ok_and(|at| at >= since)).collect())
    }
    async fn free_usage(&self, day: &str) -> anyhow::Result<Vec<(String, u32)>> {
        let of_day = |(k, n): (&(String, String), &u32)| (k.0 == day).then(|| (k.1.clone(), *n));
        Ok(self.t().free.iter().filter_map(of_day).collect())
    }
    async fn raise_free_usage(&self, day: &str, machine: &str, used: u32) -> anyhow::Result<()> {
        let mut t = self.t();
        let n = t.free.entry((day.into(), machine.into())).or_default();
        *n = used.max(*n);
        Ok(())
    }
    async fn touch_machine(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

type Clock = Arc<Lock<DateTime<Utc>>>;

struct Pc<S: Store + 'static> {
    dir: tempfile::TempDir,
    syncer: Syncer,
    db: Arc<S>,
    clock: Clock,
    cipher: Cipher,
    settings: Settings,
}

fn pc<S: Store>(name: &str, db: &Arc<S>, clock: &Clock, url: &str) -> Pc<S> {
    let dir = tempfile::tempdir().unwrap();
    let at = |p: &str| dir.path().join(p);
    let time = clock.clone();
    let syncer = Syncer::new(Places {
        folders: ["agents", "flows", "study"].map(|f| (f, at(f))).into(),
        tickets: at("tickets"),
        state: at("state/sync.json"),
        usage: at("usage.jsonl"),
        keys: at("config"),
        quota: Quota::at(at("quota.json")),
        trash: false,
        now: Box::new(move || *time.lock().unwrap()),
    });
    syncer.set_machine(name).unwrap();
    let cipher = Cipher::new(url).unwrap();
    Pc { dir, syncer, db: db.clone(), clock: clock.clone(), cipher, settings: Settings::new() }
}

fn two<S: Store>(db: S) -> (Pc<S>, Pc<S>) {
    let (db, clock) = (Arc::new(db), Clock::new(Lock::new("2026-12-13T10:00:00Z".parse().unwrap())));
    (pc("home", &db, &clock, "u"), pc("work", &db, &clock, "u"))
}

impl<S: Store> Pc<S> {
    fn tick(&self) {
        *self.clock.lock().unwrap() += chrono::Duration::minutes(1);
    }
    fn path(&self, file: &str) -> PathBuf {
        self.dir.path().join(file)
    }
    /// Changed at the time of the shared clock.
    fn write(&self, file: &str, text: &str) {
        let path = self.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        let at = SystemTime::from(*self.clock.lock().unwrap());
        fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
    }
    fn read(&self, file: &str) -> Option<String> {
        fs::read_to_string(self.path(file)).ok()
    }
    fn list(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(folder))
            .into_iter()
            .flatten()
            .map(|e| paths::base_name(&e.unwrap().path()))
            .collect();
        names.sort();
        names
    }
    fn set(&mut self, key: &str, value: &str) {
        self.settings.insert(key.into(), json!(value));
        self.syncer.note_settings(&self.settings);
    }
    async fn sync(&mut self) -> Outcome {
        let out = self.syncer.sync(&*self.db, &self.cipher, &self.settings).await.unwrap();
        self.settings.extend(out.settings.clone());
        out
    }
}

#[tokio::test]
async fn settings_each_with_its_own_time() {
    let (mut a, mut b) = two(Memory::default());
    a.set("theme", "onyx");
    a.set("effort", "low");
    a.sync().await;
    b.set("theme", "dracula");
    assert_eq!(b.sync().await.settings["theme"], "onyx", "a new computer takes what is there");
    a.tick();
    a.set("theme", "nord");
    a.tick();
    b.set("effort", "high");
    b.sync().await;
    a.sync().await;
    b.sync().await;
    assert_eq!((&a.settings["theme"], &a.settings["effort"]), (&json!("nord"), &json!("high")));
    assert_eq!(a.settings, b.settings);
    // The same one on both: the later change, whichever arrives first.
    b.tick();
    b.set("theme", "x");
    a.tick();
    a.set("theme", "later");
    b.sync().await;
    a.sync().await;
    b.sync().await;
    assert_eq!((&a.settings["theme"], &b.settings["theme"]), (&json!("later"), &json!("later")));
    assert_eq!(a.sync().await.pushed, 0);
}

#[tokio::test]
async fn notes_go_come_and_are_deleted() {
    let (mut a, mut b) = two(Memory::default());
    a.write("agents/tutor.md", "v1");
    a.write("study/sessoes/one.md", "learned");
    a.write("agents/notes.txt", "x");
    a.write("agents/.hidden.md", "x");
    a.write("agents/deep/no.md", "x");
    a.sync().await;
    let out = b.sync().await;
    assert_eq!((out.pulled["agents"], out.pulled["study"]), (1, 1));
    assert_eq!(
        (b.list("agents"), b.read("study/sessoes/one.md").as_deref()),
        (vec!["tutor.md".into()], Some("learned"))
    );
    b.tick();
    b.write("agents/tutor.md", "v2");
    assert!(b.syncer.local_changed());
    b.sync().await;
    assert!(!b.syncer.local_changed());
    a.sync().await;
    assert_eq!(a.read("agents/tutor.md").as_deref(), Some("v2"));
    fs::remove_file(a.path("agents/tutor.md")).unwrap();
    a.sync().await;
    b.sync().await;
    a.sync().await;
    assert_eq!((a.read("agents/tutor.md"), b.read("agents/tutor.md")), (None, None));
    assert_eq!(b.list("state/removed").len(), 1, "set aside, not thrown away");
}

#[tokio::test]
async fn an_edit_wins_over_a_deletion() {
    for edit_first in [true, false] {
        let (mut a, mut b) = two(Memory::default());
        a.write("agents/x.md", "v1");
        a.sync().await;
        b.sync().await;
        a.tick();
        b.write("agents/x.md", "v2");
        fs::remove_file(a.path("agents/x.md")).unwrap();
        if edit_first {
            b.sync().await;
        }
        a.sync().await;
        b.sync().await;
        a.sync().await;
        assert_eq!(a.read("agents/x.md").as_deref(), Some("v2"), "{edit_first}");
    }
}

#[tokio::test]
async fn a_note_edited_on_both_keeps_the_two() {
    let (mut a, mut b) = two(Memory::default());
    a.write("agents/tutor.md", "v1");
    a.sync().await;
    b.sync().await;
    a.tick();
    a.write("agents/tutor.md", "home's");
    a.sync().await;
    b.tick();
    b.write("agents/tutor.md", "work's");
    assert_eq!(b.sync().await.conflicts, ["agents/tutor (conflict home).md"]);
    a.sync().await;
    for pc in [&a, &b] {
        assert_eq!(pc.read("agents/tutor.md").as_deref(), Some("work's"));
        assert_eq!(pc.read("agents/tutor (conflict home).md").as_deref(), Some("home's"));
    }
}

#[tokio::test]
async fn a_path_of_the_database_stays_in_its_folder() {
    let (_, mut b) = two(Memory::default());
    for path in [
        "study/../../escaped.md",
        "study//x.md",
        "agents/a/b.md",
        "other/x.md",
        "agents/x.sh",
        "agents/.x.md",
        "agents",
    ] {
        let file = File {
            path: path.into(),
            content: Some("x".into()),
            hash: Some("h".into()),
            updated_at: Utc::now(),
            machine: "evil".into(),
        };
        b.db.put_file(file, None).await.unwrap();
        assert_eq!(b.syncer.file(path), None, "{path}");
    }
    let out = b.sync().await;
    assert!(out.pulled.values().all(|n| *n == 0) && !b.path("../escaped.md").exists());
}

#[tokio::test]
async fn tickets_open_close_and_change_their_title() {
    let (mut a, mut b) = two(Memory::default());
    let (here, there) = (a.path("tickets"), b.path("tickets"));
    let t = notes::open(&here, "Old name", "it fails", "x").unwrap();
    a.sync().await;
    assert_eq!(b.sync().await.pulled["tickets"], 1);
    let change = notes::Change {
        title: Some("New name".into()),
        status: Some(notes::Status::Done),
        result: Some("ok".into()),
        ..Default::default()
    };
    notes::update(&here, t.id, change).unwrap();
    // What is written by hand in the note is not lost.
    let note = here.join("T-0001 New name.md");
    fs::write(&note, fs::read_to_string(&note).unwrap() + "\nby hand\n").unwrap();
    a.sync().await;
    assert_eq!(a.db.t().tickets[&t.uid].status, "done");
    b.sync().await;
    assert_eq!(b.list("tickets"), ["T-0001 New name.md"]);
    let got = &notes::list(&there, None)[0];
    assert_eq!((got.uid.as_str(), got.result.as_str()), (t.uid.as_str(), "ok"));
    assert!(b.read("tickets/T-0001 New name.md").unwrap().contains("by hand"));
    assert_eq!((a.sync().await.pushed, b.sync().await.pushed), (0, 0));
}

fn ticket(id: u32, title: &str) -> String {
    format!(
        "---\nid: {id}\nstatus: open\nproject: x\ncreated: 2026-12-13T08:00\nupdated: 2026-12-13T08:00\n---\n# {title}\n\n**Scope:** {title}\n"
    )
}

#[tokio::test]
async fn the_same_number_on_two_computers() {
    let note = |uid: &str, title: &str| ticket(1, title).replace("status:", &format!("uid: {uid}\nstatus:"));
    // Which of the two has the smaller uid is chance.
    for (same_title, first, second) in [(false, "1", "2"), (false, "2", "1"), (true, "1", "2"), (true, "2", "1")] {
        let (mut a, mut b) = two(Memory::default());
        let other = if same_title { "alfa" } else { "beta" };
        a.write("tickets/T-0001 alfa.md", &note(first, "alfa"));
        b.write(&format!("tickets/T-0001 {other}.md"), &note(second, other));
        for _ in 0..2 {
            a.sync().await;
            b.sync().await;
        }
        assert_eq!(a.list("tickets"), b.list("tickets"));
        let mut ids: Vec<u32> = notes::list(&a.path("tickets"), None).iter().map(|t| t.id).collect();
        ids.sort();
        assert_eq!(ids, [1, 2], "{same_title} {first}");
        assert_eq!((a.sync().await.pushed, b.sync().await.pushed), (0, 0));
    }
}

#[tokio::test]
async fn a_ticket_edited_on_both_has_no_copy() {
    let (mut a, mut b) = two(Memory::default());
    a.write("tickets/T-0001 x.md", &ticket(1, "x"));
    a.sync().await;
    b.sync().await;
    a.write("tickets/T-0001 x.md", &(a.read("tickets/T-0001 x.md").unwrap() + "\nA"));
    a.sync().await;
    b.write("tickets/T-0001 x.md", &(b.read("tickets/T-0001 x.md").unwrap() + "\nB"));
    assert!(b.sync().await.conflicts.is_empty());
    a.sync().await;
    assert_eq!(b.list("tickets"), ["T-0001 x.md"]);
    assert_eq!(a.read("tickets/T-0001 x.md"), b.read("tickets/T-0001 x.md"));
}

#[tokio::test]
async fn keys_travel_encrypted() {
    use std::os::unix::fs::PermissionsExt;
    let (mut a, mut b) = two(Memory::default());
    a.write("config/deepseek.key", "sk-one\n");
    a.sync().await;
    assert!(!a.db.t().secrets["deepseek.key"].cipher.contains("sk-"));
    assert_eq!(b.sync().await.keys, 1);
    let mode = b.path("config/deepseek.key").metadata().unwrap().permissions().mode();
    assert_eq!((b.read("config/deepseek.key").as_deref(), mode & 0o777), (Some("sk-one\n"), 0o600));
    b.tick();
    b.write("config/deepseek.key", "sk-two\n");
    b.sync().await;
    a.sync().await;
    assert_eq!(a.read("config/deepseek.key").as_deref(), Some("sk-two\n"));
    // One deleted comes back.
    fs::remove_file(a.path("config/deepseek.key")).unwrap();
    a.sync().await;
    b.sync().await;
    assert_eq!(
        (a.read("config/deepseek.key"), b.read("config/deepseek.key")),
        (Some("sk-two\n".into()), Some("sk-two\n".into()))
    );
    let mut c = pc("other", &a.db, &a.clock, "another url");
    assert_eq!(c.sync().await.closed_keys, ["deepseek.key"]);
    assert_eq!(c.read("config/deepseek.key"), None);
}

#[tokio::test]
async fn usage_goes_up_once() {
    let (mut a, b) = two(Memory::default());
    for _ in 0..2 {
        phx_usage::record(&a.path("usage.jsonl"), Row { machine: "home".into(), ..Row::default() });
    }
    assert!(a.syncer.local_changed());
    a.sync().await;
    a.sync().await;
    assert!(!a.syncer.local_changed());
    phx_usage::record(&b.path("usage.jsonl"), Row { machine: "work".into(), ..Row::default() });
    let all = b.syncer.usage(&*b.db, DateTime::UNIX_EPOCH).await.unwrap();
    assert_eq!((all.len(), b.db.t().usage.len()), (3, 3));
}

#[test]
fn a_name_for_the_computer() {
    let (a, _) = two(Memory::default());
    assert_eq!(a.syncer.set_machine(" My  PC "), Ok("my-pc".into()));
    assert_eq!(a.syncer.info().machine, "my-pc");
    assert!(a.syncer.set_machine("a/b").is_err() && a.syncer.set_machine("").is_err());
}

/// The whole of it on a real Postgres: `PHX_TEST_DB=postgres://… cargo test -p phx-sync -- --ignored`.
#[tokio::test]
#[ignore = "needs an empty Postgres in PHX_TEST_DB"]
async fn on_a_real_database() {
    let url = std::env::var("PHX_TEST_DB").unwrap();
    assert!(url.contains("127.0.0.1"), "never on a database of the user");
    let (mut a, mut b) = two(Postgres::connect(&url).await.unwrap());
    a.set("theme", "onyx");
    a.write("agents/x.md", "v1");
    a.write("config/sandbase.key", "sk\n");
    notes::open(&a.path("tickets"), "One", "s", "p").unwrap();
    phx_usage::record(&a.path("usage.jsonl"), Row { cost_usd: Some(0.5), tokens_in: u64::MAX, ..Row::default() });
    a.syncer.places.quota.take();
    a.sync().await;
    let out = b.sync().await;
    assert_eq!(
        (&out.settings["theme"], out.pulled["agents"], out.pulled["tickets"], out.keys),
        (&json!("onyx"), 1, 1, 1)
    );
    let usage = b.syncer.usage(&*b.db, DateTime::UNIX_EPOCH).await.unwrap();
    assert_eq!((usage[0].cost_usd, usage[0].tokens_in), (Some(0.5), i32::MAX as u64));
    assert_eq!(b.db.free_usage(&utc_day()).await.unwrap().iter().map(|(_, n)| n).sum::<u32>(), 1);
    b.tick();
    fs::remove_file(b.path("agents/x.md")).unwrap();
    b.sync().await;
    a.sync().await;
    assert_eq!(a.read("agents/x.md"), None);
    let stale =
        File { path: "agents/x.md".into(), content: None, hash: None, updated_at: Utc::now(), machine: "x".into() };
    assert!(!a.db.put_file(stale.clone(), Some("old")).await.unwrap() && a.db.put_file(stale, None).await.unwrap());
    assert_eq!((a.sync().await.pushed, b.sync().await.pushed), (0, 0));
}
