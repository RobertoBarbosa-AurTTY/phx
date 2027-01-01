//! What an agent gets: only what was asked, with the file and the line that prove it, and never the whole graph.
use crate::graph::{Call, Edge, Index, Role};
use serde_json::{Value, json};

/// The most of a list that goes in an answer; how many there are is always said.
const MOST: usize = 40;

fn list<T: Into<Value>>(all: impl Iterator<Item = T>) -> Value {
    let mut all: Vec<Value> = all.map(Into::into).collect();
    if all.len() > MOST {
        let more = all.len() - MOST;
        all.truncate(MOST);
        all.push(format!("… {more} more").into());
    }
    all.into()
}

impl Index {
    fn name(&self, file: usize) -> &str {
        &self.files[file].path
    }

    /// Where one file imports the other.
    fn place(&self, e: &Edge) -> String {
        format!("{}:{}{}", self.name(e.from), e.line, if e.type_only { " (types only)" } else { "" })
    }
}

impl Index {
    /// Where a call is written, and in which symbol.
    fn call(&self, c: &Call) -> String {
        format!("{}:{} {}", self.name(c.from), c.line, if c.by.is_empty() { "(outside of any symbol)" } else { &c.by })
    }

    /// The symbol of a file as it is kept: `Cart::total` and `total` are `Cart.total`, when no other method has the name.
    fn symbol(&self, file: usize, name: &str) -> String {
        let name = name.replace("::", ".");
        let all = || self.files[file].symbols.iter().map(|s| &s.name);
        let end = format!(".{name}");
        let mut methods = all().filter(|s| s.ends_with(&end));
        match (all().any(|s| *s == name), methods.next(), methods.next()) {
            (false, Some(one), None) => one.clone(),
            _ => name,
        }
    }
}

/// What a list of callers does not have.
const CALLS: &str = "calls through a value (x.name()) need its type and are not listed: an empty list does not mean that nobody calls it";

/// What may break when a file changes, or one symbol of it.
pub fn impact(index: &Index, file: &str, symbol: Option<&str>) -> Result<Value, String> {
    let at = index.find(file)?;
    let symbol = symbol.map(|s| index.symbol(at, s));
    let symbol = symbol.as_deref();
    if let Some(symbol) = symbol
        && !index.files[at].symbols.iter().any(|s| s.name == symbol)
        && !index.used_by(at).any(|e| e.names.iter().any(|n| n == symbol))
    {
        return Err(format!("{} does not declare {symbol}", index.name(at)));
    }
    let reached = index.impact(at, symbol);
    let direct = || reached.iter().filter(|r| r.steps == 1);
    let edges = || direct().filter_map(|r| index.used_by(at).find(|e| e.from == r.file));
    let test = |i: usize| index.files[i].role == Role::Test;
    let mut answer = json!({
        "target": index.name(at),
        "direct": direct().count(),
        "transitive": reached.len() - direct().count(),
        "tests": list(reached.iter().filter(|r| test(r.file)).map(|r| index.name(r.file))),
    });
    match symbol {
        None => {
            answer["direct_dependents"] = list(edges().map(|e| index.place(e)));
            answer["callers"] = list(calls_from_others(index, at).map(|c| format!("{} -> {}", index.call(c), c.name)));
        }
        Some(symbol) => {
            let named = |e: &&Edge| e.names.iter().any(|n| n == symbol);
            answer["symbol"] = symbol.into();
            answer["direct_dependents"] = list(edges().filter(named).map(|e| index.place(e)));
            answer["may_use_it"] = list(edges().filter(|e| !named(e)).map(|e| index.place(e)));
            answer["note"] =
                "may_use_it imports the whole module (*): whether it uses this symbol was not checked".into();
            if symbol.contains('.') {
                answer["note"] = "may_use_it needs the file; whether it uses this method was not checked".into();
            }
            let callers = index.callers(at, symbol);
            let steps = |far: bool| callers.iter().filter(move |(_, steps)| (*steps > 1) == far);
            answer["callers"] = list(steps(false).map(|(c, _)| index.call(c)));
            answer["transitive_callers"] = list(steps(true).map(|(c, _)| format!("{} via {}", index.call(c), c.name)));
            answer["callers_note"] = CALLS.into();
        }
    }
    answer["transitive_dependents"] = list(
        reached
            .iter()
            .filter(|r| r.steps > 1)
            .map(|r| format!("{}:{} via {}", index.name(r.file), r.line, index.name(r.via))),
    );
    if index.used_by(at).next().is_none() {
        answer["note"] = "no file imports it, but it may still run: started by its path, by a scheduler, as a route or as the entry of the program. That was not checked: do not take it as unused".into();
    }
    Ok(answer)
}

