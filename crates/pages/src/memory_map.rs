//! What Claude Code and phx remember, as a map: project, memory, its paragraphs. Read from their own files; only Claude's
//! can be corrected here, because phx writes its own again by itself.
use crate::graph::Map;
use crate::{Problem, because};
use phx_base::{files, frontmatter, paths, shell, text::fold};
use phx_domain::{memory, rules};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

/// How many of phx's conversations are drawn per project: the latest.
const CONVERSATIONS: usize = 20;
const MAX_NOTE: usize = 100_000;
const GONE: &str = "Esta memória não está mais aí.";

#[derive(Clone, Debug, Default, Serialize)]
pub struct Node {
    pub title: String,
    /// The project it is of.
    pub book: usize,
    /// 0 a project, 1 a memory, 2 a part of it.
    pub depth: u8,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub text: String,
    /// The project's folder, or the memory's file.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<f64>,
    /// In `MEMORY.md`, the only part that every conversation loads. None on phx's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed: Option<bool>,
}

/// Where Claude Code keeps the conversations and the memories of each project.
pub fn projects() -> PathBuf {
    paths::home().join(".claude/projects")
}

struct Part {
    title: String,
    text: String,
}

/// A memory before it is drawn.
struct Note {
    file: PathBuf,
    name: String,
    kind: Option<String>,
    title: String,
    text: String,
    listed: Option<bool>,
    parts: Vec<Part>,
    /// Names of other memories it points to.
    cites: Vec<String>,
    /// What it is compared by.
    words: String,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

/// The words that say what a text is about: folded, and as written.
fn terms(text: &str) -> BTreeMap<String, String> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\p{L}[\p{L}\d-]{3,}"));
    const STOP: &str = " para pela pelo pelas pelos como mais menos quando onde porque esta este isso essa esse aquilo dele dela deles delas numa num sobre entre depois antes sempre nunca cada toda todo todas todos muito pouco ainda apenas mesmo mesma outro outra outros outras seja sera foram fazer feito quer pedir pediu disse data nesta neste nessa nesse usuario usar usado pode podem deve devem tambem this that with from have when what where which will should user into only never always then than them they their there about after before memory ";
    let mut out = BTreeMap::new();
    for word in WORD.find_iter(text) {
        let key = fold(word.as_str());
        if !STOP.contains(&format!(" {key} ")) {
            out.entry(key).or_insert_with(|| word.as_str().to_lowercase());
        }
    }
    out
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<String> = entries.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

/// The name of the folder lost the `/` and `.` of the path, so the real one comes from a conversation in it.
fn folder_of(dir: &str) -> String {
    static CWD: LazyLock<Regex> = LazyLock::new(|| re(r#""cwd":"([^"\\]+)""#));
    let root = projects().join(dir);
    for name in names(&root).iter().filter(|n| n.ends_with(".jsonl")) {
        let mut start = vec![];
        let Ok(file) = fs::File::open(root.join(name)) else { continue };
        if file.take(65_536).read_to_end(&mut start).is_err() {
            continue;
        }
        let start = String::from_utf8_lossy(&start);
        let cwd = CWD.captures(&start).and_then(|c| c.get(1)).map(|m| m.as_str());
        if let Some(cwd) = cwd.filter(|c| memory::dashed(c) == dir) {
            return paths::tilde(Path::new(cwd));
        }
    }
    dir.into()
}

/// The paragraphs of a memory, each with a short name.
fn paragraphs(body: &str) -> Vec<Part> {
    static LABELS: LazyLock<[(Regex, &str); 2]> = LazyLock::new(|| {
        [(re(r"(?i)^\*\*why:?\*\*:?\s*"), "Por quê"), (re(r"(?i)^\*\*how to apply:?\*\*:?\s*"), "Como aplicar")]
    });
    static BOLD_START: LazyLock<Regex> = LazyLock::new(|| re(r"\n(\*\*[^*\n]+\*\*)"));
    static BLANK: LazyLock<Regex> = LazyLock::new(|| re(r"\n\s*\n"));
    let body = BOLD_START.replace_all(body, "\n\n$1");
    let part = |p: &str| {
        let known = LABELS.iter().find(|(start, _)| start.is_match(p));
        let text = known.map_or(p.into(), |(start, _)| start.replace(p, "")).replace("**", "");
        let words: Vec<&str> = text.split_whitespace().collect();
        let short = || if words.len() > 6 { format!("{}…", words[..6].join(" ")) } else { words.join(" ") };
        Part { title: known.map_or_else(short, |(_, name)| name.to_string()), text }
    };
    BLANK.split(&body).map(str::trim).filter(|p| !p.is_empty()).map(part).collect()
}

/// Claude Code's own: one file per memory, listed in `MEMORY.md`.
fn claude_notes(dir: &str) -> Vec<Note> {
    static CITE: LazyLock<Regex> = LazyLock::new(|| re(r"\[\[([^\]|#]+)"));
    static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"\[(.+?)\]\("));
    let folder = projects().join(dir).join("memory");
    let list = fs::read_to_string(folder.join("MEMORY.md")).unwrap_or_default();
    let read = |name: String| {
        let file = folder.join(&name);
        let raw = fs::read_to_string(&file).ok()?;
        let (meta, body) = frontmatter::read(&raw).unwrap_or_default();
        let body = if meta.is_empty() { &raw } else { body };
        let field = |key: &str| meta.get(key).cloned();
        let listed = list.lines().find(|l| l.contains(&format!("]({name})")));
        let id = field("name").unwrap_or_else(|| name.trim_end_matches(".md").into());
        let title = listed.and_then(|l| Some(TITLE.captures(l)?.get(1)?.as_str().to_string()));
        let text = field("description").unwrap_or_default();
        Some(Note {
            file,
            kind: field("type"),
            title: title.unwrap_or_else(|| id.clone()),
            name: id,
            words: format!("{text} {body}"),
            text,
            listed: Some(listed.is_some()),
            parts: paragraphs(body),
            cites: CITE.captures_iter(body).filter_map(|c| Some(c.get(1)?.as_str().trim().into())).collect(),
        })
    };
    names(&folder).into_iter().filter(|f| f.ends_with(".md") && f != "MEMORY.md").filter_map(read).collect()
}

/// The `## ` sections whose title `wanted` takes.
fn sections(body: &str, wanted: impl Fn(&str) -> bool) -> Vec<Part> {
    let mut out: Vec<Part> = vec![];
    for line in body.lines() {
        match line.strip_prefix("## ").filter(|t| wanted(t)) {
            Some(title) => out.push(Part { title: title.into(), text: String::new() }),
            None => {
                if let Some(part) = out.last_mut() {
                    part.text += &format!("{line}\n");
                }
            }
        }
    }
    for part in &mut out {
        part.text = part.text.replace("**", "").trim().into();
    }
    out
}

/// phx's own: where the work stopped, and one note per conversation; and the project's folder, when a note says it.
fn phx_notes(dir: &str) -> (Option<PathBuf>, Vec<Note>) {
    static DATED: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{4}-(\d\d)-(\d\d)"));
    static DATE_TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"^\d{4}-\d\d-\d\d "));
    static ASKED: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*Pedido:\*\*\s*(.+)"));
    let words = |body: &str| body.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n");
    let root = memory::root().join(dir);
    let (mut cwd, mut notes) = (None, vec![]);
    let file = root.join("estado.md");
    let state = fs::read_to_string(&file).unwrap_or_default();
    let parts = sections(&state, |t| matches!(t, "Objetivo" | "Feito" | "Pendente" | "Decisões"));
    if let Some(first) = parts.first() {
        notes.push(Note {
            file,
            name: format!("{dir}/estado"),
            kind: Some("estado".into()),
            title: "onde paramos".into(),
            text: first.text.clone(),
            listed: None,
            parts,
            cites: vec![],
            words: words(&state),
        });
    }
    // The names start with the date the conversation began: their order is the order in time.
    let folder = root.join("sessoes");
    let talks: Vec<String> = names(&folder).into_iter().filter(|f| f.ends_with(".md")).collect();
    for name in &talks[talks.len().saturating_sub(CONVERSATIONS)..] {
        let file = folder.join(name);
        let Ok(raw) = fs::read_to_string(&file) else { continue };
        let (meta, body) = frontmatter::read(&raw).unwrap_or_default();
        cwd = cwd.or_else(|| meta.get("projeto").map(PathBuf::from));
        let heading = body.lines().find_map(|l| l.strip_prefix("# ")).unwrap_or("(sem título)").trim();
        let title = match DATED.captures(name) {
            Some(date) => format!("{}/{} · {heading}", &date[2], &date[1]),
            None => heading.into(),
        };
        notes.push(Note {
            file,
            name: format!("{dir}/{name}"),
            kind: Some("conversa".into()),
            title,
            text: ASKED.captures(body).map(|c| c[1].to_string()).unwrap_or_default(),
            listed: None,
            parts: sections(body, |t| DATE_TITLE.is_match(t)),
            cites: vec![],
            words: words(body),
        });
    }
    (cwd, notes)
}

