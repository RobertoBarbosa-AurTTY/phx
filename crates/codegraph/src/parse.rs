//! What one file says by itself: its symbols and what it imports. It is parsed, never executed.
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Function,
    Component,
    Class,
    Interface,
    Type,
    Enum,
    Variable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: Kind,
    pub line: u32,
    pub column: u32,
    pub exported: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Import {
    pub from: String,
    pub line: u32,
    /// Erased when compiled: it binds the types, not the running program.
    pub type_only: bool,
    /// As the other file exports them; `*` is all of it.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Parsed {
    pub lines: u32,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<Import>,
    /// Why some of it could not be read.
    pub problem: Option<String>,
}

pub fn parse(path: &Path, text: &str) -> Parsed {
    let lines = Lines::of(text);
    let mut parsed = Parsed { lines: lines.starts.len() as u32, ..Parsed::default() };
    let Ok(source) = SourceType::from_path(path) else {
        parsed.problem = Some("this kind of file is not supported".into());
        return parsed;
    };
    // Plain .js often holds JSX.
    let source = if source.is_javascript() { source.with_jsx(true) } else { source };
    let allocator = Allocator::default();
    let read = Parser::new(&allocator, text, source).parse();
    parsed.problem = read.diagnostics.errors().next().map(|e| e.message.to_string());
    let jsx = matches!(path.extension().and_then(|e| e.to_str()), Some("tsx" | "jsx"));
    let mut reader = Reader { lines, jsx, parsed, exported: HashSet::new() };
    for statement in &read.program.body {
        reader.statement(statement);
    }
    reader.visit_program(&read.program);
    let Reader { mut parsed, exported, .. } = reader;
    for symbol in &mut parsed.symbols {
        symbol.exported |= exported.contains(&symbol.name);
    }
    parsed.imports.sort_by_key(|i| i.line);
    parsed
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn of(text: &'a str) -> Self {
        Self { text, starts: std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect() }
    }

    /// From 1, the column in characters.
    fn at(&self, offset: u32) -> (u32, u32) {
        let offset = offset as usize;
        let line = self.starts.partition_point(|s| *s <= offset);
        let before = self.text.get(self.starts[line - 1]..offset).unwrap_or_default();
        (line as u32, before.chars().count() as u32 + 1)
    }
}

struct Reader<'t> {
    lines: Lines<'t>,
    jsx: bool,
    parsed: Parsed,
    /// Named in an `export { … }` apart from where they are declared.
    exported: HashSet<String>,
}

impl Reader<'_> {
    fn symbol(&mut self, name: &str, kind: Kind, at: u32, exported: bool) {
        let component = self.jsx && kind == Kind::Function && name.starts_with(|c: char| c.is_ascii_uppercase());
        let kind = if component { Kind::Component } else { kind };
        let (line, column) = self.lines.at(at);
        self.parsed.symbols.push(Symbol { name: name.into(), kind, line, column, exported });
    }

    fn import(&mut self, from: &StringLiteral, at: u32, type_only: bool, names: Vec<String>) {
        let line = self.lines.at(at).0;
        self.parsed.imports.push(Import { from: from.value.display().to_string(), line, type_only, names });
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::ImportDeclaration(d) => {
                let all: &[ImportDeclarationSpecifier] = d.specifiers.as_ref().map_or(&[], |s| s.as_slice());
                let names = all.iter().map(|s| match s {
                    ImportDeclarationSpecifier::ImportSpecifier(s) => s.imported.name().to_string(),
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => "default".into(),
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => "*".into(),
                });
                let each_type = !all.is_empty()
                    && all.iter().all(
                        |s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type()),
                    );
                self.import(&d.source, d.span.start, d.import_kind.is_type() || each_type, names.collect());
            }
            Statement::ExportAllDeclaration(d) => {
                self.import(&d.source, d.span.start, d.export_kind.is_type(), vec!["*".into()]);
            }
            Statement::ExportFromDeclaration(d) => {
                let names = d.specifiers.iter().map(|s| s.local.name().to_string()).collect();
                let each_type = !d.specifiers.is_empty() && d.specifiers.iter().all(|s| s.export_kind.is_type());
                self.import(&d.source, d.span.start, d.export_kind.is_type() || each_type, names);
            }
            Statement::ExportNamedDeclaration(d) => {
                self.exported.extend(d.specifiers.iter().map(|s| s.local.name().to_string()));
            }
            Statement::ExportDeclaration(d) => self.declaration(&d.declaration, d.span.start, true),
            Statement::ExportDefaultDeclaration(d) => {
                let at = d.span.start;
                match &d.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                        self.symbol(f.id.as_ref().map_or("default", |id| id.name.as_str()), Kind::Function, at, true);
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                        self.symbol(c.id.as_ref().map_or("default", |id| id.name.as_str()), Kind::Class, at, true);
                    }
                    ExportDefaultDeclarationKind::TSInterfaceDeclaration(i) => {
                        self.symbol(&i.id.name, Kind::Interface, at, true);
                    }
                    ExportDefaultDeclarationKind::Identifier(id) => {
                        self.exported.insert(id.name.to_string());
                    }
                    _ => self.symbol("default", Kind::Variable, at, true),
                }
            }
            other => {
                if let Some(declaration) = other.as_declaration() {
                    self.declaration(declaration, declaration.span().start, false);
                }
            }
        }
    }

    fn declaration(&mut self, declaration: &Declaration, at: u32, exported: bool) {
        match declaration {
            Declaration::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    self.symbol(&id.name, Kind::Function, at, exported);
                }
            }
            Declaration::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    self.symbol(&id.name, Kind::Class, at, exported);
                }
            }
            Declaration::TSInterfaceDeclaration(i) => self.symbol(&i.id.name, Kind::Interface, at, exported),
            Declaration::TSTypeAliasDeclaration(t) => self.symbol(&t.id.name, Kind::Type, at, exported),
            Declaration::TSEnumDeclaration(e) => self.symbol(&e.id.name, Kind::Enum, at, exported),
            Declaration::VariableDeclaration(v) => {
                for one in &v.declarations {
                    let function = matches!(
                        one.init,
                        Some(Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_))
                    );
                    let kind = if function { Kind::Function } else { Kind::Variable };
                    for id in one.id.get_binding_identifiers() {
                        self.symbol(&id.name, kind, id.span.start, exported);
                    }
                }
            }
            Declaration::TSImportEqualsDeclaration(i) => {
                if let TSModuleReference::ExternalModuleReference(r) = &i.module_reference {
                    self.import(&r.expression, at, i.import_kind.is_type(), vec!["*".into()]);
                }
            }
            _ => {}
        }
    }
}

