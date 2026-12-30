//! The learning panel, over the whole window. One of its three panels has the keyboard and a selection, whose detail is below
//! them. A small terminal shows only that one.
use super::Look;
use crate::learning::{BookScore, Data, GOOD, KINDS, Kind, Level, Summary, Week, summarize};
use crate::text::canvas::Canvas;
use crate::text::{Row, Seg, blank, cut, fit, ink, row, seg, spaces, truncate, width, width_of};
use crate::theme::{Theme, mix};
use chrono::{Datelike, NaiveDate};
use phx_base::format::usd;
use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Curve,
    Models,
    Map,
}
pub const PANELS: [Panel; 3] = [Panel::Curve, Panel::Models, Panel::Map];

#[derive(Clone, Debug, PartialEq)]
pub struct Learning {
    data: Data,
    pub summary: Summary,
    pub panel: Panel,
    pub week: usize,
    pub model: usize,
    pub kind: usize,
    pub book: usize,
    pub dot: usize,
    /// Asked to measure, which spends the plan: once more confirms.
    pub confirm: bool,
}

/// How many weeks and books fit.
const MAX_WEEKS: usize = 12;
/// The centre of each book in the map, as parts of it: up to five books, and up to eight.
const FEW: [(f64, f64); 5] = [(0.25, 0.22), (0.75, 0.22), (0.25, 0.68), (0.75, 0.68), (0.5, 0.9)];
const MANY: [(f64, f64); 8] =
    [(0.18, 0.2), (0.5, 0.2), (0.82, 0.2), (0.18, 0.55), (0.5, 0.55), (0.82, 0.55), (0.3, 0.87), (0.7, 0.87)];

impl Learning {
    /// On the last week, and on the book the search does worst.
    pub fn new(data: Data, model: Option<&str>) -> Self {
        let summary = summarize(&data, model);
        let mut new =
            Self { data, summary, panel: Panel::Curve, week: 0, model: 0, kind: 0, book: 0, dot: 0, confirm: false };
        let rates = new.books().iter().map(|b| b.rate.unwrap_or(2.0)).enumerate();
        new.book = rates.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |(i, _)| i);
        new.week = new.weeks().len().saturating_sub(1);
        new
    }

    /// Something was measured. The books are the same: reading them takes a moment.
    pub fn measured(&mut self, ended: bool) {
        self.data.read_bench();
        self.summary = summarize(&self.data, self.summary.model.as_deref());
        self.confirm = false;
        if ended {
            self.week = self.weeks().len().saturating_sub(1);
        }
    }

    fn weeks(&self) -> &[Week] {
        let all = &self.summary.weeks;
        &all[all.len().saturating_sub(MAX_WEEKS)..]
    }

    /// The advised ones first.
    fn models(&self) -> Vec<&String> {
        let mut all: Vec<&String> = self.summary.models.iter().collect();
        all.sort_by_key(|m| std::cmp::Reverse(self.summary.best.values().filter(|b| b == m).count()));
        all
    }

    fn books(&self) -> &[BookScore] {
        &self.summary.books[..self.summary.books.len().min(MANY.len())]
    }

    pub fn turn(&mut self, forward: bool) {
        let at = PANELS.iter().position(|p| *p == self.panel).unwrap_or(0);
        self.panel = PANELS[(at + if forward { 1 } else { PANELS.len() - 1 }) % PANELS.len()];
    }

    /// The arrows: what each one moves depends on the panel.
    pub fn step(&mut self, x: isize, y: isize) {
        let to = |at: usize, by: isize, len: usize| at.saturating_add_signed(by).min(len.saturating_sub(1));
        match self.panel {
            Panel::Curve => self.week = to(self.week, x, self.weeks().len()),
            Panel::Models => {
                self.kind = to(self.kind, x, KINDS.len());
                self.model = to(self.model, y, self.summary.models.len());
            }
            Panel::Map if y != 0 => (self.book, self.dot) = (to(self.book, y, self.books().len()), 0),
            Panel::Map => {
                let sections = self.books().get(self.book).map_or(0, |b| b.levels.len());
                self.dot = to(self.dot, x, sections);
            }
        }
    }

    /// The curve of another model.
    pub fn next_model(&mut self) {
        let models = &self.summary.models;
        let at = models.iter().position(|m| Some(m) == self.summary.model.as_ref()).unwrap_or(0);
        if self.panel == Panel::Curve && models.len() > 1 {
            let next = models[(at + 1) % models.len()].clone();
            self.summary = summarize(&self.data, Some(&next));
            self.week = self.weeks().len().saturating_sub(1);
        }
    }

    /// The next stretch the search misses, on through the other books and around.
    pub fn next_miss(&mut self) {
        let mut missed = vec![];
        for (book, b) in self.books().iter().enumerate() {
            let bad = b.levels.iter().enumerate().filter(|(_, l)| matches!(l, Level::Bad | Level::Mid));
            missed.extend(bad.map(|(dot, _)| (book, dot)));
        }
        let next = missed.iter().find(|m| **m > (self.book, self.dot)).or(missed.first());
        if let Some(next) = next.filter(|_| self.panel == Panel::Map) {
            (self.book, self.dot) = *next;
        }
    }

    /// The book and the page of the stretch marked.
    pub fn place(&self) -> Option<(String, u32)> {
        let book = &self.books().get(self.book)?.book;
        Some((book.slug.clone(), book.sections.get(self.dot)?.from))
    }
}

