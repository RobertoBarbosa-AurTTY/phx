//! Where the names of a file lead: the file of the project, and the symbol in it, that an import or a call means.
//!
//! It follows what is written: imports, modules and packages. What depends on the type of a value has no answer here.
use crate::index::{Entry, Goes};
use crate::lang::Lang;
use crate::parse::{Import, Kind};
use crate::sitter::first;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// Where an import goes: a file, and the name in it; no name is all of the file.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    File(usize, String),
    Outside,
    Nowhere,
}

struct File<'a> {
    path: &'a str,
    lang: Lang,
    /// Modules are not here: they are files.
    symbols: HashMap<&'a str, Kind>,
    imports: &'a [Import],
    /// The modules it says it has.
    modules: HashSet<&'a str>,
    default: Option<&'a str>,
}

pub struct Links<'a> {
    files: Vec<File<'a>>,
    at: HashMap<&'a str, usize>,
    /// The files in Go of each folder.
    packages: HashMap<&'a str, Vec<usize>>,
    /// The folder of each package in Rust, the deepest first.
    crates: Vec<Crate>,
    /// The path of each module in Go, and its folder; the longest first.
    modules: Vec<(String, String)>,
    /// The folders where the imports in Python may start, besides those above the file.
    python: Vec<String>,
    /// One for each import, in the same order.
    pub to: Vec<Vec<To>>,
}

#[derive(Default)]
struct Crate {
    folder: String,
    /// The names it is imported by.
    names: Vec<String>,
    lib: String,
    /// The files that say themselves where a program starts.
    starts: Vec<String>,
}

pub fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn under(folder: &str, rest: &str) -> String {
    [folder, rest].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("/")
}

