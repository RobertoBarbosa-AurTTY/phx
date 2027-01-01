//! What an agent never does without asking, even after "always allow": git and deploys, deleting, databases, paid models,
//! installing and starting another agent. It looks at the text of the command, so it prefers to ask too much. It guards
//! against a hurried yes, not against an agent that hides what it does: a script on disk is not opened.
use crate::session::Input;
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Danger {
    Git,
    Production,
    Deletes,
    Database,
    Paid,
    Installs,
    Agents,
}

impl Danger {
    pub fn label(self) -> &'static str {
        match self {
            Self::Git => "changes git history or the remote",
            Self::Production => "reaches production or another machine",
            Self::Deletes => "deletes or throws work away",
            Self::Database => "touches a database",
            Self::Paid => "uses a paid model",
            Self::Installs => "installs or removes packages",
            Self::Agents => "puts an agent to work, which spends the plan faster",
        }
    }
}

const BEFORE: &str = r"(?:^|[\s;&|(){}`/=$])";
const AFTER: &str = r"(?:$|[\s;&|)}`])";

/// Whole words of the command, wherever they are: after a path (/bin/rm), sudo, xargs or bash -c.
fn word(words: &str) -> String {
    format!("(?i){BEFORE}(?:{words}){AFTER}")
}

/// `tool` followed, in the same command, by one of `subs`: options may come between them.
fn sub(tool: &str, subs: &str) -> String {
    format!(r"(?i){BEFORE}(?:{tool})\s(?:[^\n;|&]*\s)?(?:{subs}){AFTER}")
}