// ---- words

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Code => "código",
        Kind::Summary => "resumo",
        Kind::Extraction => "extração",
        Kind::Reasoning => "raciocínio",
        Kind::Books => "livros",
    }
}

fn level(l: Level, t: &Theme) -> (&'static str, &'static str, Color) {
    match l {
        Level::Good => ("✓", "80% ou mais", t.green),
        Level::Mid => ("!", "50 a 79%", t.yellow),
        Level::Bad => ("✗", "abaixo de 50%", t.red),
        Level::None => ("?", "sem teste", t.dim),
    }
}

fn pct(v: f64) -> String {
    format!("{:.0}%", v * 100.0)
}

fn day(d: NaiveDate) -> String {
    format!("{:02}/{:02}", d.day(), d.month())
}

fn short(title: &str) -> &str {
    title.split(':').next().unwrap_or(title)
}

/// The weakest point measured, turned into something to do. What was never measured comes first.
fn next_step(s: &Summary) -> String {
    let Some(last) = s.weeks.last() else {
        return "faça a primeira medição: sem ela não há como ver melhora".into();
    };
    if !s.books.is_empty() && s.books.iter().all(|b| b.rate.is_none()) {
        return "teste a busca nos livros para colorir o mapa: veja \"Books\" no README".into();
    }
    let mut weak: Vec<(f64, String)> = vec![];
    for b in &s.books {
        if let Some(rate) = b.rate.filter(|r| *r < GOOD) {
            let title = short(&b.book.title);
            weak.push((rate, format!("{title} está em {}: a busca não acha as páginas certas", pct(rate))));
        }
    }
    for kind in KINDS {
        let best = s.scores.values().filter_map(|c| Some(c.get(&kind)?.rate)).max_by(f64::total_cmp);
        if let Some(rate) = best.filter(|r| *r < GOOD) {
            weak.push((rate, format!("{} está em {}: mude o prompt ou teste outro modelo", label(kind), pct(rate))));
        }
    }
    if let Some((_, text)) = weak.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
        return text;
    }
    if last.accuracy == 1.0 {
        return "100% no teste: crie tarefas mais difíceis, senão não há melhora para ver".into();
    }
    match s.books.iter().find(|b| b.rate.is_none()) {
        Some(b) => format!("{} não tem teste: escreva perguntas sobre ele", short(&b.book.title)),
        None => "tudo acima de 80%: meça de novo depois da próxima mudança".into(),
    }
}

