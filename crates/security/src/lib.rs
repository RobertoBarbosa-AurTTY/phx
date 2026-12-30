//! The security audit (layer 1): three read-only tools look at a folder, and the findings are grouped and explained into a
//! report a person can act on. Nothing here changes a file, runs the target's code, calls a model, or sends anything out. A
//! scanner can be wrong, so each finding is a lead to confirm, with the exact command that found it — never a verdict. The
//! live attacker (layer 2) is a separate, gated path; this crate is the read-only half.
pub mod audit;
pub mod report;
pub mod scanners;

pub use audit::{Event, run_audit};
pub use report::{PRIORITIES, Priority, Report, Topic};
pub use scanners::{Finding, SCANNERS, Severity};

use report::PRIORITIES as PRI;
use scanners::Severity::{Critical, High, Info, Low, Medium};
use std::path::Path;

fn badge(severity: Severity) -> &'static str {
    match severity {
        Critical => "CRIT",
        High => "HIGH",
        Medium => "MED",
        Low => "LOW",
        Info => "INFO",
    }
}

fn priority_label(priority: Priority) -> &'static str {
    PRI.iter().find(|(p, ..)| *p == priority).map_or("", |(_, label, _)| label)
}

/// Wraps a text in lines of about 100 columns, each indented.
fn wrap(text: &str, indent: &str) -> String {
    let mut out: Vec<String> = vec![];
    let mut row = String::new();
    for word in text.split_whitespace() {
        if !row.is_empty() && indent.len() + row.len() + word.len() > 100 {
            out.push(std::mem::take(&mut row));
        }
        row += &format!("{}{word}", if row.is_empty() { "" } else { " " });
    }
    out.push(row);
    out.iter().map(|l| format!("{indent}{l}")).collect::<Vec<_>>().join("\n")
}

/// Runs the audit and returns the same readable report as `phx audit <folder>`: the tools and their commands, the
/// subjects sorted by what to do first, and what was not checked.
pub async fn audit_text(dir: &Path) -> String {
    let mut events = vec![];
    run_audit(dir, |e| events.push(e)).await;
    render(dir, &events)
}

fn render(dir: &Path, events: &[Event]) -> String {
    let mut out = vec![];
    let mut line = |s: String| out.push(s);
    if let Some(Event::Refused { reason }) = events.iter().find(|e| matches!(e, Event::Refused { .. })) {
        return format!("audit refused: {reason}");
    }
    line(format!("Security audit (layer 1 · read-only) of {}", dir.display()));
    line("Three tools look at the code. Run their commands, below, yourself to confirm what they found.".into());
    line("A scanner can be wrong, so treat each one as a lead to check, not a verdict.".into());
    for e in events {
        match e {
            Event::Start { label, finds, command, .. } => {
                line(format!("\n═══ {} · {finds}", label.to_uppercase()));
                line(format!("    command:  {command}"));
            }
            Event::Tool { scanner, ms, count, note } => {
                line(format!("    tool:     {scanner:?} · {:.1}s · {count} finding(s)", *ms as f64 / 1000.0));
                if let Some(note) = note {
                    line(format!("    NOT CHECKED: the tool {note}"));
                }
            }
            _ => {}
        }
    }
    if let Some(Event::Report { report }) = events.iter().find(|e| matches!(e, Event::Report { .. })) {
        line(format!("\n{}", wrap(&report.summary, "")));
        let mut last: Option<Priority> = None;
        for (i, t) in report.topics.iter().enumerate() {
            if last != Some(t.priority) {
                line(format!("\n═══ {}", priority_label(t.priority).to_uppercase()));
            }
            last = Some(t.priority);
            line(format!("\n{}. [{}] {}", i + 1, badge(t.severity), t.title));
            line(wrap(&format!("Why here: {}", t.because), "   "));
            line(wrap(&format!("What it is: {}", t.what), "   "));
            line(wrap(&format!("What to do: {}", t.fix), "   "));
            line(wrap(&format!("To confirm: {}", t.confirm), "   "));
            line(format!("   Found by the tool ({}):", t.findings.len()));
            for f in &t.findings {
                let head = if f.pkg.is_some() {
                    format!("{} [{}]", f.title, badge(f.severity))
                } else {
                    format!("{}{}", f.where_, if report::in_test(f) { " (test)" } else { "" })
                };
                line(format!("   - {head}"));
                if let Some(a) = &f.affected {
                    line(wrap(
                        &format!("When it applies: {}", a.split_whitespace().collect::<Vec<_>>().join(" ")),
                        "       ",
                    ));
                }
                if !f.evidence.is_empty() {
                    line(format!("       tool saw: {}", f.evidence.chars().take(200).collect::<String>()));
                }
                let refs: Vec<&str> =
                    std::iter::once(f.rule.as_str()).chain(f.refs.iter().map(String::as_str)).collect();
                line(format!("       rule: {}", dedup_refs(&refs).into_iter().take(4).collect::<Vec<_>>().join(" · ")));
            }
        }
    }
    let missing: Vec<&Event> = events.iter().filter(|e| matches!(e, Event::Missing { .. })).collect();
    if !missing.is_empty() {
        line("\n─── NOT CHECKED (tool not installed) ───".into());
        for e in missing {
            if let Event::Missing { label, finds, install, .. } = e {
                line(format!("    {label}: {finds}\n           install: {install}"));
            }
        }
    }
    if let Some(Event::Done { total, high, tools }) = events.iter().find(|e| matches!(e, Event::Done { .. })) {
        line("\n─── SUMMARY ───".into());
        line(format!(
            "    {total} finding(s){} from {tools} tool(s).",
            if *total > 0 { format!(", {high} high or critical") } else { String::new() }
        ));
        line(format!("    This is not a clean bill of health: it means these checks found {total}. Logic flaws and"));
        line(
            "    anything the tools do not cover are not tested here. Confirm each finding before acting on it.".into(),
        );
    }
    out.join("\n")
}

fn dedup_refs<'a>(refs: &[&'a str]) -> Vec<&'a str> {
    let mut seen = std::collections::HashSet::new();
    refs.iter().filter(|r| !r.is_empty() && seen.insert(**r)).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_text_report_refuses_the_home_folder() {
        assert!(audit_text(&phx_base::paths::home()).await.starts_with("audit refused"));
    }
}
