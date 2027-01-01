//! Reads Rust: the items and their methods, what each `use` brings, and the paths and calls that are written there.
//!
//! Names are kept with `.` for `::`. `self` at the start is the module of the file: modules written inside it are part of
//! the names of what they have, as in `tests.it_works`.
use crate::parse::{Kind, Parsed};
use crate::sitter::{Reader, children, each, field, first, read};
use std::collections::HashSet;
use tree_sitter::Node;

pub fn parse(text: &str) -> Parsed {
    read(text, tree_sitter_rust::LANGUAGE.into(), |reader, root| {
        let mut homes = Homes::default();
        items(reader, root, &mut homes);
        let known: HashSet<String> = reader.parsed.symbols.iter().map(|s| s.name.clone()).collect();
        for (import, home) in reader.parsed.imports.iter_mut().zip(&homes.imports) {
            import.from = from_file(&import.from, home, &known);
        }
        for (one, home) in reader.parsed.uses.iter_mut().zip(&homes.uses) {
            one.name = from_file(&one.name, home, &known);
        }
    })
}

/// The module inside the file where each import and each use is, in the same order.
#[derive(Default)]
struct Homes {
    imports: Vec<String>,
    uses: Vec<String>,
}

fn joined(a: &str, b: &str) -> String {
    [a, b].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(".")
}

/// A path as it reads from the module of the file, and not from one inside it.
fn from_file(path: &str, home: &str, known: &HashSet<String>) -> String {
    if home.is_empty() {
        return path.into();
    }
    let here = |home: &str, rest: &str| joined(&joined("self", home), rest);
    let (mut home, mut rest) = (home, path);
    if let Some(after) = rest.strip_prefix("self")
        && (after.is_empty() || after.starts_with('.'))
    {
        return here(home, after.trim_start_matches('.'));
    }
    while first(rest) == "super" && !home.is_empty() {
        home = home.rsplit_once('.').map_or("", |(up, _)| up);
        rest = rest.strip_prefix("super").unwrap_or(rest).trim_start_matches('.');
    }
    if rest.len() < path.len() && first(rest) != "super" || known.contains(&joined(home, first(rest))) {
        return here(home, rest);
    }
    rest.into()
}

fn items(r: &mut Reader, root: Node, homes: &mut Homes) {
    let mut left: Vec<(Node, String)> = children(root).into_iter().rev().map(|c| (c, String::new())).collect();
    while let Some((node, home)) = left.pop() {
        let name = field(node, "name").map(|n| r.text(n)).unwrap_or_default();
        let full = joined(&home, name);
        let public = children(node).iter().any(|c| c.kind() == "visibility_modifier");
        let kind = match node.kind() {
            "mod_item" => {
                r.symbol(full.clone(), Kind::Module, node, public);
                if let Some(body) = field(node, "body") {
                    left.extend(children(body).into_iter().rev().map(|c| (c, full.clone())));
                }
                continue;
            }
            "impl_item" | "trait_item" => {
                let owner = if node.kind() == "trait_item" {
                    r.symbol(full, Kind::Trait, node, public);
                    Some(name.to_string())
                } else {
                    field(node, "type").and_then(|t| path(r, t)).and_then(|p| p.rsplit('.').next().map(String::from))
                };
                let Some(owner) = owner else { continue };
                let whole = joined(&home, &owner);
                for part in field(node, "body").map(children).unwrap_or_default() {
                    let method = field(part, "name").map(|n| r.text(n)).unwrap_or_default();
                    let by = if part.kind().starts_with("function") { joined(&whole, method) } else { whole.clone() };
                    if by != whole {
                        let public = children(part).iter().any(|c| c.kind() == "visibility_modifier");
                        r.symbol(by.clone(), Kind::Method, part, public);
                    }
                    scan(r, part, &by, Some(&owner), &home, homes);
                }
                for head in ["trait", "type", "bounds"].iter().filter_map(|f| field(node, f)) {
                    scan(r, head, &whole, None, &home, homes);
                }
                continue;
            }
            "function_item" => Kind::Function,
            "struct_item" | "union_item" => Kind::Struct,
            "enum_item" => Kind::Enum,
            "type_item" => Kind::Type,
            "const_item" | "static_item" => Kind::Variable,
            _ => {
                scan(r, node, &home, None, &home, homes);
                continue;
            }
        };
        if name != "_" {
            r.symbol(full.clone(), kind, node, public);
        }
        let owner = matches!(kind, Kind::Struct | Kind::Enum).then_some(name);
        scan(r, node, &full, owner, &home, homes);
    }
}

/// `a::b::c` as `a.b.c`, without what is between `<` and `>`.
fn path(r: &Reader, mut node: Node) -> Option<String> {
    let mut parts = vec![];
    loop {
        match node.kind() {
            "scoped_identifier" | "scoped_type_identifier" => {
                parts.push(r.text(field(node, "name")?));
                match field(node, "path") {
                    Some(path) => node = path,
                    // `::a`
                    None => break,
                }
            }
            "generic_type" | "generic_function" | "generic_type_with_turbofish" => {
                node = field(node, "type").or(field(node, "function"))?;
            }
            "identifier" | "type_identifier" | "self" | "crate" | "super" => {
                parts.push(r.text(node));
                break;
            }
            _ => return None,
        }
    }
    parts.reverse();
    Some(parts.join("."))
}

