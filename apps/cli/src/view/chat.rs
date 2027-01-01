//! The conversation: bubbles, tools, flows, the request for permission, the queue and the welcome screen.
use super::code::{CodeEdit, Target};
use super::{mascot, team};
use crate::icons::I;
use crate::images::{Preview, Previews};
use crate::links::Links;
use crate::text::markdown::{self, code_block, markdown};
use crate::text::{
    Action, Row, Seg, blank, fit, ink, paint, row, sanitize, seg, spaces, spread, truncate, width_of, wrap, wrap_rows,
    wrap_with,
};
use crate::theme::Theme;
use phx_base::{format, paths};
use phx_domain::fences::fence;
use phx_domain::state::*;
use phx_engine::wire::{Asking, TabInfo};
use ratatui::style::Color;
use regex::Regex;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, LazyLock};

/// Columns inside a bubble, at each side.
const PAD: usize = 2;

pub struct Options<'a> {
    pub t: &'a Theme,
    pub links: &'a Links<'a>,
    pub previews: &'a Previews,
    /// `tool:…`, `group:…` or `msg:…`, when the chat has the keyboard.
    pub selected: Option<&'a str>,
    pub spinner: &'a str,
    pub tick: usize,
    pub now: i64,
    pub copied: Option<&'a str>,
    pub details: bool,
    pub expanded: &'a HashSet<String>,
    pub edit: Option<&'a CodeEdit>,
}

/// Answers already drawn: a long conversation is not laid out again at every frame.
#[derive(Default)]
pub struct Cache(RefCell<HashMap<String, Drawn>>);
/// From which block, and with which options.
type Drawn = (Arc<Block>, u64, Vec<Row>);

#[derive(Default)]
pub struct Chat {
    pub rows: Vec<Row>,
    /// Where the keyboard can go, and the row of each.
    pub targets: Vec<(Action, usize)>,
    /// The row of the cursor of the code editor.
    pub cursor: Option<usize>,
}

struct Ctx<'a> {
    o: &'a Options<'a>,
    tab: &'a TabInfo,
    cache: &'a Cache,
    cols: usize,
    /// Quiet, for what is not the answer.
    t: Theme,
}

impl<'a> Ctx<'a> {
    fn cols(&self, cols: usize) -> Ctx<'a> {
        Ctx { cols, ..*self }
    }

    fn dimmed(&self) -> Ctx<'a> {
        Ctx { t: self.t.dimmed(), ..*self }
    }

    /// The tool that waits for the user.
    fn waits(&self, id: &str) -> bool {
        self.tab.permission.as_ref().is_some_and(|p| p.tool_id == id)
    }

    fn selected(&self, action: &str) -> bool {
        self.o.selected == Some(action)
    }

    /// The editor, when it changes the tool with this id.
    fn editing(&self, id: &str) -> Option<&'a CodeEdit> {
        let is =
            |e: &&CodeEdit| matches!(&e.target, Target::Permission { tool } | Target::Applied { tool } if tool == id);
        self.o.edit.filter(is)
    }

    fn editor(&self, e: &CodeEdit) -> Vec<Row> {
        e.code.rows(self.cols, &self.t, e.save_label())
    }
}

pub fn chat(tab: &TabInfo, blocks: &[Arc<Block>], cols: usize, o: &Options, cache: &Cache) -> Chat {
    let ctx = Ctx { o, tab, cache, cols, t: *o.t };
    if blocks.is_empty() {
        return Chat { rows: welcome(&ctx), ..Chat::default() };
    }
    if cache.0.borrow().len() > 2 * blocks.len() + 50 {
        cache.0.borrow_mut().retain(|id, _| blocks.iter().any(|b| b.id() == id));
    }
    let t = &ctx.t;
    let wide = ctx.cols(if cols >= 70 { (cols - 6).min(120) } else { cols });
    let mut rows: Vec<Row> = vec![];
    let mut aside = false;
    for turn in turns(blocks) {
        if !rows.is_empty() {
            rows.push(blank());
        }
        match &turn[..] {
            [Block::User(b)] => {
                aside = b.aside;
                rows.extend(user_bubble(&Bubble::sent(b, &ctx), &ctx));
            }
            [Block::Text(_) | Block::Tool(_), ..] => rows.extend(answer(&turn, blocks, &wide, aside)),
            [Block::Notice(b)] => rows.extend(notice(b, &wide)),
            [Block::Shell(b)] => rows.extend(shell(b, &wide)),
            [Block::Flow(b)] => rows.extend(flow(b, &wide)),
            [Block::Delivery(b)] => rows.extend(delivery(b, &wide)),
            [Block::Team(b)] => rows.extend(team::rows(b, wide.cols, o)),
            _ => {}
        }
    }
    if let Some(p) = &tab.permission {
        rows.push(blank());
        rows.extend(permission(p, &wide));
    }
    let waiting = tab.queue.len();
    if tab.held && !tab.busy && tab.permission.is_none() && waiting > 0 {
        // No spinner: nothing moves until the user says so.
        rows.push(blank());
        rows.push(row(vec![
            ink(format!(" {}", I.alert), t.yellow),
            ink(format!(" queue stopped · {waiting} waiting · ⏎ on an empty input sends it   "), t.dim),
            ink("send now", t.accent).bold().action("queue-resume"),
        ]));
    } else if let Some(status) = status(tab, blocks) {
        rows.push(blank());
        rows.push(row(vec![ink(format!(" {}", o.spinner), t.accent), ink(format!(" {status}"), t.dim)]));
    }
    for (i, q) in tab.queue.iter().enumerate() {
        rows.push(blank());
        rows.extend(user_bubble(&Bubble::queued(q, i, t), &ctx.dimmed()));
    }

    let line = o.edit.map(|e| format!("ce:eol:{}", e.code.editor.line()));
    let mut out = Chat { rows, ..Chat::default() };
    for (i, r) in out.rows.iter_mut().enumerate() {
        let Some(action) = &r.action else { continue };
        // The first row of each one counts.
        if ["tool:", "group:", "msg:"].iter().any(|k| action.starts_with(k)) {
            if out.targets.iter().rev().take(50).all(|(a, _)| a != action) {
                out.targets.push((action.clone(), i));
            }
        } else if line.as_deref() == Some(action) {
            out.cursor = Some(i);
        }
    }
    out
}

