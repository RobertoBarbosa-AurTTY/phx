//! The graph and what can be asked of it. Every relation comes from an import, a path or a call that is
//! written in the code, with its line.
use crate::lang::Lang;
use crate::parse::Symbol;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Module,
    Component,
    Test,
}

#[derive(Clone, Debug, Serialize)]
pub struct File {
    /// From the folder of the project, always with `/`. It is what names the file.
    pub path: String,
    /// The folder of its `package.json`, `tsconfig.json`, `Cargo.toml`, `go.mod` or `pyproject.toml`; empty for that of the project.
    pub package: String,
    pub role: Role,
    pub lines: u32,
    pub symbols: Vec<Symbol>,
    pub problem: Option<String>,
    /// In ms since the epoch.
    pub changed: u64,
}

/// `from` imports `to`, or names what is in it; both are places in `files`.
#[derive(Clone, Debug, Serialize)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub line: u32,
    pub type_only: bool,
    pub names: Vec<String>,
}

/// In the file `from`, the symbol `by` calls `name`, which is declared in the file `to`.
#[derive(Clone, Debug, Serialize)]
pub struct Call {
    pub from: usize,
    /// Empty when it is outside of every symbol.
    pub by: String,
    pub to: usize,
    pub name: String,
    pub line: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Unresolved {
    pub file: usize,
    pub import: String,
    pub line: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Cycle {
    /// All that reach each other.
    pub files: Vec<usize>,
    /// One way around, without the return to the first.
    pub path: Vec<usize>,
    /// It is there when the program runs, not only in the types.
    pub runtime: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reached {
    pub file: usize,
    pub steps: u32,
    /// The file it imports on the way to the changed one, and the line where it does.
    pub via: usize,
    pub line: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Index {
    #[serde(skip)]
    pub root: PathBuf,
    pub files: Vec<File>,
    pub edges: Vec<Edge>,
    /// Those that the names tell. One through a value (`x.go()`) needs its type, and is not here.
    pub calls: Vec<Call>,
    pub cycles: Vec<Cycle>,
    pub unresolved: Vec<Unresolved>,
    /// How many were read this time; the others had not changed.
    pub parsed: usize,
    /// When, in ms since the epoch.
    pub at: i64,
}

impl Index {
    /// By its path, or by the end of it when only one ends so.
    pub fn find(&self, name: &str) -> Result<usize, String> {
        let name = name.trim().trim_start_matches("./").replace('\\', "/");
        if let Some(i) = self.files.iter().position(|f| f.path == name) {
            return Ok(i);
        }
        let end = format!("/{name}");
        let found: Vec<usize> = (0..self.files.len()).filter(|i| self.files[*i].path.ends_with(&end)).collect();
        match found[..] {
            [one] => Ok(one),
            [] => Err(format!(
                "{name} is not in the graph (TypeScript, JavaScript, Python, Rust and Go files of this project)"
            )),
            _ => {
                let some: Vec<_> = found.iter().take(10).map(|i| self.files[*i].path.as_str()).collect();
                Err(format!("{} files end in {name}: {}", found.len(), some.join(", ")))
            }
        }
    }

    pub fn uses(&self, file: usize) -> impl Iterator<Item = &Edge> {
        self.edges.iter().filter(move |e| e.from == file)
    }

    pub fn used_by(&self, file: usize) -> impl Iterator<Item = &Edge> {
        self.edges.iter().filter(move |e| e.to == file)
    }

    /// The calls that end in a symbol, or in a method of it, and how many calls away each is; the nearest first.
    pub fn callers(&self, file: usize, symbol: &str) -> Vec<(&Call, u32)> {
        let mut to: HashMap<(usize, &str), Vec<&Call>> = HashMap::new();
        self.calls.iter().for_each(|c| to.entry((c.to, &c.name)).or_default().push(c));
        let own = format!("{symbol}.");
        let first = self.files[file].symbols.iter().map(|s| s.name.as_str());
        let mut queue: VecDeque<_> =
            first.filter(|n| *n == symbol || n.starts_with(&own)).map(|n| ((file, n), 1)).collect();
        let mut seen: HashSet<(usize, &str)> = queue.iter().map(|(at, _)| *at).collect();
        let mut found = vec![];
        while let Some((at, steps)) = queue.pop_front() {
            for call in to.get(&at).into_iter().flatten() {
                found.push((*call, steps));
                if !call.by.is_empty() && seen.insert((call.from, &call.by)) {
                    queue.push_back(((call.from, &call.by), steps + 1));
                }
            }
        }
        found
    }

    /// What may be affected when `file` changes, the nearest first. With `symbol`, it starts at the files that take that name
    /// from it, or all of it. A method does not need its type to be named, so it starts at all of them.
    pub fn impact(&self, file: usize, symbol: Option<&str>) -> Vec<Reached> {
        let symbol = symbol.filter(|s| !s.contains('.'));
        let users = self.neighbours(self.edges.iter().map(|e| (e.to, e)));
        let mut seen = HashSet::from([file]);
        let mut queue = VecDeque::from([(file, 0)]);
        let mut reached = vec![];
        while let Some((at, steps)) = queue.pop_front() {
            for e in &users[at] {
                let takes = |s: &str| e.names.iter().any(|n| n == s || n == "*");
                if steps == 0 && symbol.is_some_and(|s| !takes(s)) || !seen.insert(e.from) {
                    continue;
                }
                reached.push(Reached { file: e.from, steps: steps + 1, via: at, line: e.line });
                queue.push_back((e.from, steps + 1));
            }
        }
        reached
    }

    /// The shortest way by which `from` depends on `to`, both included.
    pub fn path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        self.way(from, to, |_| true)
    }

    fn way(&self, from: usize, to: usize, along: impl Fn(&Edge) -> bool) -> Option<Vec<usize>> {
        let uses = self.neighbours(self.edges.iter().filter(|e| along(e)).map(|e| (e.from, e)));
        let mut came: Vec<Option<usize>> = vec![None; self.files.len()];
        let mut queue = VecDeque::from([from]);
        while let Some(at) = queue.pop_front() {
            for e in &uses[at] {
                if came[e.to].is_some() {
                    continue;
                }
                came[e.to] = Some(at);
                if e.to == to {
                    let mut path = vec![to];
                    let mut at = at;
                    while at != from {
                        path.push(at);
                        at = came[at]?;
                    }
                    path.push(from);
                    path.reverse();
                    return Some(path);
                }
                queue.push_back(e.to);
            }
        }
        None
    }

    fn neighbours<'a>(&self, edges: impl Iterator<Item = (usize, &'a Edge)>) -> Vec<Vec<&'a Edge>> {
        let mut all = vec![vec![]; self.files.len()];
        edges.for_each(|(at, e)| all[at].push(e));
        all
    }

