//! Finds the files of a project, parses the ones that changed and joins them by their imports and their calls.
use crate::alias::{self, Alias};
use crate::graph::{Call, Edge, File, Index, Role, Unresolved};
use crate::lang::Lang;
use crate::links::{Links, To, folder, taken};
use crate::parse::{Kind, Parsed, parse};
use crate::{go, python, rust};
use oxc_resolver::{Resolution, ResolveError, ResolveOptions, Resolver, TsconfigDiscovery};
use phx_base::{files, format, paths, shell};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Another number leaves the saved files behind: change it when what is parsed changes.
const VERSION: u32 = 3;
/// Bigger than this it was not written by hand.
const MAX_BYTES: u64 = 1024 * 1024;

/// Where an import goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Goes {
    /// A file of the project.
    File(String),
    /// A package, or a file that is not code.
    Outside,
    Nowhere,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    changed: u64,
    size: u64,
    pub parsed: Parsed,
    /// One for each import, in the same order. Only for scripts: the others are followed by the names of the files.
    pub goes: Vec<Goes>,
}

/// A file to look at: its path, change and size, and what was parsed when only its imports go elsewhere.
type Work = (String, u64, u64, Option<Parsed>);

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    version: u32,
    /// Of what decides where an import goes: the names of the files, and the settings of TypeScript, Deno and the packages.
    listing: u64,
    files: HashMap<String, Entry>,
}

/// Whether there is a project of a language that is read here, or in a folder right inside.
pub fn applies(cwd: &Path) -> bool {
    let is = |dir: &Path| {
        let all = ["tsconfig.json", "package.json", "deno.json", "Cargo.toml", "go.mod"];
        all.iter().chain(&["pyproject.toml", "setup.py", "setup.cfg", "requirements.txt"]).any(|f| dir.join(f).exists())
    };
    cwd != paths::home()
        && (is(cwd) || fs::read_dir(cwd).into_iter().flatten().flatten().take(200).any(|e| is(&e.path())))
}

/// The real folder, written as the resolver writes it.
fn real(path: &Path) -> std::io::Result<PathBuf> {
    let path = fs::canonicalize(path)?;
    let plain = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| !p.starts_with("UNC\\"));
    Ok(plain.map_or_else(|| path.clone(), PathBuf::from))
}

/// The time of the last change, in ms, and the size.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let about = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let time = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((time.as_millis() as u64, about.len()))
}

/// The graph of the project in `cwd`. Files that did not change since the last time are not read again.
pub async fn index(cwd: &Path) -> Result<Index, String> {
    index_in(cwd, &paths::cache()).await
}

/// `cache`: where what was parsed is kept.
pub async fn index_in(cwd: &Path, cache: &Path) -> Result<Index, String> {
    if cwd == paths::home() {
        return Err("Open the folder of a project in the chat first.".into());
    }
    let root = real(cwd).map_err(|e| format!("Could not open {}: {e}", cwd.display()))?;
    let listed = shell::project_files(&root).await;
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    let saved = cache.join("codegraph").join(format!("{:016x}.json", hasher.finish()));
    tokio::task::spawn_blocking(move || build(&root, listed, &saved))
        .await
        .map_err(|e| format!("Could not index the project: {e}"))
}

