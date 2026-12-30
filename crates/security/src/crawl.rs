//! The spider. Before the attacker can hit a site "everywhere", it maps it: every page it can reach,
//! same-origin only, bounded by a page budget and a depth, and the forms with their fields. It hands back
//! the attack surface — the endpoints with their parameters — for the probes to attack one by one. It parses
//! HTML by regex, not a browser: links that appear only after JavaScript are missed, an honest limit noted in
//! the result. Everything goes through the sender, so the scope lock still decides what is really requested.
use crate::attack::{Req, Sender};
use regex::Regex;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Endpoint {
    pub method: Method,
    /// Pathname only, e.g. /search. The query lives in `query`, so a probe can rewrite one parameter.
    pub path: String,
    /// Query parameters and the values seen, kept so a probe can send an honest baseline.
    pub query: HashMap<String, String>,
    /// Form fields for a POST (and for a GET form, these become query). Absent for a plain link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<HashMap<String, String>>,
    /// Names of `<input type=file>` fields in the form — an upload the attacker can test.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub files: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
        }
    }
}

pub struct Surface {
    pub endpoints: Vec<Endpoint>,
    pub pages: usize,
    pub seen: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Default)]
pub struct CrawlOpts {
    pub max_pages: Option<usize>,
    pub max_depth: Option<usize>,
    /// Session headers to crawl WITH (e.g. a logged-in Cookie), so the spider sees what that account sees.
    pub headers: HashMap<String, String>,
}

const DEFAULT_PAGES: usize = 40;
const DEFAULT_DEPTH: usize = 3;
const MAX_FIELDS: usize = 25;

fn same(origin: &str) -> HashMap<String, String> {
    HashMap::from([
        ("Origin".into(), origin.into()),
        ("Sec-Fetch-Site".into(), "same-origin".into()),
        ("User-Agent".into(), "phx-attacker".into()),
    ])
}

fn re(p: &str) -> Regex {
    #[allow(clippy::unwrap_used, reason = "fixed expressions, covered by the tests")]
    Regex::new(p).unwrap()
}

fn is_html(ex: &crate::attack::Exchange) -> bool {
    let ct = ex.res_headers.get("content-type").map(String::as_str).unwrap_or("");
    re(r"(?i)text/html").is_match(ct) || re(r"(?i)<html|<!doctype|<body|<form").is_match(&ex.res_body)
}

/// A stable signature so the same endpoint (same shape, any values) is kept once.
fn sig(ep: &Endpoint) -> String {
    let mut q: Vec<&String> = ep.query.keys().collect();
    q.sort();
    let b = ep.body.as_ref().map(|b| {
        let mut k: Vec<&String> = b.keys().collect();
        k.sort();
        k.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",")
    });
    format!(
        "{} {}?{}#{}",
        ep.method.as_str(),
        ep.path,
        q.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","),
        b.unwrap_or_default()
    )
}

fn query_obj(u: &Url) -> HashMap<String, String> {
    let mut o = HashMap::new();
    for (k, v) in u.query_pairs() {
        o.entry(k.into_owned()).or_insert_with(|| v.into_owned());
    }
    o
}