/// What the selection says.
fn detail(o: &Learning) -> String {
    let s = &o.summary;
    match o.panel {
        Panel::Curve => {
            let Some(w) = o.weeks().get(o.week) else {
                return "a curva mostra o acerto nas mesmas tarefas, semana a semana".into();
            };
            let mut text = format!("semana de {}: {}", day(w.start), pct(w.accuracy));
            if w.runs > 1 {
                text += &format!(" · de {} a {} em {} repetições", pct(w.low), pct(w.high), w.runs);
            }
            if let Some(cost) = w.cost_per_right {
                text += &format!(" · {} por acerto", usd(cost));
            }
            if !w.events.is_empty() {
                text += &format!(" · mudou: {}", w.events.join(", "));
            }
            text
        }
        Panel::Models => {
            let (models, kind) = (o.models(), KINDS[o.kind]);
            let Some(m) = models.get(o.model) else { return "compara modelos nas mesmas tarefas".into() };
            let Some(c) = s.scores[*m].get(&kind) else {
                return format!("{m} ainda não foi medido em {}", label(kind));
            };
            let advice = match s.best.get(&kind) {
                Some(best) if best == *m => "o mais barato com 80% ou mais".into(),
                Some(best) => format!("recomendado: {best}"),
                None => "nenhum modelo chega a 80%".into(),
            };
            format!("{m} em {}: {} de {} execuções · {} cada · {advice}", label(kind), pct(c.rate), c.n, usd(c.cost))
        }
        Panel::Map => {
            let Some(b) = o.books().get(o.book) else {
                return "o mapa mostra onde a busca nos livros acerta e erra".into();
            };
            let (section, found) = (&b.book.sections[o.dot], b.levels[o.dot]);
            let said = match found {
                Level::Good => "a busca acha",
                Level::Mid => "a busca acha só parte",
                Level::Bad => "a busca NÃO acha",
                Level::None => "nenhuma pergunta de teste chega aqui",
            };
            let title = short(&b.book.title);
            format!("{title}, páginas {} a {}: {said} · ⏎ abre a página", section.from, section.to)
        }
    }
}

// ---- drawing

/// Exactly `cols` × `rows`, with what is at the right of its title.
struct Frame<'a> {
    title: &'a str,
    right: &'a str,
    focused: bool,
    action: Option<&'a str>,
}

fn framed(f: &Frame, body: Vec<Row>, cols: usize, rows: usize, t: &Theme) -> Vec<Row> {
    let edge = if f.focused { t.accent } else { t.line };
    let color = if f.focused { t.accent } else { t.white };
    let right = if f.right.is_empty() { vec![] } else { vec![ink(format!(" {} ", f.right), t.dim)] };
    let room = cols.saturating_sub(4 + width_of(&right));
    let head = truncate(vec![ink(format!(" {} ", f.title), color).bold()], room);
    let gap = room.saturating_sub(width_of(&head));
    let top = [vec![ink("╭─", edge)], head, vec![ink("─".repeat(gap), edge)], right, vec![ink("─╮", edge)]].concat();
    let mut out = vec![row(top)];
    let lines = body.into_iter().map(|r| r.segs).chain(std::iter::repeat(vec![]));
    for segs in lines.take(rows.saturating_sub(2)) {
        out.push(row([vec![ink("│ ", edge)], fit(segs, cols - 4, None), vec![ink(" │", edge)]].concat()));
    }
    out.push(row(vec![ink(format!("╰{}╯", "─".repeat(cols - 2)), edge)]));
    match f.action {
        Some(action) => out.into_iter().map(|r| r.action(action)).collect(),
        None => out,
    }
}

/// Of the same height, side by side.
fn beside(blocks: Vec<Vec<Row>>) -> Vec<Row> {
    let mut blocks = blocks.into_iter();
    let mut out = blocks.next().unwrap_or_default();
    for block in blocks {
        for (left, right) in out.iter_mut().zip(block) {
            // Each one keeps its own action.
            let own = |r: Row| match r.action.clone() {
                Some(a) => {
                    r.segs.into_iter().map(|s| if s.action.is_some() { s } else { s.action(a.clone()) }).collect()
                }
                None => r.segs,
            };
            let before = own(std::mem::replace(left, blank()));
            *left = row([before, vec![seg(" ")], own(right)].concat());
        }
    }
    out
}