/// The parts of an answer together; the rest, one by one. Agents stay below the answer that called them, which may go on.
fn turns(blocks: &[Arc<Block>]) -> Vec<Vec<&Block>> {
    let mut turns: Vec<Vec<&Block>> = vec![];
    for b in blocks.iter().map(|b| &**b) {
        if matches!(b, Block::Text(_) | Block::Tool(_)) {
            let last = turns.iter_mut().rev().find(|t| !matches!(t[0], Block::Team(_)));
            if let Some(answer) = last.filter(|t| matches!(t[0], Block::Text(_) | Block::Tool(_))) {
                answer.push(b);
                continue;
            }
        }
        turns.push(vec![b]);
    }
    turns
}

fn status(tab: &TabInfo, blocks: &[Arc<Block>]) -> Option<String> {
    if tab.permission.is_some() {
        return Some("awaiting your decision…".into());
    }
    let waiting = tab.queue.len();
    if !tab.busy {
        return (waiting > 0).then(|| format!("{waiting} message(s) queued"));
    }
    let queued = if waiting > 0 { format!(" · {waiting} queued") } else { String::new() };
    let running = blocks.iter().rev().find_map(|b| match &**b {
        Block::Tool(t) if t.status == ToolStatus::Running && !tab.thinking => Some(format!("running {}", t.name)),
        _ => None,
    });
    Some(format!("{}…{queued}  (esc twice to stop)", running.unwrap_or_else(|| "thinking".into())))
}

fn clock(ms: i64) -> String {
    format::clock(&format::local(ms))
}

/// Rounded, `cols` wide, after `margin` columns.
fn bubble(content: Vec<Row>, cols: usize, bg: Color, margin: usize) -> Vec<Row> {
    let edge = |l: &str, m: &str, r: &str| {
        row(vec![spaces(margin), ink(format!("{l}{}{r}", m.repeat(cols.saturating_sub(2))), bg)])
    };
    let side = spaces(PAD).bg(bg);
    let mut rows = vec![edge("▗", "▄", "▖")];
    for r in content {
        let bg = r.bg.unwrap_or(bg);
        let mut segs = vec![spaces(margin), side.clone()];
        segs.extend(fit(paint(r.segs, Some(bg)), cols - PAD * 2, bg));
        segs.push(side.clone());
        rows.push(Row { segs, bg: None, action: r.action });
    }
    rows.push(edge("▝", "▀", "▘"));
    rows
}

// ---- what the user wrote

enum Part {
    Prose(Vec<String>),
    /// Its language and its lines.
    Code(String, Vec<String>),
}

/// Prose and code: blocks between ```, and logs pasted without them.
fn parts(text: &str) -> Vec<Part> {
    static LOG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^\s*(at\s+\S.*[(:]|\w*(Error|Exception)\b:?|Traceback|File ".+", line \d+|\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}|\[?(ERROR|WARN|WARNING|INFO|DEBUG|FATAL)\b)"#)
            .expect("a constant pattern")
    });
    // "bug reason Error: …": the log starts in the middle of a line.
    static START: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b\w*(Error|Exception):").expect("a constant pattern"));
    let lines: Vec<&str> = text.split('\n').collect();
    let mut parts: Vec<Part> = vec![];
    let prose = |parts: &mut Vec<Part>, line: &str| match parts.last_mut() {
        Some(Part::Prose(lines)) => lines.push(line.into()),
        _ => parts.push(Part::Prose(vec![line.into()])),
    };
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if let Some((mark, lang)) = fence(line) {
            let rest = &lines[i..];
            let n = rest.iter().position(|l| l.trim_start().starts_with(mark)).unwrap_or(rest.len());
            let lang = if lang.is_empty() { "code" } else { lang };
            parts.push(Part::Code(lang.into(), rest[..n].iter().map(|l| l.to_string()).collect()));
            i += n + 1;
            continue;
        }
        let start = if LOG.is_match(line) { Some(0) } else { START.find(line).map(|m| m.start()) };
        let more = lines[i..].iter().take_while(|l| LOG.is_match(l)).count();
        match start {
            Some(at) if more > 0 => {
                if at > 0 {
                    prose(&mut parts, line[..at].trim());
                }
                let log = std::iter::once(&line[at..]).chain(lines[i..i + more].iter().copied());
                parts.push(Part::Code("shell".into(), log.map(|l| l.trim().into()).collect()));
                i += more;
            }
            _ => prose(&mut parts, line),
        }
    }
    parts
}

/// The code of part `n` of a message, for its copy button.
pub fn sent_code(text: &str, n: usize) -> Option<String> {
    match parts(sanitize(text).trim_end()).into_iter().nth(n)? {
        Part::Code(_, lines) => Some(lines.join("\n")),
        Part::Prose(_) => None,
    }
}

struct Bubble<'a> {
    text: String,
    images: &'a [String],
    reply: Option<&'a Quote>,
    aside: bool,
    at: Option<i64>,
    /// In the chat; none while it waits in the queue.
    id: Option<&'a str>,
    buttons: Vec<Seg>,
}

impl<'a> Bubble<'a> {
    fn sent(b: &'a UserBlock, ctx: &Ctx) -> Self {
        let mut buttons = vec![];
        if ctx.selected(&format!("msg:{}", b.id)) {
            buttons.push(ink(format!("{} reply", I.reply), ctx.t.accent).action(format!("reply:{}", b.id)));
            if b.uuid.is_some() && !ctx.tab.busy {
                buttons.push(seg("  "));
                buttons.push(ink(format!("{} edit", I.edit), ctx.t.accent).action(format!("edit:{}", b.id)));
            }
        }
        Self {
            text: b.text.clone(),
            images: &b.images,
            reply: b.reply.as_ref(),
            aside: b.aside,
            at: b.at,
            id: Some(&b.id),
            buttons,
        }
    }