fn changed(file: &Path) -> Option<f64> {
    let time = fs::metadata(file).and_then(|m| m.modified()).ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0)
}

/// Reads every memory of this computer.
pub fn read() -> Map<Node> {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*[^*\n]+:\*\*|\[\[.*?\]\]"));
    struct Drawn {
        id: usize,
        name: String,
        cites: Vec<String>,
        terms: BTreeMap<String, String>,
    }
    let mut map: Map<Node> = Map::default();
    let mut drawn: Vec<Drawn> = vec![];
    let dirs: BTreeSet<String> = names(&projects()).into_iter().chain(names(&memory::root())).collect();
    for dir in dirs {
        let (cwd, own) = phx_notes(&dir);
        let mut notes = claude_notes(&dir);
        notes.extend(own);
        if notes.is_empty() {
            continue;
        }
        let root = map.nodes.len();
        let path = cwd.map_or_else(|| folder_of(&dir), |c| paths::tilde(&c));
        let title =
            if path == "~" { "~ (pasta pessoal)" } else { path.rsplit('/').next().unwrap_or(&path) }.to_string();
        map.nodes.push(Node { title, book: root, path, ..Node::default() });
        for note in notes {
            let id = map.nodes.len();
            let node = Node { book: root, kind: note.kind, path: paths::tilde(&note.file), ..Node::default() };
            map.tree.push((root, id));
            map.nodes.push(Node {
                title: note.title,
                depth: 1,
                text: note.text,
                changed: changed(&note.file),
                listed: note.listed,
                ..node.clone()
            });
            for part in note.parts {
                map.tree.push((id, map.nodes.len()));
                map.nodes.push(Node { title: part.title, text: part.text, depth: 2, ..node.clone() });
            }
            let terms = terms(&NOISE.replace_all(&note.words, " "));
            drawn.push(Drawn { id, name: note.name, cites: note.cites, terms });
        }
    }
    // Related: one cites the other, or they share enough words. The rarest words say why.
    let mut used: HashMap<&String, usize> = HashMap::new();
    drawn.iter().flat_map(|d| d.terms.keys()).for_each(|w| *used.entry(w).or_default() += 1);
    for (i, a) in drawn.iter().enumerate() {
        for b in &drawn[i + 1..] {
            let cited = a.cites.contains(&b.name) || b.cites.contains(&a.name);
            let mut both: Vec<&String> = a.terms.keys().filter(|w| b.terms.contains_key(*w)).collect();
            #[allow(clippy::cast_precision_loss, reason = "counts of words")]
            let likeness = both.len() as f64 / ((a.terms.len() * b.terms.len()).max(1) as f64).sqrt();
            if !cited && (both.len() < 3 || likeness < 0.08) {
                continue;
            }
            both.sort_by_key(|w| (used[*w], std::cmp::Reverse(w.chars().count())));
            let why = cited.then(|| "uma cita a outra".to_string()).into_iter();
            let why = why.chain(both.iter().take(5).map(|w| a.terms[*w].clone())).collect();
            map.same.push((a.id, b.id, if cited { 1.0 } else { (likeness * 3.0).min(0.9) }, why));
        }
    }
    map
}