static LINK: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)(?:href|src|action)\s*=\s*["']([^"'#][^"']*)["']"#));
static FORM: LazyLock<Regex> = LazyLock::new(|| re(r"(?is)<form\b([^>]*)>(.*?)</form>"));
static FIELD: LazyLock<Regex> = LazyLock::new(|| re(r"(?is)<(?:input|textarea|select)\b([^>]*)>"));

fn attr(name: &str, tag: &str) -> Option<String> {
    re(&format!(r#"(?i)\b{name}\s*=\s*["']([^"']*)["']"#)).captures(tag).map(|c| c[1].to_string())
}

/// Pull the links and forms out of one page, resolved against its URL.
fn parse(html: &str, page_url: &Url, origin: &str) -> (Vec<String>, Vec<Endpoint>) {
    let mut links = vec![];
    for m in LINK.captures_iter(html) {
        let raw = m[1].trim();
        if re(r"(?i)^(mailto:|tel:|javascript:|data:)").is_match(raw) {
            continue;
        }
        if let Ok(u) = page_url.join(raw)
            && u.origin().ascii_serialization() == origin
            && (u.scheme() == "http" || u.scheme() == "https")
        {
            links.push(u.to_string());
        }
    }
    let mut forms = vec![];
    for m in FORM.captures_iter(html) {
        let tag = m.get(1).map(|g| g.as_str()).unwrap_or("");
        let inner = m.get(2).map(|g| g.as_str()).unwrap_or("");
        let method =
            if attr("method", tag).unwrap_or_default().to_uppercase() == "POST" { Method::Post } else { Method::Get };
        let Ok(action) =
            page_url.join(&attr("action", tag).filter(|a| !a.is_empty()).unwrap_or_else(|| page_url.to_string()))
        else {
            continue;
        };
        if action.origin().ascii_serialization() != origin {
            continue;
        }
        let mut fields = HashMap::new();
        let mut files = vec![];
        let mut n = 0;
        for f in FIELD.captures_iter(inner) {
            let tag = f.get(1).map(|g| g.as_str()).unwrap_or("");
            let Some(name) = attr("name", tag) else { continue };
            if fields.contains_key(&name) || files.contains(&name) {
                continue;
            }
            if re(r#"(?i)\btype\s*=\s*["']?file\b"#).is_match(tag) {
                files.push(name);
            } else {
                fields.insert(name, attr("value", tag).unwrap_or_else(|| "1".into()));
            }
            n += 1;
            if n >= MAX_FIELDS {
                break;
            }
        }
        if method == Method::Post {
            forms.push(Endpoint {
                method,
                path: action.path().into(),
                query: query_obj(&action),
                body: Some(fields),
                files,
            });
        } else {
            let mut query = query_obj(&action);
            query.extend(fields);
            forms.push(Endpoint { method: Method::Get, path: action.path().into(), query, body: None, files: vec![] });
        }
    }
    (links, forms)
}

fn path_and_query(u: &Url) -> String {
    format!("{}{}", u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default())
}

/// Walk the site from `seed` and return its attack surface. Breadth-first, same-origin, deduped by shape so
/// it does not loop, capped by a page budget. Only endpoints that take a parameter (plus the seed) are kept.
pub async fn crawl(seed: &str, send: &Sender, opts: &CrawlOpts) -> Surface {
    let max_pages = opts.max_pages.unwrap_or(DEFAULT_PAGES);
    let max_depth = opts.max_depth.unwrap_or(DEFAULT_DEPTH);
    let Ok(seed_u) = Url::parse(seed) else {
        return Surface { endpoints: vec![], pages: 0, seen: 0, notes: vec!["the seed URL is not valid".into()] };
    };
    let origin = seed_u.origin().ascii_serialization();
    let headers = || {
        let mut h = same(&origin);
        h.extend(opts.headers.clone());
        h
    };
    let mut notes = vec![];
    let mut queue: std::collections::VecDeque<(Url, usize)> = std::collections::VecDeque::from([(seed_u.clone(), 0)]);
    let mut visited = HashSet::new();
    let mut seen: HashSet<String> = HashSet::from([seed.to_string()]);
    let mut endpoints: HashMap<String, Endpoint> = HashMap::new();

    if !seed_u.query().unwrap_or_default().is_empty() {
        let ep = Endpoint {
            method: Method::Get,
            path: seed_u.path().into(),
            query: query_obj(&seed_u),
            body: None,
            files: vec![],
        };
        endpoints.insert(sig(&ep), ep);
    }

    let mut pages = 0;
    while let Some((url, depth)) = queue.pop_front() {
        if pages >= max_pages {
            break;
        }
        let key = path_and_query(&url);
        if !visited.insert(key.clone()) {
            continue;
        }
        let ex = send.send(Req { method: "GET".into(), path: key, headers: headers(), body: None }).await;
        pages += 1;
        if ex.status == 0 || !is_html(&ex) {
            continue;
        }
        let (links, forms) = parse(&ex.res_body, &url, &origin);
        for f in forms {
            endpoints.insert(sig(&f), f);
        }
        for href in links {
            seen.insert(href.clone());
            let Ok(u) = Url::parse(&href) else { continue };
            if !u.query().unwrap_or_default().is_empty() {
                let ep = Endpoint {
                    method: Method::Get,
                    path: u.path().into(),
                    query: query_obj(&u),
                    body: None,
                    files: vec![],
                };
                endpoints.insert(sig(&ep), ep);
            }
            let next = path_and_query(&u);
            if !visited.contains(&next) && depth < max_depth {
                queue.push_back((u, depth + 1));
            }
        }
    }
    if pages >= max_pages && !queue.is_empty() {
        notes.push(format!("stopped at the {max_pages}-page budget; {} more URL(s) were waiting", queue.len()));
    }
    notes.push("links that appear only after JavaScript runs are not seen (no browser).".into());
    Surface { endpoints: endpoints.into_values().collect(), pages, seen: seen.len(), notes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_up_its_links_and_forms() {
        let base = Url::parse("http://127.0.0.1:9/app").unwrap();
        let html = r#"<a href="/search?q=hi">s</a><form method="post" action="/login"><input name="user"><input name="pass" type="password"><input name="file" type="file"></form>"#;
        let (links, forms) = parse(html, &base, "http://127.0.0.1:9");
        assert!(links.iter().any(|l| l.contains("/search?q=hi")));
        assert_eq!(forms.len(), 1);
        let f = &forms[0];
        assert_eq!((f.method, f.path.as_str()), (Method::Post, "/login"));
        assert!(f.body.as_ref().unwrap().contains_key("user") && f.files == ["file"]);
    }
}