fn centred(lines: [Seg; 2], cols: usize, rows: usize) -> Vec<Row> {
    let mut out = vec![blank(); rows.saturating_sub(lines.len()) / 2];
    out.extend(lines.map(|l| row(vec![spaces(cols.saturating_sub(width(&l.text)) / 2), l])));
    out
}

struct Tile {
    label: &'static str,
    value: String,
    note: String,
    /// The note is good news, bad news, or neither.
    good: Option<bool>,
}

fn tiles(s: &Summary) -> [Tile; 3] {
    let none = || "–".to_string();
    let (first, last) = (s.weeks.first(), s.weeks.last());
    let trend = first.zip(last).filter(|(a, b)| a.start != b.start);
    let points = trend.map_or(0.0, |(a, b)| ((b.accuracy - a.accuracy) * 100.0).round());
    let costs = trend.and_then(|(a, b)| Some((a.cost_per_right?, b.cost_per_right?, a.start)));
    let costs = costs.filter(|(before, now, _)| before != now);
    let not_yet = "ainda sem medição";
    [
        Tile {
            label: "ACERTO NO TESTE FIXO",
            value: last.map_or_else(none, |w| pct(w.accuracy)),
            note: match trend {
                _ if last.is_none() => not_yet.into(),
                None => "primeira semana medida".into(),
                Some((a, _)) if points == 0.0 => format!("igual a {}", day(a.start)),
                Some((a, _)) => {
                    let arrow = if points > 0.0 { "▲" } else { "▼" };
                    format!("{arrow} {} pontos desde {}", points.abs(), day(a.start))
                }
            },
            good: (points != 0.0).then_some(points > 0.0),
        },
        Tile {
            label: "CUSTO POR TAREFA CERTA",
            value: last.and_then(|w| w.cost_per_right).map_or_else(none, usd),
            note: match costs {
                Some((before, now, since)) => {
                    let arrow = if now < before { "▼" } else { "▲" };
                    format!("{arrow} era {} em {}", usd(before), day(since))
                }
                None if last.is_some() => "a preço de API".into(),
                None => not_yet.into(),
            },
            good: costs.map(|(before, now, _)| now < before),
        },
        Tile {
            label: "ERROS REPETIDOS",
            value: s.repeated.as_ref().map_or_else(none, |r| r.len().to_string()),
            note: match &s.repeated {
                None => "precisa de duas semanas".into(),
                Some(tasks) if tasks.is_empty() => "nenhuma falha se repetiu".into(),
                Some(tasks) => tasks.join(", "),
            },
            good: s.repeated.as_ref().map(Vec::is_empty),
        },
    ]
}