// ---- a memory's file

#[derive(Clone, Debug, Serialize)]
pub struct NoteFile {
    pub text: String,
    pub changed: f64,
}

/// The file behind a path of the map: nothing else can be reached.
fn find(path: &str) -> Result<PathBuf, Problem> {
    let file = paths::expand_home(path);
    let shown = is_rule(&file) || read().nodes.into_iter().any(|n| n.depth == 1 && n.path == path);
    if shown { Ok(file) } else { Err(GONE.into()) }
}

fn is_rule(file: &Path) -> bool {
    rules::all().iter().any(|r| r.file == file)
}

/// Claude's own, and the folder it is in.
fn of_claude(file: &Path) -> Option<&Path> {
    let folder = file.parent()?;
    (folder.ends_with("memory") && folder.parent()?.parent()? == projects()).then_some(folder)
}

pub fn open(path: &str) -> Result<NoteFile, Problem> {
    let file = find(path)?;
    let text = fs::read_to_string(&file).map_err(because("Não consegui ler essa memória."))?;
    Ok(NoteFile { text, changed: changed(&file).unwrap_or(0.0) })
}

/// `opened`: when the file had changed as the user read it.
pub fn save(path: &str, text: &str, opened: f64) -> Result<(), Problem> {
    let file = find(path)?;
    if of_claude(&file).is_none() && !is_rule(&file) {
        return Err("Essa o phx escreve sozinho: não dá para corrigir.".into());
    }
    if text.trim().is_empty() || text.len() > MAX_NOTE {
        return Err("O texto está vazio ou grande demais.".into());
    }
    if changed(&file).is_none_or(|now| (now - opened).abs() > 0.5) {
        return Err("Ela mudou depois que você abriu. Abra de novo antes de corrigir.".into());
    }
    let end = if text.ends_with('\n') { "" } else { "\n" };
    files::write(&file, format!("{text}{end}")).map_err(because("Não consegui salvar a memória. Tente de novo."))
}