/// Each name that a `use` brings by itself.
fn imports(r: &mut Reader, node: Node, home: &str, homes: &mut Homes) {
    let mut left: Vec<(Node, String)> = field(node, "argument").map(|a| (a, String::new())).into_iter().collect();
    while let Some((at, before)) = left.pop() {
        let inside = |r: &Reader, n: Option<Node>| joined(&before, &n.and_then(|n| path(r, n)).unwrap_or_default());
        let (from, local, name) = match at.kind() {
            "use_list" => {
                left.extend(children(at).into_iter().map(|c| (c, before.clone())));
                continue;
            }
            "scoped_use_list" => {
                let before = inside(r, field(at, "path"));
                left.extend(field(at, "list").map(|l| (l, before)));
                continue;
            }
            "use_wildcard" => {
                (inside(r, children(at).into_iter().find(Node::is_named)), "*".to_string(), "*".to_string())
            }
            "use_as_clause" => {
                let from = inside(r, field(at, "path"));
                let local = field(at, "alias").map(|a| r.text(a).to_string()).unwrap_or_default();
                let name = from.rsplit('.').next().unwrap_or_default().to_string();
                (from, local, name)
            }
            // `a::{self}`
            "self" if !before.is_empty() => {
                let name = before.rsplit('.').next().unwrap_or_default().to_string();
                (before, name.clone(), name)
            }
            _ => {
                let Some(path) = path(r, at) else { continue };
                let name = path.rsplit('.').next().unwrap_or_default().to_string();
                (joined(&before, &path), name.clone(), name)
            }
        };
        r.import(from, at, false, vec![(local, name)]);
        homes.imports.push(home.into());
    }
}

/// The names that a pattern makes: not the types it opens, nor a constant it compares with.
fn bind(r: &Reader, pattern: Node, names: &mut HashSet<String>) {
    each(pattern, |node, next| match node.kind() {
        "identifier" | "shorthand_field_identifier" => {
            let name = r.text(node);
            if !name.starts_with(char::is_uppercase) {
                names.insert(name.into());
            }
        }
        "scoped_identifier" | "scoped_type_identifier" => {}
        "parameter" => next.extend(field(node, "pattern")),
        "match_pattern" => next.extend(node.child(0)),
        "tuple_struct_pattern" | "struct_pattern" => {
            let of = field(node, "type");
            next.extend(children(node).into_iter().filter(|c| Some(*c) != of));
        }
        _ => next.extend(children(node)),
    });
}

/// The paths and the calls inside `node`. `home`: the module it is in, inside the file.
fn scan(r: &mut Reader, node: Node, by: &str, owner: Option<&str>, home: &str, homes: &mut Homes) {
    let mut locals = HashSet::new();
    let mut brought = vec![];
    each(node, |at, next| {
        let given = match at.kind() {
            "let_declaration" | "parameter" | "for_expression" | "let_condition" => field(at, "pattern"),
            "closure_parameters" | "match_pattern" => Some(at),
            "function_item" if at != node => field(at, "name"),
            _ => None,
        };
        given.into_iter().for_each(|p| bind(r, p, &mut locals));
        if at.kind() == "use_declaration" { brought.push(at) } else { next.extend(children(at)) }
    });
    for one in brought {
        imports(r, one, home, homes);
    }
    let mut used = |r: &mut Reader, name: String, at: Node, call: bool| {
        let name = match (name.strip_prefix("Self."), owner) {
            (Some(rest), Some(owner)) => joined(owner, rest),
            (None, Some(owner)) if name == "Self" => owner.into(),
            _ => name,
        };
        let ours = !matches!(first(&name), "std" | "core" | "alloc" | "Self");
        if ours && !locals.contains(first(&name)) && (call || name.contains('.')) {
            r.used(name, by, at, call);
            homes.uses.push(home.into());
        }
    };
    each(node, |at, next| match at.kind() {
        "use_declaration" | "attribute_item" | "inner_attribute_item" => {}
        "call_expression" => {
            let called = field(at, "function");
            let plain =
                called.map(|f| if f.kind() == "generic_function" { field(f, "function").unwrap_or(f) } else { f });
            match plain {
                Some(f) if f.kind() == "field_expression" => {
                    let mine = field(f, "value").is_some_and(|v| v.kind() == "self");
                    if let (true, Some(method), Some(owner)) = (mine, field(f, "field"), owner) {
                        used(r, joined(owner, r.text(method)), at, true);
                    }
                    next.extend(field(f, "value"));
                }
                Some(f) => match path(r, f) {
                    Some(name) => used(r, name, at, true),
                    None => next.push(f),
                },
                None => {}
            }
            next.extend(field(at, "arguments"));
        }
        "scoped_identifier" | "scoped_type_identifier" => {
            if let Some(name) = path(r, at) {
                used(r, name, at, false);
            }
        }
        "token_tree" => {
            let parts = children(at);
            for (name, start, call) in tokens(r, &parts, owner) {
                used(r, name, parts[start], call);
            }
            next.extend(parts.into_iter().filter(|p| p.kind() == "token_tree"));
        }
        "macro_definition" => {}
        _ => next.extend(children(at)),
    });
}