    fn queued(q: &phx_engine::wire::Waiting, i: usize, t: &Theme) -> Self {
        let mut buttons = vec![];
        if q.editable {
            buttons.extend([ink(format!("{} edit", I.edit), t.accent).action(format!("queue-edit:{i}")), seg("  ")]);
        }
        buttons.push(ink(format!("{} remove", I.close), t.red).action(format!("queue-rm:{i}")));
        Self {
            text: format!("{}\n(queued)", q.text),
            images: &[],
            reply: None,
            aside: q.aside,
            at: None,
            id: None,
            buttons,
        }
    }
}

fn user_bubble(b: &Bubble, ctx: &Ctx) -> Vec<Row> {
    let (t, cols) = (&ctx.t, ctx.cols);
    let max = (cols * 72 / 100).min(96).saturating_sub(PAD * 2).max(8);
    let action = b.id.map(|id| format!("msg:{id}"));
    let on = action.as_deref().is_some_and(|a| ctx.selected(a));
    let mut body: Vec<Vec<Seg>> = vec![];
    // A blank line between the quote, the pictures and the text.
    let section = |body: &mut Vec<Vec<Seg>>, lines: Vec<Vec<Seg>>| {
        if !body.is_empty() && !lines.is_empty() {
            body.push(vec![]);
        }
        body.extend(lines);
    };
    if let Some(reply) = b.reply {
        let bar = ink("▎ ", t.accent);
        let mut quote = vec![vec![bar.clone(), ink(&reply.author, t.accent).bold()]];
        let lines = wrap(&[ink(sanitize(&reply.excerpt), t.dim)], max.saturating_sub(2).max(4));
        quote.extend(lines.into_iter().map(|l| [vec![bar.clone()], l].concat()));
        section(&mut body, quote);
    }
    for id in b.images {
        let key = format!("sent:{id}");
        let mut lines = vec![];
        match ctx.o.previews.get(&key) {
            Some(Preview::Ready(p)) => {
                lines.extend(p.rows(max));
                lines.push(vec![ink(format!("{} {}×{}", I.image, p.width, p.height), t.dim)]);
            }
            _ => lines.push(vec![ink(format!("{} image", I.image), t.dim)]),
        }
        section(&mut body, lines);
    }
    for (n, part) in parts(sanitize(&b.text).trim_end()).into_iter().enumerate() {
        let lines = match part {
            Part::Prose(lines) => match lines.join("\n").trim() {
                "" => vec![],
                prose => wrap(&[ink(prose, t.white)], max),
            },
            Part::Code(lang, lines) => {
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                let button = b.id.map(|id| (format!("copy:sent:{id}:{n}"), None));
                let rows = code_block(&lines, &lang, max, t, button, ctx.o.copied);
                let fill = |r: Row| {
                    let bg = r.bg;
                    fit(r.filled(None), max, bg)
                };
                rows.into_iter().map(fill).collect()
            }
        };
        section(&mut body, lines);
    }
    let cols_of = body.iter().map(|l| width_of(l)).max().unwrap_or(0).max(4) + PAD * 2;
    let mut meta = vec![ink(if b.text.starts_with(SENT_BACK) { "phx" } else { "you" }, t.blue).bold()];
    if b.aside {
        meta.push(ink(" · aside", t.yellow));
    }
    if let Some(at) = b.at {
        meta.push(ink(format!(" · {}", clock(at)), t.dim));
    }
    meta.push(seg(" "));
    meta.extend(b.buttons.iter().cloned());
    meta.insert(0, spaces(cols.saturating_sub(width_of(&meta))));
    let bg = on.then_some(t.selected);
    let content = body.into_iter().map(|segs| row(segs).bg(bg)).collect();
    let mut rows = vec![row(meta).bg(bg)];
    rows.extend(bubble(content, cols_of, t.bubble_user, cols.saturating_sub(cols_of)));
    let action: Option<Action> = action.map(Into::into);
    rows.into_iter().map(|r| Row { action: action.clone(), ..r }).collect()
}

// ---- the answer