/// To the trash of the system, and out of `MEMORY.md`.
pub async fn trash(path: &str) -> Result<(), Problem> {
    let failed = "Não consegui apagar a memória.";
    let file = find(path)?;
    if is_rule(&file) {
        return if shell::trash(std::slice::from_ref(&file)).await { Ok(()) } else { Err(failed.into()) };
    }
    let Some(folder) = of_claude(&file) else { return Err("Essa o phx escreve sozinho: não dá para apagar.".into()) };
    if !shell::trash(std::slice::from_ref(&file)).await {
        return Err(failed.into());
    }
    let index = folder.join("MEMORY.md");
    let list = fs::read_to_string(&index).unwrap_or_default();
    let link = format!("]({})", paths::base_name(&file));
    let kept: Vec<&str> = list.split('\n').filter(|l| !l.contains(&link)).collect();
    if kept.len() == list.split('\n').count() {
        return Ok(());
    }
    files::write(&index, kept.join("\n")).map_err(because(failed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memory_is_cut_in_named_parts() {
        let parts =
            paragraphs("One rule about the tests of this project.\n**Why:** it broke.\n\n**How to apply:** run it.\n");
        let titles: Vec<&str> = parts.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["One rule about the tests of…", "Por quê", "Como aplicar"]);
        assert_eq!(parts[1].text, "it broke.");
    }

    #[test]
    fn words_that_matter_and_sections() {
        assert_eq!(
            terms("Você deve usar a Máscara sempre").into_iter().collect::<Vec<_>>(),
            [("mascara".into(), "máscara".into()), ("voce".into(), "você".into())]
        );
        let s = sections("# t\n## Feito\n- **a**\n## other\nb\n## Pendente\nc", |t| matches!(t, "Feito" | "Pendente"));
        assert_eq!(s.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["- a\n## other\nb", "c"]);
    }
}
