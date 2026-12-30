//! Adding books: a PDF is set aside, its title is checked by the user, and then the Knowledge Engine indexes it.
use crate::python::{self, Part};
use crate::{Problem, because, library};
use phx_base::files;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use uuid::Uuid;

const MAX_BYTES: usize = 300 * 1024 * 1024;
const SCRIPT: &str = include_str!("../../../python/library.py");

/// Sent and not added yet. The page asks for its title.
#[derive(Clone, Debug, Serialize)]
pub struct Staged {
    pub id: String,
    pub file: String,
    pub title: String,
    pub author: String,
    pub pages: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// In the folder, but nobody asked to index it (added by hand).
    Pending,
    Waiting,
    Indexing,
    Done,
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct Job {
    pub file: String,
    pub title: String,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Ask {
    Add {
        id: Uuid,
        file: String,
        title: String,
        #[serde(default)]
        author: String,
    },
    Discard {
        id: Uuid,
    },
    Index,
    Dismiss {
        file: String,
    },
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    running: bool,
    again: bool,
}
static QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(Default::default);

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

/// PDFs sent and not added: private, and gone with the program.
static STAGING: LazyLock<Mutex<HashMap<Uuid, Vec<u8>>>> = LazyLock::new(Default::default);

fn staging() -> MutexGuard<'static, HashMap<Uuid, Vec<u8>>> {
    STAGING.lock().unwrap_or_else(|e| e.into_inner())
}

fn slug(name: &str) -> String {
    let slug: String =
        phx_domain::agents::slug(name.strip_suffix(".pdf").or(name.strip_suffix(".PDF")).unwrap_or(name))
            .chars()
            .take(80)
            .collect();
    if slug.is_empty() { "livro".into() } else { slug.trim_end_matches('-').into() }
}

fn pdfs(folder: &Path) -> Vec<String> {
    let names =
        std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    let mut all: Vec<String> = names.filter(|n| n.to_lowercase().ends_with(".pdf")).collect();
    all.sort();
    all
}

/// Keeps a PDF aside and reads what it says about itself, for the user to check.
pub async fn stage(data: Vec<u8>, name: &str) -> Result<Staged, Problem> {
    if data.len() > MAX_BYTES {
        return Err("O PDF passa de 300 MB.".into());
    }
    if !data.starts_with(b"%PDF-") {
        return Err("Esse arquivo não é um PDF.".into());
    }
    if !Part::Knowledge.installed() {
        return Err("A biblioteca não está instalada: rode `phx setup books` no terminal.".into());
    }
    let folder = library::folder();
    let hash = Sha256::digest(&data);
    let same = pdfs(&folder).into_iter().find(|f| {
        let file = folder.join(f);
        std::fs::metadata(&file).is_ok_and(|m| m.len() == data.len() as u64)
            && std::fs::read(&file).is_ok_and(|d| Sha256::digest(&d) == hash)
    });
    if let Some(same) = same {
        return Err(format!("Esse livro já está na biblioteca ({same})."));
    }
    let unreadable = "Não consegui abrir esse PDF.";
    let id = Uuid::new_v4();
    let draft = std::env::temp_dir().join(format!("phx-{id}.pdf"));
    files::write_private(&draft, &data).map_err(because(unreadable))?;
    let mut script = Part::Knowledge.script(SCRIPT);
    script.arg("info").arg(&draft);
    let info = python::output(script, Duration::from_secs(30)).await;
    let _ = std::fs::remove_file(&draft);
    let info: Value = serde_json::from_slice(&info.map_err(because(unreadable))?).map_err(because(unreadable))?;
    let base = slug(name);
    let free = |n: &u32| if *n == 1 { format!("{base}.pdf") } else { format!("{base}-{n}.pdf") };
    let file = (1..).map(|n| free(&n)).find(|f| !folder.join(f).exists()).unwrap_or_default();
    let title = info["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(name.trim_end_matches(".pdf")).to_string();
    let author = info["author"].as_str().unwrap_or_default().to_string();
    let pages = info["pages"].as_u64().and_then(|p| u32::try_from(p).ok()).unwrap_or(0);
    // Only one waits for its title at a time.
    let mut staged = staging();
    staged.clear();
    staged.insert(id, data);
    Ok(Staged { id: id.to_string(), file, title, author, pages })
}

pub fn ask(ask: Ask) -> Result<(), Problem> {
    match ask {
        Ask::Add { id, file, title, author } => add(id, &file, title.trim(), author.trim()),
        Ask::Discard { id } => {
            staging().remove(&id);
            Ok(())
        }
        Ask::Index => {
            start_index();
            Ok(())
        }
        Ask::Dismiss { file } => {
            queue().jobs.retain(|j| j.file != file || !matches!(j.state, State::Done | State::Error));
            Ok(())
        }
    }
}

fn add(id: Uuid, file: &str, title: &str, author: &str) -> Result<(), Problem> {
    if file != format!("{}.pdf", slug(file)) {
        return Err("Nome de arquivo inválido.".into());
    }
    if title.is_empty() {
        return Err("Falta o título.".into());
    }
    let data = staging().remove(&id).ok_or("O envio se perdeu. Escolha o PDF de novo.")?;
    place(&library::folder(), file, &data, title, author)?;
    queue().jobs.push(Job {
        file: file.into(),
        title: title.into(),
        state: State::Waiting,
        done: None,
        total: None,
        message: None,
    });
    start_index();
    Ok(())
}

/// Into the folder, and into its catalog.
fn place(folder: &Path, file: &str, data: &[u8], title: &str, author: &str) -> Result<(), Problem> {
    let failed = "Não consegui salvar o livro.";
    std::fs::create_dir_all(folder).map_err(because(failed))?;
    let path = folder.join(file);
    // Never over a book that is there.
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&path);
    let mut to = made.map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "Já existe um livro com esse nome.".to_string(),
        _ => because(failed)(e),
    })?;
    to.write_all(data).map_err(because(failed))?;
    let catalog = folder.join("catalog.json");
    let mut all: Map<String, Value> = match files::read_json(&catalog) {
        Some(Value::Object(all)) => all,
        _ if catalog.exists() => return Err("O catalog.json da biblioteca não é um JSON válido.".into()),
        _ => Map::new(),
    };
    all.insert(file.into(), json!({"title": title, "author": author}));
    // One book per line: adding one changes one line in git.
    let lines: Vec<String> = all.iter().map(|(k, v)| format!("  {}: {v}", Value::from(k.as_str()))).collect();
    files::write(&catalog, format!("{{\n{}\n}}\n", lines.join(",\n"))).map_err(because(failed))
}

