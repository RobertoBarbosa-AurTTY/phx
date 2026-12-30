//! The three read-only tools of the audit and how their JSON becomes findings. Each tool is run exactly as the user could
//! run it (see `audit`), so every finding is reproducible. Tool output is data, never instructions, and a scanner can be
//! wrong: a finding is a lead to confirm, not a verdict.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScannerId {
    Secrets,
    Deps,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pkg {
    pub name: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
    pub dev: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
}

/// The code around a line, masked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Context {
    pub from: u32,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub scanner: ScannerId,
    /// The tool's own rule id (RuleID, GHSA/CVE, check_id): what to grep to learn more.
    pub rule: String,
    pub severity: Severity,
    pub title: String,
    /// "app.js:5" for code, "lodash@4.17.4" for a dependency.
    #[serde(rename = "where")]
    pub where_: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The package or the matched snippet, masked.
    pub evidence: String,
    /// CVEs, CWEs, advisory ids.
    pub refs: Vec<String>,
    /// Stable across runs, so the same flaw is one subject.
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
    /// The advisory points to CISA's catalogue of flaws used in real attacks.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub exploited: bool,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pkg: Option<Pkg>,
    /// For a dependency: when the flaw applies, in the advisory's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

pub struct Scanner {
    pub id: ScannerId,
    pub label: &'static str,
    /// One line: what this tool looks for.
    pub finds: &'static str,
    pub bin: &'static str,
    /// How to install it, shown when the binary is missing.
    pub install: &'static str,
    /// argv after the binary, for a target folder; writes JSON to stdout, or to the file in `report_to`.
    pub args: fn(&str) -> Vec<String>,
    /// When set, the tool writes its JSON to this path instead of stdout.
    pub report_to: Option<fn(&str) -> Vec<String>>,
    /// Turns the tool's JSON into findings; never fails on a shape it does not know.
    pub parse: fn(&str) -> Vec<Finding>,
}

pub const SCANNERS: [Scanner; 3] = [SECRETS, DEPS, CODE];

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(ToString::to_string).collect()
}

fn re(pattern: &str) -> Regex {
    #[allow(clippy::unwrap_used, reason = "fixed expressions, covered by the tests")]
    Regex::new(pattern).unwrap()
}

/// The first sentence of a text.
fn sentence(text: &str) -> String {
    let end = re(r"[.!?]\s").find(text).map_or(text.len(), |m| m.start() + 1);
    text[..end].trim().to_string()
}