fn build(root: &Path, mut listed: Vec<String>, saved: &Path) -> Index {
    listed.sort();
    listed.dedup();
    let setting = |p: &&String| {
        let name = p.rsplit('/').next().unwrap_or(p);
        matches!(name, "package.json" | "deno.json" | "deno.jsonc")
            || (name.contains("tsconfig") || name == "jsconfig.json") && name.ends_with(".json")
    };
    let settings: Vec<(&String, (u64, u64))> =
        listed.iter().filter(setting).filter_map(|p| Some((p, stamp(&root.join(p))?))).collect();
    let code: Vec<(String, u64, u64)> = listed
        .iter()
        .filter(|p| Lang::of(p).is_some())
        .filter_map(|p| stamp(&root.join(p)).map(|(changed, size)| (p.clone(), changed, size)))
        .filter(|(_, _, size)| *size <= MAX_BYTES)
        .collect();

    let mut hasher = DefaultHasher::new();
    for (path, (changed, size)) in &settings {
        (path, changed, size).hash(&mut hasher);
    }
    code.iter().for_each(|(path, ..)| path.hash(&mut hasher));
    // Installing the packages changes where an import goes too.
    stamp_of_folder(&root.join("node_modules")).hash(&mut hasher);
    let listing = hasher.finish();

    let old = fs::read(saved).ok().and_then(|text| serde_json::from_slice::<Saved>(&text).ok());
    let mut old = old.filter(|s| s.version == VERSION).unwrap_or_default();
    let same_listing = old.listing == listing;

    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut work: Vec<Work> = vec![];
    for (path, changed, size) in code {
        match old.files.remove(&path).filter(|e| e.changed == changed && e.size == size) {
            Some(entry) if same_listing => drop(entries.insert(path, entry)),
            Some(entry) => work.push((path, changed, size, Some(entry.parsed))),
            None => work.push((path, changed, size, None)),
        }
    }
    let parsed = work.iter().filter(|w| w.3.is_none()).count();
    if !work.is_empty() || !same_listing || !old.files.is_empty() {
        let known: HashSet<&str> =
            entries.keys().map(String::as_str).chain(work.iter().map(|w| w.0.as_str())).collect();
        let follow = Follow::new(root, &settings);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let read = |(path, changed, size, before): &Work| {
            let full = root.join(path);
            let parsed = before.clone().unwrap_or_else(|| match fs::read(&full) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    match Lang::of(path) {
                        Some(Lang::Python) => python::parse(&text),
                        Some(Lang::Rust) => rust::parse(&text),
                        Some(Lang::Go) => go::parse(&text),
                        _ => parse(&full, &text),
                    }
                }
                Err(e) => Parsed { problem: Some(e.to_string()), ..Parsed::default() },
            });
            let scripts = if Lang::of(path) == Some(Lang::Script) { parsed.imports.as_slice() } else { &[] };
            let goes = scripts.iter().map(|i| goes(&follow, root, &full, &i.from, &known)).collect();
            (path.clone(), Entry { changed: *changed, size: *size, parsed, goes })
        };
        let done: Vec<(String, Entry)> = std::thread::scope(|scope| {
            let read = &read;
            let parts: Vec<_> = work
                .chunks(work.len().div_ceil(threads).max(1))
                .map(|part| scope.spawn(move || part.iter().map(read).collect::<Vec<_>>()))
                .collect();
            // A graph with files missing would lie: what broke one thread is said.
            parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        entries.extend(done);
        let now = Saved { version: VERSION, listing, files: entries.clone().into_iter().collect() };
        // Without it, the next time only takes longer.
        if let Err(e) = serde_json::to_vec(&now).map_err(Into::into).and_then(|text| files::write(saved, text)) {
            eprintln!("phx: could not save the index of the code: {e}");
        }
    }
    let name = |p: &str| p.rsplit('/').next().and_then(Lang::of_manifest);
    let manifests: Vec<&str> = listed.iter().map(String::as_str).filter(|p| name(p).is_some()).collect();
    let mut packages: Vec<(Lang, &str)> =
        manifests.iter().filter_map(|p| Some((name(p).filter(|l| *l != Lang::Script)?, folder(p)))).collect();
    packages.extend(settings.iter().map(|(p, _)| (Lang::Script, folder(p))));
    packages.retain(|(_, dir)| !dir.is_empty());
    let links = Links::new(root, &entries, &manifests);
    let mut index = join(&entries, &links, &packages);
    index.root = root.to_path_buf();
    index.parsed = parsed;
    index.at = format::now_ms();
    index
}