/// The imports that may be anywhere in the file. Only those with a fixed text: the others are not known without running it.
impl<'a> Visit<'a> for Reader<'_> {
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Expression::Identifier(f) = &it.callee
            && f.name == "require"
            && let [Argument::StringLiteral(from)] = it.arguments.as_slice()
        {
            self.import(from, it.span.start, false, vec!["*".into()]);
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(from) = &it.source {
            self.import(from, it.span.start, false, vec!["*".into()]);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.import(&it.source, it.span.start, true, vec!["*".into()]);
        walk::walk_ts_import_type(self, it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_symbols_where_they_are() {
        let text = "import x from 'x';\nexport function Card() { return <b/> }\nexport const useIt = () => 1;\nconst n = 1, { a, b } = x;\ninterface I {}\nexport type T = I;\nenum E { A }\nclass C {}\nexport { n, C as D };\n";
        let parsed = parse(Path::new("card.tsx"), text);
        assert_eq!(parsed.problem, None);
        let seen: Vec<_> = parsed.symbols.iter().map(|s| (s.name.as_str(), s.kind, s.line, s.exported)).collect();
        use Kind::*;
        assert_eq!(
            seen,
            [
                ("Card", Component, 2, true),
                ("useIt", Function, 3, true),
                ("n", Variable, 4, true),
                ("a", Variable, 4, false),
                ("b", Variable, 4, false),
                ("I", Interface, 5, false),
                ("T", Type, 6, true),
                ("E", Enum, 7, false),
                ("C", Class, 8, true),
            ]
        );
        assert_eq!(parsed.symbols[2].column, 7);
    }

    #[test]
    fn tells_types_from_code_in_imports() {
        let text = "import type { A } from './a';\nimport { type B } from './b';\nimport { type C, d } from './c';\nimport e, * as f from './e';\nimport './side';\nexport * from './all';\nexport { g as h } from './g';\nconst i = await import('./i');\nconst j = require('./j');\nlet k: import('./k').K;\nimport(k);\n";
        let parsed = parse(Path::new("x.ts"), text);
        assert_eq!(parsed.problem, None);
        let seen: Vec<_> =
            parsed.imports.iter().map(|i| (i.from.as_str(), i.line, i.type_only, i.names.join(","))).collect();
        let row = |from, line, type_only, names: &str| (from, line, type_only, names.to_string());
        assert_eq!(
            seen,
            [
                row("./a", 1, true, "A"),
                row("./b", 2, true, "B"),
                row("./c", 3, false, "C,d"),
                row("./e", 4, false, "default,*"),
                row("./side", 5, false, ""),
                row("./all", 6, false, "*"),
                row("./g", 7, false, "g"),
                row("./i", 8, false, "*"),
                row("./j", 9, false, "*"),
                row("./k", 10, true, "*"),
            ]
        );
    }

    #[test]
    fn a_broken_file_says_why_and_does_not_stop() {
        assert!(parse(Path::new("x.ts"), "export const = ;").problem.is_some());
        assert!(parse(Path::new("x.vue"), "<template/>").problem.is_some());
        assert_eq!(parse(Path::new("x.ts"), "").lines, 1);
    }
}
