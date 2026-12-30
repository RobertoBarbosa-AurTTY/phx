//! The attacker's guarantees, proved without a real target where possible and against a tiny local server
//! where a live request is the point. The scope lock is the one that must never break: a prod target with no
//! authorization has nothing sent to it, not even a fingerprint.
use super::*;
use crate::repeater::Scope;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn ok(body: &str, content_type: &str) -> Exchange {
    Exchange {
        method: "GET".into(),
        path: "/".into(),
        req_headers: HashMap::new(),
        req_body: None,
        status: 200,
        res_headers: HashMap::from([("content-type".into(), content_type.into())]),
        res_body: body.into(),
        ms: 1,
        error: None,
    }
}

#[test]
fn the_mode_and_the_permission_follow_the_network() {
    assert_eq!(mode_of("http://127.0.0.1:3000"), Mode::Local);
    assert_eq!(mode_of("https://example.com"), Mode::Prod);
    let local = Target {
        base: "http://127.0.0.1:3000".into(),
        url: "http://127.0.0.1:3000".into(),
        scope: Scope::default(),
        destructive: false,
        identities: vec![],
    };
    assert!(attack_allowed(&local, Impact::Rce).is_ok()); // your own copy: everything runs
    let prod = Target {
        base: "https://site.test".into(),
        url: "https://site.test".into(),
        scope: Scope { targets: vec!["site.test".into()], authorized: true },
        destructive: false,
        identities: vec![],
    };
    assert!(attack_allowed(&prod, Impact::Read).is_ok());
    assert!(attack_allowed(&prod, Impact::Write).is_err()); // write/rce still needs destructive
}

#[tokio::test]
async fn a_prod_target_without_authorization_gets_nothing_sent() {
    let sent = Arc::new(AtomicUsize::new(0));
    let seen = sent.clone();
    let send = Sender::new(move |_req| {
        seen.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { ok("", "text/html") })
    });
    let target = Target {
        base: "https://not-mine.test".into(),
        url: "https://not-mine.test".into(),
        scope: Scope { targets: vec!["not-mine.test".into()], authorized: false },
        destructive: false,
        identities: vec![],
    };
    let mut events = vec![];
    run_attack(&target, &send, |e| events.push(e), 1, Some(5)).await;
    assert_eq!(sent.load(Ordering::SeqCst), 0, "not one request may leave to an unauthorized prod target");
    assert!(events.iter().any(|e| matches!(e, AttackEvent::Held { .. })));
    assert!(matches!(events.last(), Some(AttackEvent::Done { total: 0, probes: 0, .. })));
}

#[tokio::test]
async fn a_reflected_payload_is_judged_got_in_and_an_escaped_one_blocked() {
    let opts = ProbeOpts {
        sleep_s: 1,
        endpoints: vec![Endpoint {
            method: Method::Get,
            path: "/s".into(),
            query: HashMap::from([("q".into(), "hi".into())]),
            body: None,
            files: vec![],
        }],
        identities: vec![],
    };
    // Reflects the payload raw into HTML.
    let raw = Sender::new(|req: Req| {
        let q = req.path.split("q=").nth(1).unwrap_or("").to_string();
        Box::pin(async move { ok(&format!("<html>{}</html>", percent_decode(&q)), "text/html") })
    });
    let probe = POINT_PROBES.iter().find(|p| p.id == "reflected-xss").unwrap();
    let found = (probe.run)(&raw, "http://127.0.0.1:1", &opts).await;
    assert_eq!(found[0].verdict, Verdict::Vulnerable);
    // Escapes it: reflected but neutralized.
    let escaped = Sender::new(|req: Req| {
        let q = percent_decode(req.path.split("q=").nth(1).unwrap_or(""));
        let safe = q.replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        Box::pin(async move { ok(&format!("<html>{safe}</html>"), "text/html") })
    });
    let found = (probe.run)(&escaped, "http://127.0.0.1:1", &opts).await;
    assert_eq!(found[0].verdict, Verdict::Blocked);
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(n);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A tiny site: `/` links to `/s?q=hi`, and `/s` reflects q raw into the HTML — a real reflected XSS.
async fn vulnerable_site() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { break };
            tokio::spawn(async move {
                let mut buf = vec![0; 8192];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let target = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or("/").to_string();
                let body = if let Some(q) = target.strip_prefix("/s?q=") {
                    format!("<html>you searched {}</html>", percent_decode(q))
                } else {
                    "<html><a href=\"/s?q=hi\">search</a></html>".to_string()
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-type: text/html\r\ncontent-length: {}\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(&[head.as_bytes(), body.as_bytes()].concat()).await;
            });
        }
    });
    url
}

#[tokio::test]
async fn against_a_running_site_it_maps_the_surface_and_proves_the_reflection() {
    let base = vulnerable_site().await;
    let target = Target {
        base: base.clone(),
        url: base.clone(),
        scope: Scope::default(),
        destructive: false,
        identities: vec![],
    };
    let send = raw_sender(target.clone(), Duration::from_secs(5));
    let mut events = vec![];
    run_attack(&target, &send, |e| events.push(e), 1, Some(10)).await;

    let surface = events
        .iter()
        .find_map(|e| if let AttackEvent::Surface { endpoints, .. } = e { Some(*endpoints) } else { None });
    assert!(surface.unwrap_or(0) >= 1, "the crawler should find the /s?q endpoint");
    let xss = events.iter().find_map(|e| match e {
        AttackEvent::Finding { finding } if finding.probe == "reflected-xss" => Some(finding.clone()),
        _ => None,
    });
    let xss = xss.expect("a reflected-xss finding");
    assert_eq!(xss.verdict, Verdict::Vulnerable);
    assert_eq!(xss.verified, Some(true), "re-running the probe gets in again, so it is verified");
    assert!(!xss.proof.is_empty(), "the proof carries the request and response");
    // The headers probe runs on every target and the site sends no CSP.
    assert!(events.iter().any(|e| matches!(e, AttackEvent::Finding { finding } if finding.probe == "security-headers" && finding.verdict == Verdict::Vulnerable)));
}