fn answer(parts: &[&Block], blocks: &[Arc<Block>], ctx: &Ctx, aside: bool) -> Vec<Row> {
    let t = &ctx.t;
    let inner = ctx.cols(ctx.cols - PAD * 2);
    let mut content: Vec<Row> = vec![];
    let mut before = "";
    let add = |content: &mut Vec<Row>, before: &mut &str, b: &Block, ctx: &Ctx| {
        let kind = if matches!(b, Block::Tool(_)) { "tool" } else { "text" };
        if !content.is_empty() && (kind != *before || *before == "diff") {
            content.push(blank());
        }
        *before = kind;
        match b {
            Block::Tool(tool) => {
                content.extend(tool_rows(tool, ctx));
                if tool.diff.is_some() {
                    *before = "diff";
                }
            }
            // The Arc of the block is what the cache compares.
            _ => {
                content.extend(blocks.iter().find(|x| std::ptr::eq(&***x, b)).map(|b| text(b, ctx)).unwrap_or_default())
            }
        }
    };
    // Everything up to the last tool folds into one line: only the final answer shows.
    let folded =
        if ctx.o.details { 0 } else { parts.iter().rposition(|b| matches!(b, Block::Tool(_))).map_or(0, |i| i + 1) };
    if folded > 0 {
        let steps = &parts[..folded];
        let action = format!("group:{}", steps[0].id());
        let open = ctx.o.expanded.contains(&action);
        content.push(group(steps, &action, open, &inner));
        before = "tool";
        if open {
            for b in steps {
                let quiet = if matches!(b, Block::Tool(_)) { inner.cols(inner.cols) } else { inner.dimmed() };
                add(&mut content, &mut before, b, &quiet);
            }
        } else {
            // The change that waits for permission is what the user has to judge.
            let waits = steps.iter().find_map(|b| match b {
                Block::Tool(tool) if ctx.waits(&tool.id) => Some((tool, tool.diff.as_ref()?)),
                _ => None,
            });
            if let Some((tool, diff)) = waits {
                content.extend(match ctx.editing(&tool.id) {
                    Some(e) => inner.editor(e),
                    None => diff_rows(diff, &inner, Some("cedit:perm")),
                });
                before = "diff";
            }
        }
    }
    for b in &parts[folded..] {
        add(&mut content, &mut before, b, &inner);
    }

    let at = parts.iter().find_map(|b| match b {
        Block::Text(b) => b.at,
        Block::Tool(b) => Some(b.started_at).filter(|at| *at > 0),
        _ => None,
    });
    let texts = || parts.iter().filter_map(|b| if let Block::Text(t) = b { Some(t) } else { None });
    let agent = texts().find_map(|b| b.agent);
    let model = texts().find_map(|b| b.model.as_deref());
    let model = model.map(|m| format!(" · {}", short_model(m))).unwrap_or_default();
    let mut left = match agent {
        Some(a) => {
            let icon = if a == Agent::Grok { I.grok } else { I.deepseek };
            vec![ink(format!(" {icon} "), t.text), ink(format!("{}{model}", a.name()), t.text).bold()]
        }
        None => vec![ink(" ✻ ", t.accent), ink(format!("claude{model}"), t.accent).bold()],
    };
    if let Some(at) = at {
        left.push(ink(format!(" · {}", clock(at)), t.dim));
    }
    if aside {
        left.push(ink(" · aside", t.yellow));
    }
    let edits = || {
        parts
            .iter()
            .filter_map(|b| if let Block::Tool(t) = b { Some(t) } else { None })
            .filter(|t| t.snapshot.is_some() && (t.undone || t.undoable()))
    };
    let files: HashSet<&Path> = edits().filter_map(|t| t.snapshot.as_ref()).map(|s| s.path.as_path()).collect();
    let undo = if files.is_empty() {
        vec![]
    } else if edits().all(|t| t.undone) {
        vec![ink(format!("{} undone", I.undo), t.dim), seg("   ")]
    } else {
        let many = if files.len() > 1 { format!(" ({} files)", files.len()) } else { String::new() };
        vec![ink(format!("{} undo{many}", I.undo), t.yellow).action(format!("undo:{}", parts[0].id())), seg("   ")]
    };
    let mut rows = vec![row(spread(left, undo, ctx.cols, None))];
    rows.extend(bubble(content, ctx.cols, t.bubble_claude, 0));
    rows
}

/// "claude-sonnet-5-6" → "sonnet-5.6".
pub fn short_model(model: &str) -> String {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-(\d+)-(\d+)$").expect("a constant pattern"));
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-\d{8}$").expect("a constant pattern"));
    match model {
        "" => "default".into(),
        "deepclaude-pro" => "deepseek pro".into(),
        "deepclaude-flash" => "deepseek flash".into(),
        "orchestrator" => "deepclaude".into(),
        "orchestrator-opus" => "deepclaude opus".into(),
        _ => {
            let name = model.strip_prefix("grok:").unwrap_or(model);
            let name = name.strip_prefix("claude-").unwrap_or(name).split('[').next().unwrap_or_default();
            let name = DATE.replace(name, "");
            VERSION.replace(&name, "-$1.$2").into_owned()
        }
    }
}

fn text(block: &Arc<Block>, ctx: &Ctx) -> Vec<Row> {
    let Block::Text(b) = &**block else { return vec![] };
    let (t, o) = (&ctx.t, ctx.o);
    let action = format!("msg:{}", b.id);
    let on = ctx.selected(&action);
    let copied = o.copied.filter(|c| c.starts_with(&format!("copy:{}:", b.id)));
    let editing = o.edit.and_then(|e| match &e.target {
        Target::Block { id, n } if *id == b.id => Some((*n, ctx.editor(e))),
        _ => None,
    });
    let mut hasher = DefaultHasher::new();
    (ctx.cols, t.name, t.text, on, copied, o.previews.version).hash(&mut hasher);
    let key = hasher.finish();
    if editing.is_none()
        && let Some((of, k, rows)) = ctx.cache.0.borrow().get(&b.id)
        && *k == key
        && Arc::ptr_eq(of, block)
    {
        return rows.clone();
    }
    let edited = editing.is_some();
    let pictures = |alt: &str, src: &str, cols: usize| picture(alt, src, cols, ctx);
    let options = markdown::Options { id: Some(&b.id), copied, editing, pictures: Some(&pictures) };
    let mut rows = markdown(&b.text, ctx.cols, t, &options);
    for (i, r) in rows.iter_mut().enumerate() {
        r.segs = o.links.mark(std::mem::take(&mut r.segs));
        if on {
            r.bg = Some(t.selected);
            if i == 0 {
                r.segs.insert(0, ink(format!("{} ", I.reply), t.accent).bold().action(format!("reply:{}", b.id)));
            }
        }
        r.action.get_or_insert_with(|| action.as_str().into());
    }
    if !edited {
        ctx.cache.0.borrow_mut().insert(b.id.clone(), (block.clone(), key, rows.clone()));
    }
    rows
}

fn picture(alt: &str, src: &str, cols: usize, ctx: &Ctx) -> Vec<Row> {
    let t = &ctx.t;
    let name = if alt.trim().is_empty() { src.rsplit('/').next().unwrap_or("image") } else { alt.trim() };
    let caption = ink(format!("{} {name}", I.image), t.text);
    let open = [seg("   "), ink(format!(" {} open ", I.image), t.bg).bg(t.accent).bold().action(format!("img:{src}"))];
    match ctx.o.previews.get(&format!("file:{}:{src}", ctx.tab.id)) {
        Some(Preview::Missing) => vec![row(vec![caption, ink(format!("  (not found: {src})"), t.dim)])],
        Some(Preview::Ready(p)) => {
            let mut rows: Vec<Row> = p.rows(cols).map(|segs| row(segs).action(format!("img:{src}"))).collect();
            let size = ink(format!(" · {}×{}", p.width, p.height), t.dim);
            rows.push(row([vec![caption, size], open.to_vec()].concat()));
            rows
        }
        Some(Preview::Unreadable) | None => vec![row([vec![caption], open.to_vec()].concat())],
    }
}

