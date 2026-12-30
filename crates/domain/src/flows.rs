//! Flows: Markdown files with steps every agent follows. A rule (`when: always`) goes into the system prompt; the others
//! run after an event or by hand. A step that starts with `$` is a command phx runs, stopping when it fails; any other is
//! an instruction for the model.
use crate::agents::notes_in;
use phx_base::{files, frontmatter, paths};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Always,
    TicketOpened,
    TicketDone,
    TicketCancelled,
    Manual,
}

impl Trigger {
    /// One phx does not know never runs by itself.
    fn parse(name: &str) -> Self {
        match name {
            "always" => Self::Always,
            "ticket-opened" => Self::TicketOpened,
            "ticket-done" => Self::TicketDone,
            "ticket-cancelled" => Self::TicketCancelled,
            _ => Self::Manual,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "always (rule for every agent)",
            Self::TicketOpened => "when a ticket is opened",
            Self::TicketDone => "when a ticket is done",
            Self::TicketCancelled => "when a ticket is cancelled",
            Self::Manual => "manual",
        }
    }

    fn by_ticket(self) -> bool {
        matches!(self, Self::TicketOpened | Self::TicketDone | Self::TicketCancelled)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub text: String,
    pub shell: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub trigger: Trigger,
    pub steps: Vec<Step>,
    pub body: String,
    pub path: PathBuf,
    pub project: bool,
    /// Computers (their names in sync) where it may run; none: all.
    pub machines: Vec<String>,
}

impl Flow {
    pub fn runs_on(&self, machine: &str) -> bool {
        self.machines.is_empty() || self.machines.contains(&machine.to_lowercase())
    }

