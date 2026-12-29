//! Masks secrets, personal data (LGPD) and the user's own terms before text leaves the machine.
use fancy_regex::{Captures, Regex, RegexBuilder};
use phx_base::{env, paths};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

#[derive(Debug, PartialEq)]
pub struct Redaction {
    pub text: String,
    pub count: usize,
}

/// What a match becomes.
enum To {
    /// `${1}` is the first group.
    Template(&'static str),
    Call(fn(&Captures) -> String),
}

struct Rule {
    re: Regex,
    to: To,
}

const NAMES: &str = "password|passwd|pwd|senha|secret|token|api[_-]?key|access[_-]?key|secret[_-]?key|private[_-]?key";
/// Code that only reads a secret: there is no value there to hide.
const READS: &str = r"(?:process\.env|import\.meta|os\.(?:environ|getenv)|Bun\.env)\b";
const SCHEME: &str = r"(?:Bearer|Basic|Token)\b";

/// A constant pattern. The limit is high because a long paste is normal; reaching it hides the text (see `replace`).
fn compile(pattern: &str) -> Regex {
    RegexBuilder::new(pattern).backtrack_limit(50_000_000).build().expect("a constant pattern")
}

// Repetitions before a fixed text are bounded (or left out): without a limit, a long paste would freeze the chat.
// Names never start right after ‹, which would mask the marks left by the rules above them.
// Order matters: specific secrets before the generic key/value rules.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let quoted =
        |q: char| format!(r#"(?i)((?<!‹)(?:{NAMES})["']?\s*[:=]\s*){q}(?!{SCHEME}|‹)(?:[^{q}\n\\]|\\.){{3,}}{q}"#);
    let rules: Vec<(String, To)> = vec![
        // Pasted without its end, only the key's own lines go: what the user wrote below stays.
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----|(?:\s*[\w+/=]{16,})*)".into(), To::Template("‹PRIVATE_KEY›")),
        (r"\beyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]{8,}".into(), To::Template("‹JWT›")),
        (r#"(?i)\b(authorization["']?\s*[:=]\s*["']?)(bearer|basic|token)\s+[\w.~+/=-]{8,}"#.into(), To::Template("${1}${2} ‹TOKEN›")),
        (r"\b(Bearer|Basic|Token)\s+[\w.~+/=-]{8,}".into(), To::Template("${1} ‹TOKEN›")),
        (
            r"\b(?:sk-[\w-]{20,}|[sr]k_(?:live|test)_\w{16,}|gh[pousr]_\w{20,}|github_pat_\w{20,}|npm_\w{30,}|nvapi-[\w-]{20,}|xox[abpr]-[\w-]{10,}|AKIA[0-9A-Z]{16}|AIza[\w-]{35}|glpat-[\w-]{20,})".into(),
            To::Template("‹KEY›"),
        ),
        // Up to the last @: a password may have one.
        (r#"(?i)\b([a-z][a-z0-9+.-]{0,20}://)([^:\s/@"'`]*):([^\s/"'`]+)@"#.into(), To::Template("${1}${2}:‹PASSWORD›@")),
        (r#"(?i)\b((?:set-)?cookie["']?\s*:\s*["']?)[^\s=;"']+=[^\n"']+"#.into(), To::Template("${1}‹SECRET›")),
        // A quoted value goes whole, under any name that ends like a secret's: dbPassword: "…".
        (quoted('"'), To::Template("${1}\"‹SECRET›\"")),
        (quoted('\''), To::Template("${1}'‹SECRET›'")),
        // DB_PASSWORD=…
        (
            format!(r#"((?<![A-Za-z‹])(?:PASSWORD|PASSWD|PWD|PASS|SENHA|SECRET|TOKEN|API_?KEY|KEY)\s*[:=][ \t]*)(?![\s"'‹]|{READS})[^\s"',;}}]{{3,}}"#),
            To::Template("${1}‹SECRET›"),
        ),
        (
            format!(r#"(?i)(["']?(?<!‹)\b(?:password|passwd|pwd|senha|secret|client_secret|token|access_token|refresh_token|api[_-]?key|access[_-]?key|authorization|cookie|set-cookie)\b["']?\s*[:=][ \t]*)(["']?)(?!{SCHEME}|‹|{READS})[^"'\s,;}}]{{3,}}\2"#),
            To::Template("${1}${2}‹SECRET›${2}"),
        ),
        // "a senha é abc123": only with a digit, so "a senha é inválida" stays.
        (r"(?i)\b((?:senha|password|token)\s+(?:é|eh|is)\s+)(?=\S*[0-9])[^\s‹]{4,}".into(), To::Template("${1}‹SECRET›")),
        (
            r#"(?i)(["']?\b(?:cpf|cnpj|rg|telefone|phone|celular|whatsapp|email|e-mail)\b["']?\s*[:=]\s*)(["']?)[^"',;}‹]{3,}?\2(?=[\s,;}]|$)"#.into(),
            To::Template("${1}${2}‹PERSONAL_DATA›${2}"),
        ),
        (r"\b[0-9]{3}\.[0-9]{3}\.[0-9]{3}-[0-9]{2}\b".into(), To::Template("‹CPF›")),
        // New ones may have letters.
        (r"\b[0-9A-Z]{2}\.[0-9A-Z]{3}\.[0-9A-Z]{3}/[0-9A-Z]{4}-[0-9]{2}\b".into(), To::Template("‹CNPJ›")),
        (
            r"(?i)\b(cpf|cnpj)(\s+(?:\S{1,3}\s+)?)(?:[0-9]{11}|[0-9]{14})\b".into(),
            To::Call(|m| format!("{}{}‹{}›", &m[1], &m[2], m[1].to_uppercase())),
        ),
        (r"\b(?:[0-9]{9}-?[0-9]{2}|[0-9]{12}-?[0-9]{2})\b".into(), To::Call(document)),
        (r"(?i)\b[\w.+-]{1,64}@[\w-]+(?:\.[\w-]+)*\.[a-z]{2,}\b".into(), To::Template("‹EMAIL›")),
        (
            r"(?:\+55\s?)?\([0-9]{2}\)\s?(?:9\s?)?[0-9]{4}[-\s]?[0-9]{4}\b|\+55\s?[0-9]{2}\s?(?:9\s?)?[0-9]{4}[-\s]?[0-9]{4}\b|\b[0-9]{2}\s9\s?[0-9]{4}-[0-9]{4}\b".into(),
            To::Template("‹PHONE›"),
        ),
        // Addresses of a private network: servers of the company or of the house. 127.0.0.1 stays.
        (
            r"(?<![0-9.])(?:10\.[0-9]{1,3}|172\.(?:1[6-9]|2[0-9]|3[01])|192\.168)\.[0-9]{1,3}\.[0-9]{1,3}(?!\.?[0-9])".into(),
            To::Template("‹IP›"),
        ),
    ];
    rules.into_iter().map(|(pattern, to)| Rule { re: compile(&pattern), to }).collect()
});

/// A CPF or CNPJ written without dots, told from any other number by its check digits.
fn document(m: &Captures) -> String {
    let digits = m[0].replace('-', "");
    match (is_document(&digits), digits.len()) {
        (false, _) => m[0].to_string(),
        (true, 11) => "‹CPF›".into(),
        (true, _) => "‹CNPJ›".into(),
    }
}

fn is_document(digits: &str) -> bool {
    let d: Vec<usize> = digits.bytes().map(|b| usize::from(b - b'0')).collect();
    if d.iter().all(|x| *x == d[0]) {
        return false;
    }
    // The highest weight: CPF counts 11..2, CNPJ restarts at 9.
    let top = if d.len() == 11 { 11 } else { 9 };
    (d.len() - 2..d.len()).all(|n| {
        let sum: usize = (0..n).map(|k| d[k] * ((n - 1 - k) % (top - 1) + 2)).sum();
        d[n] == (sum * 10) % 11 % 10
    })
}

/// Replaces every match. A text the pattern could not finish reading does not go out: better lost than leaked.
fn replace(re: &Regex, text: &str, mut with: impl FnMut(&Captures) -> Option<String>) -> Result<Redaction, ()> {
    let (mut out, mut last, mut count) = (String::new(), 0, 0);
    for found in re.captures_iter(text) {
        let m = found.map_err(|_| ())?;
        let (Some(whole), Some(masked)) = (m.get(0), with(&m)) else { continue };
        if masked == whole.as_str() {
            continue;
        }
        out.push_str(&text[last..whole.start()]);
        out.push_str(&masked);
        last = whole.end();
        count += 1;
    }
    out.push_str(&text[last..]);
    Ok(Redaction { text: out, count })
}

/// The user's own terms (company, clients, systems, domains). On this computer only: neither synced nor in the repository.
pub fn terms_file() -> PathBuf {
    paths::config().join("mask.txt")
}

const TERMS_HELP: &str = "# Names that must not leave this computer: company, clients, people, systems, domains.
# One per line, in any case. The whole word around it goes: \"acme\" also hides api.acme.com.br.
# A line may be a regular expression. Lines with # are comments.
";

/// The file, made with its explanation if it is not there.
pub fn open_terms_file() -> std::io::Result<PathBuf> {
    let file = terms_file();
    if !file.exists() {
        phx_base::files::write_private(&file, TERMS_HELP)?;
    }
    Ok(file)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn parse_terms(text: &str) -> Vec<Regex> {
    // Bounded: without a limit, one long word would freeze the chat.
    let around = |term: &str| {
        let whole_word = format!(r"(?i)[\w.-]{{0,64}}(?:{term})[\w.-]{{0,64}}");
        RegexBuilder::new(&whole_word).backtrack_limit(50_000_000).build().ok()
    };
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines
        .filter_map(|line| {
            // Not a regular expression, or one that matches anything: as written.
            let expression = Regex::new(line).ok().filter(|re| matches!(re.is_match(""), Ok(false)));
            let made = expression.and_then(|_| around(line));
            made.or_else(|| around(&regex::escape(line)))
        })
        .collect()
}

type Terms = (Option<SystemTime>, Arc<Vec<Regex>>);

fn internal_terms() -> Arc<Vec<Regex>> {
    static CACHE: LazyLock<Mutex<Terms>> = LazyLock::new(Default::default);
    let file = terms_file();
    let stamp = modified(&file);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.0 != stamp {
        *cache = (stamp, Arc::new(parse_terms(&std::fs::read_to_string(&file).unwrap_or_default())));
    }
    cache.1.clone()
}

/// Whether the word at `at` is the path of a file that exists: hidden, the model could not open it, and it sees the folder anyway.
fn in_path(text: &str, at: usize, cwd: &Path) -> bool {
    // `@src/a.ts:3:7,` is the file src/a.ts.
    static PATH: LazyLock<Regex> = LazyLock::new(|| compile(r#"^@?([^\s"'`()]*?)(?::[0-9]+)*[.,;:]?(?=[\s"'`()]|$)"#));
    let edge = |c: char| c.is_whitespace() || "\"'`()".contains(c);
    let start = text[..at].char_indices().rev().find(|(_, c)| edge(*c)).map_or(0, |(i, c)| i + c.len_utf8());
    let Ok(Some(found)) = PATH.captures(&text[start..]) else { return false };
    let word = &found[1];
    word.contains('/') && !word.contains("://") && cwd.join(paths::expand_home(word)).exists()
}

type Values = Vec<(String, String)>;

/// (value, name) of the project's .env files, longest first, so they can be masked wherever they show up.
fn env_values(cwd: &Path) -> Arc<Values> {
    type Stamp = Vec<(PathBuf, Option<SystemTime>)>;
    type Known = HashMap<PathBuf, (Stamp, Arc<Values>)>;
    static CACHE: LazyLock<Mutex<Known>> = LazyLock::new(Default::default);
    let mut stamp: Stamp = std::fs::read_dir(cwd)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name == ".env" || name.starts_with(".env.")) && !name.ends_with(".example") && !name.ends_with(".sample")
        })
        .map(|e| (e.path(), modified(&e.path())))
        .collect();
    stamp.sort();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((old, values)) = cache.get(cwd)
        && *old == stamp
    {
        return values.clone();
    }
    let texts = stamp.iter().filter_map(|(file, _)| std::fs::read(file).ok());
    let mut values: Values = texts.flat_map(|t| parse_env(&String::from_utf8_lossy(&t))).collect();
    values.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
    let values = Arc::new(values);
    cache.insert(cwd.to_path_buf(), (stamp, values.clone()));
    values
}

fn parse_env(text: &str) -> Values {
    const OBVIOUS: [&str; 7] = ["true", "false", "null", "localhost", "development", "production", "test"];
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (name, value) = line.strip_prefix("export ").unwrap_or(line).split_once('=')?;
            let name = name.trim();
            let named = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
            let value = value.trim();
            let bare = ['"', '\''].iter().find_map(|q| value.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(value);
            // Short or obvious values (ports, true, localhost) would mask half the log.
            let obvious = bare.chars().count() < 6
                || OBVIOUS.contains(&bare.to_lowercase().as_str())
                || bare.bytes().all(|b| b.is_ascii_digit());
            (named && !obvious).then(|| (bare.to_string(), name.to_string()))
        })
        .collect()
}

/// `keep_paths`: a term inside the path of a file that exists stays; only for the model of the tab, which works in that folder.
pub fn redact(text: &str, cwd: &Path, keep_paths: bool) -> Redaction {
    redact_with(text, cwd, keep_paths, &internal_terms())
}

fn redact_with(text: &str, cwd: &Path, keep_paths: bool, terms: &[Regex]) -> Redaction {
    let mut done = Redaction { text: text.to_string(), count: 0 };
    // Longest first, like the .env values: one secret may contain another.
    let mut typed = env::secrets();
    typed.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    let known = typed.iter().map(|(name, value)| (value, name, "SECRET"));
    for (value, name, kind) in known.chain(env_values(cwd).iter().map(|(value, name)| (value, name, "ENV"))) {
        let found = if value.is_empty() { 0 } else { done.text.matches(value.as_str()).count() };
        if found > 0 {
            done.text = done.text.replace(value.as_str(), &format!("‹{kind}:{name}›"));
            done.count += found;
        }
    }
    let mut pass = |re: &Regex, with: &dyn Fn(&Captures, &str) -> Option<String>| {
        let before = std::mem::take(&mut done.text);
        match replace(re, &before, |m| with(m, &before)) {
            Ok(r) => {
                done.text = r.text;
                done.count += r.count;
            }
            Err(()) => {
                done.text = "‹TEXT_TOO_COMPLEX_TO_CHECK›".into();
                done.count += 1;
            }
        }
    };
    for rule in RULES.iter() {
        pass(&rule.re, &|m, _| match rule.to {
            To::Template(template) => {
                let mut out = String::new();
                m.expand(template, &mut out);
                Some(out)
            }
            To::Call(call) => Some(call(m)),
        });
    }
    for term in terms {
        pass(term, &|m, whole| {
            let at = m.get(0)?.start();
            (!(keep_paths && in_path(whole, at, cwd))).then(|| "‹INTERNAL›".into())
        });
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, Instant};

    /// Made up. Built in pieces so that secret scanners do not flag this file.
    const L: &str = concat!("Zx9Kq2Lm8Rt4", "Vb7Np3Wd");

    fn mask(text: &str) -> Redaction {
        redact_with(text, Path::new("/nonexistent"), false, &[])
    }
    fn clean(text: &str) -> String {
        mask(text).text
    }

    #[test]
    fn masks_email_cpf_and_token() {
        let r = mask("pedido de joao@x.com.br cpf 123.456.789-09 Authorization: Bearer abcdefghijklmnop");
        for leak in ["joao@x.com.br", "123.456.789-09", "abcdefghijklmnop"] {
            assert!(!r.text.contains(leak), "{}", r.text);
        }
        assert!(r.text.contains("‹CPF›"));
        assert_eq!(r.count, 3);
    }

    #[test]
    fn never_lets_out() {
        let with_key: Vec<String> = [
            "DB_PASSWORD=@",
            "export OPENAI_API_KEY=@",
            "SECRET_KEY=\"@\"",
            "PASSWORD=$@",
            "{\"dbPassword\":\"@\"}",
            "senha: \"abc def @\"",
            "password=\"ab,@\"",
            "a senha é @",
            "redis://:@@host:6379",
            "postgres://u:p@@@host/db",
            "github_pat_@@",
            "nvapi-@@",
            "sk_live_@",
            "npm_@@",
            "sk-ant-@",
            "authorization: bearer @",
            "Cookie: a=1; sid=@",
            "-----BEGIN PRIVATE KEY-----\n@\n-----END PRIVATE KEY-----",
            "-----BEGIN PRIVATE KEY-----\n@\n",
        ]
        .iter()
        .map(|t| match *t {
            // Here some of the @ are real ones.
            "redis://:@@host:6379" => format!("redis://:{L}@host:6379"),
            "postgres://u:p@@@host/db" => format!("postgres://u:p@{L}@host/db"),
            t => t.replace('@', L),
        })
        .collect();
        let others = [
            ("password=$ecret9xyz", "ecret9xyz"),
            ("cliente 12345678909 ok", "12345678909"),
            ("cpf 12345678900", "12345678900"),
            ("11.222.333/0001-81", "222.333"),
            ("12.ABC.345/01DE-35", "ABC.345"),
            ("empresa 11222333000181", "11222333000181"),
            ("ligue 82 98765-4321", "98765-4321"),
            ("(82) 9 8765-4321", "8765-4321"),
            ("+5582987654321", "987654321"),
            ("(82) 3333-4444", "3333-4444"),
        ];
        for (text, leak) in with_key.iter().map(|t| (t.as_str(), L)).chain(others) {
            let r = mask(text);
            assert!(!r.text.contains(leak) && r.count > 0, "{text} → {}", r.text);
        }
    }

    #[test]
    fn leaves_ordinary_text_and_code_alone() {
        for text in [
            "max_tokens=4096",
            "tokenCount: 12",
            "a senha é inválida",
            "const apiKey = process.env.OPENAI_API_KEY;",
            "API_KEY=\nPORT=3000",
            "id 12345678901",
            "11111111111",
            "1735300000000",
            "2026-12-27 13:10",
            "http://localhost:3000/api?x=1",
            "basic understanding of the token economy",
        ] {
            assert_eq!(mask(text), Redaction { text: text.into(), count: 0 });
        }
    }

    #[test]
    fn keeps_what_is_around_readable() {
        assert_eq!(clean(&format!("postgres://app:{L}@db.host/loja")), "postgres://app:‹PASSWORD›@db.host/loja");
        assert_eq!(clean(&format!("DB_PASSWORD={L}\nPORT=3000")), "DB_PASSWORD=‹SECRET›\nPORT=3000");
        assert_eq!(
            clean(&format!("-----BEGIN PRIVATE KEY-----\n{L}\n\nwhat is this?")),
            "‹PRIVATE_KEY›\n\nwhat is this?"
        );
    }

    #[test]
    fn masking_twice_changes_nothing_more() {
        let once =
            clean(&format!("DB_PASSWORD={L} token: \"{L}\" cpf 123.456.789-09 (82) 98765-4321 a@b.com email: x@y.com"));
        assert_eq!(mask(&once), Redaction { text: once.clone(), count: 0 });
    }

    #[test]
    fn a_long_paste_does_not_freeze_the_chat() {
        for text in ["a".repeat(200_000), "a-".repeat(100_000), "password ".repeat(20_000), "x: 'a\\".repeat(30_000)] {
            let start = Instant::now();
            let r = redact_with(&text, Path::new("/nonexistent"), false, &parse_terms("acme"));
            assert_eq!(r.count, 0, "{}…", &text[..12]);
            assert!(start.elapsed() < Duration::from_secs(8), "{}… took {:?}", &text[..12], start.elapsed());
        }
    }

    #[test]
    fn a_typed_secret_is_masked_whole_even_when_it_contains_another() {
        env::set_secret("SHORT", "quartz");
        env::set_secret("LONG", "quartz-and-more");
        assert_eq!(clean("use quartz-and-more, not quartz"), "use ‹SECRET:LONG›, not ‹SECRET:SHORT›");
    }

    #[test]
    fn env_values_go_by_name() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".env"), "export HOST_NAME=\"wise-otter\"\nPORT=300000\nMODE=production\nTINY=abc\n")
            .unwrap();
        fs::write(dir.path().join(".env.example"), "SAMPLE=placeholder\n").unwrap();
        let mask = |t: &str| redact_with(t, dir.path(), false, &[]).text;
        assert_eq!(mask("connect to wise-otter now"), "connect to ‹ENV:HOST_NAME› now");
        assert_eq!(mask("300000 production abc placeholder"), "300000 production abc placeholder");
        fs::write(dir.path().join(".env.local"), "NEW_ONE=silver-fern\n").unwrap();
        assert_eq!(mask("silver-fern"), "‹ENV:NEW_ONE›");
    }

