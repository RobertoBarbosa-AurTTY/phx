//! What the page may ask (`ui/src/lib/api.ts`). Each fails with the sentence the page shows.
use chrono::Utc;
use phx_base::{files, paths};
use phx_domain::tickets::{self, Status, Ticket};
use phx_engine::wire::{Ask, Patch};
use phx_engine::{AgentEvents, AgentFile, Handle};
use phx_pages::{architecture, archive, books, context_map, knowledge_map, library, memory_map, voice};
use phx_usage::{dashboard, today};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::path::PathBuf;
use tauri::State;
use tauri::ipc::{Channel, InvokeBody, Request};

type Answer<T> = Result<T, String>;

pub fn all() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        ask,
        connect,
        leave,
        find_files,
        agents,
        agent_events,
        save_role,
        conversations,
        change_conversation,
        usage,
        day,
        map,
        open_memory,
        save_memory,
        delete_memory,
        list_books,
        book_toc,
        book_text,
        search_books,
        book_jobs,
        ask_books,
        stage_book,
        project,
        save_project,
        new_project,
        code_graph,
        code_impact,
        code_source,
        trust_now,
        trust_history,
        trust_check,
        trust_stop,
        speak,
        update,
        audit,
        attack,
        locate,
        repeat,
        window_control,
    ]
}

/// The folder or the file the user pointed the security tab at.
fn audited(raw: &str) -> std::path::PathBuf {
    let raw = raw.trim();
    if raw.is_empty() { paths::home() } else { paths::resolve(&paths::home(), &paths::expand_home(raw)) }
}

/// Where the code declares each route the attack went through, so that the map can show the line to look at.
#[tauri::command]
async fn locate(folder: String, paths: Vec<String>) -> Answer<Vec<phx_security::routes::Place>> {
    let target = audited(&folder);
    blocking(move || phx_security::routes::locate(&target, &paths)).await
}

/// Layer 1 of the security audit: the three read-only tools on a folder or on one file, streamed event by event to the
/// security tab, exactly as `phx audit <folder>` prints. It only reads the folder; the attacker is separate.
#[tauri::command]
async fn audit(folder: String, events: Channel<phx_security::Event>) -> Answer<()> {
    phx_security::run_audit(&audited(&folder), |e| {
        let _ = events.send(e);
    })
    .await;
    Ok(())
}

#[derive(Deserialize)]
struct IdentityIn {
    name: String,
    /// One header line as the user wrote it, e.g. "Cookie: session=…".
    header: String,
}

/// Layer 2 of the security audit: the live attacker against a RUNNING target, streamed event by event. The
/// scope is locked by the network in the engine — loopback runs everything; any other host needs
/// `authorized`, and a write/rce attack needs `destructive` on top. The window cannot get around it.
#[tauri::command]
async fn attack(
    url: String,
    authorized: bool,
    destructive: bool,
    identities: Vec<IdentityIn>,
    events: Channel<phx_security::AttackEvent>,
) -> Answer<()> {
    let raw = url.trim();
    let with_scheme = if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let parsed =
        phx_security::attack::parse_url(&with_scheme).map_err(|e| format!("This is not a valid target: {e}."))?;
    let external = phx_security::mode_of(&parsed.origin) == phx_security::Mode::Prod;
    let identities = identities
        .into_iter()
        .filter_map(|i| {
            let (k, v) = i.header.split_once(':')?;
            Some(phx_security::attack::Identity {
                name: i.name,
                headers: std::collections::HashMap::from([(k.trim().to_string(), v.trim().to_string())]),
            })
        })
        .collect();
    let target = phx_security::Target {
        base: parsed.origin.clone(),
        url: parsed.full,
        scope: phx_security::Scope { targets: if external { vec![parsed.host_port] } else { vec![] }, authorized },
        destructive,
        identities,
    };
    let send = phx_security::attack::raw_sender(target.clone(), std::time::Duration::from_secs(15));
    phx_security::run_attack(
        &target,
        &send,
        |e| {
            let _ = events.send(e);
        },
        3,
        None,
    )
    .await;
    Ok(())
}