    /// It can be started by hand.
    pub fn runnable(&self) -> bool {
        !self.steps.is_empty() && self.trigger != Trigger::Always
    }
}

const SEED: &str = include_str!("../seeds/delivery.md");

pub fn folder() -> PathBuf {
    paths::config().join("flows")
}

/// The first time, the folder comes with an example.
pub fn seed() -> io::Result<()> {
    if folder().exists() { Ok(()) } else { files::write(&folder().join("delivery.md"), SEED) }
}

/// One step per item or line; titles, quotes, comments and blank lines are none.
fn parse_steps(body: &str) -> Vec<Step> {
    let mut steps = vec![];
    let mut comment = false;
    for line in body.lines().map(str::trim) {
        comment |= line.starts_with("<!--");
        if comment {
            comment = !line.contains("-->");
            continue;
        }
        if line.is_empty() || line.starts_with(['#', '>']) {
            continue;
        }
        let text = without_bullet(line);
        // `$ command` may come inside backticks; without the first one, the last belongs to the command.
        let quoted = text.strip_prefix('`').and_then(|t| t.strip_suffix('`'));
        let command =
            |t: &str| t.strip_prefix('$').filter(|c| c.starts_with([' ', '\t'])).map(|c| c.trim().to_string());
        match quoted.and_then(command).or_else(|| command(text)).filter(|c| !c.is_empty()) {
            Some(text) => steps.push(Step { text, shell: true }),
            None if text.is_empty() => {}
            None => steps.push(Step { text: text.into(), shell: false }),
        }
    }
    steps
}

/// Without its `-`, `2.` or `[ ]`.
fn without_bullet(line: &str) -> &str {
    let after = |rest: &'_ str| rest.starts_with([' ', '\t']);
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered = (digits.len() < line.len()).then(|| digits.strip_prefix(['.', ')'])).flatten();
    let item = line.strip_prefix(['-', '*', '+']).or(numbered).filter(|r| after(r)).map_or(line, str::trim_start);
    let boxed = ["[ ]", "[x]", "[X]"].iter().find_map(|b| item.strip_prefix(b)).filter(|r| after(r));
    boxed.map_or(item, str::trim_start)
}

pub fn parse(text: &str, path: &Path, project: bool) -> Flow {
    let (mut meta, body) = frontmatter::read(text).unwrap_or((Default::default(), text));
    let mut take = |key: &str| meta.remove(key).unwrap_or_default();
    let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let name = Some(take("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
    let machines = take("machines").to_lowercase();
    Flow {
        id,
        name,
        description: take("description"),
        trigger: Trigger::parse(&take("when")),
        steps: parse_steps(body),
        body: body.trim().into(),
        path: path.into(),
        project,
        machines: machines.split([',', ' ', '\t']).filter(|m| !m.is_empty()).map(Into::into).collect(),
    }
}

/// Those of the user and those of the project; with the same id, the project's wins.
pub fn load(cwd: &Path) -> Vec<Flow> {
    let places = [(folder(), false), (cwd.join(".phoenix-a/flows"), true)];
    let all =
        places.iter().flat_map(|(dir, project)| notes_in(dir).into_iter().map(|(p, text)| parse(&text, &p, *project)));
    all.map(|f| (f.id.clone(), f)).collect::<BTreeMap<_, _>>().into_values().collect()
}

/// A template to fill in, or the file that already has this name.
pub fn create(name: &str) -> io::Result<PathBuf> {
    let id = crate::agents::slug(name);
    if id.is_empty() {
        return Err(io::Error::other("the name needs letters or numbers"));
    }
    let path = folder().join(format!("{id}.md"));
    if !path.exists() {
        files::write(
            &path,
            format!(
                "---\nname: {name}\ndescription: what this flow does, in one line\n# always | ticket-opened | ticket-done | ticket-cancelled | manual\nwhen: manual\n# computers where it may run (names from /sync), comma-separated; empty = all\nmachines:\n---\n- $ command phx runs (stops at the first error)\n- Text instruction Claude carries out\n"
            ),
        )?;
    }
    Ok(path)
}

/// What flows add to the system prompt: the rules, and what runs by itself.
pub fn prompt(all: &[Flow], machine: &str) -> String {
    let here = || all.iter().filter(|f| f.runs_on(machine));
    let mut parts = vec![];
    let rules: Vec<String> = here()
        .filter(|f| f.trigger == Trigger::Always && !f.body.is_empty())
        .map(|f| format!("## {}\n{}", f.name, f.body))
        .collect();
    if !rules.is_empty() {
        parts.push(format!("User rules that apply to every task, whatever the agent:\n{}", rules.join("\n\n")));
    }
    let shown = |s: &Step| if s.shell { format!("$ {}", s.text) } else { s.text.clone() };
    let auto: Vec<String> = here()
        .filter(|f| f.trigger.by_ticket() && !f.steps.is_empty())
        .map(|f| {
            format!(
                "\"{}\" ({}: {})",
                f.name,
                f.trigger.label(),
                f.steps.iter().map(shown).collect::<Vec<_>>().join(" → ")
            )
        })
        .collect();
    if !auto.is_empty() {
        parts.push(format!(
            "phx runs these flows by itself after the event, once the user confirms: {}. Do not run those steps yourself when you change a ticket's status; when a flow sends you one of its steps, do only that step.",
            auto.join("; ")
        ));
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(body: &str) -> Vec<String> {
        parse_steps(body).into_iter().map(|s| if s.shell { format!("${}", s.text) } else { s.text }).collect()
    }
    fn flow(head: &str, body: &str) -> Flow {
        parse(&format!("---\n{head}\n---\n{body}"), Path::new("/x/f.md"), false)
    }

    #[test]
    fn lists_numbers_boxes_and_lines_are_steps() {
        let body =
            "# Title\n> note\n- one\n2. two\n- [ ] three\nfour\n\n<!-- a\n- hidden\n-->\n<!-- b -->\n- $ npm test";
        assert_eq!(steps(body), ["one", "two", "three", "four", "$npm test"]);
    }

    #[test]
    fn a_command_reaches_the_shell_as_written() {
        assert_eq!(
            steps("- $ echo `date`\n- `$ npm test`\n- `$ echo \\`date\\``"),
            ["$echo `date`", "$npm test", "$echo \\`date\\`"]
        );
        assert_eq!(
            steps("- $HOME must exist\n- costs $ 5\n-flag"),
            ["$HOME must exist", "costs $ 5", "-flag"].map(String::from)
        );
        assert!(parse_steps("- $HOME must exist\n- costs $ 5").iter().all(|s| !s.shell));
    }

    #[test]
    fn an_unknown_trigger_never_runs_by_itself() {
        assert_eq!(flow("when: ticket-done", "").trigger, Trigger::TicketDone);
        assert_eq!(flow("when: whenever", "").trigger, Trigger::Manual);
        let seed = parse(SEED, Path::new("delivery.md"), false);
        assert_eq!((seed.trigger, seed.steps.len(), seed.machines.len()), (Trigger::Manual, 4, 0));
    }

    #[test]
    fn runs_only_on_its_computers() {
        let f = flow("machines: Casa, Work-PC", "x");
        assert_eq!(["casa", "Work-PC", "work-pc", "other"].map(|m| f.runs_on(m)), [true, true, true, false]);
        assert!(flow("machines:", "x").runs_on("any"));
    }

    #[test]
    fn the_prompt_has_the_rules_and_what_is_automatic_here() {
        let all = [
            flow("name: Rule\nwhen: always", "Never push."),
            flow("name: Auto\nwhen: ticket-done", "- $ npm test"),
            flow("name: Hand\nwhen: manual", "- x"),
            flow("name: Away\nwhen: always\nmachines: other", "x"),
        ];
        let p = prompt(&all, "here");
        assert!(p.contains("## Rule\nNever push.") && p.contains("\"Auto\" (when a ticket is done: $ npm test)"));
        assert!(!p.contains("Hand") && !p.contains("Away"));
        assert_eq!(prompt(&[], "here"), "");
    }
}