// ---- tools

/// Work DeepSeek does for Claude.
fn deepseek_label(tool: &str) -> Option<&str> {
    let name = tool.strip_prefix("mcp__deepseek__")?;
    Some(match name {
        "summarize_document" => "documenting",
        "extract" => "extracting",
        "delegate_code" => "writing code",
        "apply_delegation" => "applying patch",
        "discard_delegation" => "discarding patch",
        _ => name,
    })
}

/// "▸ 8 actions   Read ×5 · Bash ×3        ✓ 12.4s"
fn group(steps: &[&Block], action: &str, open: bool, ctx: &Ctx) -> Row {
    let t = &ctx.t;
    let tools: Vec<&ToolBlock> =
        steps.iter().filter_map(|b| if let Block::Tool(t) = b { Some(t) } else { None }).collect();
    let mut counts: Vec<(String, usize)> = vec![];
    for tool in &tools {
        let name = deepseek_label(&tool.name).map_or_else(|| tool.name.clone(), |l| format!("⇄ DeepSeek {l}"));
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, n)) => *n += 1,
            None => counts.push((name, 1)),
        }
    }
    let summary: Vec<String> =
        counts.iter().map(|(name, n)| if *n > 1 { format!("{name} ×{n}") } else { name.clone() }).collect();
    let of = |status| tools.iter().filter(|t| t.status == status).count();
    let (errors, denied) = (of(ToolStatus::Error), of(ToolStatus::Denied));
    let running = tools.iter().find(|t| t.status == ToolStatus::Running);
    let (state, color) = match running {
        Some(tool) if ctx.waits(&tool.id) => (format!("{} awaiting permission", I.alert), t.yellow),
        Some(tool) if deepseek_label(&tool.name).is_some() => (format!("{} DeepSeek working…", ctx.o.spinner), t.green),
        Some(tool) => (format!("{} {}…", ctx.o.spinner, tool.name), t.yellow),
        None => {
            let started = tools.iter().map(|t| t.started_at).filter(|at| *at > 0).min();
            let ended =
                tools.iter().filter(|t| t.started_at > 0).filter_map(|t| Some(t.started_at + t.duration_ms?)).max();
            let took = started.zip(ended).map_or(0, |(from, to)| to - from);
            let mut parts = vec![];
            if errors > 0 {
                parts.push(format!("{} {errors} error{}", I.error, if errors > 1 { "s" } else { "" }));
            }
            if denied > 0 {
                parts.push(format!("⊘ {denied} denied"));
            }
            parts.push(if took > 0 { format!("{} {:.1}s", I.check, took as f64 / 1000.0) } else { I.check.into() });
            (parts.join(" · "), if errors + denied > 0 { t.red } else { t.green })
        }
    };
    let selected = ctx.selected(action);
    let bg = if selected { t.selected } else { t.tool_bg };
    let left = vec![
        ink(if open { " ▾ " } else { " ▸ " }, if selected { t.accent } else { t.purple }),
        ink(format!("{} {}   ", tools.len(), if tools.len() == 1 { "action" } else { "actions" }), t.purple),
        ink(summary.join(" · "), t.dim),
    ];
    row(spread(left, vec![ink(format!("{state} "), color)], ctx.cols, bg)).bg(bg).action(action)
}

fn str_of<'a>(input: &'a phx_domain::session::Input, key: &str) -> &'a str {
    input.get(key).and_then(|v| v.as_str()).unwrap_or_default()
}

/// What the tool works on, in one line.
fn summary(b: &ToolBlock, cwd: &Path) -> String {
    let i = &b.input;
    let first = |text: &str| sanitize(text).lines().next().unwrap_or_default().to_string();
    let path = |key: &str| match str_of(i, key) {
        "" => String::new(),
        p => sanitize(&paths::relative_to(cwd, p.as_ref())),
    };
    match b.name.as_str() {
        "Read" | "Write" | "Edit" | "MultiEdit" => path("file_path"),
        "NotebookEdit" => path("notebook_path"),
        "Bash" => first(str_of(i, "command")),
        "Grep" if i.contains_key("path") => format!("\"{}\" in {}", first(str_of(i, "pattern")), path("path")),
        "Grep" => format!("\"{}\"", first(str_of(i, "pattern"))),
        "Task" | "Agent" => first(str_of(i, "description")),
        "TodoWrite" => format!("{} tasks", i.get("todos").and_then(|v| v.as_array()).map_or(0, Vec::len)),
        _ => first(i.values().find_map(|v| v.as_str()).unwrap_or_default()),
    }
}

fn copy_button(action: String, ctx: &Ctx) -> [Seg; 2] {
    let (text, color) = match ctx.o.copied == Some(action.as_str()) {
        true => (format!("{} copied", I.check), ctx.t.green),
        false => (format!("{} copy", I.copy), ctx.t.dim),
    };
    [ink(text, color).action(action), seg(" ")]
}