#[test]
fn a_raw_request_splits_into_method_path_headers_and_body() {
    let req =
        parse_raw_request("POST /api/x?q=1 HTTP/1.1\nHost: h\nContent-Type: application/json\n\n{\"a\":1}").unwrap();
    assert_eq!((req.method.as_str(), req.path.as_str()), ("POST", "/api/x?q=1"));
    assert_eq!(req.headers.get("Content-Type").map(String::as_str), Some("application/json"));
    assert_eq!(req.body.as_deref(), Some("{\"a\":1}"));
    // A GET with no blank line has no body, and the method is upper-cased.
    let get = parse_raw_request("get /only").unwrap();
    assert_eq!((get.method.as_str(), get.body), ("GET".to_string().as_str(), None));
    assert!(parse_raw_request("").is_err());
}

#[tokio::test]
async fn the_workbench_sends_one_request_and_honours_the_scope_lock() {
    let base = vulnerable_site().await;
    let target = Target {
        base: base.clone(),
        url: base.clone(),
        scope: Scope::default(),
        destructive: false,
        identities: vec![],
    };
    let req = parse_raw_request(&format!("GET /s?q=bench-7f3 HTTP/1.1\nHost: {}\n", &base[7..])).unwrap();
    let ex = send_once(&target, req, Duration::from_secs(5)).await;
    assert_eq!(ex.status, 200);
    assert!(ex.res_body.contains("bench-7f3"), "the reflected value comes back in the body");

    // A prod host that is not in scope gets nothing sent: the exchange carries the refusal, not an answer.
    let prod = Target {
        base: "https://not-mine.test".into(),
        url: "https://not-mine.test".into(),
        scope: Scope::default(),
        destructive: false,
        identities: vec![],
    };
    let blocked = send_once(&prod, parse_raw_request("GET /").unwrap(), Duration::from_secs(5)).await;
    assert_eq!(blocked.status, 0);
    assert!(blocked.error.unwrap_or_default().contains("out of scope"));
}

#[test]
fn the_grid_tells_got_in_blocked_untested_and_not_applicable() {
    use super::{Cover, Endpoint, Method, Verdict, build_coverage, route_key};
    use std::collections::HashSet;
    let ep = |m: Method, path: &str, q: &[(&str, &str)]| Endpoint {
        method: m,
        path: path.into(),
        query: q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        body: None,
        files: vec![],
    };
    let finding = |probe: &str, verdict: Verdict, method: &str, path: &str| crate::attack::AttackFinding {
        probe: probe.into(),
        title: probe.into(),
        severity: crate::scanners::Severity::High,
        verdict,
        impact: crate::attack::Impact::Read,
        cwe: vec![],
        what: String::new(),
        reading: String::new(),
        proof: vec![crate::attack::Exchange {
            method: method.into(),
            path: path.into(),
            req_headers: Default::default(),
            req_body: None,
            status: 200,
            res_headers: Default::default(),
            res_body: String::new(),
            ms: 0,
            error: None,
        }],
        verified: None,
    };
    let search = ep(Method::Get, "/search", &[("q", "x")]);
    let orders = ep(Method::Get, "/api/orders/1", &[("id", "1")]);
    let home = ep(Method::Get, "/", &[]);
    let endpoints = [search.clone(), orders, home];
    // SQL and XSS were sent at /search; Access at /api/orders/1. SQL got in at /search.
    let hits: HashSet<(String, String)> =
        [("sqli-error", "GET /search"), ("reflected-xss", "GET /search"), ("broken-access", "GET /api/orders/1")]
            .iter()
            .map(|(p, k)| ((*p).to_string(), (*k).to_string()))
            .collect();
    let findings = [finding("sqli-error", Verdict::Vulnerable, "GET", "/search?q=x'")];
    let cov = build_coverage(&endpoints, &hits, &findings);
    let col = |c: &str| cov.columns.iter().position(|x| x == c).unwrap();
    let row = |path: &str| cov.routes.iter().position(|r| r.path == path).unwrap();
    assert_eq!(cov.cells[row("/search")][col("SQL")], Cover::GotIn);
    assert_eq!(cov.cells[row("/search")][col("XSS")], Cover::Blocked);
    assert_eq!(cov.cells[row("/search")][col("SSRF")], Cover::Untested); // applies, never sent
    assert_eq!(cov.cells[row("/search")][col("Upload")], Cover::Na); // GET, no sense
    assert_eq!(cov.cells[row("/api/orders/1")][col("Access")], Cover::Blocked);
    assert_eq!(cov.cells[row("/api/orders/1")][col("SQL")], Cover::Untested);
    assert_eq!(cov.cells[row("/")][col("SQL")], Cover::Na); // no parameter
    assert_eq!(route_key("get", "/a?b=1"), "GET /a");
}