fn calls_from_others(index: &Index, file: usize) -> impl Iterator<Item = &Call> {
    index.calls.iter().filter(move |c| c.to == file && c.from != file)
}

/// One file: what it declares, uses and is used by.
pub fn file(index: &Index, file: &str) -> Result<Value, String> {
    let at = index.find(file)?;
    let file = &index.files[at];
    let names = |e: &Edge| if e.names.is_empty() { String::new() } else { format!(" {{{}}}", e.names.join(", ")) };
    let symbols = file.symbols.iter().map(|s| {
        let kind = json!(s.kind);
        let exported = if s.exported { "export " } else { "" };
        format!("{}: {exported}{} {}", s.line, kind.as_str().unwrap_or_default(), s.name)
    });
    Ok(json!({
        "file": file.path,
        "lines": file.lines,
        "problem": file.problem,
        "symbols": list(symbols),
        "uses": list(index.uses(at).map(|e| format!("{}{} (line {})", index.name(e.to), names(e), e.line))),
        "used_by": list(index.used_by(at).map(|e| index.place(e))),
        "calls": list(index.calls.iter().filter(|c| c.from == at && c.to != at).map(|c| {
            let by = if c.by.is_empty() { "(outside of any symbol)" } else { &c.by };
            format!("{}: {by} -> {} {}", c.line, index.name(c.to), c.name)
        })),
        "called_by": list(calls_from_others(index, at).map(|c| format!("{} -> {}", index.call(c), c.name))),
        "in_cycle": index.cycles.iter().any(|c| c.files.contains(&at)),
    }))
}

/// Files and symbols whose name has `text`; the exact ones first.
pub fn find(index: &Index, text: &str) -> Value {
    let wanted = text.to_lowercase();
    let mut symbols: Vec<_> = index
        .files
        .iter()
        .flat_map(|f| f.symbols.iter().map(move |s| (f, s)))
        .filter(|(_, s)| s.name.to_lowercase().contains(&wanted))
        .collect();
    symbols.sort_by_key(|(_, s)| (s.name.to_lowercase() != wanted, !s.exported, s.name.len()));
    let files = index.files.iter().filter(|f| f.path.to_lowercase().contains(&wanted)).map(|f| f.path.as_str());
    let symbols = symbols.into_iter().map(|(f, s)| {
        let kind = json!(s.kind);
        format!("{} {} {}:{}", kind.as_str().unwrap_or_default(), s.name, f.path, s.line)
    });
    json!({"symbols": list(symbols), "files": list(files)})
}

/// How one file comes to depend on another.
pub fn path(index: &Index, from: &str, to: &str) -> Result<Value, String> {
    let (from, to) = (index.find(from)?, index.find(to)?);
    let Some(path) = index.path(from, to) else {
        return Ok(json!({"depends": false}));
    };
    let steps = path.windows(2).filter_map(|w| {
        let e = index.uses(w[0]).find(|e| e.to == w[1])?;
        Some(format!("{} -> {}", index.place(e), index.name(w[1])))
    });
    Ok(json!({"depends": true, "path": list(steps)}))
}

