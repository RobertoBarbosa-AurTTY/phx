//! Turns the raw findings into a report a person can act on: what each thing is, when it really affects this project, what to
//! do and how to confirm it. Many findings are one piece of work (six advisories of a package are one update), so they are
//! grouped into subjects, sorted by what to do first. Nothing here is guessed and no model is called: the text comes from the
//! advisory, from the tool's own rule, or from the short glossary below, and every subject says WHY it was placed where it is.
use crate::scanners::{Confidence, Finding, Severity};
use regex::Regex;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Fix,
    Check,
    Last,
}

pub const PRIORITIES: [(Priority, &str, &str); 3] = [
    (Priority::Fix, "Fix first", "What to do is known: do it."),
    (
        Priority::Check,
        "Confirm in the code",
        "May be real or a false alarm: each one brings the question that decides it.",
    ),
    (Priority::Last, "Look at last", "Unlikely to matter, but shown so that you decide."),
];

#[derive(Clone, Debug, Serialize)]
pub struct Topic {
    pub id: String,
    pub priority: Priority,
    /// Why it is in that priority: the reader can disagree.
    pub because: String,
    pub severity: Severity,
    pub title: String,
    /// What it is and what an attacker gets from it.
    pub what: String,
    /// What to do about it.
    pub fix: String,
    /// The question that tells a real flaw from a false alarm.
    pub confirm: String,
    pub findings: Vec<Finding>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub dir: String,
    /// One paragraph to read before anything else.
    pub summary: String,
    pub topics: Vec<Topic>,
}

struct Weakness {
    title: &'static str,
    what: &'static str,
    fix: &'static str,
    confirm: &'static str,
}

const SECRET: Weakness = Weakness {
    title: "Password or key written in the code",
    what: "Whoever can read the repository can use the key. If it is real, it must be treated as leaked, even in a private repository.",
    fix: "Revoke the key where it was created and make a new one, kept outside the code (environment variable or a vault). Deleting the line is not enough: the value stays in the git history.",
    confirm: "Is the value real, or an invented example? If it was ever real, revoke it even if it is old.",
};