fn curve(o: &Learning, cols: usize, rows: usize, t: &Theme) -> Vec<Row> {
    let weeks = o.weeks();
    if weeks.is_empty() {
        let lines = [ink("Nenhuma medição ainda.", t.dim), ink("r mede agora", t.accent).bold()];
        return centred(lines, cols, rows);
    }
    const LEFT: f64 = 6.0;
    let (w, bottom, last) = (cols as f64, rows as f64 - 2.0, weeks.len() - 1);
    let worst = weeks.iter().map(|w| w.low).fold(1.0, f64::min);
    let floor = ((worst * 5.0).floor() / 5.0).min(0.4);
    let col = |i: usize| match last {
        0 => ((LEFT + w) / 2.0).round(),
        _ => (LEFT + 3.0 + i as f64 * (w - LEFT - 11.0) / last as f64).round(),
    };
    let line = |v: f64| (bottom - 1.0 - (v - floor) / (1.0 - floor) * (bottom - 3.0)).round();
    let (x, y) = (|i| col(i) * 2.0 + 1.0, |v| line(v) * 4.0 + 2.0);

    let mut c = Canvas::new(cols, rows);
    let edge = c.size().0 - 1.0;
    for step in 0.. {
        let v = floor + 0.2 * f64::from(step);
        if v > 1.001 {
            break;
        }
        c.line((LEFT * 2.0, y(v)), (edge, y(v)), t.line, 0, 2);
        c.text(0, line(v) as i64, ink(format!("{:>4}", pct(v)), t.dim));
    }
    // What may be only chance, as a light band behind the line.
    let tint = mix(t.bg, t.accent, 0.16);
    for (i, pair) in weeks.windows(2).enumerate() {
        let (from, to) = (col(i), col(i + 1));
        for k in from as i64..=to as i64 {
            let f = (k as f64 - from) / (to - from).max(1.0);
            let at = |a: f64, b: f64| line(a * (1.0 - f) + b * f) as i64;
            for r in at(pair[0].high, pair[1].high)..=at(pair[0].low, pair[1].low) {
                c.background(k, r, tint);
            }
        }
    }
    for (i, week) in weeks.iter().enumerate() {
        let Some(event) = week.events.first() else { continue };
        for r in 1..bottom as i64 {
            c.text(col(i) as i64, r, ink("┊", t.dim));
        }
        let more = if week.events.len() > 1 { format!(" +{}", week.events.len() - 1) } else { String::new() };
        let text = cut(event, 24) + &more;
        // The first has the axis at its left.
        let at = if i == 0 { col(i) as i64 + 2 } else { (col(i) as i64 - width(&text) as i64 - 1).max(0) };
        c.text(at, (i % 2) as i64, ink(text, t.yellow));
    }
    for (i, pair) in weeks.windows(2).enumerate() {
        for thick in [0.0, 1.0] {
            let (from, to) = ((x(i), y(pair[0].accuracy) + thick), (x(i + 1), y(pair[1].accuracy) + thick));
            c.line(from, to, t.accent, 2, 1);
        }
    }
    for (i, week) in weeks.iter().enumerate() {
        let (on, at, r) = (i == o.week, col(i) as i64, line(week.accuracy) as i64);
        let action = format!("learnweek:{i}");
        let dot = ink(if on { "◉" } else { "●" }, if on { t.white } else { t.accent }).bold();
        c.text(at, r, dot.action(action.as_str()));
        let date = ink(day(week.start), if on { t.white } else { t.dim }).bold_if(on);
        c.text(at - 2, rows as i64 - 1, date.action(action.as_str()));
        if on || i == 0 || i == last {
            let beside = if last == 0 {
                0
            } else if r <= 2 {
                1
            } else {
                -1
            };
            c.text(at + 2, r + beside, ink(pct(week.accuracy), t.white).bold());
        }
    }
    c.into_rows()
}

fn table(o: &Learning, cols: usize, rows: usize, t: &Theme) -> Vec<Row> {
    let (s, models) = (&o.summary, o.models());
    if models.is_empty() {
        let lines = [ink("Nenhum modelo medido ainda.", t.dim), ink("r mede o Sonnet", t.accent).bold()];
        return centred(lines, cols, rows);
    }
    let name = (cols * 24 / 100).min(22);
    let cell = ((cols - name) / KINDS.len()).saturating_sub(1).max(4);
    let mid = |text: &str| {
        let text = cut(text, cell);
        let left = (cell - width(&text)) / 2;
        format!("{}{text}{}", " ".repeat(left), " ".repeat(cell - left - width(&text)))
    };
    let mut head = vec![spaces(name)];
    head.extend(KINDS.map(|k| ink(format!("{} ", mid(label(k))), t.text)));
    let mut out = vec![row(head)];
    // Two rows to a model, and a blank one when all of them fit that way.
    let each = if models.len() * 3 < rows { 3 } else { 2 };
    let room = (rows.saturating_sub(1) / each).max(1);
    let start = (o.model + 1).saturating_sub(room).min(models.len().saturating_sub(room));
    for (i, m) in models.iter().enumerate().skip(start).take(room) {
        let scores = &s.scores[*m];
        let line = |first: Seg, text: &dyn Fn(Kind) -> String| {
            let mut segs = fit(vec![first], name, None);
            for (j, kind) in KINDS.into_iter().enumerate() {
                let rate = scores.get(&kind).map(|c| c.rate);
                let here = o.panel == Panel::Models && (i, j) == (o.model, o.kind);
                let bg = if here { t.white } else { rate.map_or(t.panel, |r| mix(t.selected, t.accent, r)) };
                let fg = if here || rate.is_some_and(|r| r > 0.75) { t.bg } else { t.white };
                segs.push(ink(mid(&text(kind)), fg).bg(bg).bold().action(format!("learncell:{i}:{j}")));
                segs.push(seg(" "));
            }
            row(segs)
        };
        let n: usize = scores.values().map(|c| c.n).sum();
        let cost = scores.values().map(|c| c.cost * c.n as f64).sum::<f64>() / n.max(1) as f64;
        let (shown, about) = match m.strip_prefix("ollama:") {
            Some(local) => (local, "local, grátis".to_string()),
            None => (m.as_str(), format!("{} por tarefa", usd(cost))),
        };
        let score = |kind| scores.get(&kind).map_or("–".into(), |c| pct(c.rate));
        let advised = |kind| match s.best.get(&kind) == Some(m) {
            true if cell >= 13 => "◆ recomendado".into(),
            true => "◆".into(),
            false => String::new(),
        };
        out.push(line(ink(cut(shown, name - 1), t.white).bold(), &score));
        out.push(line(ink(cut(&about, name - 1), t.dim), &advised));
        if each == 3 {
            out.push(blank());
        }
    }
    out
}