/// The workbench of the security tab: send ONE request the user typed, as themselves or as one of the
/// logged-in accounts, and get the exact answer back. Same scope lock as the attacker — a prod host is sent
/// to only when it is listed and authorized — and the chosen account's header is masked in what comes back,
/// so the session token never reaches the page. `send_as` is the index of an identity, or none for nobody.
#[tauri::command]
async fn repeat(
    base: String,
    authorized: bool,
    request: String,
    send_as: Option<usize>,
    identities: Vec<IdentityIn>,
) -> Answer<phx_security::attack::Exchange> {
    let parsed = phx_security::attack::parse_url(base.trim())
        .map_err(|e| format!("The target of the bench is not valid: {e}."))?;
    let external = phx_security::mode_of(&parsed.origin) == phx_security::Mode::Prod;
    let mut req = phx_security::attack::parse_raw_request(&request)?;
    // The chosen account: add its header to the request, and remember it so it can be masked on the way back.
    let chosen = send_as.and_then(|i| identities.get(i)).and_then(|id| {
        id.header.split_once(':').map(|(k, v)| (id.name.clone(), k.trim().to_string(), v.trim().to_string()))
    });
    if let Some((_, key, value)) = &chosen {
        req.headers.insert(key.clone(), value.clone());
    }
    let target = phx_security::Target {
        base: parsed.origin.clone(),
        url: parsed.full,
        scope: phx_security::Scope { targets: if external { vec![parsed.host_port] } else { vec![] }, authorized },
        destructive: false,
        identities: vec![],
    };
    let mut ex = phx_security::attack::send_once(&target, req, std::time::Duration::from_secs(15)).await;
    if let Some((name, key, _)) = &chosen {
        ex.req_headers.insert(key.clone(), format!("{{{{{name}}}}}"));
    }
    Ok(ex)
}

/// Work that reads files leaves the window free.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|_| "phx failed here: see its log.".into())
}

// ---- the engine

#[tauri::command]
async fn ask(engine: State<'_, Handle>, ask: Ask) -> Answer<()> {
    engine.ask(ask).await
}

