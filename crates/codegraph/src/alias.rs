//! The other names of folders (`@/`), read from `deno.json` and, when the resolver refuses it, from `tsconfig.json`.
//! TypeScript and Deno take comments, commas in excess and repeated keys, so these files are read as the code they are.
use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, ObjectExpression, ObjectPropertyKind};
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::path::{Path, PathBuf};

pub struct Alias {
    /// The folder of the file that says it; it holds for what is inside.
    pub folder: PathBuf,
    name: String,
    to: String,
}

impl Alias {
    /// The same import seen from `folder`, when it uses this name.
    pub fn apply(&self, from: &str) -> Option<String> {
        if self.name.ends_with('/') {
            from.strip_prefix(&self.name).map(|rest| format!("{}{rest}", self.to))
        } else {
            (from == self.name).then(|| self.to.clone())
        }
    }
}

/// The last one counts when a key is repeated.
fn get<'a, 'b>(object: &'b ObjectExpression<'a>, key: &str) -> Option<&'b Expression<'a>> {
    object.properties.iter().rev().find_map(|p| match p {
        ObjectPropertyKind::ObjectProperty(p) if p.key.static_name().is_some_and(|n| n == key) => Some(&p.value),
        _ => None,
    })
}

fn object<'a, 'b>(value: Option<&'b Expression<'a>>) -> Option<&'b ObjectExpression<'a>> {
    match value? {
        Expression::ObjectExpression(o) => Some(o),
        _ => None,
    }
}

fn string(value: Option<&Expression>) -> Option<String> {
    match value? {
        Expression::StringLiteral(s) => Some(s.value.display().to_string()),
        _ => None,
    }
}

/// Those of one file. Only what stays in the project: packages and addresses are not folders.
pub fn read(file: &Path, text: &str) -> Vec<Alias> {
    let Some(folder) = file.parent() else { return vec![] };
    let allocator = Allocator::default();
    let code = format!("({text}\n)");
    let Ok(read) = Parser::new(&allocator, &code, SourceType::mjs()).parse_expression() else { return vec![] };
    let Expression::ObjectExpression(all) = read.get_inner_expression() else { return vec![] };
    let options = object(get(all, "compilerOptions"));
    let base = options.and_then(|o| string(get(o, "baseUrl"))).unwrap_or_else(|| ".".into());
    let deno = file.file_name().is_some_and(|n| n.to_string_lossy().starts_with("deno."));
    let names = if deno { object(get(all, "imports")) } else { options.and_then(|o| object(get(o, "paths"))) };
    let pairs = names.into_iter().flat_map(|o| &o.properties).filter_map(|p| {
        let ObjectPropertyKind::ObjectProperty(p) = p else { return None };
        let name = p.key.static_name()?.as_str()?.to_string();
        let to = match &p.value {
            Expression::ArrayExpression(a) => string(a.elements.first()?.as_expression())?,
            one => string(Some(one))?,
        };
        if deno {
            return to.starts_with('.').then_some((name, to));
        }
        let star = |s: &str| s.strip_suffix('*').unwrap_or(s).to_string();
        Some((star(&name), format!("./{base}/{}", star(&to))))
    });
    pairs.map(|(name, to)| Alias { folder: folder.into(), name, to }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(file: &str, text: &str, from: &str) -> Option<String> {
        read(Path::new(file), text).iter().find_map(|a| a.apply(from))
    }

    #[test]
    fn of_deno_and_of_typescript() {
        let deno = r#"{ "imports": { "@std/assert": "jsr:@std/assert@1", "@/": "./src/", "db": "./src/db.ts" } }"#;
        assert_eq!(seen("/p/deno.json", deno, "@/api/a.ts").unwrap(), "./src/api/a.ts");
        assert_eq!(seen("/p/deno.json", deno, "db").unwrap(), "./src/db.ts");
        assert_eq!(seen("/p/deno.json", deno, "@std/assert"), None);
        let ts = r#"{ "compilerOptions": { "strict": true, /* again */ "strict": false, "paths": { "@/*": ["src/*"] }, }, }"#;
        assert_eq!(seen("/p/tsconfig.json", ts, "@/a").unwrap(), "././src/a");
        assert_eq!(seen("/p/tsconfig.json", "{ broken", "@/a"), None);
    }
}
