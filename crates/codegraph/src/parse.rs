//! What one file says by itself: its symbols, what it imports and what it calls. It is parsed, never executed.
//! The shapes are of every language; the reader here is the one of TypeScript and JavaScript.
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_semantic::{ScopeFlags, Scoping, SemanticBuilder};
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
    Method,
    Struct,
    Trait,
    Module,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    /// A method has the name of its type before it: `Cart.total`.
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
    /// How each of `names` is called here, in the same order. Empty when it gets no name; `*` when they come loose.
    pub locals: Vec<String>,
}

/// A name of another place that is used here, with `.` between its parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Use {
    pub name: String,
    /// The symbol it is in; empty when it is in none.
    pub by: String,
    pub line: u32,
    /// Or only named, which is kept where that alone tells that a file needs another.
    pub call: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Parsed {
    pub lines: u32,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<Import>,
    pub uses: Vec<Use>,
    /// The symbol that `export default` gives.
    pub default: Option<String>,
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
    let scoping = SemanticBuilder::new().build(&read.program).semantic.into_scoping();
    let mut reader = Reader { lines, jsx, parsed, exported: HashSet::new(), scoping, by: String::new() };
    for statement in &read.program.body {
        reader.statement(statement);
    }
    reader.visit_program(&read.program);
    let Reader { mut parsed, exported, .. } = reader;
    for symbol in &mut parsed.symbols {
        symbol.exported |= exported.contains(&symbol.name);
    }
    parsed.imports.sort_by_key(|i| i.line);
    let mut seen = HashSet::new();
    parsed.uses.retain(|u| seen.insert((u.by.clone(), u.name.clone())));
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
    /// Tells a name of the file from one that a function gave to something else.
    scoping: Scoping,
    /// The symbol that is being read.
    by: String,
}

impl Reader<'_> {
    fn symbol(&mut self, name: &str, kind: Kind, at: u32, exported: bool) {
        let component = self.jsx && kind == Kind::Function && name.starts_with(|c: char| c.is_ascii_uppercase());
        let kind = if component { Kind::Component } else { kind };
        let (line, column) = self.lines.at(at);
        self.parsed.symbols.push(Symbol { name: name.into(), kind, line, column, exported });
    }

    fn import(&mut self, from: &StringLiteral, at: u32, type_only: bool, names: Vec<(String, String)>) {
        let line = self.lines.at(at).0;
        let (names, locals) = names.into_iter().unzip();
        self.parsed.imports.push(Import { from: from.value.display().to_string(), line, type_only, names, locals });
    }

    /// `name` is called, when it is one of the file and not of a function in it.
    fn called(&mut self, name: &IdentifierReference, member: Option<&str>, at: u32) {
        let symbol = name.reference_id.get().and_then(|r| self.scoping.get_reference(r).symbol_id());
        if symbol.is_some_and(|s| self.scoping.symbol_scope_id(s) == self.scoping.root_scope_id()) {
            let name = member.map_or_else(|| name.name.to_string(), |m| format!("{}.{m}", name.name));
            self.parsed.uses.push(Use { name, by: self.by.clone(), line: self.lines.at(at).0, call: true });
        }
    }

    fn callee(&mut self, callee: &Expression, at: u32) {
        match callee.without_parentheses() {
            Expression::Identifier(name) => self.called(name, None, at),
            Expression::StaticMemberExpression(m) => {
                if let Expression::Identifier(of) = &m.object {
                    self.called(of, Some(m.property.name.as_str()), at);
                }
            }
            _ => {}
        }
    }

    /// Reads what is inside of the symbol `name`, when it is one of the file and not of a function in it.
    fn inside(&mut self, name: Option<&str>, read: impl FnOnce(&mut Self)) {
        let name = name.filter(|n| self.by.is_empty() && self.parsed.symbols.iter().any(|s| s.name == **n));
        let Some(name) = name else { return read(self) };
        self.by = name.into();
        read(self);
        self.by.clear();
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::ImportDeclaration(d) => {
                let all: &[ImportDeclarationSpecifier] = d.specifiers.as_ref().map_or(&[], |s| s.as_slice());
                let names = all.iter().map(|s| match s {
                    ImportDeclarationSpecifier::ImportSpecifier(s) => {
                        (s.imported.name().to_string(), s.local.name.to_string())
                    }
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                        ("default".into(), s.local.name.to_string())
                    }
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => ("*".into(), s.local.name.to_string()),
                });
                let each_type = !all.is_empty()
                    && all.iter().all(
                        |s| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type()),
                    );
                self.import(&d.source, d.span.start, d.import_kind.is_type() || each_type, names.collect());
            }
            Statement::ExportAllDeclaration(d) => {
                let local = d.exported.as_ref().map_or_else(|| "*".into(), |e| e.name().to_string());
                self.import(&d.source, d.span.start, d.export_kind.is_type(), vec![("*".into(), local)]);
            }
            Statement::ExportFromDeclaration(d) => {
                let names = d.specifiers.iter();
                let names = names.map(|s| (s.local.name().to_string(), s.exported.name().to_string())).collect();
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
                        let name = f.id.as_ref().map_or("default", |id| id.name.as_str());
                        self.symbol(name, Kind::Function, at, true);
                        self.parsed.default = Some(name.into());
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                        let name = c.id.as_ref().map_or("default", |id| id.name.as_str());
                        self.symbol(name, Kind::Class, at, true);
                        self.parsed.default = Some(name.into());
                    }
                    ExportDefaultDeclarationKind::TSInterfaceDeclaration(i) => {
                        self.symbol(&i.id.name, Kind::Interface, at, true);
                    }
                    ExportDefaultDeclarationKind::Identifier(id) => {
                        self.exported.insert(id.name.to_string());
                        self.parsed.default = Some(id.name.to_string());
                    }
                    _ => {
                        self.symbol("default", Kind::Variable, at, true);
                        self.parsed.default = Some("default".into());
                    }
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
                    self.import(&r.expression, at, i.import_kind.is_type(), vec![("*".into(), i.id.name.to_string())]);
                }
            }
            _ => {}
        }
    }
}