/// Slug and number of passages of each book in the index.
fn indexed() -> HashMap<String, u32> {
    let read = || -> rusqlite::Result<HashMap<String, u32>> {
        let Some(db) = library::open()? else { return Ok(HashMap::new()) };
        let sql = "SELECT d.slug, count(c.doc_id) FROM docs d LEFT JOIN chunks c ON c.doc_id = d.id GROUP BY d.id";
        db.prepare(sql)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    };
    read().unwrap_or_default()
}

pub fn jobs() -> Vec<Job> {
    let known = indexed();
    let mut all = queue().jobs.clone();
    for file in pdfs(&library::folder()) {
        let title = &file[..file.len() - 4];
        if !known.contains_key(title) && !all.iter().any(|j| j.file == file) {
            all.push(Job { title: title.into(), file, state: State::Pending, done: None, total: None, message: None });
        }
    }
    all
}

/// Runs the indexer, which takes every new or changed book. One at a time.
fn start_index() {
    let mut all = jobs();
    for job in &mut all {
        if matches!(job.state, State::Pending | State::Error) {
            (job.state, job.message) = (State::Waiting, None);
        }
    }
    let mut queue = queue();
    queue.jobs = all;
    if std::mem::replace(&mut queue.running, true) {
        queue.again = true;
        return;
    }
    tokio::spawn(run_index());
}

async fn run_index() {
    loop {
        let failed = index_once().await.inspect_err(|e| eprintln!("phx: indexing the books: {e}")).is_err();
        let known = indexed();
        let mut queue = queue();
        let again = std::mem::take(&mut queue.again) && !failed;
        for job in queue.jobs.iter_mut().filter(|j| j.state != State::Done) {
            match known.get(&job.file[..job.file.len() - 4]) {
                Some(passages) => {
                    let empty = "sem texto (PDF de imagens?): abre para ler, mas não entra na busca";
                    (job.state, job.message) = (State::Done, (*passages == 0).then_some(empty));
                }
                None if again => {}
                None => (job.state, job.message) = (State::Error, Some("a indexação falhou: veja o log do phx")),
            }
        }
        if !again {
            queue.running = false;
            return;
        }
    }
}

async fn index_once() -> std::io::Result<()> {
    let engine = library::engine();
    let engine = engine.as_std();
    // The computer stays usable while it works.
    let mut command = phx_base::shell::command("nice");
    command.args(["-n", "10"]).arg(engine.get_program()).args(engine.get_args()).arg("index");
    command.envs(engine.get_envs().filter_map(|(k, v)| Some((k, v?)))).current_dir(phx_base::paths::home());
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
    let mut child = command.spawn()?;
    let Some(said) = child.stderr.take() else { return Err(std::io::Error::other("it says nothing")) };
    let mut lines = BufReader::new(said).lines();
    let (mut current, mut last) = (String::new(), String::new());
    while let Some(line) = lines.next_line().await? {
        if let Some(file) = line.strip_prefix("indexing ") {
            current = file.into();
        }
        if let Some(job) = queue().jobs.iter_mut().find(|j| j.file == current) {
            job.state = State::Indexing;
            if let Some((done, total)) = progress(&line) {
                (job.done, job.total) = (Some(done), Some(total));
            }
        }
        last = line;
    }
    if child.wait().await?.success() { Ok(()) } else { Err(std::io::Error::other(last)) }
}

/// `name: 12/340 chunks`
fn progress(line: &str) -> Option<(u32, u32)> {
    let numbers = line.split(": ").find_map(|p| p.split(" chunks").next()?.split_once('/'))?;
    Some((numbers.0.parse().ok()?, numbers.1.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_goes_to_the_folder_and_the_catalog_once() {
        let dir = tempfile::tempdir().unwrap();
        place(dir.path(), "a.pdf", b"%PDF-1", "A \"book\"", "").unwrap();
        place(dir.path(), "b.pdf", b"%PDF-2", "B", "Someone").unwrap();
        let catalog = std::fs::read_to_string(dir.path().join("catalog.json")).unwrap();
        assert_eq!(catalog.lines().count(), 4, "{catalog}");
        assert!(serde_json::from_str::<Value>(&catalog).is_ok());
        assert!(place(dir.path(), "a.pdf", b"other", "A", "").unwrap_err().contains("Já existe"));
        assert_eq!(std::fs::read(dir.path().join("a.pdf")).unwrap(), b"%PDF-1");
    }

    #[test]
    fn names_and_progress() {
        assert_eq!(
            slug("Construção de Software (2ª ed).pdf"),
            slug("construcao de software 2a ed.pdf").replace("2a", "2")
        );
        assert_eq!(slug("...pdf"), "livro");
        assert_eq!(progress("  ddia: 64/900 chunks"), Some((64, 900)));
        assert_eq!(progress("indexing ddia.pdf"), None);
    }
}