    #[test]
    fn the_users_own_terms() {
        let mask = |terms: &str, text: &str| redact_with(text, Path::new("/nonexistent"), false, &parse_terms(terms));
        assert_eq!(mask(TERMS_HELP, "acme and api.acme.com.br").count, 0);
        let r = mask(
            "# mine\nacme\njoão da silva\nsrv-\\d+\n",
            "ACME: api.acme.com.br caiu no srv-12, avisa João da Silva",
        );
        assert_eq!(r.text, "‹INTERNAL›: ‹INTERNAL› caiu no ‹INTERNAL›, avisa ‹INTERNAL›");
        assert_eq!(r.count, 4);
        // No regular expression, or one that matches anything: as written.
        let r = mask("acme (sp\n.*\nglobex\n", "pedido da acme (sp e da Globex hoje");
        assert_eq!(r.text, "pedido da ‹INTERNAL› e da ‹INTERNAL› hoje");
    }

    #[test]
    fn a_path_that_exists_stays_for_the_model_of_the_tab() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("acme-api");
        fs::create_dir_all(project.join("src/acme")).unwrap();
        fs::write(project.join("src/acme/a.ts"), "").unwrap();
        let shown = project.display();
        let text = format!("veja @src/acme/a.ts:3, {shown}/src e acme/nope.ts da acme");
        let terms = parse_terms("acme");
        assert_eq!(
            redact_with(&text, &project, true, &terms).text,
            format!("veja @src/acme/a.ts:3, {shown}/src e ‹INTERNAL›/nope.ts da ‹INTERNAL›")
        );
        assert!(!redact_with(&text, &project, false, &terms).text.contains("acme"));
    }

    #[test]
    fn private_addresses_go() {
        assert_eq!(clean("10.1.2.3 172.16.0.9:5432 http://192.168.0.10/x"), "‹IP› ‹IP›:5432 http://‹IP›/x");
        let stay = "127.0.0.1:3000 0.0.0.0 8.8.8.8 172.40.1.1 1.10.2.3.4 v10.2.3";
        assert_eq!(clean(stay), stay);
    }
}
