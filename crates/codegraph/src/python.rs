//! Reads Python: functions, classes and their methods, the imports, and the calls by a name that is written there.
use crate::parse::{Kind, Parsed};
use crate::sitter::{Reader, children, each, field, fields, first, read};
use std::collections::HashSet;
use tree_sitter::Node;

pub fn parse(text: &str) -> Parsed {
    read(text, tree_sitter_python::LANGUAGE.into(), |reader, root| {
        imports(reader, root);
        items(reader, root);
    })
}

fn imports(r: &mut Reader, root: Node) {
    // With whether it is under `if TYPE_CHECKING`.
    let mut left = vec![(root, false)];
    while let Some((node, types)) = left.pop() {
        match node.kind() {
            "import_statement" => {
                for name in fields(node, "name") {
                    let (path, local) = named(r, name);
                    r.import(path, node, types, vec![(local, "*".into())]);
                }
            }
            "import_from_statement" => {
                let Some(from) = field(node, "module_name").map(|m| spaceless(r.text(m))) else { continue };
                // Each by itself: one may be a file and the other something inside `__init__.py`.
                for name in fields(node, "name") {
                    let (path, local) = named(r, name);
                    r.import(from.clone(), node, types, vec![(local, path)]);
                }
                if children(node).iter().any(|c| c.kind() == "wildcard_import") {
                    r.import(from, node, types, vec![("*".into(), "*".into())]);
                }
            }
            "if_statement" => {
                let checks = field(node, "condition").is_some_and(|c| {
                    let text = r.text(c);
                    text == "TYPE_CHECKING" || text.ends_with(".TYPE_CHECKING")
                });
                let then = field(node, "consequence");
                left.extend(children(node).into_iter().map(|c| (c, types || checks && Some(c) == then)));
            }
            _ => left.extend(children(node).into_iter().map(|c| (c, types))),
        }
    }
}

fn spaceless(text: &str) -> String {
    text.split_whitespace().collect()
}

/// `a.b as c`: the path, and the name it has here.
fn named(r: &Reader, node: Node) -> (String, String) {
    let text = |n: Option<Node>| n.map(|n| spaceless(r.text(n))).unwrap_or_default();
    if node.kind() == "aliased_import" {
        return (text(field(node, "name")), text(field(node, "alias")));
    }
    let path = text(Some(node));
    (path.clone(), path)
}

fn items(r: &mut Reader, root: Node) {
    // With the class they are in.
    let mut left: Vec<(Node, Option<String>)> = vec![(root, None)];
    while let Some((node, class)) = left.pop() {
        match node.kind() {
            "module" | "block" | "if_statement" | "elif_clause" | "else_clause" | "try_statement" | "except_clause"
            | "finally_clause" => left.extend(children(node).into_iter().rev().map(|c| (c, class.clone()))),
            "decorated_definition" => {
                let Some(what) = field(node, "definition") else { continue };
                let by = name_of(r, what, class.as_deref());
                for decorator in children(node).into_iter().filter(|c| c.kind() == "decorator") {
                    scan(r, decorator, &by, class.as_deref());
                }
                left.push((what, class));
            }
            "function_definition" => {
                let name = name_of(r, node, class.as_deref());
                let kind = if class.is_some() { Kind::Method } else { Kind::Function };
                r.symbol(name.clone(), kind, node, public(&name));
                scan(r, node, &name, class.as_deref());
            }
            // A class inside another is only part of it.
            "class_definition" if class.is_none() => {
                let name = name_of(r, node, None);
                r.symbol(name.clone(), Kind::Class, node, public(&name));
                if let Some(bases) = field(node, "superclasses") {
                    scan(r, bases, &name, None);
                }
                left.extend(field(node, "body").map(|body| (body, Some(name))));
            }
            "expression_statement" if class.is_none() => {
                let set = children(node).into_iter().find(|c| c.kind() == "assignment");
                let mut names = HashSet::new();
                set.and_then(|a| field(a, "left")).into_iter().for_each(|to| bind(r, to, &mut names));
                let mut names: Vec<String> = names.into_iter().collect();
                names.sort();
                let by = names.first().cloned().unwrap_or_default();
                for name in names {
                    if !r.parsed.symbols.iter().any(|s| s.name == name) {
                        let public = public(&name);
                        r.symbol(name, Kind::Variable, node, public);
                    }
                }
                scan(r, node, &by, None);
            }
            "import_statement" | "import_from_statement" => {}
            _ => scan(r, node, class.as_deref().unwrap_or_default(), class.as_deref()),
        }
    }
}

fn name_of(r: &Reader, node: Node, class: Option<&str>) -> String {
    let name = field(node, "name").map(|n| r.text(n)).unwrap_or_default();
    class.map_or_else(|| name.to_string(), |c| format!("{c}.{name}"))
}

/// Python hides nothing: a name that starts with `_` only asks not to be used.
fn public(name: &str) -> bool {
    name.split('.').all(|part| !part.starts_with('_') || part.ends_with("__"))
}