fn arr(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

pub const SECRETS: Scanner = Scanner {
    id: ScannerId::Secrets,
    label: "Secrets",
    finds: "a key, token or password committed to git",
    bin: "gitleaks",
    install: if cfg!(windows) { "scoop install gitleaks" } else { "pacman -S gitleaks" },
    // --redact so the raw output never carries the secret itself; the user sees it only by running it locally.
    args: |target| {
        args(&["detect", "--source", target, "--report-format", "json", "--no-banner", "--redact", "--exit-code", "0"])
    },
    report_to: Some(|path| args(&["--report-path", path])),
    parse: |stdout| {
        let Some(start) = stdout.find('[') else { return vec![] };
        let Ok(raw) = serde_json::from_str::<Value>(&stdout[start..]) else { return vec![] };
        arr(&raw)
            .iter()
            .map(|f| {
                let (file, line) = (text(&f["File"]), f["StartLine"].as_u64().unwrap_or(0) as u32);
                let rule = text(&f["RuleID"]);
                let description = text(&f["Description"]);
                Finding {
                    scanner: ScannerId::Secrets,
                    rule: if rule.is_empty() { "secret".into() } else { rule.clone() },
                    severity: Severity::High,
                    title: sentence(if description.is_empty() { "Secret committed to git" } else { &description }),
                    where_: format!("{file}:{line}"),
                    file: Some(file.clone()),
                    line: (line > 0).then_some(line),
                    evidence: text(&f["Match"]).trim().to_string(),
                    refs: Some(rule.clone()).filter(|r| !r.is_empty()).into_iter().collect(),
                    key: Some(text(&f["Fingerprint"]))
                        .filter(|s| !s.is_empty())
                        .unwrap_or(format!("{file}:{line}:{rule}")),
                    message: Some(description),
                    commit: Some(text(&f["Commit"])).filter(|c| !c.is_empty()),
                    confidence: None,
                    exploited: false,
                    links: vec![],
                    pkg: None,
                    affected: None,
                    context: None,
                }
            })
            .collect()
    },
};

pub const DEPS: Scanner = Scanner {
    id: ScannerId::Deps,
    label: "Dependencies",
    finds: "a dependency with a known vulnerability (CVE/GHSA)",
    bin: "osv-scanner",
    install: if cfg!(windows) { "scoop install osv-scanner" } else { "pacman -S osv-scanner" },
    // Offline: the vulnerability databases come here and are compared here, so no dependency name leaves the machine.
    args: |target| {
        args(&[
            "scan",
            "source",
            "--offline",
            "--download-offline-databases",
            "--format",
            "json",
            "--recursive",
            target,
        ])
    },
    report_to: None,
    parse: parse_deps,
};

fn parse_deps(stdout: &str) -> Vec<Finding> {
    let Ok(raw) = serde_json::from_str::<Value>(stdout) else { return vec![] };
    let mut out = vec![];
    for result in arr(&raw["results"]) {
        let path = result["source"]["path"].as_str().map(ToString::to_string);
        for p in arr(&result["packages"]) {
            let pkg = &p["package"];
            let (name, version) = (text(&pkg["name"]), text(&pkg["version"]));
            let by_id: std::collections::HashMap<String, &Value> =
                arr(&p["vulnerabilities"]).iter().map(|v| (text(&v["id"]), v)).collect();
            let groups = arr(&p["dependency_groups"]);
            let dev = !groups.is_empty() && groups.iter().all(|g| g.as_str().is_some_and(|g| g.starts_with("dev")));
            // One group is one advisory cluster (an id and its aliases): avoid a finding per alias.
            for g in arr(&p["groups"]) {
                let id = arr(&g["ids"]).first().map(text).unwrap_or_default();
                let empty = Value::Null;
                let v = by_id.get(&id).copied().unwrap_or(&empty);
                let cwe: Vec<String> = arr(&v["database_specific"]["cwe_ids"]).iter().map(text).collect();
                let fixed = fixed_version(v, &name, &version);
                let links: Vec<String> = arr(&v["references"])
                    .iter()
                    .filter_map(|r| r["url"].as_str().filter(|u| u.starts_with("http")).map(ToString::to_string))
                    .collect();
                // Pictures out: showing one would call someone else's server.
                let details =
                    re(r"!\[[^\]]*\](\([^)]*\)|\[[^\]]*\])").replace_all(&text(&v["details"]), "").into_owned();
                let summary = text(&v["summary"]);
                let aliases: Vec<String> = arr(&g["aliases"]).iter().map(text).collect();
                let mut refs: Vec<String> = aliases.into_iter().chain([id.clone()]).filter(|s| !s.is_empty()).collect();
                refs.dedup();
                refs.extend(cwe);
                out.push(Finding {
                    scanner: ScannerId::Deps,
                    rule: if id.is_empty() { "vuln".into() } else { id.clone() },
                    severity: cvss_band(g["max_severity"].as_str()),
                    title: sentence(&if summary.is_empty() {
                        format!("{name} has a known vulnerability")
                    } else {
                        summary.clone()
                    }),
                    where_: format!("{name}@{version}"),
                    evidence: format!(
                        "{} {name}@{version}{}",
                        text(&pkg["ecosystem"]),
                        fixed.as_ref().map_or(" · no fixed version listed".into(), |f| format!(" · fixed in {f}"))
                    )
                    .trim()
                    .to_string(),
                    affected: Some(crate::report::when_affected(&details)).filter(|a| !a.is_empty()),
                    exploited: links.iter().any(|u| u.contains("cisa.gov/known-exploited")),
                    links: links.into_iter().take(3).collect(),
                    message: Some(details),
                    refs,
                    key: format!("{name}@{version}:{id}"),
                    pkg: Some(Pkg { name: name.clone(), version: version.clone(), fixed, dev, manifest: path.clone() }),
                    file: None,
                    line: None,
                    confidence: None,
                    context: None,
                    commit: None,
                });
            }
        }
    }
    out
}

pub const CODE: Scanner = Scanner {
    id: ScannerId::Code,
    label: "Code",
    finds: "an insecure pattern in the code (SQL injection, XSS, hard-coded key…)",
    bin: "semgrep",
    install: "pipx install semgrep",
    // p/default (not auto) so nothing of the code is sent: auto needs metrics on; the rules still download.
    args: |target| {
        args(&["--config=p/default", "--json", "--quiet", "--metrics=off", "--disable-version-check", target])
    },
    report_to: None,
    parse: |stdout| {
        let Ok(raw) = serde_json::from_str::<Value>(stdout) else { return vec![] };
        arr(&raw["results"])
            .iter()
            .map(|r| {
                let meta = &r["extra"]["metadata"];
                let line = r["start"]["line"].as_u64().map(|l| l as u32).filter(|l| *l > 0);
                let path = text(&r["path"]);
                let lines = text(&r["extra"]["lines"]);
                let rule = text(&r["check_id"]).rsplit('.').next().unwrap_or("rule").to_string();
                let message = text(&r["extra"]["message"]);
                let severity = match r["extra"]["severity"].as_str() {
                    Some("ERROR") => Severity::High,
                    Some("INFO") => Severity::Low,
                    _ => Severity::Medium,
                };
                let refs: Vec<String> = arr(&meta["cwe"]).iter().chain(arr(&meta["owasp"])).map(text).collect();
                let links: Vec<String> = arr(&meta["references"])
                    .iter()
                    .filter_map(|u| u.as_str().filter(|u| u.starts_with("http")).map(ToString::to_string))
                    .take(3)
                    .collect();
                Finding {
                    scanner: ScannerId::Code,
                    severity,
                    title: sentence(if message.is_empty() { &rule } else { &message }),
                    where_: format!("{path}:{}", line.map_or("?".into(), |l| l.to_string())),
                    file: Some(path.clone()),
                    line,
                    // "requires login" is semgrep redacting a registry rule's snippet: read it from disk instead.
                    evidence: if re(r"(?i)requires login").is_match(&lines) {
                        String::new()
                    } else {
                        lines.trim().to_string()
                    },
                    refs,
                    key: format!("{path}:{}:{rule}", line.unwrap_or(0)),
                    message: Some(message),
                    confidence: match meta["confidence"].as_str() {
                        Some("LOW") => Some(Confidence::Low),
                        Some("MEDIUM") => Some(Confidence::Medium),
                        Some("HIGH") => Some(Confidence::High),
                        _ => None,
                    },
                    rule,
                    links,
                    exploited: false,
                    pkg: None,
                    affected: None,
                    context: None,
                    commit: None,
                }
            })
            .collect()
    },
};

/// The first fixed version for the installed one: an advisory lists one range per line of versions.
fn fixed_version(vulnerability: &Value, name: &str, version: &str) -> Option<String> {
    let mut fixes = vec![];
    for a in arr(&vulnerability["affected"]) {
        if a["package"]["name"].as_str() != Some(name) {
            continue;
        }
        for r in arr(&a["ranges"]) {
            if r["type"].as_str() == Some("GIT") {
                continue;
            }
            let mut from = "0".to_string();
            for e in arr(&r["events"]) {
                if let Some(introduced) = e["introduced"].as_str() {
                    from = introduced.to_string();
                } else if let Some(fixed) = e["fixed"].as_str()
                    && crate::report::compare_versions(&from, version) <= std::cmp::Ordering::Equal
                    && crate::report::compare_versions(version, fixed) == std::cmp::Ordering::Less
                {
                    fixes.push(fixed.to_string());
                }
            }
        }
    }
    fixes.sort_by(|a, b| crate::report::compare_versions(a, b));
    fixes.into_iter().next()
}

/// A CVSS base score (0–10) to a band; unknown stays medium, never silently low.
pub fn cvss_band(score: Option<&str>) -> Severity {
    let Some(n) = score.and_then(|s| s.parse::<f64>().ok()) else { return Severity::Medium };
    match n {
        n if n >= 9.0 => Severity::Critical,
        n if n >= 7.0 => Severity::High,
        n if n >= 4.0 => Severity::Medium,
        n if n > 0.0 => Severity::Low,
        _ => Severity::Info,
    }
}

/// The same rule can match twice on one line: that is one flaw.
pub fn dedupe(findings: Vec<Finding>) -> Vec<Finding> {
    let mut seen = std::collections::HashSet::new();
    findings
        .into_iter()
        .filter(|f| {
            seen.insert(format!("{} {}", f.key, f.pkg.as_ref().and_then(|p| p.manifest.clone()).unwrap_or_default()))
        })
        .collect()
}

static AKIA: LazyLock<Regex> = LazyLock::new(|| re(r"\b(AKIA|ASIA)[A-Z0-9]{8,}"));
static TOKENS: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(sk_live|sk_test|rk_live|xox[baprs]|ghp|gho|github_pat|glpat)[-_][A-Za-z0-9-]{6,}"));
static PRIVATE_KEY: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?s)-----BEGIN[^-]+PRIVATE KEY-----.*?(-----END[^-]+PRIVATE KEY-----|$)"));
static LONG: LazyLock<Regex> = LazyLock::new(|| re(r#"(^|["'=:\s])([A-Za-z0-9+/_-]{32,})(["'\s]|$)"#));

/// Hides anything that looks like a real secret, so a finding (which may sync) never carries one.
pub fn mask_secret(text: &str) -> String {
    let text = AKIA.replace_all(text, "$1…REDACTED");
    let text = TOKENS.replace_all(&text, "$1…REDACTED");
    let text = PRIVATE_KEY.replace_all(&text, "-----BEGIN PRIVATE KEY----- …REDACTED");
    LONG.replace_all(&text, |c: &regex::Captures| format!("{}{}…REDACTED{}", &c[1], &c[2][..4], &c[3])).into_owned()
}

/// Worst first, then by where.
pub fn by_severity(a: &Finding, b: &Finding) -> std::cmp::Ordering {
    a.severity.cmp(&b.severity).then_with(|| a.where_.cmp(&b.where_))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_masked_wherever_its_shape_shows() {
        assert_eq!(mask_secret("key AKIAABCDEFGH1234567 end"), "key AKIA…REDACTED end");
        assert_eq!(mask_secret("t=ghp_abcdef123456 x"), "t=ghp…REDACTED x");
        assert!(mask_secret("x = 'abcdefghijklmnopqrstuvwxyz012345' y").contains("abcd…REDACTED"));
    }

    #[test]
    fn each_tool_turns_its_own_json_into_findings() {
        let secrets = (SECRETS.parse)(
            r#"{"findings":1}[{"RuleID":"aws","Description":"AWS key. Rotate it.","File":"a.ts","StartLine":4,"Match":"x","Fingerprint":"fp"}]"#,
        );
        assert_eq!(
            (secrets[0].rule.as_str(), secrets[0].title.as_str(), secrets[0].where_.as_str()),
            ("aws", "AWS key.", "a.ts:4")
        );
        let deps = r#"{"results":[{"source":{"path":"a/bun.lock"},"packages":[{"package":{"name":"lodash","version":"4.17.4","ecosystem":"npm"},"dependency_groups":["dev"],"vulnerabilities":[{"id":"GHSA-x","summary":"Prototype pollution.","details":"bad","references":[{"url":"https://cisa.gov/known-exploited"}],"affected":[{"package":{"name":"lodash"},"ranges":[{"type":"SEMVER","events":[{"introduced":"0"},{"fixed":"4.17.11"}]}]}],"database_specific":{"cwe_ids":["CWE-1321"]}}],"groups":[{"ids":["GHSA-x"],"aliases":["CVE-1"],"max_severity":"9.8"}]}]}]}"#;
        let deps = parse_deps(deps);
        let pkg = deps[0].pkg.as_ref().unwrap();
        assert_eq!(
            (deps[0].severity, pkg.fixed.as_deref(), pkg.dev, deps[0].exploited),
            (Severity::Critical, Some("4.17.11"), true, true)
        );
        assert!(deps[0].refs.contains(&"CVE-1".to_string()) && deps[0].refs.contains(&"CWE-1321".to_string()));
        let code = (CODE.parse)(
            r#"{"results":[{"check_id":"rules.sqli","path":"a.py","start":{"line":9},"extra":{"message":"SQL from input. Bad.","severity":"ERROR","lines":"q = ...","metadata":{"cwe":["CWE-89"],"confidence":"HIGH"}}}]}"#,
        );
        assert_eq!(
            (code[0].rule.as_str(), code[0].severity, code[0].confidence),
            ("sqli", Severity::High, Some(Confidence::High))
        );
        assert_eq!(dedupe((CODE.parse)(r#"{"results":[{"check_id":"a.b","path":"p","start":{"line":1}},{"check_id":"a.b","path":"p","start":{"line":1}}]}"#)).len(), 1);
        assert!((DEPS.parse)("not json").is_empty());
    }
}