fn is_under(folder: &str, path: &str) -> bool {
    folder.is_empty() || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

fn dotted(a: &str, b: &str) -> String {
    [a, b].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(".")
}

/// The first part of `a.b.c`, and the others.
fn split(name: &str) -> (&str, &str) {
    name.split_once('.').unwrap_or((name, ""))
}

fn cargo(folder: &str, text: &str) -> Option<Crate> {
    let all: toml::Table = text.parse().ok()?;
    let text = |v: Option<&toml::Value>| v.and_then(toml::Value::as_str).map(String::from);
    let lib = all.get("lib");
    let name = text(all.get("package")?.get("name"))?;
    let mut names = vec![name.replace('-', "_")];
    names.extend(text(lib.and_then(|l| l.get("name"))));
    let path = |of: &toml::Value| text(of.get("path")).map(|p| under(folder, p.trim_start_matches("./")));
    let programs = ["bin", "test", "example", "bench"].iter().filter_map(|k| all.get(*k)?.as_array()).flatten();
    Some(Crate {
        folder: folder.into(),
        names,
        starts: programs.filter_map(path).collect(),
        lib: lib.and_then(path).unwrap_or_else(|| under(folder, "src/lib.rs")),
    })
}

impl<'a> Links<'a> {
    /// `manifests`: the files that say where the packages are, from the folder of the project.
    pub fn new(root: &Path, entries: &'a BTreeMap<String, Entry>, manifests: &[&str]) -> Self {
        let files: Vec<File> = entries
            .iter()
            .map(|(path, entry)| File {
                path,
                lang: Lang::of(path).unwrap_or(Lang::Script),
                symbols: entry
                    .parsed
                    .symbols
                    .iter()
                    .filter(|s| s.kind != Kind::Module)
                    .map(|s| (s.name.as_str(), s.kind))
                    .collect(),
                imports: &entry.parsed.imports,
                modules: entry
                    .parsed
                    .symbols
                    .iter()
                    .filter(|s| s.kind == Kind::Module)
                    .map(|s| s.name.as_str())
                    .collect(),
                default: entry.parsed.default.as_deref(),
            })
            .collect();
        let mut packages: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, file) in files.iter().enumerate().filter(|(_, f)| f.lang == Lang::Go) {
            packages.entry(folder(file.path)).or_default().push(i);
        }
        let (mut crates, mut modules, mut python) = (vec![], vec![], vec![]);
        for path in manifests {
            let name = path.rsplit('/').next().unwrap_or(path);
            let read = || std::fs::read_to_string(root.join(path)).ok();
            match Lang::of_manifest(name) {
                Some(Lang::Rust) => crates.extend(read().and_then(|text| cargo(folder(path), &text))),
                Some(Lang::Go) => {
                    let module = read().and_then(|t| {
                        let name = t.lines().find_map(|l| l.trim().strip_prefix("module "))?;
                        Some(name.split("//").next()?.trim().trim_matches('"').to_string())
                    });
                    modules.extend(module.map(|m| (m, folder(path).to_string())));
                }
                Some(Lang::Python) => python.push(folder(path).to_string()),
                _ => {}
            }
        }
        crates.sort_by_key(|c: &Crate| std::cmp::Reverse(c.folder.len()));
        modules.sort_by_key(|(m, _): &(String, String)| std::cmp::Reverse(m.len()));
        python.dedup();
        let at = files.iter().enumerate().map(|(i, f)| (f.path, i)).collect();
        let mut links = Self { files, at, packages, crates, modules, python, to: vec![] };
        links.to = entries
            .values()
            .enumerate()
            .map(|(file, entry)| {
                let each = entry.parsed.imports.iter().enumerate();
                each.map(|(n, import)| match links.files[file].lang {
                    Lang::Script => links.script(entry.goes.get(n)),
                    Lang::Python => links.python(file, import),
                    Lang::Rust => {
                        let to = links.rust(file, &import.from);
                        to.map_or(To::Outside, |(to, name)| To::File(to, name))
                    }
                    Lang::Go => links.go(&import.from),
                })
                .collect()
            })
            .collect();
        links
    }

    fn file(&self, path: &str) -> Option<usize> {
        self.at.get(path).copied()
    }

    pub fn lang(&self, file: usize) -> Lang {
        self.files[file].lang
    }

    /// The files of the package in Go of this one.
    pub fn package(&self, file: usize) -> &[usize] {
        self.packages.get(folder(self.files[file].path)).map_or(&[], Vec::as_slice)
    }

    fn script(&self, goes: Option<&Goes>) -> To {
        match goes {
            // It may bring many names at once: `look` finds each.
            Some(Goes::File(path)) => self.file(path).map_or(To::Outside, |to| To::File(to, String::new())),
            Some(Goes::Nowhere) => To::Nowhere,
            _ => To::Outside,
        }
    }

    // ---- Python

    /// `a.b` from a folder: its file, or that of its package.
    fn python_module(&self, from: &str, module: &str) -> Option<usize> {
        let path = under(from, &module.replace('.', "/"));
        let file = if module.is_empty() { None } else { self.file(&format!("{path}.py")) };
        file.or_else(|| self.file(&under(&path, "__init__.py")))
    }

    fn python(&self, file: usize, import: &Import) -> To {
        let here = folder(self.files[file].path);
        let name = import.names.first().map(String::as_str).filter(|n| *n != "*");
        // `from a import b`: the file `a/b.py`, or else what `a` has with that name.
        let find = |from: &str, module: &str| {
            let inside = name.and_then(|n| self.python_module(from, &dotted(module, n)));
            let whole = inside.map(|to| To::File(to, String::new()));
            whole.or_else(|| Some(To::File(self.python_module(from, module)?, name.unwrap_or_default().into())))
        };
        let module = import.from.trim_start_matches('.');
        let dots = import.from.len() - module.len();
        if dots > 0 {
            let from = (1..dots).try_fold(here, |at, _| (!at.is_empty()).then(|| folder(at)));
            return from.and_then(|from| find(from, module)).unwrap_or(To::Nowhere);
        }
        let mut above = Some(here);
        let above = std::iter::from_fn(|| {
            let at = above?;
            above = (!at.is_empty()).then(|| folder(at));
            Some(at)
        });
        // Inside a package, a file does not see the ones by its side without a dot.
        let starts = above.filter(|dir| self.file(&under(dir, "__init__.py")).is_none());
        starts
            .chain(self.python.iter().map(String::as_str))
            .flat_map(|dir| [dir.to_string(), under(dir, "src")])
            .find_map(|dir| find(&dir, module))
            .unwrap_or(To::Outside)
    }

    // ---- Go

    fn go(&self, path: &str) -> To {
        let inside = |module: &str| path.strip_prefix(module).filter(|r| r.is_empty() || r.starts_with('/'));
        let Some((rest, dir)) = self.modules.iter().find_map(|(m, dir)| Some((inside(m)?, dir))) else {
            return To::Outside;
        };
        let Some(files) = self.packages.get(under(dir, rest.trim_start_matches('/')).as_str()) else {
            return To::Nowhere;
        };
        // Any of its files stands for the package: the others are found from it.
        let code = files.iter().find(|f| !Lang::Go.is_test(self.files[**f].path));
        code.or(files.first()).map_or(To::Nowhere, |f| To::File(*f, String::new()))
    }

    // ---- Rust

    fn crate_of(&self, file: usize) -> Option<&Crate> {
        self.crates.iter().find(|c| is_under(&c.folder, self.files[file].path))
    }

    /// Whether a crate starts at this file: a library, or a program.
    fn starts(&self, file: usize) -> bool {
        let path = self.files[file].path;
        let Some(c) = self.crate_of(file) else { return matches!(path.rsplit('/').next(), Some("lib.rs" | "main.rs")) };
        let inside = if c.folder.is_empty() { path } else { &path[c.folder.len() + 1..] };
        let alone = ["src/bin", "tests", "examples", "benches"].contains(&folder(inside));
        let program = inside.ends_with("/main.rs")
            && ["src/bin", "tests", "examples", "benches"].contains(&folder(folder(inside)));
        path == c.lib
            || c.starts.iter().any(|s| s == path)
            || matches!(inside, "src/main.rs" | "build.rs")
            || alone
            || program
    }

    /// `crate`: where the crate of the file starts.
    fn start_of(&self, file: usize) -> Option<usize> {
        // By the modules above, which also tells apart the program and the library of a folder.
        let mut at = file;
        for _ in 0..64 {
            if self.starts(at) {
                return Some(at);
            }
            at = self.above(at)?;
        }
        None
    }

    /// `super`: the module that has this one.
    fn above(&self, file: usize) -> Option<usize> {
        if self.starts(file) {
            return None;
        }
        let path = self.files[file].path;
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let (dir, name) =
            if name == "mod.rs" { (folder(dir), dir.rsplit('/').next()?) } else { (dir, name.strip_suffix(".rs")?) };
        let near: Vec<usize> =
            ["lib.rs", "main.rs", "mod.rs"].iter().filter_map(|n| self.file(&under(dir, n))).collect();
        // The library and the program may be side by side: the one that says it has the module.
        let says = |f: &&usize| self.files[**f].modules.contains(name);
        near.iter().find(says).or(near.first()).copied().or_else(|| self.file(&format!("{dir}.rs")))
    }

    /// The file of the module `name` of this one.
    fn child(&self, file: usize, name: &str) -> Option<usize> {
        let path = self.files[file].path;
        let dir = match self.files[file].lang {
            Lang::Rust if self.starts(file) || path.ends_with("/mod.rs") => folder(path),
            Lang::Rust => path.strip_suffix(".rs")?,
            Lang::Python if path.ends_with("__init__.py") => return self.python_module(folder(path), name),
            _ => return None,
        };
        self.file(&under(dir, &format!("{name}.rs"))).or_else(|| self.file(&under(dir, &format!("{name}/mod.rs"))))
    }

    /// The file that a path means, and what is left of it to look for in that file.
    fn rust(&self, file: usize, path: &str) -> Option<(usize, String)> {
        let (at, rest) = match split(path) {
            ("crate", rest) => (self.start_of(file)?, rest),
            ("self", rest) => (file, rest),
            ("super", rest) => (self.above(file)?, rest),
            (name, rest) => match self.child(file, name) {
                Some(child) => (child, rest),
                None => {
                    let named = self.crates.iter().find(|c| c.names.iter().any(|n| n == name))?;
                    (self.file(&named.lib)?, rest)
                }
            },
        };
        Some(self.down(at, rest))
    }

    /// From a file, through the modules under it that the path names.
    fn down(&self, mut at: usize, mut rest: &str) -> (usize, String) {
        while !rest.is_empty() {
            let (name, more) = split(rest);
            let next = if name == "super" { self.above(at) } else { self.child(at, name) };
            // `mod pay; pub use pay::pay;`: the last name is what is in the module, not the module.
            let taken = more.is_empty()
                && (self.files[at].symbols.contains_key(name)
                    || self.files[at].imports.iter().any(|i| i.locals.iter().any(|l| l == name)));
            match next {
                Some(next) if !taken => (at, rest) = (next, more),
                _ => break,
            }
        }
        (at, rest.into())
    }

    /// The file that a name used in this one needs: by an import, or by a path that needs none.
    pub fn needs(&self, file: usize, name: &str) -> Option<(usize, String)> {
        for (import, to) in self.files[file].imports.iter().zip(&self.to[file]) {
            let Some(rest) = import.locals.iter().find_map(|l| after(l, name)) else { continue };
            let To::File(to, inside) = to else { return None };
            return Some(self.down(*to, &dotted(inside, rest)));
        }
        if self.files[file].lang == Lang::Rust { self.rust(file, name) } else { None }
    }

    // ---- names

    pub fn kind(&self, file: usize, name: &str) -> Option<Kind> {
        self.files[file].symbols.get(name).copied()
    }

    /// The symbol that `name` means in a file, through the imports, and where it is.
    pub fn symbol(&self, file: usize, name: &str) -> Option<(usize, String)> {
        self.look(file, name, &mut HashSet::new())
    }

    fn look(&self, file: usize, name: &str, seen: &mut HashSet<(usize, String)>) -> Option<(usize, String)> {
        if name.is_empty() || !seen.insert((file, name.into())) {
            return None;
        }
        let here = &self.files[file];
        if here.symbols.contains_key(name) {
            return Some((file, name.into()));
        }
        let imports = || here.imports.iter().zip(&self.to[file]);
        for (import, to) in imports() {
            let To::File(to, inside) = to else { continue };
            for (local, theirs) in import.locals.iter().zip(&import.names) {
                let Some(rest) = after(local, name) else { continue };
                let theirs = match theirs.as_str() {
                    "default" if here.lang == Lang::Script => self.files[*to].default.unwrap_or("default"),
                    name if here.lang == Lang::Script && name != "*" => name,
                    _ => inside,
                };
                if let Some(found) = self.look(*to, &dotted(theirs, rest), seen) {
                    return Some(found);
                }
            }
        }
        match here.lang {
            Lang::Go => {
                let sibling = self.package(file).iter().find(|f| self.files[**f].symbols.contains_key(name));
                if let Some(sibling) = sibling {
                    return Some((*sibling, name.into()));
                }
            }
            Lang::Rust => {
                if let Some((to, rest)) = self.rust(file, name)
                    && let Some(found) = self.look(to, &rest, seen)
                {
                    return Some(found);
                }
            }
            Lang::Python => {
                let (part, rest) = split(name);
                if let Some(found) = self.child(file, part).and_then(|to| self.look(to, rest, seen)) {
                    return Some(found);
                }
            }
            Lang::Script => {}
        }
        imports().filter(|(i, _)| i.locals.iter().any(|l| l == "*")).find_map(|(_, to)| match to {
            To::File(to, inside) => self.look(*to, &dotted(inside, name), seen),
            _ => None,
        })
    }
}