fn map(o: &Learning, cols: usize, rows: usize, t: &Theme) -> Vec<Row> {
    let books = o.books();
    if books.is_empty() {
        let lines = [ink("Nenhum livro indexado.", t.dim), ink("veja \"Books\" no README", t.accent).bold()];
        return centred(lines, cols, rows);
    }
    struct Spot {
        centre: (f64, f64),
        bottom: i64,
        dots: Vec<(f64, f64)>,
    }
    let mut c = Canvas::new(cols, rows - 1);
    let (w, h) = c.size();
    let few = o.summary.books.len() <= FEW.len();
    let places: &[(f64, f64)] = if few { &FEW } else { &MANY };
    let size = if few { (w * 0.23).min(h * 0.2) } else { (w * 0.15).min(h * 0.15) };
    let spot = |(b, place): (&BookScore, &(f64, f64))| {
        let (cx, cy, n) = (place.0 * w, place.1 * h, b.levels.len());
        let radius = (size * (n as f64 / 84.0).sqrt()).max(9.0);
        let dot = |k: usize| {
            let r = 7.0 + (radius - 7.0) * ((k as f64 + 0.5) / n as f64).sqrt();
            // The golden angle spreads them evenly, and a book always looks the same.
            let angle = k as f64 * 2.39996;
            (cx + r * angle.cos(), cy + r * angle.sin())
        };
        let below = if n > 4 { radius } else { 4.0 };
        Spot { centre: (cx, cy), bottom: ((cy + below) / 4.0) as i64 + 1, dots: (0..n).map(dot).collect() }
    };
    let spots: Vec<Spot> = books.iter().zip(places).map(spot).collect();
    let at = |(book, dot): (usize, usize)| spots.get(book)?.dots.get(dot).copied();
    for [a, b] in &o.summary.links {
        if let Some((from, to)) = at(*a).zip(at(*b)) {
            c.line(from, to, mix(t.bg, t.dim, 0.45), 0, 2);
        }
    }
    let grey = mix(t.bg, t.dim, 0.85);
    let cell = |(x, y): (f64, f64)| ((x / 2.0).floor() as i64, (y / 4.0).floor() as i64);
    for (i, (b, spot)) in books.iter().zip(&spots).enumerate() {
        for (k, (l, dot)) in b.levels.iter().zip(&spot.dots).enumerate() {
            let action = format!("learndot:{i}:{k}").into();
            if *l == Level::None {
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    c.dot(dot.0 + dx, dot.1 + dy, grey, 1, Some(&action));
                }
            } else {
                let (col, r) = cell(*dot);
                c.text(col, r, ink("●", level(*l, t).2).action(action));
            }
        }
    }
    for (i, (b, spot)) in books.iter().zip(&spots).enumerate() {
        let (icon, none, color) = level(Level::of(b.rate), t);
        let here = o.panel == Panel::Map && i == o.book;
        let action = format!("learnbook:{i}");
        let (col, r) = cell(spot.centre);
        c.text(col - 1, r, ink(format!(" {icon} "), t.bg).bg(color).bold().action(action.as_str()));
        let title = cut(short(&b.book.title), cols * if few { 34 } else { 20 } / 100);
        let text = format!(" {title} · {} ", b.rate.map_or(none.into(), pct));
        let (fg, bg) = if here { (t.bg, t.accent) } else { (t.white, t.selected) };
        let left = (spot.centre.0 / 2.0 - width(&text) as f64 / 2.0).round().max(0.0) as i64;
        let left = left.min(cols.saturating_sub(width(&text)) as i64);
        c.text(left, spot.bottom.min(rows as i64 - 2), ink(text, fg).bg(bg).bold_if(here).action(action));
    }
    if let Some((col, r)) = at((o.book, o.dot)).filter(|_| o.panel == Panel::Map).map(cell) {
        c.text(col, r, ink("◉", t.white).bold());
    }
    let mut out = c.into_rows();
    out.push(row([Level::Good, Level::Mid, Level::Bad, Level::None]
        .into_iter()
        .flat_map(|l| {
            let (icon, text, color) = level(l, t);
            [ink(format!("{icon} "), color).bold(), ink(format!("{text}   "), t.dim)]
        })
        .collect()));
    out
}