fn tool_rows(b: &ToolBlock, ctx: &Ctx) -> Vec<Row> {
    let (t, spinner) = (&ctx.t, ctx.o.spinner);
    let action = format!("tool:{}", b.id);
    let open = ctx.o.expanded.contains(&action);
    let selected = ctx.selected(&action);
    let bg = if selected { t.selected } else { t.tool_bg };
    let deepseek = deepseek_label(&b.name);
    let left = vec![
        ink(if open { " ▾ " } else { " ▸ " }, if selected { t.accent } else { t.purple }),
        match deepseek {
            Some(label) => ink(format!("⇄ DeepSeek · {label}"), t.green).bold(),
            None => ink(&b.name, t.purple),
        },
        seg("  "),
        ink(summary(b, ctx.o.links.cwd), t.text),
    ];
    let hint = if open { "⏎ collapse" } else { "⏎ expand" };
    let (state, color) = match b.status {
        ToolStatus::Running if ctx.waits(&b.id) => (format!("{} awaiting permission", I.alert), t.yellow),
        ToolStatus::Running if deepseek.is_some() => (format!("{spinner} DeepSeek working…"), t.green),
        ToolStatus::Running => (format!("{spinner} running"), t.yellow),
        ToolStatus::Denied => ("⊘ denied".into(), t.red),
        ToolStatus::Error => (format!("{} error · {hint}", I.error), t.red),
        ToolStatus::Ok => match (&b.result, b.duration_ms) {
            (Some(text), _) if b.name == "Read" => (format!("{} lines · {hint}", text.lines().count()), t.dim),
            (_, Some(ms)) if b.started_at > 0 => (format!("{} {:.1}s", I.check, ms as f64 / 1000.0), t.green),
            _ => (format!("{} · {hint}", I.check), t.green),
        },
    };
    let mut right = vec![ink(format!("{state} "), color)];
    if b.name == "Bash" {
        right.extend(copy_button(format!("copy:cmd:{}", b.id), ctx));
    }
    let mut rows = vec![row(spread(left, right, ctx.cols, bg)).bg(bg).action(action)];
    if open {
        let about = str_of(&b.input, "description");
        if b.name == "Bash" && !about.is_empty() {
            rows.push(row(vec![ink(format!("   {}", sanitize(about)), t.dim).italic()]).bg(t.code_bg));
        }
        let input = || serde_json::to_string_pretty(&b.input).unwrap_or_default();
        rows.extend(output(&b.result.clone().unwrap_or_else(input), ctx, 40));
    }
    if let Some(e) = ctx.editing(&b.id) {
        rows.extend(ctx.editor(e));
    } else if let Some(diff) = &b.diff {
        let applied = format!("cedit:tool:{}", b.id);
        let edit = match b.name.as_str() {
            "Edit" | "Write" if ctx.waits(&b.id) => Some("cedit:perm"),
            "Edit" | "Write" if b.status == ToolStatus::Ok && !b.undone => Some(applied.as_str()),
            _ => None,
        };
        rows.extend(diff_rows(diff, ctx, edit));
    }
    rows
}

fn output(text: &str, ctx: &Ctx, max: usize) -> Vec<Row> {
    let t = &ctx.t;
    let text = sanitize(text);
    let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    let margin = [seg("   ")];
    let mut rows = vec![];
    for line in lines.iter().take(max) {
        let line = ctx.o.links.mark(vec![ink(if line.is_empty() { " " } else { line }, t.dim)]);
        rows.extend(wrap_with(&line, ctx.cols, &margin, &margin).into_iter().map(|r| r.bg(t.code_bg)));
    }
    if lines.len() > max {
        rows.push(row(vec![ink(format!("   … +{} lines", lines.len() - max), t.dim).italic()]).bg(t.code_bg));
    }
    rows
}

fn diff_rows(d: &Diff, ctx: &Ctx, edit: Option<&str>) -> Vec<Row> {
    let (t, cols) = (&ctx.t, ctx.cols);
    let digits = (d.start_line + d.removed.len().max(d.added.len()) + 1).to_string().len().max(3);
    let line = |sign: &str, n: usize, text: &str, fg: Color, bg: Color| {
        row(fit(vec![ink(format!(" {sign} {n:>digits$}   {}", sanitize(text)), fg)], cols, bg)).bg(bg)
    };
    let file = ink(format!(" {}", sanitize(&paths::relative_to(ctx.o.links.cwd, d.file.as_ref()))), t.dim);
    let button = edit.map(|action| {
        let what = if action == "cedit:perm" { "edit before applying" } else { "edit" };
        ink(format!("{} {what} ", I.edit), t.blue).action(action)
    });
    let mut rows = vec![row(spread(vec![file], button.into_iter().collect(), cols, None)).bg(t.code_bg)];
    rows.extend(d.before.iter().map(|l| line(" ", d.start_line.saturating_sub(1), l, t.dim, t.code_bg)));
    rows.extend(d.removed.iter().enumerate().map(|(i, l)| line("-", d.start_line + i, l, t.red, t.del_bg)));
    rows.extend(d.added.iter().enumerate().map(|(i, l)| line("+", d.start_line + i, l, t.green, t.add_bg)));
    if d.hidden > 0 {
        rows.push(row(vec![ink(format!("   … +{} lines", d.hidden), t.dim).italic()]).bg(t.code_bg));
    }
    rows.extend(d.after.iter().map(|l| line(" ", d.start_line + d.removed.len(), l, t.dim, t.code_bg)));
    rows
}

// ---- the others

fn notice(b: &NoticeBlock, ctx: &Ctx) -> Vec<Row> {
    let (color, mark) = match b.tone {
        Tone::Error => (ctx.t.red, format!(" {} ", I.error)),
        Tone::Info => (ctx.t.dim, " • ".into()),
    };
    let mark = ink(mark, color);
    let rest = spaces(width_of(std::slice::from_ref(&mark)));
    wrap_with(&[ink(sanitize(&b.text), color)], ctx.cols, &[mark], &[rest])
}

fn shell(b: &ShellBlock, ctx: &Ctx) -> Vec<Row> {
    let t = &ctx.t;
    let state = if b.exit_code == 0 {
        ink(format!("{} ", I.check), t.green)
    } else {
        ink(format!("{} {} ", I.error, b.exit_code), t.red)
    };
    let left = vec![ink(" ! ", t.yellow).bold(), ink(crate::text::one_line(&b.command), t.text)];
    let mut right = vec![state];
    right.extend(copy_button(format!("copy:cmd:{}", b.id), ctx));
    let mut rows = vec![row(spread(left, right, ctx.cols, t.tool_bg)).bg(t.tool_bg)];
    rows.extend(output(&b.output, ctx, 20));
    rows
}