/// By rule when the text only fits that rule, or by CWE number. What is not here uses the tool's own message.
fn glossary(key: &str) -> Option<Weakness> {
    Some(match key {
        "798" => SECRET,
        "89" => Weakness {
            title: "SQL built by joining text",
            what: "If text from outside goes into the query, an attacker can change the query and read, alter or delete data in the database (SQL injection).",
            fix: "Send the values as parameters (? or :name), never inside the text. Names of tables and columns cannot be parameters: accept only those of a fixed list.",
            confirm: "What is joined into the query? If it is only '?' marks or fixed names, it is a false alarm. If any part comes from a request, a file or a user, it is real.",
        },
        "79" => Weakness {
            title: "Text from outside written into the page",
            what: "An attacker can make their script run in another person's browser, with that person's session (XSS).",
            fix: "Let the template or framework escape the value; if it must be HTML, clean it with a sanitizer first.",
            confirm: "Can someone else choose this text? Send <b>test</b> on a local copy: if it shows in bold, it is real.",
        },
        "22" => Weakness {
            title: "File path built from a variable",
            what: "If the variable comes from outside, '../' in it can reach files out of the intended folder (path traversal).",
            fix: "Resolve the full path and refuse it when it is not inside the allowed folder.",
            confirm: "Who chooses the value? In a script that you run yourself, with your own names, there is no attacker. In a route that receives it from a request, it is real until it is checked.",
        },
        "78" => Weakness {
            title: "System command built from a variable",
            what: "If text from outside reaches the command, an attacker runs any program on the machine.",
            fix: "Call the program with a list of arguments, without a shell.",
            confirm: "Does it go through a shell, and can anything from outside reach the text?",
        },
        "95" | "94" => Weakness {
            title: "Text executed as code",
            what: "If text from outside gets here, the attacker runs code inside the application.",
            fix: "Replace the eval with a parser or a fixed table of options.",
            confirm: "Can any part of the text come from outside the program?",
        },
        "502" => Weakness {
            title: "Unsafe reading of serialized data",
            what: "Some formats run code while they are read: a crafted file or message takes over the process.",
            fix: "Use a data-only format, such as JSON, or the safe loader of the library.",
            confirm: "Where does the data come from? If only this program writes it, in a place that only it can change, the risk is small.",
        },
        "918" => Weakness {
            title: "Server calls an address chosen by a variable",
            what: "An attacker can make the server open internal addresses that they cannot reach themselves (SSRF).",
            fix: "Accept only addresses of a fixed list, and check again after redirects.",
            confirm: "Can someone outside choose the address?",
        },
        "dynamic-urllib-use-detected" => Weakness {
            title: "Address opened from a variable",
            what: "urllib also opens file://: whoever chooses the address could read files of the machine.",
            fix: "Check that the address starts with http:// or https:// before opening it.",
            confirm: "Where does the address come from? Fixed in the code or in your own configuration, there is no attacker.",
        },
        "detect-non-literal-regexp" => Weakness {
            title: "Regular expression built from a variable",
            what: "A malicious pattern can freeze the process while it is evaluated, and nobody else is served (ReDoS).",
            fix: "Use a fixed pattern, or escape the variable before putting it in the pattern.",
            confirm: "Who chooses the text of the pattern? If it comes from a constant of the code, it is a false alarm.",
        },
        "gcm-no-tag-length" => Weakness {
            title: "Encryption with a missing check",
            what: "The data is encrypted, but part of the verification is left to the default. In AES-GCM, accepting a short tag makes it easier to forge a message.",
            fix: "State the tag length ({ authTagLength: 16 }) when creating the decipher, and refuse a tag of another size.",
            confirm: "Can someone else change the encrypted text before it is read? Is the size of the tag checked anywhere before?",
        },
        "319" => Weakness {
            title: "Request without encryption (http://)",
            what: "Whoever is on the network path can read and change what goes through, including passwords.",
            fix: "Use https://.",
            confirm: "Does the request leave the machine? To localhost or a local socket, it does not matter.",
        },
        "wildcard-postmessage-configuration" => Weakness {
            title: "Message sent to any site",
            what: "postMessage with '*' delivers the message to whatever page is in that window, even one that you did not expect.",
            fix: "Put the exact origin in place of '*'.",
            confirm: "Does the message carry something private? A command such as 'pause the video' does not leak anything.",
        },
        "incomplete-sanitization" => Weakness {
            title: "Replaces only the first occurrence",
            what: "replace() with a text changes only the first match. If it is there to clean dangerous characters, the second one gets through.",
            fix: "Use replaceAll(), or a regular expression with the g flag.",
            confirm: "Is this replacement a protection, or just formatting?",
        },
        "unsafe-formatstring" => Weakness {
            title: "Variable in the text of a log",
            what: "Someone who controls the value can forge or confuse lines of the log. It gives no access to the system.",
            fix: "Use a fixed text as the first argument and pass the values after it.",
            confirm: "Does the value come from outside, and does someone rely on this log?",
        },
        _ => return None,
    })
}

fn cwe_of(f: &Finding) -> String {
    f.refs.iter().find_map(|r| re(r"^CWE-(\d+)").captures(r).map(|c| c[1].to_string())).unwrap_or_default()
}

pub fn is_secret(f: &Finding) -> bool {
    f.scanner == crate::scanners::ScannerId::Secrets || cwe_of(f) == "798"
}

pub fn in_test(f: &Finding) -> bool {
    let path = f.file.as_deref().unwrap_or_default();
    re(r"(?i)(^|/)(tests?|__tests__|spec|e2e|fixtures?|__mocks__)/|[._](test|spec)\.\w+$|(^|/)test_[^/]+\.py$")
        .is_match(path)
}

fn re(pattern: &str) -> Regex {
    #[allow(clippy::unwrap_used, reason = "fixed expressions, covered by the tests")]
    Regex::new(pattern).unwrap()
}