fn stamp_of_folder(path: &Path) -> Option<u128> {
    Some(fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos())
}

fn resolver(tsconfig: Option<TsconfigDiscovery>) -> Resolver {
    let list = |all: &[&str]| all.iter().map(ToString::to_string).collect::<Vec<_>>();
    let written = |as_: &str, is: &[&str]| (as_.to_string(), list(is));
    Resolver::new(ResolveOptions {
        tsconfig,
        extensions: list(&[".ts", ".tsx", ".mts", ".cts", ".d.ts", ".js", ".jsx", ".mjs", ".cjs", ".json"]),
        // TypeScript imports `./x.js` and means `./x.ts`.
        extension_alias: vec![
            written(".js", &[".ts", ".tsx", ".d.ts", ".js", ".jsx"]),
            written(".jsx", &[".tsx", ".jsx"]),
            written(".mjs", &[".mts", ".mjs"]),
            written(".cjs", &[".cts", ".cjs"]),
        ],
        condition_names: list(&["types", "import", "require", "node", "default"]),
        main_fields: list(&["types", "module", "main"]),
        builtin_modules: true,
        ..ResolveOptions::default()
    })
}

/// Follows the imports the way the project says.
struct Follow {
    resolver: Resolver,
    /// For a project whose `tsconfig.json` the first one refuses, and for the other names.
    plain: Resolver,
    /// Those of the innermost folder first.
    aliases: Vec<Alias>,
}

impl Follow {
    fn new(root: &Path, settings: &[(&String, (u64, u64))]) -> Self {
        let named = settings.iter().filter(|(p, _)| !p.ends_with("package.json")).map(|(p, _)| root.join(p));
        let mut aliases: Vec<Alias> =
            named.filter_map(|p| Some(alias::read(&p, &fs::read_to_string(&p).ok()?))).flatten().collect();
        aliases.sort_by_key(|a| std::cmp::Reverse(a.folder.components().count()));
        Self { resolver: resolver(Some(TsconfigDiscovery::Auto)), plain: resolver(None), aliases }
    }

    fn find(&self, file: &Path, from: &str) -> Result<PathBuf, ResolveError> {
        let path = |r: Resolution| r.path().to_path_buf();
        let why = match self.resolver.resolve_file(file, from) {
            Ok(found) => return Ok(path(found)),
            Err(e @ ResolveError::Builtin { .. }) => return Err(e),
            Err(e) => e,
        };
        let here = self.aliases.iter().filter(|a| file.starts_with(&a.folder));
        for (folder, from) in here.filter_map(|a| Some((&a.folder, a.apply(from)?))) {
            if let Ok(found) = self.plain.resolve(folder, &from) {
                return Ok(path(found));
            }
        }
        // One setting that could not be read does not take every import with it.
        file.parent().and_then(|dir| self.plain.resolve(dir, from).ok()).map(path).ok_or(why)
    }
}

fn goes(follow: &Follow, root: &Path, file: &Path, from: &str, known: &HashSet<&str>) -> Goes {
    match follow.find(file, from) {
        Ok(path) => {
            let inside = path.strip_prefix(root).is_ok().then(|| paths::relative_to(root, &path));
            inside.filter(|p| known.contains(p.as_str())).map_or(Goes::Outside, Goes::File)
        }
        Err(ResolveError::Builtin { .. }) => Goes::Outside,
        // A package that is not installed is still a package; a path that leads nowhere is a mistake to show.
        Err(_) if from.starts_with(['.', '/', '#', '~']) || from.starts_with("@/") => Goes::Nowhere,
        Err(_) => Goes::Outside,
    }
}

fn role(path: &str, lang: Lang) -> Role {
    if lang.is_test(path) {
        Role::Test
    } else if path.ends_with(".tsx") || path.ends_with(".jsx") {
        Role::Component
    } else {
        Role::Module
    }
}