pub fn cycles(index: &Index) -> Value {
    let one = |c: &crate::graph::Cycle| {
        json!({
            "path": list(c.path.iter().chain(c.path.first()).map(|i| index.name(*i))),
            "files": c.files.len(),
            "at_run_time": c.runtime,
        })
    };
    json!({"count": index.cycles.len(), "cycles": list(index.cycles.iter().map(one))})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::tests::Project;

    #[test]
    fn proves_what_it_says_and_marks_what_it_guesses() {
        let index = Project::new(&[
            ("pay.ts", "export const pay = 1;\nexport const VAT = 2;"),
            ("cart.ts", "import { pay } from './pay';"),
            ("all.ts", "import * as p from './pay';"),
            ("cart.test.ts", "\nimport './cart';"),
        ])
        .index();
        let all = impact(&index, "pay.ts", None).unwrap();
        assert_eq!((&all["direct"], &all["transitive"]), (&json!(2), &json!(1)));
        assert_eq!(all["direct_dependents"], json!(["all.ts:1", "cart.ts:1"]));
        assert_eq!(all["transitive_dependents"], json!(["cart.test.ts:2 via cart.ts"]));
        assert_eq!(all["tests"], json!(["cart.test.ts"]));
        let one = impact(&index, "pay.ts", Some("pay")).unwrap();
        assert_eq!((&one["direct_dependents"], &one["may_use_it"]), (&json!(["cart.ts:1"]), &json!(["all.ts:1"])));
        assert!(impact(&index, "pay.ts", Some("nope")).is_err());
        assert_eq!(path(&index, "cart.test.ts", "pay.ts").unwrap()["path"][1], "cart.ts:1 -> pay.ts");
        assert_eq!(path(&index, "pay.ts", "cart.ts").unwrap()["depends"], false);
        assert_eq!(find(&index, "vat")["symbols"], json!(["variable VAT pay.ts:2"]));
        assert_eq!(file(&index, "cart.ts").unwrap()["uses"], json!(["pay.ts {pay} (line 1)"]));
    }

    #[test]
    fn says_who_calls_a_symbol_and_what_it_does_not_know() {
        let index = Project::new(&[
            (
                "pay.py",
                "class Till:\n    def add(self): pass\n    def go(self):\n        self.add()\ndef tax(): pass\n",
            ),
            ("cart.py", "from pay import Till, tax\ndef total():\n    tax()\n    Till()\n"),
            ("main.py", "import cart\ncart.total()\n"),
        ])
        .index();
        let tax = impact(&index, "pay.py", Some("tax")).unwrap();
        assert_eq!(tax["callers"], json!(["cart.py:3 total"]));
        assert_eq!(tax["transitive_callers"], json!(["main.py:2 (outside of any symbol) via total"]));
        assert!(tax["callers_note"].as_str().is_some_and(|n| n.contains("does not mean")));
        for name in ["add", "Till::add", "Till.add"] {
            let add = impact(&index, "pay.py", Some(name)).unwrap();
            assert_eq!((&add["symbol"], &add["callers"]), (&json!("Till.add"), &json!(["pay.py:4 Till.go"])));
            assert_eq!((&add["direct_dependents"], &add["may_use_it"]), (&json!([]), &json!(["cart.py:1"])));
        }
        let all = impact(&index, "pay.py", None).unwrap();
        assert_eq!(all["callers"], json!(["cart.py:3 total -> tax", "cart.py:4 total -> Till"]));
        let cart = file(&index, "cart.py").unwrap();
        assert_eq!(cart["calls"], json!(["3: total -> pay.py tax", "4: total -> pay.py Till"]));
        assert_eq!(cart["called_by"], json!(["main.py:2 (outside of any symbol) -> total"]));
    }

    #[test]
    fn nobody_importing_a_file_does_not_mean_nobody_runs_it() {
        let index = Project::new(&[("job.ts", "import './log';\nexport const run = 1;"), ("log.ts", "")]).index();
        for symbol in [None, Some("run")] {
            let alone = impact(&index, "job.ts", symbol).unwrap();
            assert_eq!(alone["direct"], 0);
            assert!(alone["note"].as_str().is_some_and(|n| n.contains("by its path")), "{alone}");
        }
        assert!(impact(&index, "log.ts", None).unwrap()["note"].is_null());
    }

    #[test]
    fn a_long_answer_is_cut_and_says_so() {
        let files: Vec<String> = (0..100).map(|i| format!("f{i}.ts")).collect();
        let mut all: Vec<(&str, &str)> = files.iter().map(|f| (f.as_str(), "import './base';")).collect();
        all.push(("base.ts", ""));
        let answer = impact(&Project::new(&all).index(), "base.ts", None).unwrap();
        assert_eq!(answer["direct"], 100);
        assert_eq!(answer["direct_dependents"].as_array().unwrap().last().unwrap(), "… 60 more");
    }
}