    pub(crate) fn find_cycles(&self) -> Vec<Cycle> {
        // In Rust and Go the files of a package may need each other without harm.
        let ordered: Vec<bool> =
            self.files.iter().map(|f| Lang::of(&f.path).is_some_and(Lang::loads_in_order)).collect();
        let running: Vec<Vec<usize>> = self.groups(|e| ordered[e.from] && !e.type_only);
        let mut cycles: Vec<Cycle> = self
            .groups(|e| ordered[e.from])
            .into_iter()
            .map(|files| {
                let inner = running.iter().find(|g| files.contains(&g[0]));
                let inside: HashSet<usize> = inner.unwrap_or(&files).iter().copied().collect();
                let first = inner.unwrap_or(&files)[0];
                let along =
                    |e: &Edge| inside.contains(&e.from) && inside.contains(&e.to) && (inner.is_none() || !e.type_only);
                let mut path = self.way(first, first, along).unwrap_or_else(|| files.clone());
                if path.len() > 1 && path.first() == path.last() {
                    path.pop();
                }
                Cycle { files, path, runtime: inner.is_some() }
            })
            .collect();
        cycles.sort_by_key(|c| (!c.runtime, c.files.clone()));
        cycles
    }

    /// The files that all reach each other (Tarjan), without recursion: a project may be deep.
    fn groups(&self, along: impl Fn(&Edge) -> bool) -> Vec<Vec<usize>> {
        let uses = self.neighbours(self.edges.iter().filter(|e| along(e)).map(|e| (e.from, e)));
        let count = self.files.len();
        let (mut order, mut low, mut on) = (vec![usize::MAX; count], vec![0; count], vec![false; count]);
        let (mut next, mut stack, mut groups) = (0, vec![], vec![]);
        for start in 0..count {
            if order[start] != usize::MAX {
                continue;
            }
            let mut calls = vec![(start, 0)];
            while let Some((at, i)) = calls.pop() {
                if i == 0 {
                    (order[at], low[at], on[at]) = (next, next, true);
                    next += 1;
                    stack.push(at);
                } else {
                    // Back from the one before.
                    low[at] = low[at].min(low[uses[at][i - 1].to]);
                }
                let mut i = i;
                let mut down = None;
                while let Some(e) = uses[at].get(i) {
                    i += 1;
                    if order[e.to] == usize::MAX {
                        down = Some(e.to);
                        break;
                    }
                    if on[e.to] {
                        low[at] = low[at].min(order[e.to]);
                    }
                }
                if let Some(to) = down {
                    calls.extend([(at, i), (to, 0)]);
                } else if low[at] == order[at] {
                    let mut group = vec![];
                    while let Some(file) = stack.pop() {
                        on[file] = false;
                        group.push(file);
                        if file == at {
                            break;
                        }
                    }
                    if group.len() > 1 {
                        group.sort_unstable();
                        groups.push(group);
                    }
                }
            }
        }
        groups
    }
}