/// What is left of `name` after `local`, when it starts with it.
fn after<'n>(local: &str, name: &'n str) -> Option<&'n str> {
    let rest = name.strip_prefix(local).filter(|_| !local.is_empty())?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('.') }
}

/// The name that a file takes from another: that of the type, when it is one of its methods.
pub fn taken(name: &str) -> String {
    if name.is_empty() { "*".into() } else { first(name).into() }
}

/// A small project of each language, from the files to the relations and the calls.
#[cfg(test)]
mod tests {
    use crate::graph::{Index, Role};
    use crate::index::tests::Project;

    fn edges(index: &Index) -> Vec<String> {
        let path = |i: usize| index.files[i].path.as_str();
        let mut all: Vec<_> = index
            .edges
            .iter()
            .map(|e| {
                format!(
                    "{} {} {} {}",
                    path(e.from),
                    if e.type_only { "~>" } else { "->" },
                    path(e.to),
                    e.names.join(",")
                )
            })
            .collect();
        all.sort();
        all
    }

    fn calls(index: &Index) -> Vec<String> {
        let path = |i: usize| index.files[i].path.as_str();
        let mut all: Vec<_> = index
            .calls
            .iter()
            .map(|c| format!("{}:{} {} -> {} {}", path(c.from), c.line, c.by, path(c.to), c.name))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_project_of_typescript() {
        let index = Project::new(&[
            ("pay.ts", "export function pay() { tax(); }\nfunction tax() {}\nexport default pay;"),
            ("index.ts", "export * from './pay';\nexport { pay as charge } from './pay';"),
            ("cart.ts", "import { charge, pay } from './index';\nimport go, * as all from './pay';\nexport const total = () => { charge(); pay(); go(); all.pay(); gone(); };"),
            ("card.tsx", "export default function Card() { return null; }"),
            ("page.tsx", "import Mine from './card';\nexport const Page = () => <Mine/>;"),
        ])
        .index();
        assert_eq!(
            edges(&index),
            [
                "cart.ts -> index.ts charge,pay",
                "cart.ts -> pay.ts default,*",
                "index.ts -> pay.ts *,pay",
                "page.tsx -> card.tsx default",
            ]
        );
        // Four names of the same function, each written once.
        let pay = "cart.ts:3 total -> pay.ts pay";
        assert_eq!(
            calls(&index),
            [pay, pay, pay, pay, "page.tsx:2 Page -> card.tsx Card", "pay.ts:1 pay -> pay.ts tax"]
        );
    }

    #[test]
    fn a_project_of_python() {
        let index = Project::new(&[
            ("pyproject.toml", ""),
            ("src/shop/__init__.py", "from .pay import pay\n"),
            ("src/shop/pay.py", "import json\nfrom .models import Bill\n\ndef pay():\n    json.dumps(1)\n    return Bill.make()\n"),
            ("src/shop/models.py", "from __future__ import annotations\nfrom typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from .pay import pay\n\nclass Bill:\n    @classmethod\n    def make(cls):\n        return cls.check()\n    @classmethod\n    def check(cls): pass\n"),
            ("src/shop/json.py", ""),
            ("src/shop/web/views.py", "from .. import models, pay\nfrom ..gone import x\nimport shop.models\n\ndef view():\n    models.Bill()\n    shop.models.Bill.make()\n    pay()\n"),
            ("tests/test_pay.py", "import shop\nfrom shop import *\nfrom helpers import setup\n\ndef test_it():\n    shop.pay()\n    pay()\n    setup()\n"),
            ("tests/helpers.py", "def setup(): pass\n"),
        ])
        .index();
        assert_eq!(
            edges(&index),
            [
                "src/shop/__init__.py -> src/shop/pay.py pay",
                "src/shop/models.py ~> src/shop/pay.py pay",
                "src/shop/pay.py -> src/shop/models.py Bill",
                "src/shop/web/views.py -> src/shop/models.py *,Bill",
                "src/shop/web/views.py -> src/shop/pay.py *",
                "tests/test_pay.py -> src/shop/__init__.py *,pay",
                "tests/test_pay.py -> tests/helpers.py setup",
            ]
        );
        assert_eq!(
            calls(&index),
            [
                "src/shop/models.py:9 Bill.make -> src/shop/models.py Bill.check",
                "src/shop/pay.py:6 pay -> src/shop/models.py Bill.make",
                "src/shop/web/views.py:6 view -> src/shop/models.py Bill",
                "src/shop/web/views.py:7 view -> src/shop/models.py Bill.make",
                "tests/test_pay.py:6 test_it -> src/shop/pay.py pay",
                "tests/test_pay.py:7 test_it -> src/shop/pay.py pay",
                "tests/test_pay.py:8 test_it -> tests/helpers.py setup",
            ]
        );
        let lost: Vec<_> = index.unresolved.iter().map(|u| (u.import.as_str(), u.line)).collect();
        assert_eq!(lost, [("..gone", 2)]);
        assert_eq!(index.cycles.iter().map(|c| c.runtime).collect::<Vec<_>>(), [false]);
        let tests = index.files.iter().filter(|f| f.role == Role::Test).count();
        assert_eq!(tests, 2);
    }

    #[test]
    fn a_project_of_rust() {
        let index = Project::new(&[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            ("crates/shop-core/Cargo.toml", "[package]\nname = \"shop-core\"\n"),
            ("crates/shop-core/src/lib.rs", "mod pay;\npub mod store;\npub use pay::pay;\npub struct Config;\n"),
            ("crates/shop-core/src/pay.rs", "use crate::Config;\nuse super::store::{self, Store};\n\npub fn pay(c: Config) {\n    let s = Store::open();\n    s.close();\n    store::disk::sync();\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn pays() { assert!(pay(Config)); }\n}\n"),
            ("crates/shop-core/src/store/mod.rs", "pub mod disk;\npub struct Store;\nimpl Store {\n    pub fn open() -> Self { Self::new() }\n    fn new() -> Self { Store }\n    pub fn close(&self) { self.flush() }\n    fn flush(&self) {}\n}\n"),
            ("crates/shop-core/src/store/disk.rs", "pub fn sync() { super::super::pay::pay(crate::Config) }\n"),
            ("crates/app/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("crates/app/src/main.rs", "mod args;\nuse std::fs;\nfn main() {\n    args::read();\n    shop_core::pay(shop_core::Config);\n}\n"),
            ("crates/app/src/args.rs", "pub fn read() {}\n"),
            ("crates/app/tests/run.rs", "use shop_core::store::Store as S;\n#[test]\nfn runs() { S::open(); }\n"),
        ])
        .index();
        assert_eq!(
            edges(&index),
            [
                "crates/app/src/main.rs -> crates/app/src/args.rs read",
                "crates/app/src/main.rs -> crates/shop-core/src/lib.rs pay,Config",
                "crates/app/tests/run.rs -> crates/shop-core/src/store/mod.rs Store",
                "crates/shop-core/src/lib.rs -> crates/shop-core/src/pay.rs pay",
                "crates/shop-core/src/pay.rs -> crates/shop-core/src/lib.rs Config",
                "crates/shop-core/src/pay.rs -> crates/shop-core/src/store/disk.rs sync",
                "crates/shop-core/src/pay.rs -> crates/shop-core/src/store/mod.rs Store,*",
                "crates/shop-core/src/store/disk.rs -> crates/shop-core/src/lib.rs Config",
                "crates/shop-core/src/store/disk.rs -> crates/shop-core/src/pay.rs pay",
            ]
        );
        assert_eq!(
            calls(&index),
            [
                "crates/app/src/main.rs:4 main -> crates/app/src/args.rs read",
                "crates/app/src/main.rs:5 main -> crates/shop-core/src/pay.rs pay",
                "crates/app/tests/run.rs:3 runs -> crates/shop-core/src/store/mod.rs Store.open",
                "crates/shop-core/src/pay.rs:14 tests.pays -> crates/shop-core/src/pay.rs pay",
                "crates/shop-core/src/pay.rs:5 pay -> crates/shop-core/src/store/mod.rs Store.open",
                "crates/shop-core/src/pay.rs:7 pay -> crates/shop-core/src/store/disk.rs sync",
                "crates/shop-core/src/store/disk.rs:1 sync -> crates/shop-core/src/pay.rs pay",
                "crates/shop-core/src/store/mod.rs:4 Store.open -> crates/shop-core/src/store/mod.rs Store.new",
                "crates/shop-core/src/store/mod.rs:6 Store.close -> crates/shop-core/src/store/mod.rs Store.flush",
            ]
        );
        // Modules that need each other are how Rust is written.
        assert!(index.cycles.is_empty());
        assert_eq!(index.files[0].package, "crates/app");
    }

    #[test]
    fn a_library_and_a_program_side_by_side() {
        let index = Project::new(&[
            ("Cargo.toml", "[package]\nname = \"my-tool\"\n"),
            ("src/lib.rs", "pub mod core;\npub fn start() {}\n"),
            ("src/main.rs", "mod cli;\nfn start() {}\nfn main() { cli::go(); my_tool::start(); }\n"),
            ("src/cli.rs", "pub fn go() { crate::start(); }\n"),
            ("src/core.rs", "pub fn run() { crate::start(); }\n"),
        ])
        .index();
        assert_eq!(
            calls(&index),
            [
                "src/cli.rs:1 go -> src/main.rs start",
                "src/core.rs:1 run -> src/lib.rs start",
                "src/main.rs:3 main -> src/cli.rs go",
                "src/main.rs:3 main -> src/lib.rs start",
            ]
        );
    }

    #[test]
    fn a_project_of_go() {
        let index = Project::new(&[
            ("go.mod", "module example.com/shop // the shop\n\ngo 1.22\n"),
            ("main.go", "package main\n\nimport (\n\t\"fmt\"\n\t\"example.com/shop/store\"\n\t_ \"example.com/shop/drivers\"\n\t\"example.com/shop/gone\"\n)\n\nfunc main() {\n\ts := store.Open(store.ID(1))\n\ts.Close()\n\tfmt.Println(gone.X)\n}\n"),
            ("store/store.go", "package store\n\ntype Store struct{ kind Kind }\n\nfunc Open(id ID) *Store { return build(id) }\n\nfunc (s *Store) Close() { s.flush() }\n"),
            ("store/build.go", "package store\n\ntype ID int\ntype Kind int\n\nfunc build(id ID) *Store { return &Store{} }\n\nfunc (s *Store) flush() {}\n"),
            ("store/alone.go", "package store\n\nfunc alone() {}\n"),
            ("store/store_test.go", "package store\n\nfunc TestOpen() { Open(1) }\n"),
            ("drivers/a.go", "package drivers\n\nfunc init() {}\n"),
        ])
        .index();
        assert_eq!(
            edges(&index),
            [
                "main.go -> drivers/a.go *",
                "main.go -> store/build.go ID",
                "main.go -> store/store.go Open",
                "store/build.go -> store/store.go Store",
                "store/store.go -> store/build.go Kind,build,ID,Store",
                "store/store_test.go -> store/store.go Open",
            ]
        );
        assert_eq!(
            calls(&index),
            [
                "main.go:11 main -> store/store.go Open",
                "store/store.go:5 Open -> store/build.go build",
                "store/store.go:7 Store.Close -> store/build.go Store.flush",
                "store/store_test.go:3 TestOpen -> store/store.go Open",
            ]
        );
        let lost: Vec<_> = index.unresolved.iter().map(|u| (u.import.as_str(), u.line)).collect();
        assert_eq!(lost, [("example.com/shop/gone", 7)]);
        assert!(index.cycles.is_empty());
        assert_eq!(index.files.iter().filter(|f| f.role == Role::Test).count(), 1);
    }

    #[test]
    fn a_name_that_leads_in_circles_ends() {
        let index =
            Project::new(&[("a.py", "from b import *\nx()\n"), ("b.py", "from a import *\nfrom a import y\ny()\n")])
                .index();
        assert!(index.calls.is_empty());
    }
}
