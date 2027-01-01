//! What the readers of Python, Rust and Go share: walking the tree that `tree-sitter` makes of a file.
use crate::parse::{Import, Kind, Parsed, Symbol, Use};
use std::collections::HashSet;
use tree_sitter::{Language, Node, Parser};

pub struct Reader<'t> {
    text: &'t str,
    pub parsed: Parsed,
}

pub fn read<'t>(text: &'t str, language: Language, items: impl FnOnce(&mut Reader<'t>, Node)) -> Parsed {
    let lines = text.matches('\n').count() as u32 + 1;
    let mut reader = Reader { text, parsed: Parsed { lines, ..Parsed::default() } };
    let mut parser = Parser::new();
    let tree = match parser.set_language(&language) {
        Ok(()) => parser.parse(text, None),
        Err(e) => {
            reader.parsed.problem = Some(e.to_string());
            return reader.parsed;
        }
    };
    let Some(tree) = tree else {
        reader.parsed.problem = Some("it could not be parsed".into());
        return reader.parsed;
    };
    items(&mut reader, tree.root_node());
    let mut parsed = reader.parsed;
    parsed.problem = first_error(tree.root_node()).map(|line| format!("line {line} could not be read"));
    parsed.imports.sort_by_key(|i| i.line);
    // The same name used again in the same place says nothing new.
    parsed.uses.sort_by_key(|u| u.line);
    let mut seen = HashSet::new();
    parsed.uses.retain(|u| seen.insert((u.by.clone(), u.name.clone(), u.call)));
    parsed
}

fn first_error(root: Node) -> Option<u32> {
    let mut first: Option<u32> = None;
    each(root, |node, next| {
        if node.is_error() || node.is_missing() {
            let line = line_of(node);
            first = Some(first.map_or(line, |f| f.min(line)));
        } else if node.has_error() {
            next.extend(children(node));
        }
    });
    first
}

pub fn line_of(node: Node) -> u32 {
    node.start_position().row as u32 + 1
}

pub fn children(node: Node<'_>) -> Vec<Node<'_>> {
    node.children(&mut node.walk()).collect()
}

pub fn field<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    node.child_by_field_name(name)
}

pub fn fields<'a>(node: Node<'a>, name: &str) -> Vec<Node<'a>> {
    node.children_by_field_name(name, &mut node.walk()).collect()
}

/// Goes through what `enter` puts in the list, from `node` on. Without recursion: a file may nest as deep as it wants.
pub fn each<'a>(node: Node<'a>, mut enter: impl FnMut(Node<'a>, &mut Vec<Node<'a>>)) {
    let mut left = vec![node];
    while let Some(node) = left.pop() {
        enter(node, &mut left);
    }
}

impl<'t> Reader<'t> {
    pub fn text(&self, node: Node) -> &'t str {
        self.text.get(node.byte_range()).unwrap_or_default()
    }

    pub fn symbol(&mut self, name: String, kind: Kind, at: Node, exported: bool) {
        let from = at.start_byte() - at.start_position().column;
        let column = self.text.get(from..at.start_byte()).unwrap_or_default().chars().count() as u32 + 1;
        self.parsed.symbols.push(Symbol { name, kind, line: line_of(at), column, exported });
    }

    /// `names`: each name in this file, and what it is in the other.
    pub fn import(&mut self, from: String, at: Node, type_only: bool, names: Vec<(String, String)>) {
        let (locals, names) = names.into_iter().unzip();
        self.parsed.imports.push(Import { from, line: line_of(at), type_only, names, locals });
    }

    pub fn used(&mut self, name: String, by: &str, at: Node, call: bool) {
        self.parsed.uses.push(Use { name, by: by.into(), line: line_of(at), call });
    }
}

/// The first part of `a.b.c`.
pub fn first(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}
