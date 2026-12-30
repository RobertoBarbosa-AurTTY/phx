//! Layer 2 of phx's security workbench: the ATTACKER. It does not read the code; it sends real HTTP requests
//! to a RUNNING target and tries to break in, then shows the exact request and response as proof. A probe
//! never trusts the source: it tries the attack and reports what actually happened — `vulnerable` (it got
//! through), `blocked` (the target refused, shown so you see it was really tried), or `inconclusive`.
//! "Blocked" is evidence the defence held this time, never a clean bill of health.
//!
//! Two modes, decided by the network, not by a prompt (see [`repeater`] for the scope lock):
//! - local — a loopback target is your own copy: every attack may run, destructive ones included.
//! - prod  — any other host runs only when it is listed AND the scope is authorized (written authorization).
//!   There, an attack that writes or runs code needs `destructive` on top.
//!
//! Nothing here calls a model. The sender speaks HTTP so a probe can set Host, Origin and Sec-Fetch-* as a
//! real attacker (or a DNS-rebinding page) would. The sender is injected so the engine stays testable.
use crate::crawl::{Endpoint, Method, Surface, crawl};
use crate::repeater::{Scope, host_port, in_scope, is_loopback};
use crate::scanners::{Severity, mask_secret};
use futures_util::future::BoxFuture;
use reqwest::Url;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What an attack costs if it works: read of data, a write to the target, or code running on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Impact {
    Read,
    Write,
    Rce,
}

