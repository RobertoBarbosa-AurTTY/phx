//! Reads Go: what is declared in the package, the imports, and every name of a package that is used, called or not.
//!
//! The files of a package use each other without an import, so in Go it is the names that tell which file needs which.
use crate::parse::{Kind, Parsed};
use crate::sitter::{Reader, children, each, field, fields, first, read};
use std::collections::HashSet;
use tree_sitter::Node;

pub fn parse(text: &str) -> Parsed {
    read(text, tree_sitter_go::LANGUAGE.into(), items)
}

fn public(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

fn items(r: &mut Reader, root: Node) {
    for node in children(root) {
        let name = |r: &Reader| field(node, "name").map(|n| r.text(n).to_string()).unwrap_or_default();
        match node.kind() {
            "import_declaration" => each(node, |at, next| {
                if at.kind() != "import_spec" {
                    return next.extend(children(at));
                }
                let Some(path) = field(at, "path").map(|p| r.text(p).trim_matches(['"', '`']).to_string()) else {
                    return;
                };
                let local = field(at, "name").map_or_else(|| package_of(&path), |n| r.text(n)).to_string();
                let names = match local.as_str() {
                    "_" => vec![],
                    "." => vec![("*".into(), "*".into())],
                    _ => vec![(local, "*".into())],
                };
                r.import(path, at, false, names);
            }),
            "function_declaration" => {
                let name = name(r);
                r.symbol(name.clone(), Kind::Function, node, public(&name));
                scan(r, node, &name, None);
            }
            "method_declaration" => {
                let method = name(r);
                let (me, owner) = receiver(r, node);
                let full = format!("{owner}.{method}");
                r.symbol(full.clone(), Kind::Method, node, public(&owner) && public(&method));
                scan(r, node, &full, me.as_deref().map(|me| (me, owner.as_str())));
            }
            "type_declaration" => {
                for spec in children(node).into_iter().filter(|c| matches!(c.kind(), "type_spec" | "type_alias")) {
                    let name = field(spec, "name").map(|n| r.text(n).to_string()).unwrap_or_default();
                    let kind = match field(spec, "type").map(|t| t.kind()) {
                        Some("struct_type") => Kind::Struct,
                        Some("interface_type") => Kind::Interface,
                        _ => Kind::Type,
                    };
                    r.symbol(name.clone(), kind, spec, public(&name));
                    scan(r, spec, &name, None);
                }
            }
            "const_declaration" | "var_declaration" => each(node, |at, next| {
                if !matches!(at.kind(), "const_spec" | "var_spec") {
                    return next.extend(children(at).into_iter().rev());
                }
                let names: Vec<_> = fields(at, "name").into_iter().filter(|n| n.kind() == "identifier").collect();
                for name in names.iter().filter(|n| r.text(**n) != "_").copied().collect::<Vec<_>>() {
                    let text = r.text(name);
                    r.symbol(text.into(), Kind::Variable, name, public(text));
                }
                let by = names.first().map(|n| r.text(*n)).unwrap_or_default();
                scan(r, at, by, None);
            }),
            _ => {}
        }
    }
}

/// The name of a package that is imported without one: the end of its path, before the version.
fn package_of(path: &str) -> &str {
    let mut parts = path.rsplit('/');
    let last = parts.next().unwrap_or(path);
    let version = last.strip_prefix('v').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if version { parts.next().unwrap_or(last) } else { last }
}

/// The name of the receiver, when it has one, and its type.
fn receiver(r: &Reader, method: Node) -> (Option<String>, String) {
    let (mut me, mut owner) = (None, String::new());
    if let Some(list) = field(method, "receiver") {
        each(list, |at, next| match at.kind() {
            "parameter_declaration" => {
                me = field(at, "name").map(|n| r.text(n).to_string());
                next.extend(field(at, "type"));
            }
            "generic_type" => next.extend(field(at, "type")),
            "type_identifier" => owner = r.text(at).into(),
            _ => next.extend(children(at)),
        });
    }
    (me, owner)
}

/// The names used inside `node`. One that is also given to a variable or a parameter there is not followed.
fn scan(r: &mut Reader, node: Node, by: &str, me: Option<(&str, &str)>) {
    let mut locals: HashSet<&str> = HashSet::new();
    // At the level of the package, what is declared is not local.
    let inside = matches!(node.kind(), "function_declaration" | "method_declaration");
    each(node, |at, next| {
        let given = match at.kind() {
            "type_parameter_declaration" => fields(at, "name"),
            "parameter_declaration" | "variadic_parameter_declaration" | "var_spec" | "const_spec" if inside => {
                fields(at, "name")
            }
            "type_spec" | "type_alias" if inside => fields(at, "name"),
            "short_var_declaration" | "range_clause" | "receive_statement" => fields(at, "left"),
            "type_switch_statement" => fields(at, "alias"),
            _ => vec![],
        };
        for name in given {
            each(name, |at, next| match at.kind() {
                "identifier" | "type_identifier" => drop(locals.insert(r.text(at))),
                "expression_list" => next.extend(children(at)),
                _ => {}
            });
        }
        next.extend(children(at));
    });
    if let Some((me, _)) = me {
        locals.insert(me);
    }
    each(node, |at, next| {
        match at.kind() {
            "call_expression" => {
                let mut called = field(at, "function");
                // `Map[int](x)`
                while let Some(f) =
                    called.filter(|f| matches!(f.kind(), "index_expression" | "type_instantiation_expression"))
                {
                    called = field(f, "operand").or(field(f, "type"));
                }
                let name = called.and_then(|f| path(r, f));
                match (name, me) {
                    (Some(name), Some((me, owner))) if name.strip_prefix(me).is_some_and(|m| m.starts_with('.')) => {
                        let method = &name[me.len() + 1..];
                        if !method.contains('.') {
                            r.used(format!("{owner}.{method}"), by, at, true);
                        }
                    }
                    (Some(name), _) if !locals.contains(first(&name)) => r.used(name, by, at, true),
                    _ => {}
                }
            }
            // `Map[int](x)` reads as a change of type; whether it is one is known where `Map` is found.
            "type_conversion_expression" => {
                let of = field(at, "type").filter(|t| t.kind() == "generic_type").and_then(|t| field(t, "type"));
                if let Some(name) = of.map(|t| r.text(t)).filter(|n| !locals.contains(first(n))) {
                    r.used(name.into(), by, at, true);
                }
            }
            "selector_expression" => {
                if let Some(name) = path(r, at).filter(|n| !locals.contains(first(n))) {
                    r.used(name, by, at, false);
                }
                return next.extend(field(at, "operand"));
            }
            "qualified_type" => return r.used(r.text(at).into(), by, at, false),
            "identifier" | "type_identifier" if !locals.contains(r.text(at)) => {
                return r.used(r.text(at).into(), by, at, false);
            }
            "composite_literal" => {
                // `T{Name: x}` names a field, and `map[K]V{Name: x}` a value of the package.
                let keys = field(at, "type").is_some_and(|t| {
                    t.kind() == "map_type" || t.kind().ends_with("array_type") || t.kind() == "slice_type"
                });
                if let Some(body) = field(at, "body").filter(|_| keys) {
                    next.extend(
                        children(body).into_iter().filter(|c| c.kind() == "keyed_element").filter_map(|k| k.child(0)),
                    );
                }
            }
            "keyed_element" => return next.extend(children(at).last().copied()),
            _ => {}
        }
        next.extend(children(at));
    });
}

/// `a.b.c`, when it is only names.
fn path(r: &Reader, mut node: Node) -> Option<String> {
    let mut parts = vec![];
    while node.kind() == "selector_expression" {
        parts.push(r.text(field(node, "field")?));
        node = field(node, "operand")?;
    }
    (node.kind() == "identifier").then(|| parts.push(r.text(node)))?;
    parts.reverse();
    Some(parts.join("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = r#"package shop

import (
	"fmt"
	db "example.com/shop/store"
	_ "example.com/shop/drivers"
	"example.com/shop/api/v2"
)

type Cart struct{ items []Item }
type Payer interface{ Pay() error }
type ID int

const (
	Max = 3
	min = 1
)

var names = map[Color]string{Red: "red"}

func (c *Cart) Total(rate int) int {
	c.sort()
	c.log.Print()
	tax := rate
	return tax(1) + round(Max) + db.Price(c.items)
}

func New() *Cart { return &Cart{Label: Default} }

func Map[T any](x T) { fmt.Println(Map[int](1), api.Go) }
"#;

    #[test]
    fn finds_what_the_package_declares() {
        let p = parse(SHOP);
        assert_eq!(p.problem, None);
        let seen: Vec<_> = p.symbols.iter().map(|s| (s.name.as_str(), s.kind, s.line, s.exported)).collect();
        use Kind::*;
        assert_eq!(
            seen,
            [
                ("Cart", Struct, 10, true),
                ("Payer", Interface, 11, true),
                ("ID", Type, 12, true),
                ("Max", Variable, 15, true),
                ("min", Variable, 16, false),
                ("names", Variable, 19, false),
                ("Cart.Total", Method, 21, true),
                ("New", Function, 28, true),
                ("Map", Function, 30, true),
            ]
        );
        let imports: Vec<_> = p.imports.iter().map(|i| (i.from.as_str(), i.locals.join(","))).collect();
        assert_eq!(
            imports,
            [
                ("fmt", "fmt".into()),
                ("example.com/shop/store", "db".into()),
                ("example.com/shop/drivers", String::new()),
                ("example.com/shop/api/v2", "api".to_string())
            ]
        );
    }

    #[test]
    fn tells_calls_uses_and_what_is_local() {
        let p = parse(SHOP);
        let of = |by: &str, call: bool| -> Vec<&str> {
            let mut all: Vec<_> =
                p.uses.iter().filter(|u| u.by == by && u.call == call).map(|u| u.name.as_str()).collect();
            all.sort_unstable();
            all
        };
        assert_eq!(of("Cart.Total", true), ["Cart.sort", "db.Price", "round"]);
        assert!(of("Cart.Total", false).contains(&"Max"));
        assert!(of("New", false).contains(&"Default") && !of("New", false).contains(&"Label"));
        assert!(of("names", false).contains(&"Red") && of("names", false).contains(&"Color"));
        assert_eq!(of("Map", true), ["Map", "fmt.Println"]);
        assert!(!of("Map", false).contains(&"T") && of("Map", false).contains(&"api.Go"));
    }
}