/// The check of a work the model says it finished: what was seen, what was asked for, and what is left.
fn delivery(b: &DeliveryBlock, ctx: &Ctx) -> Vec<Row> {
    let (t, bg) = (&ctx.t, ctx.t.tool_bg);
    let state = match b.state {
        DeliveryState::Checking => ink("checking… ", t.accent),
        DeliveryState::Ask | DeliveryState::Waiting => ink("waiting for you ", t.yellow),
        DeliveryState::Back => ink("↩ sent back ", t.yellow),
        DeliveryState::Done if b.unsure => ink("? not all verified ", t.yellow),
        DeliveryState::Done => ink(format!("{} delivered ", I.check), t.green),
        DeliveryState::Failed => ink(format!("{} not finished ", I.error), t.red),
        DeliveryState::Stopped => ink("not checked ", t.dim),
    };
    let mut head = vec![ink(format!(" {} ", I.done), t.purple).bold(), ink("delivery", t.white).bold()];
    if b.round > 1 {
        head.push(ink(format!("  ·  round {}", b.round), t.dim));
    }
    let mut rows = vec![row(spread(head, vec![state], ctx.cols, bg)).bg(bg)];
    let mut add = |text: String, color: Color, mark: String, mark_color: Color| {
        let rest = seg(" ".repeat(width_of(&[ink(mark.clone(), mark_color)])));
        let lines = wrap_with(&[ink(text, color)], ctx.cols - 2, &[ink(mark, mark_color)], &[rest]);
        rows.extend(lines.into_iter().map(|r| r.bg(bg)));
    };
    if !b.title.is_empty() {
        add(sanitize(&b.title), t.text, "   ".into(), t.dim);
    }
    for command in &b.commands {
        add(sanitize(command), t.white, "   $ ".into(), t.yellow);
    }
    // Suggestions are only counted: the window shows them, in CodeTrust.
    let (notes, told): (Vec<_>, Vec<_>) = b.lines.iter().partition(|l| l.mark == Mark::Note);
    for line in told {
        let (icon, color) = match line.mark {
            Mark::Ok => (I.done, t.green),
            Mark::Warn => (I.progress, t.yellow),
            Mark::Fail => (I.error, t.red),
            Mark::Unknown | Mark::Note => ("?", t.yellow),
        };
        add(sanitize(&line.text), if line.mark == Mark::Ok { t.text } else { color }, format!("   {icon} "), color);
        for detail in line.detail.lines().filter(|l| !l.trim().is_empty()).take(6) {
            add(sanitize(detail), t.dim, "     ".into(), t.dim);
        }
    }
    if !notes.is_empty() {
        add("Suggestions, which did not send it back:".into(), t.dim, "   ".into(), t.dim);
        for note in notes.iter().take(5) {
            add(sanitize(&note.text), t.dim, "   · ".into(), t.dim);
        }
    }
    let button =
        |text: &str, bg: Color, what: &str| ink(text, t.bg).bg(bg).bold().action(format!("delivery:{what}:{}", b.id));
    let quiet = |text: &str, what: &str| ink(text, t.text).bg(t.line).action(format!("delivery:{what}:{}", b.id));
    let buttons = match b.state {
        DeliveryState::Ask => vec![
            button(" always in this project ", t.green, "always"),
            seg("  "),
            button(" only now ", t.yellow, "run"),
            seg("  "),
            quiet(" do not run ", "skip"),
        ],
        DeliveryState::Checking => vec![quiet(" stop ", "stop")],
        _ => vec![],
    };
    if !buttons.is_empty() {
        rows.push(row([vec![seg("   ")], buttons].concat()).bg(bg));
    }
    rows
}

fn flow(b: &FlowBlock, ctx: &Ctx) -> Vec<Row> {
    let (t, bg) = (&ctx.t, ctx.t.tool_bg);
    let state = match b.state {
        FlowState::Ask => ink("waiting for you ", t.yellow),
        FlowState::Running => ink("running… ", t.accent),
        FlowState::Done => ink(format!("{} done ", I.check), t.green),
        FlowState::Failed => ink(format!("{} stopped with error ", I.error), t.red),
        FlowState::Skipped => ink("skipped ", t.dim),
    };
    let title = vec![
        ink(format!(" {} ", I.tools), t.purple).bold(),
        ink("flow ", t.dim),
        ink(sanitize(&b.name), t.white).bold(),
        ink(format!("  ·  {}", sanitize(&b.reason)), t.dim),
    ];
    let mut rows = vec![row(spread(title, vec![state], ctx.cols, bg)).bg(bg)];
    for step in &b.steps {
        let (icon, color) = match step.status {
            StepStatus::Pending => (I.todo, t.dim),
            StepStatus::Running => (I.progress, t.yellow),
            StepStatus::Ok => (I.done, t.green),
            StepStatus::Fail => (I.error, t.red),
            StepStatus::Skipped => ("–", t.dim),
        };
        let body = ink(sanitize(&step.text), if step.status == StepStatus::Pending { t.text } else { color });
        let body = if step.shell { vec![ink("$ ", t.yellow), body] } else { vec![body.italic()] };
        let lines = wrap_with(&body, ctx.cols - 2, &[ink(format!("   {icon} "), color)], &[seg("     ")]);
        rows.extend(lines.into_iter().map(|r| r.bg(bg)));
        if let (StepStatus::Fail, Some(text)) = (step.status, &step.output) {
            let lines: Vec<&str> = text.trim_end().lines().collect();
            rows.extend(output(&lines[lines.len().saturating_sub(12)..].join("\n"), ctx, 12));
        }
    }
    let button = |text: &str, bg: Color| ink(text, t.bg).bg(bg).bold();
    let buttons = match b.state {
        FlowState::Ask => vec![
            button(" ▶ run ", t.green).action(format!("flow:run:{}", b.id)),
            seg("  "),
            ink(" skip ", t.text).bg(t.line).action(format!("flow:skip:{}", b.id)),
        ],
        FlowState::Failed => {
            vec![button(" ↻ run again from the failed step ", t.yellow).action(format!("flow:run:{}", b.id))]
        }
        _ => vec![],
    };
    if !buttons.is_empty() {
        rows.push(row([vec![seg("   ")], buttons].concat()).bg(bg));
    }
    rows
}