impl Impact {
    fn label(self) -> &'static str {
        match self {
            Impact::Read => "read",
            Impact::Write => "write",
            Impact::Rce => "rce",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Vulnerable,
    Blocked,
    Inconclusive,
}

/// One request sent and its answer: the proof a person can replay by hand. Bodies are masked and capped.
#[derive(Clone, Debug, Serialize)]
pub struct Exchange {
    pub method: String,
    pub path: String,
    #[serde(rename = "reqHeaders")]
    pub req_headers: HashMap<String, String>,
    #[serde(rename = "reqBody", skip_serializing_if = "Option::is_none")]
    pub req_body: Option<String>,
    pub status: u16,
    #[serde(rename = "resHeaders")]
    pub res_headers: HashMap<String, String>,
    #[serde(rename = "resBody")]
    pub res_body: String,
    pub ms: u128,
    /// The request never left (out of scope) or failed at the socket; `status` is 0 then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttackFinding {
    pub probe: String,
    pub title: String,
    pub severity: Severity,
    pub verdict: Verdict,
    pub impact: Impact,
    pub cwe: Vec<String>,
    /// What the attack tries and what getting through would mean.
    pub what: String,
    /// The engine's reading of THIS result, marked as interpretation, never fact.
    pub reading: String,
    /// The requests that make the case, in order.
    pub proof: Vec<Exchange>,
    /// Set when a vulnerable finding was re-run and still got in — confirmed, not a one-off fluke.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
}

/// A request a probe asks the sender to make. `path` may be relative to the target base or absolute.
#[derive(Clone, Debug)]
pub struct Req {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Option<String>,
}

type SendFut = BoxFuture<'static, Exchange>;

/// An HTTP client that honours the scope lock and lets a probe set any header, Host included. Injected so a
/// test can feed canned answers in place of a live target.
#[derive(Clone)]
pub struct Sender(Arc<dyn Fn(Req) -> SendFut + Send + Sync>);

impl Sender {
    pub fn new(f: impl Fn(Req) -> SendFut + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
    pub async fn send(&self, req: Req) -> Exchange {
        (self.0)(req).await
    }
}

#[derive(Clone, Debug, Default)]
pub struct Identity {
    /// A label for the account, e.g. "alice" or "admin".
    pub name: String,
    /// The headers that make a request act as this account, e.g. { Cookie: "session=…" }.
    pub headers: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct Target {
    /// Origin of the running target, e.g. http://127.0.0.1:3000.
    pub base: String,
    /// The full URL the user gave, path and query included. Generic probes attack ITS endpoint.
    pub url: String,
    pub scope: Scope,
    /// Allow attacks that write or run code. Loopback copies allow them anyway.
    pub destructive: bool,
    /// Logged-in sessions to test access control with (IDOR/BOLA). Empty = no access testing.
    pub identities: Vec<Identity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Local,
    Prod,
}

/// A target URL split into what the CLI and the tab need: its origin, the full URL, and "host:port".
pub struct Parsed {
    pub origin: String,
    pub full: String,
    pub host_port: String,
}

/// Parses a target URL (already carrying a scheme). Err when it is not a valid http/https URL.
pub fn parse_url(raw: &str) -> Result<Parsed, String> {
    let url = Url::parse(raw).map_err(|_| "not a valid URL".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("only http and https targets".into());
    }
    Ok(Parsed { origin: url.origin().ascii_serialization(), full: url.to_string(), host_port: host_port(&url) })
}

pub fn mode_of(base: &str) -> Mode {
    let loopback = Url::parse(base).ok().and_then(|u| u.host_str().map(is_loopback)).unwrap_or(false);
    if loopback { Mode::Local } else { Mode::Prod }
}

/// May a probe of this impact run against this target? Loopback (your copy) allows everything. A prod target
/// must be authorized for anything, and authorized AND destructive to write or run code.
pub fn attack_allowed(target: &Target, impact: Impact) -> Result<(), String> {
    if mode_of(&target.base) == Mode::Local {
        return Ok(());
    }
    if !target.scope.authorized {
        return Err("prod target without written authorization (scope not authorized)".into());
    }
    if impact != Impact::Read && !target.destructive {
        return Err(format!("a {} attack on a prod target needs the destructive opt-in", impact.label()));
    }
    Ok(())
}

const RES_CAP: usize = 64 * 1024;

fn flatten(headers: &reqwest::header::HeaderMap) -> HashMap<String, String> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (k, v) in headers {
        out.entry(k.as_str().to_lowercase()).or_default().push(v.to_str().unwrap_or_default().to_string());
    }
    out.into_iter().map(|(k, v)| (k, v.join(", "))).collect()
}

/// An HTTP client that honours the scope lock. Redirects are not followed, so the proof is the exact answer
/// to the exact request, and a probe may set Host and Origin that `fetch` would forbid.
pub fn raw_sender(target: Target, timeout: Duration) -> Sender {
    let base = target.base.clone();
    let scope = target.scope.clone();
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string());
    Sender::new(move |req: Req| {
        let (base, scope, client) = (base.clone(), scope.clone(), client.clone());
        Box::pin(async move {
            let started = Instant::now();
            let mut ex = Exchange {
                method: req.method.clone(),
                path: req.path.clone(),
                req_headers: req.headers.clone(),
                req_body: req.body.clone(),
                status: 0,
                res_headers: HashMap::new(),
                res_body: String::new(),
                ms: 0,
                error: None,
            };
            let url = match Url::options().base_url(Url::parse(&base).ok().as_ref()).parse(&req.path) {
                Ok(u) => u,
                Err(_) => {
                    ex.error = Some("the path is not a valid URL".into());
                    return ex;
                }
            };
            if let Err(reason) = in_scope(url.as_str(), &scope) {
                ex.error = Some(format!("out of scope: {reason}"));
                return ex;
            }
            let client = match client {
                Ok(c) => c,
                Err(e) => {
                    ex.error = Some(e);
                    return ex;
                }
            };
            let method = reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET);
            let mut headers = reqwest::header::HeaderMap::new();
            for (k, v) in &req.headers {
                if let (Ok(name), Ok(value)) =
                    (reqwest::header::HeaderName::from_bytes(k.as_bytes()), reqwest::header::HeaderValue::from_str(v))
                {
                    headers.insert(name, value);
                }
            }
            let mut builder = client.request(method, url).headers(headers);
            if let Some(body) = req.body.clone() {
                builder = builder.body(body);
            }
            match builder.send().await {
                Ok(res) => {
                    ex.status = res.status().as_u16();
                    ex.res_headers = flatten(res.headers());
                    let bytes = res.bytes().await.unwrap_or_default();
                    ex.res_body = String::from_utf8_lossy(&bytes[..bytes.len().min(RES_CAP)]).into_owned();
                }
                Err(e) => ex.error = Some(if e.is_timeout() { "timed out".into() } else { e.to_string() }),
            }
            ex.ms = started.elapsed().as_millis();
            ex
        })
    })
}

/// Hides secrets and private content in the proof before it is shown or synced.
fn clean(mut e: Exchange) -> Exchange {
    e.res_body = mask_secret(&e.res_body).chars().take(4000).collect();
    e.req_body = e.req_body.map(|b| mask_secret(&b));
    e
}