/// The calls, and the imports that may be anywhere in the file. Of these, only those with a fixed text: the others are not known without running it.
impl<'a> Visit<'a> for Reader<'_> {
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Expression::Identifier(f) = &it.callee
            && f.name == "require"
            && let [Argument::StringLiteral(from)] = it.arguments.as_slice()
        {
            self.import(from, it.span.start, false, vec![("*".into(), String::new())]);
        }
        self.callee(&it.callee, it.span.start);
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        self.callee(&it.callee, it.span.start);
        walk::walk_new_expression(self, it);
    }

    /// `<Card/>` is how a component is called.
    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        match &it.name {
            JSXElementName::IdentifierReference(name) => self.called(name, None, it.span.start),
            JSXElementName::MemberExpression(m) => {
                if let JSXMemberExpressionObject::IdentifierReference(of) = &m.object {
                    self.called(of, Some(m.property.name.as_str()), it.span.start);
                }
            }
            _ => {}
        }
        walk::walk_jsx_opening_element(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.inside(it.id.as_ref().map(|id| id.name.as_str()), |r| walk::walk_function(r, it, flags));
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        self.inside(it.id.as_ref().map(|id| id.name.as_str()), |r| walk::walk_class(r, it));
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        let name = it.id.get_binding_identifiers().first().map(|id| id.name.as_str());
        self.inside(name, |r| walk::walk_variable_declarator(r, it));
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        self.inside(Some("default"), |r| walk::walk_export_default_declaration(r, it));
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(from) = &it.source {
            self.import(from, it.span.start, false, vec![("*".into(), String::new())]);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.import(&it.source, it.span.start, true, vec![("*".into(), String::new())]);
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
    fn calls_of_what_the_file_has_and_not_of_a_local_name() {
        let text = "import { a, b } from './x';\nimport * as shop from './shop';\nexport function Page({ b }) {\n  a(1); b(); shop.pay(); fetch('x');\n  const go = () => a(2);\n  go();\n  return <Card on={new Date()}><shop.Item/></Card>;\n}\nconst Card = () => new Store();\nclass Store { save() { a(); this.save(); } }\nexport default () => Page();\nPage();\n";
        let parsed = parse(Path::new("x.tsx"), text);
        assert_eq!(parsed.problem, None);
        let seen: Vec<_> = parsed.uses.iter().map(|u| format!("{}:{}>{}", u.line, u.by, u.name)).collect();
        assert_eq!(
            seen,
            [
                "4:Page>a",
                "4:Page>shop.pay",
                "7:Page>Card",
                "7:Page>shop.Item",
                "9:Card>Store",
                "10:Store>a",
                "11:default>Page",
                "12:>Page"
            ]
        );
        assert_eq!(parsed.default.as_deref(), Some("default"));
    }

    #[test]
    fn a_broken_file_says_why_and_does_not_stop() {
        assert!(parse(Path::new("x.ts"), "export const = ;").problem.is_some());
        assert!(parse(Path::new("x.vue"), "<template/>").problem.is_some());
        assert_eq!(parse(Path::new("x.ts"), "").lines, 1);
    }
}