fn permission(p: &Asking, ctx: &Ctx) -> Vec<Row> {
    let (t, cols) = (&ctx.t, ctx.cols);
    let inner = cols - 4;
    let edits = matches!(p.tool_name.as_str(), "Edit" | "Write");
    let title = match p.tool_name.as_str() {
        "Edit" | "Write" | "MultiEdit" => {
            format!(
                "Allow edit to {}?",
                sanitize(&paths::relative_to(ctx.o.links.cwd, str_of(&p.input, "file_path").as_ref()))
            )
        }
        "Bash" => "Allow this command?".into(),
        name => format!("Allow {}?", sanitize(name)),
    };
    let mut body = wrap_rows(&[ink(format!("{} {title}", I.alert), t.yellow).bold()], inner);
    let editing = ctx.o.edit.filter(|e| matches!(e.target, Target::Permission { .. }));
    match editing {
        Some(e) if !edits => body.extend(ctx.cols(inner).editor(e)),
        _ if p.tool_name == "Bash" => {
            // Whole: what is allowed is what is read.
            let command = [ink(sanitize(str_of(&p.input, "command")), t.white)];
            body.extend(wrap_with(&command, inner, &[ink("$ ", t.dim)], &[seg("  ")]));
        }
        _ if edits => {}
        _ => body.extend(p.description.iter().flat_map(|d| wrap_rows(&[ink(sanitize(d), t.text)], inner))),
    }
    if let Some(danger) = p.danger {
        body.extend(wrap_rows(&[ink(format!("{danger}: asked every time"), t.yellow)], inner));
    }
    if editing.is_some() {
        body.push(row(vec![
            ink("editing · ", t.dim),
            ink("ctrl+s", t.green).bold(),
            ink(" saves and allows · ", t.dim),
            ink("esc", t.red).bold(),
            ink(" back", t.dim),
        ]));
    } else {
        let key = |k: &str, label: &str, color: Color| {
            let action = format!("perm:{k}");
            let one = |s: Seg| s.action(action.as_str());
            [one(ink("[", t.text)), one(ink(k, color).bold()), one(ink(format!("] {label}"), t.text)), seg("   ")]
        };
        let mut keys = key("y", "yes", t.green).to_vec();
        if p.danger.is_none() {
            keys.extend(key("Y", "always this session", t.green));
        }
        keys.extend(key("n", "no", t.red));
        keys.extend(key("e", "edit first", t.blue));
        body.push(row(keys));
    }
    // No background: the line of the box is in the middle of its cells.
    let edge = |l: &str, r: &str| row(vec![ink(format!("{l}{}{r}", "─".repeat(cols - 2)), t.yellow)]);
    let mut rows = vec![edge("╭", "╮")];
    for r in body {
        let mut segs = vec![ink("│ ", t.yellow)];
        segs.extend(fit(r.segs, inner, None));
        segs.push(ink(" │", t.yellow));
        rows.push(Row { segs, ..Row::default() });
    }
    rows.push(edge("╰", "╯"));
    rows
}

// ---- the first screen

const TIPS: [(&str, &str); 6] = [
    ("^h", "today's requests, and the finished tickets"),
    ("^d", "today's usage and what the routing saved"),
    ("^g", "pick an agent: focus, analytical, tutor…"),
    ("⇧tab", "switch between agent and chat mode"),
    ("^b", "show or hide the sidebar"),
    ("^t", "change the theme"),
];
/// Of 120 ms: about 7 s for each tip.
const TIP_TICKS: usize = 60;

fn welcome(ctx: &Ctx) -> Vec<Row> {
    let (t, cols, tick) = (&ctx.t, ctx.cols, ctx.o.tick);
    let center =
        |segs: Vec<Seg>| row([vec![spaces(cols.saturating_sub(width_of(&segs)) / 2)], truncate(segs, cols)].concat());
    let mut place = vec![ink(format!("{} ", I.folder), t.blue), ink(&ctx.tab.cwd, t.text)];
    if let Some(branch) = &ctx.tab.branch {
        place.push(ink(format!("   {} {branch}", I.branch), t.purple));
    }
    let keys = |shown: &[(&str, &str)]| {
        let one = |(i, (key, label)): (usize, &(&str, &str))| {
            [
                seg(if i > 0 { "   " } else { "" }),
                ink(format!(" {key} "), t.accent).bg(t.selected).bold(),
                ink(format!(" {label}"), t.dim),
            ]
        };
        shown.iter().enumerate().flat_map(one).collect::<Vec<_>>()
    };
    let all = [("@", "file"), ("/", "command"), ("!", "shell"), ("^k", "palette"), ("F1", "help")];
    let wide = keys(&all);
    let (tip, about) = TIPS[tick / TIP_TICKS % TIPS.len()];
    let mut rows = vec![blank()];
    rows.extend(mascot::lume(tick, cols.saturating_sub(4)).into_iter().map(center));
    rows.extend([
        blank(),
        center(vec![ink("Phoenix A", t.accent).bold()]),
        center(place),
        blank(),
        center(vec![ink("Type a message and press ", t.white), ink("⏎", t.accent).bold(), ink(" to start.", t.white)]),
        blank(),
        center(if width_of(&wide) + 2 <= cols { wide } else { keys(&all[..3]) }),
        blank(),
        center(vec![ink("tip  ", t.yellow), ink(tip, t.text).bold(), ink(format!("  {about}"), t.dim)]),
        blank(),
    ]);
    rows
}