/// A raw HTTP request typed by hand in the workbench, split into parts. The first line is
/// "METHOD path [HTTP/x]"; header lines (`Key: value`) follow until a blank line; the rest is the body. The
/// Host line is kept for the record but the base decides the real host, so a typo there cannot change scope.
pub fn parse_raw_request(text: &str) -> Result<Req, String> {
    let text = text.replace("\r\n", "\n");
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    let mut words = first.split_whitespace();
    let method = words.next().ok_or("the first line needs a method and a path")?.to_uppercase();
    let path = words.next().ok_or("the first line needs a path, e.g. GET /api/x")?.to_string();
    let mut headers = HashMap::new();
    let mut body: Option<String> = None;
    for line in lines {
        if let Some(b) = body.as_mut() {
            if !b.is_empty() {
                b.push('\n');
            }
            b.push_str(line);
        } else if line.trim().is_empty() {
            body = Some(String::new());
        } else if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    Ok(Req { method, path, headers, body: body.filter(|b| !b.is_empty()) })
}

/// One request sent by hand from the workbench: scope-locked like every probe (a prod host still needs to be
/// listed and authorized), and masked like every proof before it comes back. Nothing here runs a probe.
pub async fn send_once(target: &Target, req: Req, timeout: Duration) -> Exchange {
    clean(raw_sender(target.clone(), timeout).send(req).await)
}

pub struct ProbeOpts {
    /// Seconds a timing attack asks the target to sleep; small in tests.
    pub sleep_s: u64,
    /// The attack surface the crawler mapped.
    pub endpoints: Vec<Endpoint>,
    /// The logged-in sessions to test access control with.
    pub identities: Vec<Identity>,
}

pub struct Probe {
    pub id: &'static str,
    pub label: &'static str,
    pub impact: Impact,
    /// One line: what this probe attacks.
    pub about: &'static str,
    pub run: for<'a> fn(&'a Sender, &'a str, &'a ProbeOpts) -> BoxFuture<'a, Vec<AttackFinding>>,
}

// ── helpers shared by the probes ────────────────────────────────────────────────────────────────

fn same(origin: &str) -> HashMap<String, String> {
    HashMap::from([("Origin".into(), origin.into()), ("Sec-Fetch-Site".into(), "same-origin".into())])
}

fn get(path: impl Into<String>, origin: &str) -> Req {
    Req { method: "GET".into(), path: path.into(), headers: same(origin), body: None }
}

fn params(ep: &Endpoint) -> Vec<String> {
    ep.query.keys().chain(ep.body.iter().flat_map(|b| b.keys())).cloned().collect()
}

fn base_value(ep: &Endpoint, name: &str) -> String {
    ep.query.get(name).or_else(|| ep.body.as_ref().and_then(|b| b.get(name))).cloned().unwrap_or_default()
}

fn at(ep: &Endpoint, name: &str) -> String {
    format!("{name} in {} {}", ep.method.as_str(), ep.path)
}