/// The paths in what is given to a macro, which the parser leaves as loose words: `assert_eq!(a::b(1), 2)`.
fn tokens(r: &Reader, parts: &[Node], owner: Option<&str>) -> Vec<(String, usize, bool)> {
    let text = |i: usize| parts.get(i).map(|p| r.text(*p)).unwrap_or_default();
    let word = |i: usize| parts.get(i).is_some_and(|p| matches!(p.kind(), "identifier" | "self" | "crate" | "super"));
    let called = |i: usize| parts.get(i).is_some_and(|p| p.kind() == "token_tree") && text(i).starts_with('(');
    let mut found = vec![];
    let mut i = 0;
    while i < parts.len() {
        if !word(i) {
            i += 1;
            continue;
        }
        let start = i;
        let mut name = text(i).to_string();
        while text(i + 1) == "::" && word(i + 2) {
            name = joined(&name, text(i + 2));
            i += 2;
        }
        let before = if start == 0 { "" } else { text(start - 1) };
        if name == "self" && text(i + 1) == "." && word(i + 2) && called(i + 3) {
            found.extend(owner.map(|o| (joined(o, text(i + 2)), start, true)));
            i += 2;
        } else if !matches!(before, "." | "fn" | "::") {
            found.push((name, start, called(i + 1)));
        }
        i += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Parsed {
        parse(text)
    }

    #[test]
    fn finds_items_methods_and_the_modules_inside() {
        let p = of(
            "mod store;\npub struct Cart<T>(T);\nenum Kind { A }\npub trait Pay { fn pay(&self); }\nimpl<T> Cart<T> {\n    pub fn new() -> Self { todo!() }\n}\nimpl<T> Pay for Cart<T> { fn pay(&self) {} }\npub const MAX: u8 = 1;\ntype Id = u8;\npub(crate) fn go() {}\nmod tests {\n    fn works() {}\n}\n",
        );
        assert_eq!(p.problem, None);
        let seen: Vec<_> = p.symbols.iter().map(|s| (s.name.as_str(), s.kind, s.line, s.exported)).collect();
        use Kind::*;
        assert_eq!(
            seen,
            [
                ("store", Module, 1, false),
                ("Cart", Struct, 2, true),
                ("Kind", Enum, 3, false),
                ("Pay", Trait, 4, true),
                ("Pay.pay", Method, 4, false),
                ("Cart.new", Method, 6, true),
                ("Cart.pay", Method, 8, false),
                ("MAX", Variable, 9, true),
                ("Id", Type, 10, false),
                ("go", Function, 11, true),
                ("tests", Module, 12, false),
                ("tests.works", Function, 13, false),
            ]
        );
    }

    #[test]
    fn opens_every_use() {
        let p = of(
            "use crate::a::{self, b::C, d as e, f::*};\npub use g::H;\nuse super::k;\nmod tests {\n    use super::*;\n    use super::super::up;\n    use self::m::n;\n}\n",
        );
        let mut seen: Vec<String> =
            p.imports.iter().map(|i| format!("{} {} as {}", i.line, i.from, i.locals[0])).collect();
        seen.sort();
        assert_eq!(
            seen,
            [
                "1 crate.a as a",
                "1 crate.a.b.C as C",
                "1 crate.a.d as e",
                "1 crate.a.f as *",
                "2 g.H as H",
                "3 super.k as k",
                "5 self as *",
                "6 super.up as up",
                "7 self.tests.m.n as n",
            ]
        );
    }

    #[test]
    fn calls_by_name_also_inside_macros_and_not_through_a_value() {
        let p = of(
            "impl Cart {\n    fn go(&self, run: fn()) {\n        run();\n        self.add(tax::<u8>(1));\n        Self::new();\n        self.db.save();\n        let send = 1; send();\n        assert_eq!(store::get(2), self.sum(help()));\n        x.map(|n| n(1)).each(crate::a::done);\n    }\n}\nfn top() {}\nmod tests {\n    fn help() {}\n    fn t() { help(); top(); super::top() }\n}\n",
        );
        assert_eq!(p.problem, None);
        let of = |by: &str, call: bool| -> Vec<&str> {
            let mut all: Vec<_> =
                p.uses.iter().filter(|u| u.by == by && u.call == call).map(|u| u.name.as_str()).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(of("Cart.go", true), ["Cart.add", "Cart.new", "Cart.sum", "help", "store.get", "tax"]);
        assert_eq!(of("Cart.go", false), ["crate.a.done"]);
        assert_eq!(of("tests.t", true), ["self.tests.help", "self.top", "top"]);
    }
}