fn parts(v: &str) -> Vec<i64> {
    re(r"^v").replace(v, "").split(['.', '+', '-']).map(|n| n.parse().unwrap_or(0)).collect()
}

/// Compares the numbers of two versions, enough to pick the fix of the line in use.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let order = x.get(i).copied().unwrap_or(0).cmp(&y.get(i).copied().unwrap_or(0));
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

fn worst(list: &[Finding]) -> Severity {
    list.iter().map(|f| f.severity).min().unwrap_or(Severity::Info)
}

fn unique(list: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter().filter(|s| seen.insert(s.clone())).collect()
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn serious(severity: Severity) -> bool {
    matches!(severity, Severity::Critical | Severity::High)
}

fn dependency(id: String, findings: Vec<Finding>) -> Topic {
    let pkg = findings[0].pkg.clone().unwrap_or_default();
    let (name, version) = (pkg.name, pkg.version);
    let flaws = unique(findings.iter().map(|f| f.rule.clone())).len();
    let severity = worst(&findings);
    let dev = findings.iter().all(|f| f.pkg.as_ref().is_some_and(|p| p.dev));
    let exploited = findings.iter().any(|f| f.exploited);
    let unfixed =
        unique(findings.iter().filter(|f| f.pkg.as_ref().is_none_or(|p| p.fixed.is_none())).map(|f| f.rule.clone()));
    let mut targets: Vec<String> = findings.iter().filter_map(|f| f.pkg.as_ref()?.fixed.clone()).collect();
    targets.sort_by(|a, b| compare_versions(a, b));
    let target = targets.last().cloned();
    let files = unique(findings.iter().filter_map(|f| f.pkg.as_ref()?.manifest.clone()));
    let major = target.as_ref().is_some_and(|t| parts(t).first() != parts(&version).first());
    let serious = serious(severity);
    let priority = if exploited || (serious && !dev) { Priority::Fix } else { Priority::Check };
    let because = if exploited {
        format!(
            "Its advisory points to CISA's list of flaws already used in real attacks.{}",
            if dev { " It is a development tool, so the danger is on the machine of whoever runs it." } else { "" }
        )
    } else if dev {
        "It is a development tool: it does not go to production with the system.".into()
    } else if serious {
        "It is a dependency of the system, with a flaw rated high or critical.".into()
    } else {
        "It is a dependency of the system, with a flaw of medium or low severity.".into()
    };
    let fix = [
        target.as_ref().map_or(String::new(), |t| {
            format!(
                "Update {name} to {t} or newer{}{}.",
                if files.is_empty() { String::new() } else { format!(" ({})", files.join(", ")) },
                if flaws > 1 && unfixed.is_empty() {
                    format!(": one update closes all {flaws}")
                } else {
                    String::new()
                }
            )
        }),
        if unfixed.is_empty() {
            String::new()
        } else {
            format!(
                "No fixed version is listed for {}: avoid the affected feature or replace the package.",
                unfixed.join(", ")
            )
        },
        if major {
            "It changes the major version, so something may stop working: read its migration notes and run the tests."
                .into()
        } else {
            String::new()
        },
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    Topic {
        id,
        priority,
        because,
        severity,
        title: target.map_or(format!("{name} {version} has no fixed version yet"), |t| format!("Update {name} from {version} to {t}")),
        what: format!("{name} {version} has {}. Having the package is not the same as being exposed: each flaw below says when it applies.", count(flaws, "published flaw")),
        fix,
        confirm: "Does the project use the feature that each flaw describes? Even if not, updating is usually cheaper than proving it.".into(),
        findings,
    }
}

fn pattern(id: String, findings: Vec<Finding>) -> Topic {
    let first = &findings[0];
    let secret = is_secret(first);
    let known = if secret { Some(SECRET) } else { glossary(&first.rule).or_else(|| glossary(&cwe_of(first))) };
    let real: Vec<&Finding> = findings.iter().filter(|f| !in_test(f)).collect();
    let severity = worst(&findings);
    let sure = real.iter().any(|f| f.confidence == Some(Confidence::High));
    let (priority, because): (Priority, String) = if real.is_empty() {
        (
            Priority::Last,
            format!(
                "It is only in test files{}.",
                if secret { ", where keys are usually invented" } else { ", which do not run in production" }
            ),
        )
    } else if secret {
        (Priority::Fix, "A key outside the tests: if it is real, anyone with the code can use it.".into())
    } else if matches!(severity, Severity::Low | Severity::Info) {
        (Priority::Last, "The tool itself rates it as low severity.".into())
    } else if serious(severity) && sure {
        (Priority::Fix, "High severity, and the rule rarely raises a false alarm.".into())
    } else if real.iter().all(|f| f.confidence == Some(Confidence::Low)) {
        (Priority::Check, "The rule declares low confidence: it recognizes the shape of the code, but does not know where the value comes from.".into())
    } else {
        (Priority::Check, "The tool sees the pattern, not whether an attacker can reach it.".into())
    };
    Topic {
        id,
        priority,
        because,
        severity,
        title: known.as_ref().map_or_else(|| first.title.clone(), |k| k.title.into()),
        what: known
            .as_ref()
            .map_or_else(|| first.message.clone().unwrap_or_else(|| first.title.clone()), |k| k.what.into()),
        fix: known
            .as_ref()
            .map_or_else(|| "Follow the tool's own explanation and the links below.".into(), |k| k.fix.to_string()),
        confirm: known.as_ref().map_or_else(
            || "Can someone outside control the value that gets to this line?".into(),
            |k| k.confirm.to_string(),
        ),
        findings,
    }
}

fn order(priority: Priority) -> usize {
    [Priority::Fix, Priority::Check, Priority::Last].iter().position(|p| *p == priority).unwrap_or(0)
}

pub fn build_report(dir: &str, findings: Vec<Finding>) -> Report {
    let mut groups: BTreeMap<String, Vec<Finding>> = BTreeMap::new();
    for f in findings.iter() {
        let id = match &f.pkg {
            Some(pkg) => format!("deps:{}@{}", pkg.name, pkg.version),
            None if is_secret(f) => format!("secret:{}", if in_test(f) { "test" } else { "code" }),
            None => format!("code:{}", f.rule),
        };
        groups.entry(id).or_default().push(f.clone());
    }
    let mut topics: Vec<Topic> = groups
        .into_iter()
        .map(|(id, list)| if list[0].pkg.is_some() { dependency(id, list) } else { pattern(id, list) })
        .collect();
    topics.sort_by(|a, b| {
        order(a.priority)
            .cmp(&order(b.priority))
            .then(a.severity.cmp(&b.severity))
            .then(b.findings.len().cmp(&a.findings.len()))
            .then(a.title.cmp(&b.title))
    });
    let n = |p: Priority| topics.iter().filter(|t| t.priority == p).count();
    let summary = if topics.is_empty() {
        "These checks found nothing. It does not mean that the system is safe: they do not test logic, permissions or the running system.".into()
    } else {
        format!(
            "{} in {}: {} to fix first, {} to confirm in the code, {} to look at last.{}",
            count(findings.len(), "finding"),
            count(topics.len(), "subject"),
            n(Priority::Fix),
            n(Priority::Check),
            n(Priority::Last),
            if n(Priority::Fix) > 0 { format!(" Start with: {}.", topics[0].title) } else { String::new() }
        )
    };
    Report { dir: dir.into(), summary, topics }
}

/// The part of an advisory that says who is affected; without such a section, its first paragraph.
pub fn when_affected(details: &str) -> String {
    let lines: Vec<&str> = details.split('\n').collect();
    let heading = |l: &str| re(r"^(#{1,6})\s+(.*)$").captures(l).map(|c| (c[1].len(), c[2].to_string()));
    for wanted in [r"(?i)affected|am i|conditions", r"(?i)impact"] {
        let want = re(wanted);
        let Some(at) = lines.iter().position(|l| want.is_match(&heading(l).map(|h| h.1).unwrap_or_default())) else {
            continue;
        };
        let level = heading(lines[at]).map_or(0, |h| h.0);
        let end = lines.iter().enumerate().position(|(i, l)| i > at && heading(l).is_some_and(|h| h.0 <= level));
        let body: Vec<&str> =
            lines[at + 1..end.unwrap_or(lines.len())].iter().filter(|l| heading(l).is_none()).copied().collect();
        let text = shorten(&body.join("\n"));
        if !text.is_empty() {
            return text;
        }
    }
    shorten(&lines.iter().filter(|l| heading(l).is_none()).copied().collect::<Vec<_>>().join("\n"))
}

/// Whole paragraphs up to about 600 characters.
fn shorten(text: &str) -> String {
    let mut out = String::new();
    for p in text.trim().split("\n\n") {
        let p = p.trim();
        if !out.is_empty() && out.len() + p.len() > 600 {
            break;
        }
        if !p.is_empty() {
            out += &format!("{}{p}", if out.is_empty() { "" } else { "\n\n" });
        }
    }
    if out.chars().count() > 900 { format!("{}…", out.chars().take(900).collect::<String>().trim_end()) } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanners::{Pkg, ScannerId};

    fn dep(name: &str, severity: Severity, fixed: Option<&str>, exploited: bool) -> Finding {
        Finding {
            scanner: ScannerId::Deps,
            rule: format!("GHSA-{name}"),
            severity,
            title: format!("{name} is bad"),
            where_: format!("{name}@1.0.0"),
            file: None,
            line: None,
            evidence: String::new(),
            refs: vec![],
            key: format!("{name}@1.0.0:GHSA-{name}"),
            message: None,
            confidence: None,
            exploited,
            links: vec![],
            pkg: Some(Pkg {
                name: name.into(),
                version: "1.0.0".into(),
                fixed: fixed.map(Into::into),
                dev: false,
                manifest: None,
            }),
            affected: None,
            context: None,
            commit: None,
        }
    }

    fn code(rule: &str, cwe: &str, file: &str, confidence: Option<Confidence>) -> Finding {
        Finding {
            scanner: ScannerId::Code,
            rule: rule.into(),
            severity: Severity::High,
            title: "found".into(),
            where_: format!("{file}:1"),
            file: Some(file.into()),
            line: Some(1),
            evidence: String::new(),
            refs: vec![format!("CWE-{cwe}")],
            key: format!("{file}:1:{rule}"),
            message: Some("the tool's words".into()),
            confidence,
            exploited: false,
            links: vec![],
            pkg: None,
            affected: None,
            context: None,
            commit: None,
        }
    }

    #[test]
    fn subjects_are_sorted_and_explained_by_what_to_do_first() {
        let findings = vec![
            dep("exploited", Severity::High, Some("2.0.0"), true),
            dep("devonly", Severity::Low, None, false),
            code("sqli", "89", "src/db.ts", Some(Confidence::High)),
            code("sqli", "89", "tests/db.test.ts", Some(Confidence::High)),
        ];
        let report = build_report("/x", findings);
        assert_eq!(report.topics[0].priority, Priority::Fix);
        let sqli = report.topics.iter().find(|t| t.id == "code:sqli").unwrap();
        // One real and one in a test: the real one rules, and the glossary speaks.
        assert_eq!((sqli.priority, sqli.title.as_str()), (Priority::Fix, "SQL built by joining text"));
        assert!(sqli.what.contains("SQL injection"));
        assert!(report.summary.contains("to fix first"));
        assert!(build_report("/x", vec![]).summary.contains("does not mean"));
    }

    #[test]
    fn compares_versions_and_pulls_the_affected_section() {
        assert_eq!(compare_versions("1.2.0", "1.10.0"), Ordering::Less);
        assert_eq!(compare_versions("v2.0.0", "2.0.0"), Ordering::Equal);
        let details = "# Summary\nsomething\n\n## Affected\nonly when X is on.\n\n## Fix\nupdate";
        assert_eq!(when_affected(details), "only when X is on.");
    }
}
