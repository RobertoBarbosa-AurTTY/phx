//! The user's books: the index of the Knowledge Engine, which phx only reads, and the pages of their PDFs.
use crate::python::{self, Part};
use crate::{Problem, because};
use phx_base::{env, paths};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;

pub const PROMPT: &str =
    "Library: the user's own technical books are indexed (mcp__library__library_search, library_read, library_books).
Consult them only when the user asks for it (the books, the library, a book or a page), or when the step of a study
plan you are teaching lists pages to read. Never search them on your own for a code or design problem.
When you do use them, cite each passage as library:<slug>#p<page>, exactly as the search returns it:
phx turns it into a link that opens the page in its reader. Do not cite pages you did not get from the tools.";
/// Only Claude Code defers tools.
pub const LOAD: &str = "The library tools are deferred: load them with ToolSearch (select:mcp__library__library_search,mcp__library__library_read,mcp__library__library_books) before the first use.";

const SCRIPT: &str = include_str!("../../../python/library.py");
const LIMIT: Duration = Duration::from_secs(20);
/// Around each word found, in the text of a passage.
const MARK: [&str; 2] = ["\u{1}", "\u{2}"];

pub fn index() -> PathBuf {
    env::var("PHX_KNOWLEDGE_INDEX").map_or_else(|| paths::cache().join("knowledge"), PathBuf::from).join("index.sqlite")
}