/// The names that a pattern gives a value to: not `a.b` nor `a[b]`.
fn bind(r: &Reader, pattern: Node, names: &mut HashSet<String>) {
    each(pattern, |node, next| match node.kind() {
        "identifier" => drop(names.insert(r.text(node).into())),
        "attribute" | "subscript" | "type" | "call" => {}
        "default_parameter" | "typed_default_parameter" => next.extend(field(node, "name")),
        _ => next.extend(children(node)),
    });
}

/// The calls inside `node`. A name that is given a value there is not followed: it is not the one of the module.
fn scan(r: &mut Reader, node: Node, by: &str, class: Option<&str>) {
    let mut locals = HashSet::new();
    if node.kind() == "function_definition" {
        each(node, |at, next| {
            match at.kind() {
                "parameters" | "lambda_parameters" | "as_pattern_target" => bind(r, at, &mut locals),
                "assignment" | "for_statement" | "for_in_clause" => {
                    field(at, "left").into_iter().for_each(|to| bind(r, to, &mut locals));
                }
                "named_expression" => field(at, "name").into_iter().for_each(|to| bind(r, to, &mut locals)),
                "function_definition" | "class_definition" if at != node => {
                    field(at, "name").into_iter().for_each(|to| bind(r, to, &mut locals));
                }
                _ => {}
            }
            next.extend(children(at));
        });
    }
    each(node, |at, next| {
        let called = match at.kind() {
            "call" => field(at, "function"),
            // `@cached` calls `cached`; the one of `@route("/")` is found below.
            "decorator" => children(at).into_iter().find(|c| matches!(c.kind(), "identifier" | "attribute")),
            _ => None,
        };
        if let Some(name) = called.and_then(|c| path(r, c)) {
            let own = class.zip(name.strip_prefix("self.").or(name.strip_prefix("cls.")));
            match own {
                Some((class, method)) if !method.contains('.') => r.used(format!("{class}.{method}"), by, at, true),
                _ if locals.contains(first(&name)) => {}
                _ => r.used(name, by, at, true),
            }
        }
        next.extend(children(at));
    });
}

/// `a.b.c`, when it is only names.
fn path(r: &Reader, mut node: Node) -> Option<String> {
    let mut parts = vec![];
    while node.kind() == "attribute" {
        parts.push(r.text(field(node, "attribute")?));
        node = field(node, "object")?;
    }
    (node.kind() == "identifier").then(|| parts.push(r.text(node)))?;
    parts.reverse();
    Some(parts.join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Parsed {
        parse(text)
    }

    #[test]
    fn finds_symbols_and_methods() {
        let p = of(
            "import os\nLIMIT = 3\nLIMIT = 4\n\n@cached\ndef pay(a):\n    x = 1\n\nclass Cart(Base):\n    size = 1\n    def total(self): pass\n    async def _go(self): pass\n\nif LIMIT:\n    def late(): pass\n",
        );
        assert_eq!(p.problem, None);
        let seen: Vec<_> = p.symbols.iter().map(|s| (s.name.as_str(), s.kind, s.line, s.exported)).collect();
        use Kind::*;
        assert_eq!(
            seen,
            [
                ("LIMIT", Variable, 2, true),
                ("pay", Function, 6, true),
                ("Cart", Class, 9, true),
                ("Cart.total", Method, 11, true),
                ("Cart._go", Method, 12, false),
                ("late", Function, 15, true),
            ]
        );
    }

    #[test]
    fn reads_every_form_of_import() {
        let p = of(
            "import a.b, c as d\nfrom .x import (y, z as w)\nfrom .. import k\nfrom m import *\nif TYPE_CHECKING:\n    from t import T\nelse:\n    from u import U\ndef f():\n    import late\n",
        );
        let seen: Vec<String> = p
            .imports
            .iter()
            .map(|i| {
                format!(
                    "{} {} {}={}{}",
                    i.line,
                    i.from,
                    i.locals[0],
                    i.names[0],
                    if i.type_only { " type" } else { "" }
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                "1 a.b a.b=*",
                "1 c d=*",
                "2 .x y=y",
                "2 .x w=z",
                "3 .. k=k",
                "4 m *=*",
                "6 t T=T type",
                "8 u U=U",
                "10 late late=*"
            ]
        );
    }

    #[test]
    fn calls_by_name_and_not_through_a_value() {
        let p = of(
            "def go(run, *rest):\n    run()\n    pay(tax())\n    shop.cart.add()\n    x = make()\n    x.send()\n    [f(i) for f in rest]\n\nclass A:\n    def one(self):\n        self.two()\n        self.db.save()\n\n@route('/')\ndef page(): pass\n\ngo(1)\n",
        );
        let seen: Vec<String> = p.uses.iter().map(|u| format!("{}:{}>{}", u.line, u.by, u.name)).collect();
        assert_eq!(
            seen,
            ["3:go>pay", "3:go>tax", "4:go>shop.cart.add", "5:go>make", "11:A.one>A.two", "14:page>route", "17:>go"]
        );
    }

    #[test]
    fn a_broken_file_says_where_and_goes_on() {
        let p = of("def ok(): pass\n\ndef (:\n");
        assert!(p.problem.is_some_and(|w| w.contains("line 3")));
        assert_eq!(p.symbols[0].name, "ok");
        // As deep as it wants.
        assert!(of(&"(".repeat(200_000)).problem.is_some());
    }
}