/// The relations of one file with the others: two imports of the same file are one.
struct Relations<'a> {
    from: usize,
    edges: &'a mut Vec<Edge>,
    seen: HashMap<usize, usize>,
}

impl Relations<'_> {
    fn add(&mut self, to: usize, line: u32, type_only: bool, names: &[String]) {
        if to == self.from {
            return;
        }
        let i = *self.seen.entry(to).or_insert_with(|| {
            self.edges.push(Edge { from: self.from, to, line, type_only: true, names: vec![] });
            self.edges.len() - 1
        });
        let edge = &mut self.edges[i];
        edge.type_only &= type_only;
        edge.names.extend(names.iter().filter(|n| !edge.names.contains(n)).cloned().collect::<Vec<_>>());
    }
}

fn join(entries: &BTreeMap<String, Entry>, links: &Links, packages: &[(Lang, &str)]) -> Index {
    let mut index = Index::default();
    for (from, (path, entry)) in entries.iter().enumerate() {
        let lang = links.lang(from);
        let uses = &entry.parsed.uses;
        let mut relations = Relations { from, edges: &mut index.edges, seen: HashMap::new() };
        // In Go what is used tells the file; the import only tells the package.
        for one in uses.iter().filter(|_| lang == Lang::Go) {
            let short = one.name.splitn(3, '.').take(2).collect::<Vec<_>>().join(".");
            let found = links.symbol(from, &short).or_else(|| links.symbol(from, crate::sitter::first(&one.name)));
            if let Some((to, name)) = found {
                relations.add(to, one.line, false, &[taken(&name)]);
            }
        }
        for (import, to) in entry.parsed.imports.iter().zip(&links.to[from]) {
            match to {
                To::Outside => {}
                To::Nowhere => {
                    index.unresolved.push(Unresolved { file: from, import: import.from.clone(), line: import.line });
                }
                To::File(to, _) if lang == Lang::Script => {
                    relations.add(*to, import.line, import.type_only, &import.names);
                }
                To::File(to, _) if lang == Lang::Go => {
                    // Imported only to run, or for what was not found: any of its files.
                    let package = links.package(*to);
                    if !package.iter().any(|f| relations.seen.contains_key(f)) {
                        for file in package.iter().filter(|f| index.files.get(**f).is_none_or(|f| f.role != Role::Test))
                        {
                            relations.add(*file, import.line, false, &["*".into()]);
                        }
                    }
                }
                To::File(to, name) => relations.add(*to, import.line, import.type_only, &[taken(name)]),
            }
        }
        // `crate::pay::tax()` needs no `use`, and `store::disk::sync()` needs more than the `store` that was imported.
        for one in uses.iter().filter(|_| matches!(lang, Lang::Rust | Lang::Python)) {
            if let Some((to, name)) = links.needs(from, &one.name) {
                relations.add(to, one.line, false, &[taken(&name)]);
            }
        }
        for one in uses.iter().filter(|u| u.call) {
            let Some((to, name)) = links.symbol(from, &one.name) else { continue };
            // `ID(3)` in Go changes the type of a value.
            let type_ = matches!(links.kind(to, &name), Some(Kind::Struct | Kind::Type | Kind::Interface));
            if lang != Lang::Go || !type_ {
                index.calls.push(Call { from, by: one.by.clone(), to, name, line: one.line });
            }
        }
        let inside = |dir: &&str| path.strip_prefix(*dir).is_some_and(|rest| rest.starts_with('/'));
        let mine = packages.iter().filter(|(l, _)| *l == lang).map(|(_, dir)| *dir);
        index.files.push(File {
            path: path.clone(),
            package: mine.filter(inside).max_by_key(|d| d.len()).map_or(String::new(), ToString::to_string),
            role: role(path, lang),
            lines: entry.parsed.lines,
            symbols: entry.parsed.symbols.clone(),
            problem: entry.parsed.problem.clone(),
            changed: entry.changed,
        });
    }
    index.cycles = index.find_cycles();
    index
}

