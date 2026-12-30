//! What fills the context of the latest conversation of Claude Code: kind, then item, each with its tokens. The results of
//! the tools are only measured, never shown: they may hold anything, even a key.
use crate::graph::Map;
use crate::memory_map::projects;
use phx_base::paths;
use serde::Serialize;
use serde_json::{Map as Object, Value};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Base,
    Summary,
    Asked,
    Answers,
    Thinking,
    Files,
    Commands,
    Tools,
    Notices,
}

const KINDS: [(Kind, &str); 9] = [
    (Kind::Base, "Base fixa"),
    (Kind::Summary, "Resumo do que veio antes"),
    (Kind::Asked, "Seus pedidos"),
    (Kind::Answers, "Respostas"),
    (Kind::Thinking, "Raciocínio"),
    (Kind::Files, "Arquivos"),
    (Kind::Commands, "Comandos"),
    (Kind::Tools, "Outras ferramentas"),
    (Kind::Notices, "Avisos do sistema"),
];

#[derive(Clone, Debug, Serialize)]
pub struct Node {
    pub title: String,
    pub book: usize,
    pub depth: u8,
    /// Estimated; together they add up to the real total.
    pub tokens: i64,
    pub text: String,
    /// How many times it came in (a file read twice).
    pub times: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Conversation {
    pub title: String,
    pub folder: String,
    pub changed: f64,
    pub tokens: i64,
    pub model: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ContextMap {
    #[serde(flatten)]
    pub map: Map<Node>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Conversation>,
}

/// Letters per token and tokens of an image, about.
const TOKEN: f64 = 3.5;
const IMAGE: f64 = 1500.0;

fn parts(content: &Value) -> Vec<Value> {
    match content {
        Value::String(text) => vec![serde_json::json!({"type": "text", "text": text})],
        Value::Array(parts) => parts.clone(),
        _ => vec![],
    }
}

#[allow(clippy::cast_precision_loss, reason = "an estimate")]
fn letters(text: &str) -> f64 {
    text.chars().count() as f64 / TOKEN
}

fn weigh(parts: &[Value]) -> f64 {
    let one = |p: &Value| match p["type"].as_str() {
        Some("image") => IMAGE,
        Some("text") => letters(p["text"].as_str().unwrap_or_default()),
        _ => letters(&p.to_string()),
    };
    parts.iter().map(one).sum()
}

fn cut(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line,
    }
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn prompt_of(usage: &Value) -> i64 {
    let n = |k: &str| usage[k].as_i64().unwrap_or(0);
    n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens")
}

fn is(entry: &Value, flag: &str) -> bool {
    entry[flag] == true
}

/// What is still in the context: after the last compaction, on the branch that is alive (not what was taken back).
fn alive(entries: &[Value]) -> Vec<&Value> {
    let start = entries.iter().rposition(|e| e["subtype"] == "compact_boundary");
    let kept = start.map(|s| &entries[s]["compactMetadata"]["preservedMessages"]["allUuids"]);
    let kept: HashSet<&str> = kept.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let after = &entries[start.map_or(0, |s| s + 1)..];
    let by_id: HashMap<&str, &Value> = after.iter().map(|e| (str_of(e, "uuid"), e)).collect();
    let mut branch: HashSet<&str> = HashSet::new();
    let mut at = after.iter().rfind(|e| e["uuid"].is_string() && !is(e, "isSidechain") && e["message"].is_object());
    while let Some(e) = at.filter(|e| e["uuid"].is_string() && branch.insert(str_of(e, "uuid"))) {
        at = by_id.get(str_of(e, "parentUuid")).copied();
    }
    // Tools called together sit on side branches: an answer comes whole, with the result of each call.
    let of_branch = |e: &&Value| branch.contains(str_of(e, "uuid")) && e["type"] == "assistant";
    let answers: HashSet<&str> = after.iter().filter(of_branch).map(|e| str_of(&e["message"], "id")).collect();
    let called = after.iter().filter(|e| e["message"].is_object() && answers.contains(str_of(&e["message"], "id")));
    let calls: HashSet<String> =
        called.flat_map(|e| parts(&e["message"]["content"])).map(|p| str_of(&p, "id").to_string()).collect();
    let stays = |(i, e): &(usize, &Value)| {
        if !e["message"].is_object() || is(e, "isSidechain") || !e["uuid"].is_string() {
            return false;
        }
        let new = start.is_none_or(|s| *i > s);
        if kept.contains(str_of(e, "uuid"))
            || (new && (branch.contains(str_of(e, "uuid")) || is(e, "isCompactSummary")))
        {
            return true;
        }
        new && if e["type"] == "assistant" {
            answers.contains(str_of(&e["message"], "id"))
        } else {
            let result = |p: &Value| p["tool_use_id"].as_str().is_some_and(|id| calls.contains(id));
            parts(&e["message"]["content"]).iter().any(result)
        }
    };
    entries.iter().enumerate().filter(stays).map(|(_, e)| e).collect()
}

struct Item {
    kind: Kind,
    title: String,
    text: String,
    weight: f64,
    times: usize,
    turns: BTreeSet<String>,
}

/// In the order they came.
#[derive(Default)]
struct Items {
    keys: Vec<String>,
    all: HashMap<String, Item>,
    turn: String,
}

impl Items {
    fn add(&mut self, key: String, kind: Kind, title: String, text: String, weight: f64) -> String {
        let item = self.all.entry(key.clone()).or_insert_with(|| {
            self.keys.push(key.clone());
            Item { kind, title, text, weight: 0.0, times: 0, turns: BTreeSet::new() }
        });
        item.weight += weight;
        item.times += 1;
        if !self.turn.is_empty() && self.turn != key {
            item.turns.insert(self.turn.clone());
        }
        key
    }
}

fn injected(text: &str) -> bool {
    const TAGS: [&str; 5] = ["<command-", "<local-command", "<system-reminder", "<bash-", "<task-notification"];
    TAGS.iter().any(|t| text.trim_start().starts_with(t)) || text.starts_with("[Request interrupted")
}

fn items_of(entries: &[Value]) -> Items {
    let mut items = Items::default();
    let mut calls: HashMap<String, String> = HashMap::new();
    let mut thought: HashSet<String> = HashSet::new();
    let mut live = alive(entries);
    // The summary is written after the messages it keeps, but it stands for what came before them.
    live.sort_by_key(|e| !is(e, "isCompactSummary"));
    for e in live {
        let (uuid, message) = (str_of(e, "uuid"), &e["message"]);
        let said = parts(&message["content"]);
        if e["type"] == "assistant" {
            let thinking = message["usage"]["output_tokens_details"]["thinking_tokens"].as_f64().unwrap_or(0.0);
            if thinking > 0.0 && thought.insert(str_of(message, "id").into()) {
                let text = "O que o modelo pensou antes de agir ou responder. O texto não fica salvo, só o tamanho.";
                items.add(
                    format!("thinking:{}", items.turn),
                    Kind::Thinking,
                    "Raciocínio".into(),
                    text.into(),
                    thinking,
                );
            }
            for p in &said {
                let weight = weigh(std::slice::from_ref(p));
                let text = str_of(p, "text");
                if p["type"] == "text" && !text.trim().is_empty() {
                    let title = cut(&text.replace(['*', '#', '`'], ""), 60);
                    items.add(format!("answer:{uuid}"), Kind::Answers, title, cut(text, 300), weight);
                }
                if p["type"] == "tool_use" {
                    let key = call(&mut items, p, weight);
                    calls.insert(str_of(p, "id").into(), key);
                }
            }
            continue;
        }
        if is(e, "isCompactSummary") {
            let text = "A conversa ficou grande e foi compactada: isto está no lugar do que veio antes.";
            items.turn =
                items.add("summary".into(), Kind::Summary, "Resumo da conversa".into(), text.into(), weigh(&said));
            continue;
        }
        let (results, said): (Vec<Value>, Vec<Value>) = said.into_iter().partition(|p| p["type"] == "tool_result");
        for p in results {
            let weight = weigh(&parts(&p["content"]));
            match calls.get(str_of(&p, "tool_use_id")).and_then(|key| items.all.get_mut(key)) {
                Some(call) => call.weight += weight,
                None => {
                    let text = "Resultados de chamadas que ficaram fora do resumo.";
                    items.add("lost".into(), Kind::Tools, "Resultados anteriores".into(), text.into(), weight);
                }
            }
        }
        if said.is_empty() {
            continue;
        }
        let text = said.iter().map(|p| str_of(p, "text")).collect::<Vec<_>>().join("\n").trim().to_string();
        if is(e, "isMeta") || injected(&text) {
            let about = "Textos que o Claude Code acrescenta sozinho: comandos com /, lembretes, instruções de skills.";
            let turn = std::mem::take(&mut items.turn);
            items.add("notices".into(), Kind::Notices, "Avisos do Claude Code".into(), about.into(), weigh(&said));
            items.turn = turn;
        } else {
            let title = Some(cut(&text, 60)).filter(|t| !t.is_empty()).unwrap_or_else(|| "imagem".into());
            items.turn.clear();
            items.turn = items.add(format!("asked:{uuid}"), Kind::Asked, title, cut(&text, 300), weigh(&said));
        }
    }
    items
}

/// A tool call, under the file it is about, the command, or the tool.
fn call(items: &mut Items, p: &Value, weight: f64) -> String {
    let (none, name) = (Object::new(), str_of(p, "name"));
    let input = p["input"].as_object().unwrap_or(&none);
    let first = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k)?.as_str()).unwrap_or_default().to_string();
    let path = first(&["file_path", "notebook_path"]);
    if !path.is_empty() {
        let path = Path::new(&path);
        let key = format!("file:{}", path.display());
        return items.add(key, Kind::Files, paths::base_name(path), paths::tilde(path), weight);
    }
    if name == "Bash" {
        let title = cut(&first(&["description", "command"]), 60);
        return items.add(
            format!("call:{}", str_of(p, "id")),
            Kind::Commands,
            title,
            cut(&first(&["command"]), 300),
            weight,
        );
    }
    let title = name.trim_start_matches("mcp__").replace("__", " · ");
    items.add(format!("tool:{name}"), Kind::Tools, title, cut(&first(&["description", "query", "skill"]), 300), weight)
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "estimates of tokens")]
fn build(entries: &[Value], changed: f64) -> Option<ContextMap> {
    let measured =
        |e: &Value| e["type"] == "assistant" && !is(e, "isSidechain") && prompt_of(&e["message"]["usage"]) > 0;
    let first = entries.iter().position(measured)?;
    let last = entries.iter().rposition(measured)?;
    let items = items_of(entries);

    // The first answer already carried the system prompt and the tools: that part never leaves.
    let before = entries[..first].iter().filter(|e| e["message"].is_object() && !is(e, "isSidechain"));
    let opening: f64 = before.map(|e| weigh(&parts(&e["message"]["content"]))).sum();
    let base = (prompt_of(&entries[first]["message"]["usage"]) as f64 - opening).max(0.0);
    let weight: f64 = items.all.values().map(|i| i.weight).sum();
    let usage = &entries[last]["message"]["usage"];
    let compacted = entries.iter().rposition(|e| e["subtype"] == "compact_boundary").is_some_and(|b| b > last);
    let answered = (prompt_of(usage) + usage["output_tokens"].as_i64().unwrap_or(0)) as f64;
    let total = if compacted { base + weight } else { answered };
    // Letters per token vary: the estimates are stretched to add up to the total that was counted.
    let scale = if weight > 0.0 { (total - base).max(0.0) / weight } else { 0.0 };
    let tokens = |weight: f64| weight * scale;
    let biggest = items.all.values().map(|i| tokens(i.weight)).fold(1.0, f64::max);

    let mut map: Map<Node> = Map::default();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (kind, name) in KINDS {
        let inside: Vec<&String> = items.keys.iter().filter(|k| items.all[*k].kind == kind).collect();
        if inside.is_empty() && kind != Kind::Base {
            continue;
        }
        let root = map.nodes.len();
        let (all, text) = if kind == Kind::Base {
            (
                base,
                "Instruções do sistema, descrição das ferramentas, skills e memórias. Já estava aqui antes da sua primeira mensagem e vai junto em toda resposta.",
            )
        } else {
            (inside.iter().map(|k| tokens(items.all[*k].weight)).sum(), "")
        };
        map.nodes.push(Node {
            title: name.into(),
            book: root,
            depth: 0,
            tokens: all.round() as i64,
            text: text.into(),
            times: inside.len(),
            size: None,
        });
        for key in inside {
            let item = &items.all[key];
            at.insert(key, map.nodes.len());
            map.tree.push((root, map.nodes.len()));
            map.nodes.push(Node {
                title: item.title.clone(),
                book: root,
                depth: 1,
                tokens: tokens(item.weight).round() as i64,
                text: item.text.clone(),
                times: item.times,
                size: Some(tokens(item.weight) / biggest),
            });
        }
    }
    for key in &items.keys {
        for turn in &items.all[key].turns {
            if let (Some(turn), Some(item)) = (at.get(turn.as_str()), at.get(key.as_str())) {
                map.same.push((*turn, *item, 0.4, vec![]));
            }
        }
    }
    let latest = |field: &str| entries.iter().rev().find_map(|e| e[field].as_str()).map(String::from);
    let asked = || items.keys.iter().map(|k| &items.all[k]).find(|i| i.kind == Kind::Asked).map(|i| i.title.clone());
    let title = latest("customTitle").or_else(|| latest("aiTitle")).or_else(asked);
    let conversation = Conversation {
        title: title.unwrap_or_else(|| "sem título".into()),
        folder: latest("cwd").map(|c| paths::tilde(Path::new(&c))).unwrap_or_default(),
        changed,
        tokens: total.round() as i64,
        model: str_of(&entries[last]["message"], "model").into(),
    };
    Some(ContextMap { map, conversation: Some(conversation) })
}