fn query_string(q: &HashMap<String, String>) -> String {
    q.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect::<Vec<_>>().join("&")
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Build the request that sets ONE parameter to a payload and keeps the rest — the heart of attacking the
/// whole surface. A query parameter is rewritten in the URL; a form field, in the POST body.
fn inject(ep: &Endpoint, name: &str, value: &str, origin: &str) -> Req {
    let mut query = ep.query.clone();
    let mut body = ep.body.clone();
    if query.contains_key(name) {
        query.insert(name.into(), value.into());
    } else if let Some(b) = body.as_mut()
        && b.contains_key(name)
    {
        b.insert(name.into(), value.into());
    }
    let qs = query_string(&query);
    let path = format!("{}{}", ep.path, if qs.is_empty() { String::new() } else { format!("?{qs}") });
    if ep.method == Method::Post {
        let mut headers = same(origin);
        headers.insert("content-type".into(), "application/x-www-form-urlencoded".into());
        Req { method: "POST".into(), path, headers, body: Some(query_string(&body.unwrap_or_default())) }
    } else {
        Req { method: "GET".into(), path, headers: same(origin), body: None }
    }
}

fn points2(endpoints: &[Endpoint]) -> Vec<(Endpoint, String)> {
    endpoints.iter().flat_map(|ep| params(ep).into_iter().map(move |name| (ep.clone(), name))).collect()
}

fn no_points(probe_id: &str, label: &str, about: &str, impact: Impact, cwe: &[&str]) -> AttackFinding {
    AttackFinding {
        probe: probe_id.into(),
        title: format!("{label}: nothing to test"),
        severity: Severity::Info,
        verdict: Verdict::Inconclusive,
        impact,
        cwe: cwe.iter().map(ToString::to_string).collect(),
        what: about.into(),
        reading: "The crawler found no endpoint with a parameter to attack. Give a URL with parameters, or a site the spider can walk (links and forms), so there is a surface to test.".into(),
        proof: vec![],
        verified: None,
    }
}

fn looks_html(ex: &Exchange) -> bool {
    let ct = ex.res_headers.get("content-type").map(String::as_str).unwrap_or("");
    ct.to_lowercase().contains("text/html") || {
        let b = ex.res_body.to_lowercase();
        b.contains("<html") || b.contains("<!doctype")
    }
}

fn cwes(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

/// Small regex helpers shared by the probes; patterns are fixed, covered by the tests.
fn re(pattern: &str) -> regex::Regex {
    #[allow(clippy::unwrap_used, reason = "fixed expressions")]
    regex::Regex::new(pattern).unwrap()
}
fn re_is_match(pattern: &str, text: &str) -> bool {
    re(pattern).is_match(text)
}
fn re_cap(pattern: &str, text: &str) -> Option<String> {
    re(pattern).captures(text).map(|c| c.get(1).map_or_else(|| c[0].to_string(), |m| m.as_str().to_string()))
}

mod probes;
pub use probes::{PHX_PROBES, POINT_PROBES, SITE_PROBES, all_probes};

// ── the orchestrator ────────────────────────────────────────────────────────────────────────────

/// Attacks that write to the target or run code on it, declared so the plan is visible but not implemented.
pub const HELD_PROBES: [(&str, &str, Impact, &str); 2] = [
    (
        "mask-bypass",
        "Make a secret or private IP escape redact",
        Impact::Read,
        "feed shapes that the mask may miss and see if they come back unmasked",
    ),
    (
        "write-outside",
        "Write a file outside the project (cwd on PUT/POST)",
        Impact::Write,
        "does the save route confine where a file lands?",
    ),
];

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum AttackEvent {
    Target {
        base: String,
        mode: Mode,
    },
    Probe {
        id: String,
        label: String,
        about: String,
        impact: Impact,
    },
    Finding {
        finding: Box<AttackFinding>,
    },
    Held {
        id: String,
        label: String,
        impact: Impact,
        reason: String,
    },
    Surface {
        pages: usize,
        endpoints: usize,
        #[serde(rename = "isPhx")]
        is_phx: bool,
        notes: Vec<String>,
    },
    /// The grid of every route the crawler found against every parameter attack: tested, got in, or not reached.
    Coverage {
        coverage: Coverage,
    },
    Done {
        total: usize,
        vulnerable: usize,
        probes: usize,
    },
}

/// One cell of the coverage grid: what happened when a kind of attack met a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cover {
    /// The attack got through here.
    GotIn,
    /// Tried and refused this time (not a guarantee).
    Blocked,
    /// Tried, but the answer did not settle it.
    Unclear,
    /// Not sent here: this route was never tested for this attack.
    Untested,
    /// This attack makes no sense for this route (no parameter, wrong method).
    Na,
}

/// A route on the grid: how it is called and the parameters it takes.
#[derive(Clone, Debug, Serialize)]
pub struct Route {
    pub method: String,
    pub path: String,
    pub params: Vec<String>,
}

/// The whole grid: the routes (rows), the attack groups (columns) and a cell for each pair.
#[derive(Clone, Debug, Serialize)]
pub struct Coverage {
    pub columns: Vec<String>,
    pub routes: Vec<Route>,
    pub cells: Vec<Vec<Cover>>,
}

/// The columns of the grid: a label and the probe ids it stands for.
const GROUPS: [(&str, &[&str]); 8] = [
    ("SQL", &["sqli-error", "sqli-blind"]),
    ("XSS", &["reflected-xss", "stored-xss"]),
    ("Template", &["ssti"]),
    ("SSRF", &["ssrf"]),
    ("Access", &["broken-access"]),
    ("CSRF", &["csrf"]),
    ("Redirect", &["open-redirect"]),
    ("Upload", &["file-upload"]),
];

/// A route's identity on the grid: the method and the path, without the query that a payload changes.
fn route_key(method: &str, path: &str) -> String {
    format!("{} {}", method.to_uppercase(), path.split('?').next().unwrap_or(path))
}

/// A parameter that names or carries an object id, which the access attack needs to tamper with.
fn id_like(ep: &Endpoint) -> bool {
    params(ep).iter().any(|n| {
        let v = base_value(ep, n);
        re_is_match(r"(?i)(^|_)(id|user|order|account|invoice|number|uuid|key)s?$", n)
            || re_is_match(r"^\d+$", &v)
            || re_is_match(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-", &v)
    })
}

/// Whether an attack group even makes sense for a route, by its shape — so "not tested" is not confused with
/// "does not apply". A guess from the shape, not a test.
fn applies(group: &str, ep: &Endpoint) -> bool {
    let has_param = !ep.query.is_empty() || ep.body.as_ref().is_some_and(|b| !b.is_empty());
    match group {
        "Access" => id_like(ep),
        "CSRF" | "Upload" => ep.method == Method::Post,
        _ => has_param,
    }
}

/// Builds the grid from the routes the crawler found, the ledger of what was actually sent, and the findings.
/// Pure, so the whole truth table is pinned by tests. A route appears once; the query that varies is dropped.
pub fn build_coverage(
    endpoints: &[Endpoint],
    hits: &HashSet<(String, String)>,
    findings: &[AttackFinding],
) -> Coverage {
    let mut seen = HashSet::new();
    let rows: Vec<&Endpoint> =
        endpoints.iter().filter(|ep| seen.insert(route_key(ep.method.as_str(), &ep.path))).collect();
    let cells = rows
        .iter()
        .map(|ep| {
            let key = route_key(ep.method.as_str(), &ep.path);
            GROUPS
                .iter()
                .map(|(col, ids)| {
                    let group: Vec<&AttackFinding> =
                        findings.iter().filter(|f| ids.contains(&f.probe.as_str())).collect();
                    let got_in = group.iter().any(|f| {
                        f.verdict == Verdict::Vulnerable
                            && f.proof.iter().any(|ex| route_key(&ex.method, &ex.path) == key)
                    });
                    let tested = ids.iter().any(|id| hits.contains(&((*id).to_string(), key.clone())));
                    if got_in {
                        Cover::GotIn
                    } else if tested {
                        // The group reached this route but did not get in: refused, or it could not tell.
                        if !group.is_empty()
                            && group
                                .iter()
                                .all(|f| f.verdict == Verdict::Inconclusive && !f.title.ends_with("nothing to test"))
                        {
                            Cover::Unclear
                        } else {
                            Cover::Blocked
                        }
                    } else if applies(col, ep) {
                        Cover::Untested
                    } else {
                        Cover::Na
                    }
                })
                .collect()
        })
        .collect();
    Coverage {
        columns: GROUPS.iter().map(|(c, _)| (*c).to_string()).collect(),
        routes: rows
            .iter()
            .map(|ep| Route { method: ep.method.as_str().into(), path: ep.path.clone(), params: params(ep) })
            .collect(),
        cells,
    }
}

/// The probe running now, and the (probe, route) pairs that were really sent. The sender fills it as it goes.
type Ledger = Mutex<(String, HashSet<(String, String)>)>;

/// Wraps a sender so every request it carries is noted under the probe running now: the ledger of what was
/// really sent where, which tells a tested route from one that was never reached.
fn watched(inner: Sender, ledger: Arc<Ledger>) -> Sender {
    Sender::new(move |req| {
        if let Ok(led) = ledger.lock() {
            let (probe, _) = &*led;
            if !probe.is_empty() {
                let key = route_key(&req.method, &req.path);
                let probe = probe.clone();
                drop(led);
                if let Ok(mut led) = ledger.lock() {
                    led.1.insert((probe, key));
                }
            }
        }
        (inner.0)(req)
    })
}

/// Is this target a phx install? A phx API route answers with its refuse message to a cross-site caller, and
/// with JSON to a same-origin one. Either tells us it is phx — so detection still works when the guard is
/// broken and lets the cross-site request straight through.
async fn detect_phx(send: &Sender, origin: &str) -> bool {
    let ex = send.send(get("/api/conversations", origin)).await;
    let body = ex.res_body.to_lowercase();
    if body.contains("use phx") || body.contains("phoenix-a") {
        return true;
    }
    ex.status == 200
        && ex.res_headers.get("content-type").is_some_and(|c| c.to_lowercase().contains("application/json"))
}

/// The autonomous run: target in, full report out. It fingerprints the target, maps the whole site, then
/// attacks — site-wide probes once, phx-specific probes when it IS phx, and every parameter probe across
/// every endpoint found. Each step is emitted so a screen (or the CLI) shows the work live.
pub async fn run_attack(
    target: &Target,
    send: &Sender,
    mut emit: impl FnMut(AttackEvent),
    sleep_s: u64,
    max_pages: Option<usize>,
) {
    emit(AttackEvent::Target { base: target.base.clone(), mode: mode_of(&target.base) });

    // If we may not even read the target (a prod host with no authorization), send nothing — not even the
    // fingerprint or the crawl. Hold the whole plan, with the reason, so the user sees what would have run.
    if attack_allowed(target, Impact::Read).is_err() {
        let mut seen = std::collections::HashSet::new();
        for p in all_probes() {
            if !seen.insert(p.id) {
                continue;
            }
            let reason = attack_allowed(target, p.impact).err().unwrap_or_default();
            emit(AttackEvent::Held { id: p.id.into(), label: p.label.into(), impact: p.impact, reason });
        }
        for (id, label, impact, _) in HELD_PROBES {
            let reason = attack_allowed(target, impact).err().unwrap_or_else(|| "declared, not implemented yet".into());
            emit(AttackEvent::Held { id: id.into(), label: label.into(), impact, reason });
        }
        emit(AttackEvent::Done { total: 0, vulnerable: 0, probes: 0 });
        return;
    }

    let identities = target.identities.clone();
    let is_phx = detect_phx(send, &target.base).await;
    let crawl_opts = crate::crawl::CrawlOpts {
        max_pages,
        headers: identities.first().map(|i| i.headers.clone()).unwrap_or_default(),
        ..Default::default()
    };
    let surface: Surface = crawl(&target.url, send, &crawl_opts).await;
    emit(AttackEvent::Surface {
        pages: surface.pages,
        endpoints: surface.endpoints.len(),
        is_phx,
        notes: surface.notes.clone(),
    });

    let opts = ProbeOpts { sleep_s, endpoints: surface.endpoints, identities };
    // What each probe actually sends, under the probe's name, so the grid can tell tested from not reached.
    let ledger = Arc::new(Mutex::new((String::new(), HashSet::new())));
    let probe_send = watched(send.clone(), ledger.clone());
    let mut all_findings: Vec<AttackFinding> = vec![];
    // Site-wide, then phx-only (if phx), then every parameter probe. When it is phx, the phx command probe
    // already covers execution, so the generic one (same id) is left out to avoid a duplicate finding.
    let plan: Vec<&Probe> = SITE_PROBES
        .iter()
        .chain(if is_phx { PHX_PROBES.iter() } else { [].iter() })
        .chain(POINT_PROBES.iter().filter(|p| !(is_phx && p.id == "command-injection")))
        .collect();

    let (mut total, mut vulnerable, mut probes) = (0, 0, 0);
    for probe in plan {
        if let Err(reason) = attack_allowed(target, probe.impact) {
            emit(AttackEvent::Held { id: probe.id.into(), label: probe.label.into(), impact: probe.impact, reason });
            continue;
        }
        probes += 1;
        if let Ok(mut led) = ledger.lock() {
            led.0 = probe.id.to_string();
        }
        emit(AttackEvent::Probe {
            id: probe.id.into(),
            label: probe.label.into(),
            about: probe.about.into(),
            impact: probe.impact,
        });
        let mut findings = (probe.run)(&probe_send, &target.base, &opts).await;
        for finding in &mut findings {
            // Verification: re-run the probe for anything that got in. A real hole gets in again; a fluke does not.
            if finding.verdict == Verdict::Vulnerable {
                let again = (probe.run)(&probe_send, &target.base, &opts).await;
                finding.verified = Some(again.iter().any(|g| g.verdict == Verdict::Vulnerable));
                vulnerable += 1;
            }
            emit(AttackEvent::Finding { finding: Box::new(finding.clone()) });
            all_findings.push(finding.clone());
            total += 1;
        }
    }
    let hits = ledger.lock().map(|l| l.1.clone()).unwrap_or_default();
    emit(AttackEvent::Coverage { coverage: build_coverage(&opts.endpoints, &hits, &all_findings) });
    for (id, label, impact, _) in HELD_PROBES {
        let reason = attack_allowed(target, impact).err().unwrap_or_else(|| "declared, not implemented yet".into());
        emit(AttackEvent::Held { id: id.into(), label: label.into(), impact, reason });
    }
    emit(AttackEvent::Done { total, vulnerable, probes });
}

#[cfg(test)]
mod tests;