/// The text of a file of the project, for the page to show. Nothing that is not code, and nothing outside.
pub fn source(cwd: &Path, file: &str) -> Result<String, String> {
    let gone = || format!("Could not open {file}.");
    let root = real(cwd).map_err(|_| gone())?;
    let path = real(&root.join(file)).map_err(|_| gone())?;
    let inside = path.strip_prefix(&root).is_ok() && Lang::of(file).is_some();
    if !inside || stamp(&path).is_none_or(|(_, size)| size > MAX_BYTES) {
        return Err(gone());
    }
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|_| gone())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::TempDir;

    pub struct Project {
        pub dir: TempDir,
    }

    impl Project {
        pub fn new(files: &[(&str, &str)]) -> Self {
            let project = Self { dir: tempfile::tempdir().unwrap() };
            files.iter().for_each(|(path, text)| project.write(path, text));
            project
        }

        pub fn write(&self, path: &str, text: &str) {
            let path = self.dir.path().join("p").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        pub fn index(&self) -> Index {
            let root = real(&self.dir.path().join("p")).unwrap();
            let mut listed = vec![];
            let mut folders = vec![root.clone()];
            while let Some(dir) = folders.pop() {
                for entry in fs::read_dir(dir).unwrap().flatten() {
                    if entry.path().is_dir() {
                        folders.push(entry.path());
                    } else {
                        listed.push(paths::relative_to(&root, &entry.path()));
                    }
                }
            }
            build(&root, listed, &self.dir.path().join("saved.json"))
        }
    }

    fn edges(index: &Index) -> Vec<String> {
        let path = |i: usize| index.files[i].path.as_str();
        let mut all: Vec<_> = index
            .edges
            .iter()
            .map(|e| format!("{}{}{}", path(e.from), if e.type_only { " ~> " } else { " -> " }, path(e.to)))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn only_code_that_people_wrote() {
        for yes in ["a.ts", "src/b.tsx", "x/y.cjs", "a.rs", "build/b.go", "c.py"] {
            assert!(Lang::of(yes).is_some(), "{yes}");
        }
        for no in [
            "a.rb",
            "ts",
            "vendor/a/b.go",
            "target/x.rs",
            ".venv/lib/c.py",
            "node_modules/a/i.js",
            "ui/dist/a.js",
            "a.min.js",
            "web/.next/x.js",
            "coverage/l.js",
        ] {
            assert!(Lang::of(no).is_none(), "{no}");
        }
    }

    #[test]
    fn a_project_of_each_language_has_a_graph() {
        for manifest in ["package.json", "Cargo.toml", "go.mod", "pyproject.toml", "requirements.txt", "api/go.mod"] {
            let p = Project::new(&[(manifest, "")]);
            assert!(applies(&p.dir.path().join("p")), "{manifest}");
        }
        assert!(!applies(&Project::new(&[("notes.md", "")]).dir.path().join("p")));
    }

    #[test]
    fn follows_aliases_extensions_and_folders() {
        let p = Project::new(&[
            ("ui/tsconfig.json", r#"{ /* why */ "compilerOptions": { "paths": { "@/*": ["./src/*"] } }, }"#),
            (
                "ui/src/a.ts",
                "import { b } from '@/lib/b';\nimport './c.js';\nimport 'react';\nimport 'node:fs';\nimport './style.css';",
            ),
            ("ui/src/lib/b.ts", "import type { I } from '..';\nexport const b = 1;"),
            ("ui/src/c.ts", "import '@/nope';\nimport './gone';"),
            ("ui/src/index.ts", "export interface I {}"),
            ("ui/src/style.css", ""),
            ("tool.mjs", "import './ui/src/a';"),
        ]);
        let index = p.index();
        assert_eq!(
            edges(&index),
            [
                "tool.mjs -> ui/src/a.ts",
                "ui/src/a.ts -> ui/src/c.ts",
                "ui/src/a.ts -> ui/src/lib/b.ts",
                "ui/src/lib/b.ts ~> ui/src/index.ts",
            ]
        );
        let lost: Vec<_> = index.unresolved.iter().map(|u| (u.import.as_str(), u.line)).collect();
        assert_eq!(lost, [("@/nope", 1), ("./gone", 2)]);
        let packages: Vec<_> = index.files.iter().map(|f| f.package.as_str()).collect();
        assert_eq!(packages, ["", "ui", "ui", "ui", "ui"]);
    }

    #[test]
    fn a_tsconfig_with_a_repeated_key_and_the_names_of_deno() {
        let files = [
            ("src/a.ts", "import '@/api/b.ts';\nimport './c.ts';"),
            ("src/api/b.ts", "import '../c.ts';"),
            ("src/c.ts", ""),
        ];
        let all = ["src/a.ts -> src/api/b.ts", "src/a.ts -> src/c.ts", "src/api/b.ts -> src/c.ts"];
        let twice = r#"{ "compilerOptions": { "strict": true, "strict": false, "paths": { "@/*": ["src/*"] } } }"#;
        let deno = r#"{ "imports": { "@/": "./src/" } }"#;
        for settings in [
            vec![("tsconfig.json", twice)],
            vec![("deno.json", deno)],
            vec![("tsconfig.json", "{ broken"), ("deno.json", deno)],
        ] {
            let index = Project::new(&[&files[..], &settings].concat()).index();
            assert_eq!((edges(&index), index.unresolved.len()), (all.map(String::from).to_vec(), 0), "{settings:?}");
        }
    }

    #[test]
    fn only_what_changed_is_parsed_again() {
        let p = Project::new(&[("a.ts", "import './b';"), ("b.ts", "export const b = 1;"), ("c.ts", "")]);
        assert_eq!(p.index().parsed, 3);
        assert_eq!(p.index().parsed, 0);
        p.write("c.ts", "import './a';");
        let index = p.index();
        assert_eq!((index.parsed, edges(&index)), (1, vec!["a.ts -> b.ts".into(), "c.ts -> a.ts".into()]));
        // One that is gone leaves the others as they were, and who used it with an import to nowhere.
        fs::remove_file(p.dir.path().join("p/b.ts")).unwrap();
        let index = p.index();
        assert_eq!((index.parsed, index.files.len(), index.unresolved.len()), (0, 2, 1));
        // One that is new is found by who already asked for it.
        p.write("b.ts", "");
        assert_eq!(edges(&p.index()), ["a.ts -> b.ts", "c.ts -> a.ts"]);
    }

    #[test]
    fn a_broken_file_does_not_hide_the_others() {
        let p = Project::new(&[("a.ts", "export const = ;"), ("b.ts", "import './a';")]);
        let index = p.index();
        assert!(index.files[0].problem.is_some() && index.files[1].problem.is_none());
        assert_eq!(edges(&index), ["b.ts -> a.ts"]);
    }

    #[test]
    fn a_saved_index_that_is_broken_is_made_again() {
        let p = Project::new(&[("a.ts", "")]);
        fs::write(p.dir.path().join("saved.json"), "{").unwrap();
        assert_eq!(p.index().parsed, 1);
    }

    #[test]
    fn shows_only_the_code_of_the_project() {
        let p = Project::new(&[("a.ts", "hi"), (".env", "KEY=1")]);
        fs::write(p.dir.path().join("out.ts"), "secret").unwrap();
        let cwd = p.dir.path().join("p");
        assert_eq!(source(&cwd, "a.ts").as_deref(), Ok("hi"));
        for no in [".env", "../out.ts", "gone.ts"] {
            assert!(source(&cwd, no).is_err(), "{no}");
        }
    }
}