type Kept = Option<((PathBuf, SystemTime), Option<Arc<ContextMap>>)>;
static KEPT: Mutex<Kept> = Mutex::new(None);

/// Of the conversation written to most recently, in any folder.
pub fn read() -> Arc<ContextMap> {
    let list =
        |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let files = list(&projects()).into_iter().flat_map(|dir| list(&dir));
    let files = files.filter(|f| f.extension().is_some_and(|e| e == "jsonl"));
    let mut files: Vec<_> = files.filter_map(|f| Some((fs::metadata(&f).ok()?.modified().ok()?, f))).collect();
    files.sort_by_key(|(time, _)| Reverse(*time));
    for (time, file) in files.into_iter().take(10) {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let key = (file, time);
        if kept.as_ref().is_none_or(|(k, _)| *k != key) {
            let text = fs::read_to_string(&key.0).unwrap_or_default();
            let wanted = |l: &&str| ["\"uuid\":", "\"aiTitle\":", "\"customTitle\":"].iter().any(|k| l.contains(k));
            // The last line may still be being written.
            let entries: Vec<Value> =
                text.lines().filter(wanted).filter_map(|l| serde_json::from_str(l).ok()).collect();
            #[allow(clippy::cast_precision_loss, reason = "milliseconds fit")]
            let changed = time.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
            *kept = Some((key, build(&entries, changed).map(Arc::new)));
        }
        if let Some((_, Some(map))) = &*kept {
            return map.clone();
        }
    }
    Arc::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adds_up_to_what_was_counted_and_leaves_out_what_was_taken_back() {
        let user = |uuid: &str, parent: Value, content: Value| json!({"type": "user", "uuid": uuid, "parentUuid": parent, "cwd": "/tmp/x", "message": {"content": content}});
        let answer = |uuid: &str, parent: &str, content: Value, input: i64| json!({"type": "assistant", "uuid": uuid, "parentUuid": parent, "message": {"id": uuid, "model": "m", "content": content, "usage": {"input_tokens": input, "output_tokens": 100}}});
        let entries = [
            user("u1", Value::Null, json!("fix the login please")),
            answer(
                "a1",
                "u1",
                json!([{"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "/tmp/x/a.rs"}}]),
                10_000,
            ),
            user(
                "r1",
                json!("a1"),
                json!([{"type": "tool_result", "tool_use_id": "t1", "content": "SECRET ".repeat(100)}]),
            ),
            answer("a2", "r1", json!([{"type": "text", "text": "gone"}]), 10_300),
            user("u2", json!("r1"), json!("another way")),
            answer("a3", "u2", json!([{"type": "text", "text": "**Done**"}]), 10_400),
        ];
        let map = build(&entries, 0.0).unwrap();
        let text = serde_json::to_string(&map).unwrap();
        assert!(!text.contains("SECRET") && !text.contains("gone"), "{text}");
        assert_eq!(map.conversation.as_ref().unwrap().tokens, 10_500);
        let roots: i64 = map.map.nodes.iter().filter(|n| n.depth == 0).map(|n| n.tokens).sum();
        assert!((roots - 10_500).abs() <= 3, "{roots}");
        assert_eq!(map.conversation.unwrap().title, "fix the login please");
        assert!(map.map.nodes.iter().any(|n| n.title == "a.rs" && n.depth == 1));
    }
}