#[cfg(test)]
mod tests {
    use crate::index::tests::Project;

    fn shop() -> Project {
        Project::new(&[
            ("pay.ts", "export const pay = 1; export const VAT = 2;"),
            ("cart.ts", "import { pay } from './pay';"),
            ("price.ts", "import { VAT } from './pay';"),
            ("all.ts", "import * as p from './pay';"),
            ("page.tsx", "\nimport './cart';"),
            ("page.test.ts", "import './page';"),
            ("alone.ts", ""),
        ])
    }

    #[test]
    fn what_a_change_reaches_and_by_where() {
        let index = shop().index();
        let of = |symbol: Option<&str>| -> Vec<String> {
            let name = |i: usize| index.files[i].path.as_str();
            let reached = index.impact(index.find("pay.ts").unwrap(), symbol);
            reached.iter().map(|r| format!("{} {} {}:{}", r.steps, name(r.file), name(r.via), r.line)).collect()
        };
        assert_eq!(
            of(None),
            [
                "1 all.ts pay.ts:1",
                "1 cart.ts pay.ts:1",
                "1 price.ts pay.ts:1",
                "2 page.tsx cart.ts:2",
                "3 page.test.ts page.tsx:1"
            ]
        );
        assert_eq!(of(Some("VAT")), ["1 all.ts pay.ts:1", "1 price.ts pay.ts:1"]);
        assert!(index.impact(index.find("alone.ts").unwrap(), None).is_empty());
    }

    #[test]
    fn the_way_between_two_files() {
        let index = shop().index();
        let at = |name: &str| index.find(name).unwrap();
        let names = |path: Vec<usize>| path.iter().map(|i| index.files[*i].path.clone()).collect::<Vec<_>>();
        assert_eq!(
            index.path(at("page.test.ts"), at("pay.ts")).map(names).unwrap(),
            ["page.test.ts", "page.tsx", "cart.ts", "pay.ts"]
        );
        assert_eq!(index.path(at("pay.ts"), at("page.tsx")), None);
    }

    #[test]
    fn cycles_that_run_and_cycles_of_types() {
        let index = Project::new(&[
            ("a.ts", "import './b';"),
            ("b.ts", "import './c';"),
            ("c.ts", "import './a'; import './d';"),
            ("d.ts", ""),
            ("x.ts", "import type { Y } from './y';"),
            ("y.ts", "import './x'; export type Y = 1;"),
            ("z.ts", "import './x';"),
        ])
        .index();
        let seen: Vec<_> = index.cycles.iter().map(|c| (c.path.clone(), c.runtime)).collect();
        assert_eq!(seen, [(vec![0, 1, 2], true), (vec![4, 5], false)]);
    }

    #[test]
    fn a_long_chain_does_not_overflow() {
        let files: Vec<(String, String)> =
            (0..3000).map(|i| (format!("f{i}.ts"), format!("import './f{}';", (i + 1) % 3000))).collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let index = Project::new(&files).index();
        assert_eq!((index.cycles.len(), index.cycles[0].path.len()), (1, 3000));
    }

    #[test]
    fn a_file_by_the_end_of_its_path() {
        let index = Project::new(&[("a/x.ts", ""), ("b/x.ts", ""), ("b/y.ts", "")]).index();
        assert_eq!(index.find("y.ts"), index.find("./b/y.ts"));
        assert!(index.find("x.ts").unwrap_err().contains("a/x.ts, b/x.ts"));
        assert!(index.find("z.ts").is_err());
    }
}