pub fn rows(o: &Learning, look: &Look) -> Vec<Row> {
    let (t, w, h, s) = (look.t, look.cols, look.height, &o.summary);
    let all = w >= 120 && h >= 34;
    let of = s.model.as_ref().map(|m| format!("{m} · {} tarefas fixas", s.tasks)).unwrap_or_default();
    let panel = |p: Panel, cols: usize, rows: usize| {
        type Draw = fn(&Learning, usize, usize, &Theme) -> Vec<Row>;
        let (title, right, action, draw): (_, _, _, Draw) = match p {
            Panel::Curve => ("CURVA DE APRENDIZADO", of.as_str(), "learnpanel:0", curve),
            Panel::Models => ("QUEM RESOLVE O QUÊ", "% de acerto", "learnpanel:1", table),
            Panel::Map if w >= 170 || !all => {
                ("MAPA DE CONHECIMENTO", "a busca acha a página certa?", "learnpanel:2", map)
            }
            Panel::Map => ("MAPA DE CONHECIMENTO", "", "learnpanel:2", map),
        };
        let frame = Frame { title, right, focused: o.panel == p, action: Some(action) };
        framed(&frame, draw(o, cols - 4, rows - 2, t), cols, rows, t)
    };
    const FOOT: usize = 3;
    let mut out = vec![];
    if all {
        let third = (w - 2) / 3;
        let boxes = tiles(s).into_iter().enumerate().map(|(i, x)| {
            let tone = x.good.map_or(t.dim, |good| if good { t.green } else { t.red });
            let body = row(vec![ink(x.value, t.white).bold(), ink(format!("   {}", x.note), tone)]);
            let frame = Frame { title: x.label, right: "", focused: false, action: None };
            framed(&frame, vec![body], if i == 2 { w - 2 - third * 2 } else { third }, 3, t)
        });
        out.extend(beside(boxes.collect()));
        let body = h - out.len() - FOOT;
        let left = w * 54 / 100;
        let low = (body * 45 / 100).min(3 + s.models.len().clamp(3, 4) * 3);
        let mut first = panel(Panel::Curve, left, body - low);
        first.extend(panel(Panel::Models, left, low));
        out.extend(beside(vec![first, panel(Panel::Map, w - left - 1, body)]));
    } else {
        let short = tiles(s).into_iter().enumerate().flat_map(|(i, x)| {
            let name = format!("{}{} ", if i > 0 { "  ·  " } else { "" }, x.label.to_lowercase());
            [ink(name, t.dim), ink(x.value, t.white).bold()]
        });
        out.push(row(short.collect()));
        let names = ["curva de aprendizado", "quem resolve o quê", "mapa de conhecimento"];
        let tabs = PANELS.into_iter().zip(names).enumerate().flat_map(|(i, (p, name))| {
            let (fg, bg) = if o.panel == p { (t.bg, t.accent) } else { (t.dim, t.selected) };
            [ink(format!(" {} {name} ", i + 1), fg).bg(bg).action(format!("learnpanel:{i}")), seg(" ")]
        });
        out.push(row(tabs.collect()));
        out.extend(panel(o.panel, w, h.saturating_sub(2 + FOOT).max(6)));
    }

    out.push(row(vec![ink("▸ ", t.accent), ink(detail(o), t.white)]));
    out.push(row(match look.measuring {
        Some(now) => vec![ink(format!("{} medindo: ", look.spinner), t.yellow).bold(), ink(now, t.text)],
        None if o.confirm => {
            let what = "50 chamadas curtas no Sonnet, alguns minutos, usa seu plano do Claude · r confirma · qualquer outra tecla cancela";
            vec![ink("medir agora? ", t.yellow).bold(), ink(what, t.text)]
        }
        None => vec![ink("próximo passo: ", t.accent).bold(), ink(next_step(s), t.text)],
    }));
    let arrows = match o.panel {
        Panel::Map => "↑↓ livro · ←→ trecho · n próximo erro · ⏎ abre",
        Panel::Models => "↑↓ modelo · ←→ tarefa",
        Panel::Curve if s.models.len() > 1 => "←→ semana · m modelo",
        Panel::Curve => "←→ semana",
    };
    let button = match look.measuring {
        Some(_) => ink(" medindo… ", t.dim).bg(t.selected),
        None => ink(" r medir agora ", t.bg).bg(t.accent),
    };
    let help = ink(format!("  tab painel · {arrows} · esc volta ao chat"), t.dim);
    out.push(row(vec![button.bold().action("learnbench"), help]));
    out.into_iter().map(|r| Row { segs: truncate(r.segs, w), ..r }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::tests::sample;
    use crate::text::plain;
    use crate::theme::THEMES;

    #[test]
    fn each_panel_is_drawn_whole_with_and_without_data() {
        let t = &THEMES[0];
        for data in [sample(), Data::default()] {
            let mut o = Learning::new(data, None);
            for (p, draw) in PANELS.into_iter().zip([curve, table, map]) {
                o.panel = p;
                for (cols, rows) in [(60, 12), (110, 30)] {
                    let frame = Frame { title: "x", right: "", focused: true, action: None };
                    let drawn = framed(&frame, draw(&o, cols - 4, rows - 2, t), cols, rows, t);
                    assert!(drawn.len() == rows && drawn.iter().all(|r| width_of(&r.segs) == cols));
                }
                assert!(!detail(&o).is_empty() && !next_step(&o.summary).is_empty());
            }
        }
        let o = Learning::new(sample(), None);
        let text = plain(&curve(&o, 80, 14, t)).join("\n");
        assert!(["◉", "●", "50%", "new prompt", "14/12"].iter().all(|x| text.contains(x)), "{text}");
        assert!(plain(&table(&o, 100, 14, t)).join("\n").contains("◆ recomendado"));
    }

    #[test]
    fn the_keys_move_inside_each_panel() {
        let mut o = Learning::new(sample(), None);
        assert_eq!((o.week, o.book), (1, 0));
        o.step(1, 0);
        o.step(-1, 0);
        assert_eq!(o.week, 0);
        o.next_model();
        assert_eq!((o.summary.model.as_deref(), o.week), (Some("ollama:x"), 0));
        o.turn(false);
        assert_eq!(o.panel, Panel::Map);
        o.next_miss();
        assert_eq!(o.place(), Some(("one".into(), 7)));
        o.next_miss();
        assert_eq!(o.dot, 1);
        o.step(0, 1);
        assert_eq!(o.place(), Some(("two".into(), 1)));
    }
}