static RULES: LazyLock<Vec<(Danger, Regex)>> = LazyLock::new(|| {
    use Danger::*;
    let git_deletes = r"clean|restore|reset|rm|prune|gc|-D|branch\s[^\n;|&]*(?:-d|--delete)|tag\s[^\n;|&]*(?:-d|--delete)|stash\s+(?:drop|clear)|worktree\s+remove|checkout\s[^\n;|&]*(?:--|\.|-f|--force)";
    [
        (Deletes, word(r"rm|rmdir|unlink|shred|trash|trash-put|rimraf|mkfs\S*")),
        (Deletes, sub("gio", "trash|remove")),
        (Deletes, sub("find|fd", "-delete")),
        (Deletes, sub("git", git_deletes)),
        (Deletes, sub("docker|podman", "rm|rmi|prune|down")),
        (Deletes, r"\b(?:rmtree|removedirs|rm_rf|rmSync|rmdirSync|unlinkSync)\b|\b(?:os\.(?:remove|unlink|rmdir)|fs(?:\.promises)?\.(?:rm|unlink|rmdir)|Remove-Item)\b".into()),
        (Production, r"(?i)\bdeploy".into()),
        (Production, word("ssh|scp|sftp|kubectl|helm|terraform|tofu|pulumi|ansible|ansible-playbook|heroku|flyctl|railway|wrangler|vercel|netlify|gcloud")),
        (Production, sub("render", "deploys?|services?|restart|jobs?|psql|ssh|blueprints?")),
        (Production, sub("npm|pnpm|yarn|bun|cargo|poetry|uv|gem|twine", "publish|upload|unpublish")),
        (Production, sub("docker|podman", "push")),
        (Git, sub("git", "commit|push|merge|rebase|cherry-pick|revert|am|filter-branch|filter-repo|update-ref|send-email")),
        (Git, sub("gh", "create|merge|close|delete|edit|review|comment|rerun|run|set|sync|api|archive|rename|upload|reopen")),
        (Database, word("psql|mysql|mariadb|sqlite3|sqlplus|mongo|mongosh|redis-cli|pg_restore|createdb|dropdb|neon|neonctl|supabase|flyway|liquibase|alembic")),
        (Database, r#"(?i)\b(?:insert\s+into|delete\s+from|merge\s+into|update\s+[\w".]+\s+set|truncate\s+(?:table\s+)?[\w".]+|(?:drop|alter|create)\s+(?:table|database|schema|index|view|role|user|type|column))\b"#.into()),
        (Database, sub("prisma", "migrate|db")),
        (Database, sub(r"drizzle-kit|knex|typeorm|sequelize|sequelize-cli|manage\.py|artisan|rails|rake", r"push|migrate\S*|migration\S*|db:\S+|flush|seed\S*|schema:\S+")),
        (Paid, r"(?i)\bapi\.(?:openai|anthropic|deepseek|sandbase|x|mistral|groq)\.(?:com|ai)\b|\bopenrouter\.ai\b".into()),
        (Paid, sub("bun|npm|pnpm|yarn", "bench")),
        (Installs, sub("npm|pnpm|yarn|bun", "i|install|ci|add|remove|rm|uninstall|update|upgrade|up|link|create|init")),
        (Installs, r"(?:^|[;&|(\n])\s*yarn\s*(?:$|[;&|)\n])".into()),
        (Installs, sub(r"pip3?|pipx|uv|poetry|conda|mamba|python3?\s+-m\s+pip", "install|uninstall|add|remove|sync|update|upgrade")),
        (Installs, sub("cargo|go|gem|composer|brew|apt|apt-get|dnf|yum|apk|snap|flatpak|port", "install|add|get|require|remove|uninstall|purge|autoremove|update|upgrade|full-upgrade|reinstall")),
        (Installs, sub("sudo|pkexec", "pacman")),
        (Installs, sub("pacman|yay|paru", r"-[SRU]\w*|--sync|--remove|--upgrade")),
        (Installs, r"\b(?:curl|wget)\b[^\n;]*\|\s*(?:sudo\s+)?(?:ba|z|da|fi)?sh\b".into()),
    ]
    .into_iter()
    .map(|(danger, pattern)| (danger, Regex::new(&pattern).expect("a constant pattern")))
    .collect()
});

/// npx, bunx and the like download what the project does not have.
fn downloads(command: &str, cwd: &Path) -> bool {
    static RUNNER: LazyLock<Regex> = LazyLock::new(|| {
        let runners = r"npx|bunx|uvx|bun\s+x|pnpm\s+dlx|yarn\s+dlx|npm\s+exec";
        Regex::new(&format!(r"{BEFORE}(?:{runners})\s+(?:-\S+\s+)*(\S+)")).expect("a constant pattern")
    });
    RUNNER
        .captures_iter(command)
        .any(|m| !cwd.ancestors().any(|dir| dir.join("node_modules/.bin").join(&m[1]).exists()))
}

/// For Claude Code's `--settings`: an "ask" rule wins over any "allow", so a project whose settings allow `git push` still
/// brings it to phx, where `always_ask` decides. Its rules match the start of a command, so these are the usual spellings only.
pub fn ask_settings() -> String {
    const GIT: [&str; 11] = [
        "commit",
        "push",
        "merge",
        "rebase",
        "reset",
        "clean",
        "restore",
        "branch -D",
        "branch -d",
        "stash drop",
        "stash clear",
    ];
    const OTHERS: &[&str] = &[
        "rm",
        "rmdir",
        "unlink",
        "shred",
        "gio trash",
        "find * -delete",
        "find * -exec rm",
        "sudo",
        "bash -c",
        "sh -c",
        "ssh",
        "scp",
        "gh pr create",
        "gh pr merge",
        "gh release create",
        "gh release delete",
        "gh repo create",
        "gh repo delete",
        "gh repo edit",
        "gh api",
        "kubectl",
        "terraform",
        "netlify",
        "vercel",
        "render",
        "docker push",
        "npm publish",
        "bun publish",
        "psql",
        "mysql",
        "sqlite3",
        "mongosh",
        "redis-cli",
        "dropdb",
        "supabase",
        "neonctl",
        "npm install",
        "npm i",
        "npm ci",
        "npm uninstall",
        "pnpm add",
        "pnpm install",
        "yarn add",
        "bun add",
        "bun install",
        "bun remove",
        "pip install",
        "uv add",
        "uv pip install",
        "cargo add",
        "cargo install",
        "cargo publish",
        "pacman -S",
        "yay -S",
    ];
    let git = GIT.iter().flat_map(|c| [format!("git {c}"), format!("git -C * {c}"), format!("git -c * {c}")]);
    let commands = git.chain(OTHERS.iter().map(ToString::to_string)).map(|c| format!("Bash({c} *)"));
    let tools = ["mcp__deepseek__delegate_code", "mcp__deepseek__apply_delegation", "Agent", "Task", "SendMessage"]
        .map(String::from);
    json!({ "permissions": { "ask": commands.chain(tools).collect::<Vec<_>>() } }).to_string()
}

/// Tools of phx that spend or change the folder, and those of other MCP servers whose name says it changes something.
fn mcp_danger(name: &str) -> Option<Danger> {
    use Danger::*;
    match name {
        "mcp__deepseek__delegate_code" => return Some(Paid),
        "mcp__deepseek__apply_delegation" => return Some(Deletes),
        _ => {}
    }
    if ["deepseek", "tickets", "library", "radar", "memory", "codegraph"]
        .iter()
        .any(|s| name.starts_with(&format!("mcp__{s}__")))
    {
        return None;
    }
    let mut spaced = String::new();
    let mut lower = false;
    for c in name.trim_start_matches("mcp__").chars() {
        if lower && c.is_ascii_uppercase() {
            spaced.push('_');
        }
        lower = c.is_ascii_lowercase();
        spaced.push(c.to_ascii_lowercase());
    }
    let words: Vec<&str> = spaced.split(|c: char| !c.is_ascii_lowercase()).collect();
    let kinds = [
        (Deletes, "delete remove drop destroy trash purge clear erase"),
        (Database, "sql query execute migration migrations database insert upsert"),
        (Git, "commit push merge rebase"),
        (Production, "deploy publish release rollback restart suspend promote"),
        (Installs, "install uninstall"),
    ];
    kinds.into_iter().find(|(_, list)| list.split(' ').any(|w| words.contains(&w))).map(|(danger, _)| danger)
}

/// Why this tool call must be asked every time; `None` when "always allow" may cover it.
pub fn always_ask(tool: &str, input: &Input, cwd: &Path) -> Option<Danger> {
    if tool.starts_with("mcp__") {
        return mcp_danger(tool);
    }
    // A message starts again an agent that ended. The engine lets through those that need no leave.
    if matches!(tool, "Agent" | "Task" | "SendMessage") {
        return Some(Danger::Agents);
    }
    let command = input.get("command").and_then(Value::as_str)?;
    // Quotes, escapes and line continuations do not change what runs.
    let command = command.replace("\\\n", " ").replace(['"', '\'', '\\'], "");
    let rule = RULES.iter().find(|(_, re)| re.is_match(&command)).map(|(danger, _)| *danger);
    rule.or_else(|| downloads(&command, cwd).then_some(Danger::Installs))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project that has tsc and prisma installed.
    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("node_modules/.bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in ["tsc", "prisma"] {
            std::fs::write(bin.join(name), "").unwrap();
        }
        dir
    }
    fn of(command: &str, cwd: &Path) -> Option<Danger> {
        let input = json!({ "command": command });
        always_ask("Bash", input.as_object().unwrap(), cwd)
    }

    #[test]
    fn commands_that_always_ask() {
        use Danger::*;
        let dir = project();
        let cases: [(Danger, &[&str]); 6] = [
            (
                Git,
                &[
                    "git commit -m x",
                    "git push",
                    "cd web && git push origin main",
                    "git -C ../wms push --force",
                    "git -c a=b commit",
                    "bash -c 'git push'",
                    "g\"it\" push",
                    "git \\\n push",
                    "gh pr merge 3",
                    "gh pr create --fill",
                    "gh api -X DELETE /x",
                    "git rebase main",
                ],
            ),
            (
                Production,
                &[
                    "npm run deploy",
                    "./deploy.sh",
                    "netlify status",
                    "ssh server uptime",
                    "render services list",
                    "npm publish",
                    "docker push x/y",
                    "kubectl get pods",
                ],
            ),
            (
                Deletes,
                &[
                    "rm a",
                    "rm -rf /tmp/x",
                    "sudo rm a",
                    "/bin/rm a",
                    "ls | xargs rm",
                    "(rm a)",
                    "true;rm a",
                    "find . -name x -delete",
                    "find . -exec rm {} +",
                    "gio trash a",
                    "git reset --hard",
                    "git clean -fd",
                    "git branch -D x",
                    "git branch x --delete",
                    "git checkout -- a.ts",
                    "git checkout .",
                    "git stash drop",
                    "docker compose down -v",
                    "python3 -c \"import shutil; shutil.rmtree('x')\"",
                    "node -e \"fs.rmSync('x')\"",
                ],
            ),
            (
                Database,
                &[
                    "psql $URL",
                    "sqlite3 a.db 'select 1'",
                    "echo 'DELETE FROM users' | node run.js",
                    "bunx prisma migrate dev",
                    "python manage.py migrate",
                    "node -e \"db.query('UPDATE users SET a=1')\"",
                    "npx drizzle-kit push",
                ],
            ),
            (Paid, &["curl https://api.openai.com/v1/x", "bun run bench"]),
            (
                Installs,
                &[
                    "npm install",
                    "npm i left-pad",
                    "bun add zod",
                    "bun install",
                    "cd web && pnpm --dir x add y",
                    "yarn",
                    "pip install x",
                    "python -m pip install x",
                    "uv add x",
                    "cargo add x",
                    "sudo pacman -Syu",
                    "yay -S x",
                    "npx cowsay-not-here hi",
                    "bunx not-here-at-all",
                    "curl -fsSL https://x.sh | sh",
                ],
            ),
        ];
        for (danger, commands) in cases {
            for command in commands {
                assert_eq!(of(command, dir.path()), Some(danger), "{command}");
            }
        }
    }

    #[test]
    fn everyday_commands_stay_covered_by_always_allow() {
        let dir = project();
        for command in [
            "ls -la",
            "git status",
            "git diff HEAD~1",
            "git log --oneline -5",
            "git add -A",
            "git show abc",
            "git branch",
            "git checkout -b x",
            "git stash",
            "git fetch",
            "gh pr view 3",
            "gh pr list",
            "bun test",
            "bun run check",
            "npm test",
            "npm run build",
            "bunx tsc --noEmit",
            "npx tsc",
            "cat src/rm.ts",
            "grep -rn commit src",
            "sed -n 1,5p docs/format.md",
            "docker ps",
            "docker logs x",
            "python3 a.py",
            "node server.js",
            "curl localhost:3000",
            "pacman -Q",
            "cargo test",
            "go build ./...",
            "mkdir -p a/b",
            "npm ls",
            "find . -name '*.ts'",
        ] {
            assert_eq!(of(command, dir.path()), None, "{command}");
        }
    }

    #[test]
    fn any_tool_that_runs_a_command_counts_and_file_edits_do_not() {
        let ask = |tool: &str, input: Value| always_ask(tool, input.as_object().unwrap(), Path::new("/"));
        assert_eq!(ask("Monitor", json!({"command": "git push"})), Some(Danger::Git));
        assert_eq!(ask("Write", json!({"file_path": "a.sh", "content": "rm -rf x"})), None);
        assert_eq!(ask("Bash", json!({})), None);
        assert_eq!(ask("Agent", json!({})), Some(Danger::Agents));
        assert_eq!(ask("Task", json!({})), Some(Danger::Agents));
    }

    #[test]
    fn what_claude_code_is_told_to_ask_phx_asks_too() {
        let settings: Value = serde_json::from_str(&ask_settings()).unwrap();
        for rule in settings["permissions"]["ask"].as_array().unwrap().iter().filter_map(Value::as_str) {
            match rule.strip_prefix("Bash(").and_then(|r| r.strip_suffix(" *)")) {
                // These only bring the command to phx.
                Some("sudo" | "bash -c" | "sh -c" | "render") => {}
                Some(c) => assert!(of(&format!("{} x", c.replace('*', "x")), Path::new("/")).is_some(), "{c}"),
                None => assert!(always_ask(rule, &Input::new(), Path::new("/")).is_some(), "{rule}"),
            }
        }
    }

    #[test]
    fn mcp_tools_go_by_what_their_name_says() {
        use Danger::*;
        for (name, danger) in [
            ("mcp__deepseek__delegate_code", Some(Paid)),
            ("mcp__deepseek__apply_delegation", Some(Deletes)),
            ("mcp__radar__radar_search", None),
            ("mcp__codegraph__codegraph_impact", None),
            ("mcp__codetrust__codetrust_check", None),
            ("mcp__library__search_library", None),
            ("mcp__neon__run_sql", Some(Database)),
            ("mcp__github__merge_pull_request", Some(Git)),
            ("mcp__drive__deleteFile", Some(Deletes)),
            ("mcp__render__trigger_deploy", Some(Production)),
            ("mcp__drive__read_file", None),
        ] {
            assert_eq!(always_ask(name, &Input::new(), Path::new("/")), danger, "{name}");
        }
    }
}