/// Its MCP server, when the engine is installed and has books.
pub fn mcp_server() -> Option<Value> {
    let ready = Part::Knowledge.installed() && index().exists();
    ready.then(|| json!({"command": Part::Knowledge.python(), "args": ["-m", "phx_knowledge.server"]}))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Book {
    pub slug: String,
    pub title: String,
    pub author: String,
    pub pages: u32,
    /// Changes when the file changes, so an old picture is never shown.
    pub version: String,
    /// Its PDF is on this computer: the real pages can be shown, not only their text.
    pub pdf: bool,
    #[serde(skip)]
    pub path: PathBuf,
}

impl Book {
    fn read(row: &Row) -> rusqlite::Result<Self> {
        let path = PathBuf::from(row.get::<_, String>("path")?);
        let sha: String = row.get("sha")?;
        Ok(Self {
            slug: row.get("slug")?,
            title: row.get("title")?,
            author: row.get::<_, Option<String>>("author")?.unwrap_or_default(),
            pages: row.get("pages")?,
            version: sha.chars().take(12).collect(),
            pdf: path.extension().is_some_and(|e| e == "pdf") && path.exists(),
            path,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Heading {
    pub depth: u32,
    pub title: String,
    pub page: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Passage {
    pub slug: String,
    pub page: u32,
    pub text: String,
}

/// None: nothing indexed yet.
pub(crate) fn open() -> rusqlite::Result<Option<Connection>> {
    let file = index();
    if !file.exists() {
        return Ok(None);
    }
    Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).map(Some)
}

pub fn books() -> Result<Vec<Book>, Problem> {
    let read = || -> rusqlite::Result<Vec<Book>> {
        let Some(db) = open()? else { return Ok(vec![]) };
        let mut all = db.prepare("SELECT * FROM docs")?.query_map([], Book::read)?.collect::<Result<Vec<_>, _>>()?;
        all.sort_by_cached_key(|b| b.title.to_lowercase());
        Ok(all)
    };
    read().map_err(because("Não consegui abrir a biblioteca."))
}

fn find(slug: &str) -> Result<Book, Problem> {
    let read = || -> rusqlite::Result<Option<Book>> {
        let Some(db) = open()? else { return Ok(None) };
        db.query_row("SELECT * FROM docs WHERE slug = ?", [slug], Book::read).optional()
    };
    let found = read().map_err(because("Não consegui abrir a biblioteca."))?;
    found.ok_or_else(|| "Este livro não está na biblioteca.".into())
}

pub async fn toc(slug: &str) -> Result<Vec<Heading>, Problem> {
    let book = find(slug)?;
    if !book.pdf {
        return Ok(vec![]);
    }
    let failed = "Não consegui ler o sumário.";
    let mut script = Part::Knowledge.script(SCRIPT);
    script.arg("toc").arg(&book.path);
    let out = python::output(script, LIMIT).await.map_err(because(failed))?;
    let rows: Vec<(u32, String, u32)> = serde_json::from_slice(&out).map_err(because(failed))?;
    Ok(rows.into_iter().map(|(depth, title, page)| Heading { depth, title, page }).collect())
}

pub fn text(slug: &str, page: u32) -> Result<String, Problem> {
    let read = || -> rusqlite::Result<Option<String>> {
        let Some(db) = open()? else { return Ok(None) };
        let sql = "SELECT p.text FROM pages p JOIN docs d ON d.id = p.doc_id WHERE d.slug = ? AND p.page = ?";
        db.query_row(sql, params![slug, page], |r| r.get(0)).optional()
    };
    let found = read().map_err(because("Não consegui abrir a página."))?;
    found.ok_or_else(|| "Esta página não está na biblioteca.".into())
}

type Drawn = Arc<Vec<u8>>;
/// The latest pages drawn, so that turning back is instant.
static DRAWN: LazyLock<Mutex<VecDeque<(String, Drawn)>>> = LazyLock::new(Default::default);
const KEEP: usize = 60;
/// A key held down asks for many pages.
static DRAWING: Semaphore = Semaphore::const_new(3);

/// A page as it is in the PDF, as a WebP image `width` pixels wide.
pub async fn page(slug: &str, page: u32, width: u32) -> Result<Drawn, Problem> {
    let book = find(slug)?;
    if !book.pdf || page < 1 || page > book.pages {
        return Err("Esta página não está na biblioteca.".into());
    }
    let key = format!("{}:{page}:{width}", book.version);
    let cached = || {
        let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        let at = drawn.iter().position(|(k, _)| *k == key)?;
        let entry = drawn.remove(at)?;
        // Back to the end: the oldest is the first to go.
        drawn.push_back(entry.clone());
        Some(entry.1)
    };
    if let Some(image) = cached() {
        return Ok(image);
    }
    let _turn = DRAWING.acquire().await.map_err(because("Não consegui abrir a página."))?;
    if let Some(image) = cached() {
        return Ok(image);
    }
    let mut script = Part::Knowledge.script(SCRIPT);
    script.arg("page").arg(&book.path).args([page.to_string(), width.to_string()]);
    let image = Arc::new(python::output(script, LIMIT).await.map_err(because("Não consegui abrir a página."))?);
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    drawn.push_back((key.clone(), image.clone()));
    if drawn.len() > KEEP {
        drawn.pop_front();
    }
    Ok(image)
}

/// By the letters typed, straight from the index. Passages with all the words; with any of them when none has all.
pub fn search_words(query: &str, book: Option<&str>) -> Result<Vec<Passage>, Problem> {
    let words: Vec<&str> =
        query.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).take(12).collect();
    if words.is_empty() {
        return Ok(vec![]);
    }
    // Quoted, so that nothing typed is read as FTS5 syntax; the last one may still be being typed.
    let last = words.len() - 1;
    let terms: Vec<String> =
        words.iter().enumerate().map(|(i, w)| format!("\"{w}\"{}", if i == last { "*" } else { "" })).collect();
    let search = || -> rusqlite::Result<Vec<Passage>> {
        let Some(db) = open()? else { return Ok(vec![]) };
        let mut ask = db.prepare(
            "SELECT d.slug, c.page, snippet(chunks_fts, 0, ?3, ?4, '…', 26)
             FROM chunks_fts JOIN chunks c ON c.id = chunks_fts.rowid JOIN docs d ON d.id = c.doc_id
             WHERE chunks_fts MATCH ?1 AND (?2 IS NULL OR d.slug = ?2) ORDER BY bm25(chunks_fts) LIMIT 60",
        )?;
        let mut run = |wanted: String| -> rusqlite::Result<Vec<Passage>> {
            let read = |r: &Row| Ok(Passage { slug: r.get(0)?, page: r.get(1)?, text: r.get(2)? });
            ask.query_map(params![wanted, book, MARK[0], MARK[1]], read)?.collect()
        };
        let found = run(terms.join(" "))?;
        if found.is_empty() && terms.len() > 1 { run(terms.join(" OR ")) } else { Ok(found) }
    };
    let mut found = search().map_err(because("A busca falhou."))?;
    let mut seen = HashSet::new();
    found.retain(|p| seen.insert((p.slug.clone(), p.page)));
    found.truncate(30);
    Ok(found)
}

/// The model takes over 1 GB of memory: one search at a time.
static MODEL: Semaphore = Semaphore::const_new(1);

/// By what the question is about, in any language: some seconds, most of them to load the model. Without the second
/// model, which takes twenty seconds of every core.
pub async fn search_meaning(query: &str, book: Option<&str>) -> Result<Vec<Passage>, Problem> {
    #[derive(serde::Deserialize)]
    struct Hit {
        slug: String,
        page: u32,
        text: String,
    }
    let failed = "A busca falhou.";
    let _turn = MODEL.acquire().await.map_err(because(failed))?;
    let mut command = engine();
    command.args(["search", "--json", "--no-rerank", "-k", "10"]);
    if let Some(book) = book {
        command.args(["--book", book]);
    }
    command.args(["--", query]);
    let out = python::output(command, Duration::from_secs(60)).await.map_err(because(failed))?;
    let hits: Vec<Hit> = serde_json::from_slice(&out).map_err(because(failed))?;
    let short = |text: String| match text.char_indices().nth(240) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text,
    };
    Ok(hits.into_iter().map(|h| Passage { slug: h.slug, page: h.page, text: short(h.text) }).collect())
}

/// The four best passages for a question, with their references, for a model to answer from. The slow and precise search.
pub async fn passages(query: &str) -> std::io::Result<String> {
    #[derive(serde::Deserialize)]
    struct Hit {
        r#ref: String,
        text: String,
    }
    let mut command = engine();
    command.args(["search", "--json", "-k", "4", "--", query]);
    let out = python::output(command, Duration::from_secs(300)).await?;
    let hits: Vec<Hit> = serde_json::from_slice(&out)?;
    let all: Vec<String> = hits.iter().map(|h| format!("[{}]\n{}", h.r#ref, h.text)).collect();
    Ok(all.join("\n\n"))
}

/// The command line of the Knowledge Engine, on the user's library.
pub(crate) fn engine() -> tokio::process::Command {
    let mut command = phx_base::shell::command(Part::Knowledge.python());
    command.args(["-m", "phx_knowledge.cli"]).env("PHX_LIBRARY", folder()).current_dir(paths::home());
    command
}

/// Where the PDFs are: the folder of those already indexed (it may be another than phx's own), or phx's.
pub fn folder() -> PathBuf {
    if let Some(folder) = env::var("PHX_LIBRARY") {
        return paths::expand_home(&folder);
    }
    let known = || -> rusqlite::Result<Option<PathBuf>> {
        let Some(db) = open()? else { return Ok(None) };
        let paths = db
            .prepare("SELECT path FROM docs")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut folders = paths.iter().filter_map(|p| PathBuf::from(p).parent().map(PathBuf::from));
        Ok(folders.find(|f| f.join("catalog.json").exists()))
    };
    known().ok().flatten().unwrap_or_else(|| paths::data().join("library"))
}