#[tauri::command]
async fn connect(engine: State<'_, Handle>, client: String, patches: Channel<Patch>) -> Answer<()> {
    let mut from = engine.connect(client);
    tauri::async_runtime::spawn(async move {
        while let Some(patch) = from.recv().await {
            if patches.send(patch).is_err() {
                return;
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn leave(engine: State<'_, Handle>, client: String) -> Answer<()> {
    engine.leave(client);
    Ok(())
}

#[tauri::command(rename = "files")]
async fn find_files(engine: State<'_, Handle>, query: String) -> Answer<Vec<String>> {
    Ok(engine.files(&query).await)
}

#[tauri::command]
async fn agent_events(engine: State<'_, Handle>) -> Answer<AgentEvents> {
    Ok(engine.agent_events().await)
}

#[tauri::command]
async fn save_role(engine: State<'_, Handle>, draft: phx_domain::team::Draft) -> Answer<()> {
    engine.save_role(draft).await
}

#[tauri::command]
async fn agents(engine: State<'_, Handle>) -> Answer<Vec<AgentFile>> {
    Ok(engine.agents().await)
}

#[derive(Serialize)]
struct Listed {
    id: String,
    agent: &'static str,
    title: String,
    ago: String,
    archived: bool,
    /// Of another folder than the one in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippet: Option<String>,
}

fn ago(ms: i64) -> String {
    match (Utc::now().timestamp_millis() - ms) / 60_000 {
        ..1 => "now".into(),
        m @ 1..60 => format!("{m}m"),
        m @ 60..1440 => format!("{}h", m / 60),
        m @ 1440..10_080 => format!("{}d", m / 1440),
        m => format!("{}w", m / 10_080),
    }
}

#[tauri::command]
async fn conversations(engine: State<'_, Handle>, query: String) -> Answer<Vec<Listed>> {
    let found = engine.conversations(query.trim().into()).await;
    let archive = archive::read();
    let folder = |cwd: &PathBuf| {
        let name = if *cwd == paths::home() { "~".into() } else { paths::base_name(cwd) };
        (*cwd != found.cwd).then_some(name)
    };
    let row = |c: &phx_engine::SavedConversation| Listed {
        id: c.id.clone(),
        agent: c.agent,
        title: c.title.clone(),
        ago: ago(c.mtime),
        archived: archive.contains_key(&c.id),
        folder: folder(&c.cwd),
        snippet: c.snippet.clone(),
    };
    Ok(found.list.iter().map(row).collect())
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Change {
    Archive,
    Unarchive,
    Delete,
}

#[tauri::command]
async fn change_conversation(engine: State<'_, Handle>, id: String, change: Change) -> Answer<()> {
    if change == Change::Delete {
        engine.trash_conversation(id.clone()).await?;
    }
    archive::set(&id, change == Change::Archive).map_err(|e| format!("Could not change the conversation: {e}"))
}

#[tauri::command]
async fn usage() -> Answer<dashboard::Dashboard> {
    blocking(dashboard::read).await
}

#[derive(Serialize)]
struct Closed {
    id: u32,
    title: String,
    status: Status,
    closed: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    minutes: Option<i64>,
    scope: String,
    result: String,
}

#[derive(Serialize)]
struct Stats {
    delivered: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    median: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    average: Option<i64>,
}

#[derive(Serialize)]
struct Day {
    #[serde(flatten)]
    today: today::Today,
    project: String,
    /// Newest first.
    tickets: Vec<Closed>,
    stats: Stats,
}

/// Today's requests, and the closed tickets of the project in use.
#[tauri::command(rename = "today")]
async fn day(engine: State<'_, Handle>) -> Answer<Day> {
    let project = paths::base_name(&engine.folder().await);
    let read = move || {
        let mut closed = tickets::list(&tickets::folder(), Some(&project));
        closed.retain(|t| t.status != Status::Open);
        let when = |t: &Ticket| t.delivered.clone().unwrap_or_else(|| t.updated.clone());
        closed.sort_by_key(|t| Reverse(when(t)));
        let tickets::Stats { delivered, median, average } = tickets::stats(&closed);
        let row = |t: &Ticket| Closed {
            id: t.id,
            title: t.title.clone(),
            status: t.status,
            closed: tickets::short_when(&when(t)),
            minutes: t.minutes,
            scope: t.scope.clone(),
            result: t.result.clone(),
        };
        let tickets = closed.iter().map(row).collect();
        Day { today: today::read(), project, tickets, stats: Stats { delivered, median, average } }
    };
    blocking(read).await
}

// ---- memory

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MapName {
    Knowledge,
    Memory,
    Context,
}

#[tauri::command]
async fn map(name: MapName) -> Answer<Value> {
    let failed = |e: serde_json::Error| e.to_string();
    match name {
        MapName::Knowledge => Ok(knowledge_map::read().await?.as_ref().clone()),
        MapName::Memory => blocking(|| serde_json::to_value(memory_map::read())).await?.map_err(failed),
        MapName::Context => blocking(|| serde_json::to_value(&*context_map::read())).await?.map_err(failed),
    }
}

#[tauri::command]
async fn open_memory(path: String) -> Answer<memory_map::NoteFile> {
    blocking(move || memory_map::open(&path)).await?
}

#[tauri::command]
async fn save_memory(path: String, text: String, opened: f64) -> Answer<()> {
    blocking(move || memory_map::save(&path, &text, opened)).await?
}

#[tauri::command]
async fn delete_memory(path: String) -> Answer<()> {
    memory_map::trash(&path).await
}

// ---- the library

#[tauri::command(rename = "books")]
async fn list_books() -> Answer<Vec<library::Book>> {
    blocking(library::books).await?
}

#[tauri::command]
async fn book_toc(slug: String) -> Answer<Vec<library::Heading>> {
    library::toc(&slug).await
}

#[tauri::command]
async fn book_text(slug: String, page: u32) -> Answer<String> {
    blocking(move || library::text(&slug, page)).await?
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SearchMode {
    Words,
    Meaning,
}

#[tauri::command]
async fn search_books(query: String, mode: SearchMode, book: Option<String>) -> Answer<Vec<library::Passage>> {
    let query: String = query.trim().chars().take(300).collect();
    if mode == SearchMode::Meaning {
        return library::search_meaning(&query, book.as_deref()).await;
    }
    blocking(move || library::search_words(&query, book.as_deref())).await?
}

#[tauri::command]
async fn book_jobs() -> Answer<Vec<books::Job>> {
    blocking(books::jobs).await
}

#[tauri::command]
async fn ask_books(ask: books::Ask) -> Answer<Vec<books::Job>> {
    books::ask(ask)?;
    blocking(books::jobs).await
}

/// The bytes of a PDF, with its name in a header.
#[tauri::command]
async fn stage_book(request: Request<'_>) -> Answer<books::Staged> {
    let name = request.headers().get("name").and_then(|n| n.to_str().ok()).unwrap_or("livro.pdf");
    let name = percent_encoding::percent_decode_str(name).decode_utf8_lossy().into_owned();
    let InvokeBody::Raw(data) = request.body() else { return Err("Esse arquivo não é um PDF.".into()) };
    books::stage(data.clone(), &name).await
}

// ---- the architecture of a project

/// The folder of a tab, as the page knows it (`~/x`). No other can be read or written.
async fn open_folder(engine: &Handle, cwd: &str) -> Answer<PathBuf> {
    let dir = paths::resolve(&paths::home(), &paths::expand_home(cwd));
    let open = engine.folders().await.contains(&dir) && dir.is_dir();
    if open { Ok(dir) } else { Err("This folder is not open in phx.".into()) }
}

/// The guide and the checker, written where the agents can run them.
fn write_tools() -> std::io::Result<PathBuf> {
    const TOOLS: [(&str, &str); 3] = [
        ("guide.md", include_str!("../../../ui/tools/guide.md")),
        ("screens.md", include_str!("../../../studio/public/agent.md")),
        ("architecture.cjs", include_str!("../../../ui/dist-tools/architecture.cjs")),
    ];
    let folder = paths::data().join("architecture");
    for (name, text) in TOOLS {
        let file = folder.join(name);
        if std::fs::read_to_string(&file).is_ok_and(|now| now == text) {
            continue;
        }
        files::write(&file, text)?;
    }
    Ok(folder)
}

#[tauri::command]
async fn project(engine: State<'_, Handle>, cwd: String) -> Answer<architecture::Project> {
    let dir = open_folder(&engine, &cwd).await?;
    let tools = write_tools().map_err(|e| format!("Could not write the tools of the agents: {e}"))?;
    blocking(move || architecture::read(&dir, tools)).await?
}

#[tauri::command]
async fn save_project(
    engine: State<'_, Handle>,
    cwd: String,
    name: architecture::Name,
    text: String,
    seen: f64,
    generated: Option<String>,
) -> Answer<f64> {
    let dir = open_folder(&engine, &cwd).await?;
    blocking(move || architecture::save(&dir, name, &text, seen, generated.as_deref())).await?
}

#[tauri::command]
async fn new_project(name: String) -> Answer<PathBuf> {
    architecture::new_folder(&name)
}

// ---- the graph of the code

#[tauri::command]
async fn code_graph(engine: State<'_, Handle>, cwd: String) -> Answer<phx_codegraph::Index> {
    phx_codegraph::index(&open_folder(&engine, &cwd).await?).await
}

#[derive(Serialize)]
struct Impact {
    reached: Vec<phx_codegraph::Reached>,
    /// Word for word what an agent gets when it asks the same.
    answer: Value,
}

#[tauri::command]
async fn code_impact(engine: State<'_, Handle>, cwd: String, file: String) -> Answer<Impact> {
    let index = phx_codegraph::index(&open_folder(&engine, &cwd).await?).await?;
    Ok(Impact { reached: index.impact(index.find(&file)?, None), answer: phx_codegraph::impact(&index, &file, None)? })
}

#[tauri::command]
async fn code_source(engine: State<'_, Handle>, cwd: String, file: String) -> Answer<String> {
    let dir = open_folder(&engine, &cwd).await?;
    blocking(move || phx_codegraph::source(&dir, &file)).await?
}

// ---- whether what changed is verified

/// Tells the check that is running, if one is, to stop.
#[derive(Default)]
pub struct Checking(tokio::sync::Mutex<Option<tokio::sync::watch::Sender<bool>>>);

#[tauri::command]
async fn trust_now(engine: State<'_, Handle>, cwd: String) -> Answer<phx_trust::Now> {
    phx_trust::now(&open_folder(&engine, &cwd).await?).await
}

#[tauri::command]
async fn trust_history() -> Answer<Vec<phx_trust::Past>> {
    blocking(phx_trust::history).await
}

/// Runs the types and the tests of the project, so only for the button of the page. Its id.
#[tauri::command]
async fn trust_check(
    engine: State<'_, Handle>,
    checking: State<'_, Checking>,
    cwd: String,
    request: String,
    said: String,
    events: Channel<phx_trust::Stage>,
) -> Answer<String> {
    let dir = open_folder(&engine, &cwd).await?;
    let (tx, stop) = tokio::sync::watch::channel(false);
    {
        let mut running = checking.0.lock().await;
        // Its receiver is gone when it ended.
        if running.as_ref().is_some_and(|tx| tx.receiver_count() > 0) {
            return Err("Another check is running: wait for it, or stop it.".into());
        }
        *running = Some(tx);
    }
    let asked = phx_trust::Asked { by: phx_trust::By::You, request, said };
    let done = phx_trust::check(&dir, asked, stop, |stage| {
        let _ = events.send(stage.clone());
    });
    Ok(done.await?.id)
}

#[tauri::command]
async fn trust_stop(checking: State<'_, Checking>) -> Answer<()> {
    if let Some(tx) = checking.0.lock().await.as_ref() {
        let _ = tx.send(true);
    }
    Ok(())
}

// ---- the voice

#[tauri::command(rename = "voice")]
async fn speak(ask: voice::Ask) -> Answer<Value> {
    voice::ask(ask).await
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum WindowAct {
    Drag,
    Minimize,
    Maximize,
    Close,
}

/// On Windows the bar of the window is drawn by the page. Closing asks first, as the X of the system does.
#[tauri::command]
fn window_control(window: tauri::WebviewWindow, act: WindowAct) -> Answer<()> {
    let done = match act {
        WindowAct::Drag => window.start_dragging(),
        WindowAct::Minimize => window.minimize(),
        WindowAct::Maximize if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        WindowAct::Maximize => window.maximize(),
        WindowAct::Close => window.close(),
    };
    done.map_err(|e| e.to_string())
}

/// Installs the latest version. What to say, when phx does not start again by itself.
#[tauri::command]
async fn update(app: tauri::AppHandle, engine: State<'_, Handle>) -> Answer<String> {
    match phx_engine::update::run().await.map_err(|why| format!("Could not update: {why:#}"))? {
        None => Ok(format!("phx {} is the latest.", phx_engine::VERSION)),
        Some(new) if engine.busy().await => {
            Ok(format!("phx {new} is installed: it starts the next time you open phx."))
        }
        Some(_) => app.restart(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_ago() {
        let before = |minutes: i64| ago(phx_base::format::now_ms() - minutes * 60_000);
        assert_eq!([0, 5, 90, 3000, 30_000].map(before), ["now", "5m", "1h", "2d", "2w"]);
    }

    #[test]
    fn the_checker_of_the_agents_is_inside() {
        assert!(include_str!("../../../ui/dist-tools/architecture.cjs").contains("All ok."));
    }
}
