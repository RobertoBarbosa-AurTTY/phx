//! Where the commands of a project run: by themselves, with `bubblewrap` (Linux). They see the tools of this computer and
//! the project, and nothing else of the user; what they write outside of the project is gone when they end.
//!
//! What is not listed here does not exist inside. `/run` is left out on purpose: the sockets there (Docker, the desktop)
//! are a way out.
use phx_base::{paths, shell};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

/// How the commands that check a project run. The user's to choose, with `/isolation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Isolation {
    On,
    /// Isolated, and with the network.
    Net,
    Off,
}

impl Default for Isolation {
    /// Only Linux has bubblewrap: elsewhere every check would be refused.
    fn default() -> Self {
        if cfg!(target_os = "linux") { Self::On } else { Self::Off }
    }
}

impl Isolation {
    pub fn words(self) -> &'static str {
        match self {
            Self::On => "isolated, without network",
            Self::Net => "isolated, with network",
            Self::Off => "not isolated",
        }
    }

    /// When a command that failed says what the isolation does not let it do.
    pub fn may_be_why(self, output: &str) -> Option<&'static str> {
        static NETWORK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)ENOTFOUND|EAI_AGAIN|ENETUNREACH|ECONNREFUSED|connection refused|could not resolve host|name resolution|network is unreachable|failed to lookup address|dns error|offline mode")
                .expect("a constant pattern")
        });
        static DISK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)EROFS|read-only file system").expect("a constant pattern"));
        if self == Self::On && NETWORK.is_match(output) {
            Some(
                "it looked for the network, which the isolation does not let: the user may allow it with /isolation net",
            )
        } else if self != Self::Off && DISK.is_match(output) {
            Some(
                "it tried to write outside of the project, which the isolation does not let: the user may turn it off with /isolation off",
            )
        } else {
            None
        }
    }
}

/// Of the system, to read. On most of them `/bin` and the like are links into `/usr`.
const SYSTEM: [&str; 11] =
    ["/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt", "/nix", "/gnu", "/home/linuxbrew"];
/// Of the home folder, to read: tools and the packages they downloaded. No folder that is known to keep a key, but for
/// `.cargo`, whose keys are covered.
const TOOLS: [&str; 27] = [
    ".cargo",
    ".rustup",
    ".bun",
    ".deno",
    ".cache/deno",
    ".nvm",
    ".fnm",
    ".volta",
    ".asdf",
    ".pyenv",
    ".rbenv",
    ".gem/ruby",
    ".sdkman",
    ".m2/repository",
    ".npm-global",
    "go/bin",
    "go/pkg/mod",
    ".local/bin",
    ".local/lib",
    ".local/share/fnm",
    ".local/share/mise",
    ".local/share/pnpm",
    ".local/share/uv/python",
    ".local/share/uv/tools",
    ".cache/ms-playwright",
    ".cache/puppeteer",
    ".cache/node",
];
/// The variables that say that one of these is somewhere else.
const MOVED: [&str; 7] = ["CARGO_HOME", "RUSTUP_HOME", "DENO_DIR", "BUN_INSTALL", "NVM_DIR", "VOLTA_HOME", "JAVA_HOME"];
/// Of the project, only to read: what is there runs later, outside of the isolation, without anybody looking.
const KEPT: [&str; 3] = [".git", ".claude", ".mcp.json"];

/// The arguments of bubblewrap, in the order that they are applied.
#[derive(Default)]
struct Walls(Vec<OsString>);

impl Walls {
    fn add(&mut self, what: &str, places: &[&Path]) {
        self.0.push(what.into());
        self.0.extend(places.iter().map(|p| p.as_os_str().to_os_string()));
    }

    /// Shows a path where it is. Its folder is written without links, which do not exist inside.
    fn show(&mut self, how: &str, path: &Path) {
        let place = path.parent().and_then(|dir| dir.canonicalize().ok()).zip(path.file_name());
        if let Some((dir, name)) = place.filter(|_| path.exists()) {
            self.add(how, &[path, &dir.join(name)]);
        }
    }
}

fn home() -> PathBuf {
    let home = paths::home();
    home.canonicalize().unwrap_or(home)
}

/// The repository of a folder, which its tools may write in; the folder itself when it has none, or when that would show
/// the home folder.
fn project(cwd: &Path) -> &Path {
    let home = home();
    cwd.ancestors().find(|d| d.join(".git").exists()).filter(|d| !home.starts_with(d)).unwrap_or(cwd)
}

/// Where git keeps a repository whose `.git` is only a file that points there, as in a worktree.
fn pointed(git: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(git).ok()?;
    let own = git.parent()?.join(text.strip_prefix("gitdir:")?.trim());
    let shared = std::fs::read_to_string(own.join("commondir")).ok().map(|dir| own.join(dir.trim()));
    shared.unwrap_or(own).canonicalize().ok()
}

/// `cwd`, without links: the folder that is checked.
fn walls(cwd: &Path, network: bool) -> Vec<OsString> {
    let home = home();
    let mut w = Walls::default();
    for flag in ["--unshare-all", "--die-with-parent", "--new-session"] {
        w.add(flag, &[]);
    }
    if network {
        w.add("--share-net", &[]);
    }
    // `/home` is a link in some systems, and the variables name it.
    for path in SYSTEM.iter().chain(&["/home"]).map(Path::new) {
        match std::fs::read_link(path) {
            Ok(to) => w.add("--symlink", &[&to, path]),
            Err(_) if path != Path::new("/home") => w.show("--ro-bind", path),
            Err(_) => {}
        }
    }
    w.add("--proc", &[Path::new("/proc")]);
    w.add("--dev", &[Path::new("/dev")]);
    for empty in [Path::new("/tmp"), Path::new("/var/tmp"), &home] {
        w.add("--tmpfs", &[empty]);
    }
    if network && let Ok(names) = Path::new("/etc/resolv.conf").canonicalize() {
        // Usually a link into `/run`.
        w.show("--ro-bind", &names);
    }
    let moved = || MOVED.iter().filter_map(std::env::var_os).map(PathBuf::from);
    let programs = std::env::split_paths(shell::path()).collect::<Vec<_>>();
    let system = |p: &Path| p.canonicalize().is_ok_and(|p| SYSTEM.iter().any(|s| p.starts_with(s)));
    for tool in TOOLS.iter().map(|t| home.join(t)).chain(moved()).chain(programs) {
        // One that holds the home folder would show all of it.
        let whole = tool.canonicalize().is_ok_and(|t| home.starts_with(t));
        if tool.is_absolute() && !whole && !system(&tool) {
            w.show("--ro-bind", &tool);
        }
    }
    for cargo in [home.join(".cargo")].into_iter().chain(std::env::var_os("CARGO_HOME").map(PathBuf::from)) {
        for keys in ["credentials", "credentials.toml"].map(|n| cargo.join(n)).iter().filter(|k| k.is_file()) {
            if let Ok(place) = cargo.canonicalize() {
                w.add("--ro-bind", &[Path::new("/dev/null"), &place.join(keys.file_name().unwrap_or_default())]);
            }
        }
    }
    let built = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).filter(|d| d.is_absolute());
    if let Some(dir) = built.filter(|d| !home.starts_with(d)) {
        w.show("--bind", &dir);
    }
    let root = project(cwd);
    w.show("--bind", root);
    for dir in cwd.ancestors().take_while(|d| d.starts_with(root)) {
        for kept in KEPT.map(|name| dir.join(name)) {
            w.show("--ro-bind", &kept);
        }
    }
    if let Some(git) = pointed(&root.join(".git")) {
        w.show("--ro-bind", &git);
    }
    w.0
}

/// `bwrap` by its whole path: the programs of the project come first in the PATH of what it runs, and one of them could
/// have this name.
fn program() -> Option<PathBuf> {
    std::env::split_paths(shell::path()).filter(|d| d.is_absolute()).map(|d| d.join("bwrap")).find(|p| p.is_file())
}

/// The command that runs a line of the shell in `dir`, a folder of `cwd`.
pub fn shell_in(cwd: &Path, dir: &Path, line: &str, isolation: Isolation) -> Result<tokio::process::Command, String> {
    if isolation == Isolation::Off {
        let mut cmd = shell::command("sh");
        cmd.arg("-c").arg(line).current_dir(dir);
        return Ok(cmd);
    }
    if !cfg!(target_os = "linux") {
        return Err("phx can only isolate on Linux: /isolation off runs it without".into());
    }
    let real = |path: &Path| path.canonicalize().map_err(|e| format!("could not open {}: {e}", path.display()));
    let (cwd, dir) = (real(cwd)?, real(dir)?);
    let program =
        program().ok_or("bubblewrap (bwrap) is not installed: install it, or /isolation off runs it without")?;
    let mut cmd = shell::command(program);
    cmd.args(walls(&cwd, isolation == Isolation::Net)).arg("--chdir").arg(dir).args(["--", "sh", "-c", line]);
    Ok(cmd)
}

/// The variables that are not the same inside.
pub fn variables(isolation: Isolation) -> Vec<(&'static str, OsString)> {
    let mut all: Vec<(&str, OsString)> = vec![];
    if isolation != Isolation::Off {
        all.push(("HOME", home().into()));
        all.extend(["TMPDIR", "TMP", "TEMP"].map(|name| (name, "/tmp".into())));
    }
    if isolation == Isolation::On {
        // It says at once what is missing, instead of trying to download it.
        all.push(("CARGO_NET_OFFLINE", "true".into()));
    }
    all
}

/// Why the commands cannot run isolated here: it is tried, with nothing of the project in it.
pub async fn problem(cwd: &Path, isolation: Isolation) -> Option<String> {
    if isolation == Isolation::Off {
        return None;
    }
    let cmd = match shell_in(cwd, cwd, "true", isolation) {
        Ok(cmd) => cmd,
        Err(why) => return Some(why),
    };
    let out = shell::finish(cmd, Duration::from_secs(10), std::future::pending()).await;
    let said = out.text.trim();
    (out.code != 0)
        .then(|| format!("bubblewrap does not work here ({said}): correct it, or /isolation off runs it without"))
}

#[cfg(test)]
#[cfg(target_os = "linux")]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    /// Some computers do not let a program isolate itself.
    pub async fn works() -> bool {
        let dir = tempfile::tempdir().unwrap();
        let problem = problem(dir.path(), Isolation::On).await;
        if let Some(why) = &problem {
            println!("NOT CHECKED: the isolation of CodeTrust ({why})");
        }
        problem.is_none()
    }

    async fn run(cwd: &Path, line: &str, isolation: Isolation) -> shell::Output {
        let mut cmd = shell_in(cwd, cwd, line, isolation).unwrap();
        cmd.envs(variables(isolation));
        shell::finish(cmd, Duration::from_secs(20), std::future::pending()).await
    }

    #[tokio::test]
    async fn writes_only_in_the_project_and_in_what_is_thrown_away() {
        if !works().await {
            return;
        }
        // Not in /tmp, which is another one inside.
        let beside = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let project = beside.path().join("project");
        for dir in ["project/.git/hooks", "project/.claude", "project/sub"] {
            fs::create_dir_all(beside.path().join(dir)).unwrap();
        }
        fs::write(beside.path().join("secret"), "KEY").unwrap();
        let name = format!("phx-isolation-{}", std::process::id());
        let line = format!(
            "echo 1 > made; echo 1 > /tmp/{name} && echo 1 > ~/{name} && echo temporary; cat ../secret; \
             for f in .git/hooks/pre-commit .claude/settings.json /usr/{name} /etc/{name}; do echo 1 > $f && echo WROTE $f; done; \
             mv .git other && echo WROTE git; true"
        );
        let out = run(&project, &line, Isolation::On).await;
        assert!(out.text.contains("temporary") && out.text.contains("Read-only file system"), "{}", out.text);
        assert!(!out.text.contains("WROTE") && !out.text.contains("KEY"), "{}", out.text);
        assert!(project.join("made").exists() && project.join(".git").exists());
        assert!(!Path::new("/tmp").join(&name).exists() && !paths::home().join(&name).exists());
        // From a folder of the repository, all of it is the project.
        let out = run(&project.join("sub"), "echo 1 > ../root", Isolation::On).await;
        assert!(out.code == 0 && project.join("root").exists(), "{}", out.text);
        let out = run(&project, "cat ../secret", Isolation::Off).await;
        assert!(out.text.contains("KEY"), "without it, all is as before");
    }

    #[tokio::test]
    async fn the_network_is_there_only_when_it_was_allowed() {
        if !works().await {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // The networks of this computer, without calling anybody: the first two lines are titles.
        let count = async |isolation| {
            let out = run(dir.path(), "tail -n +3 /proc/net/dev | wc -l", isolation).await;
            out.text.trim().parse::<usize>().unwrap()
        };
        let outside = fs::read_to_string("/proc/net/dev").unwrap().lines().count() - 2;
        assert_eq!(count(Isolation::On).await, 1, "only the one that ends in itself");
        assert_eq!(count(Isolation::Net).await, outside);
        let sockets = run(dir.path(), "ls /run /var/run", Isolation::Net).await;
        assert!(!sockets.text.contains("docker") && !sockets.text.contains("user"), "{}", sockets.text);
    }

    #[tokio::test]
    async fn the_limit_of_time_ends_all_that_it_started() {
        if !works().await {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let line = "(sleep 2; echo 1 > late) & setsid sh -c 'sleep 2; echo 1 > later' & sleep 30";
        let cmd = shell_in(dir.path(), dir.path(), line, Isolation::On).unwrap();
        let started = Instant::now();
        let out = shell::finish(cmd, Duration::from_millis(700), std::future::pending()).await;
        assert!(out.cut && started.elapsed() < Duration::from_secs(2), "{}", out.text);
        tokio::time::sleep(Duration::from_millis(2300)).await;
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "not even what left the group goes on");
    }

    #[tokio::test]
    async fn a_program_of_the_project_does_not_take_the_place_of_the_walls() {
        let Some(program) = program() else { return println!("NOT CHECKED: which bwrap runs (bwrap)") };
        assert!(program.is_absolute());
        let dir = tempfile::tempdir().unwrap();
        let cmd = shell_in(dir.path(), dir.path(), "true", Isolation::On).unwrap();
        assert_eq!(cmd.as_std().get_program(), program.as_os_str());
    }

    #[test]
    fn the_home_folder_is_never_shown_whole() {
        let home = home();
        assert_eq!(project(&home.join("x")), home.join("x"));
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let shown = walls(&cwd, false);
        let whole = |w: &[OsString]| matches!(w[0].to_str(), Some("--bind" | "--ro-bind")) && home.starts_with(&w[2]);
        assert!(!shown.windows(3).any(whole), "{shown:?}");
    }

    #[test]
    fn no_folder_with_keys_is_shown() {
        let keys = [
            ".ssh/id",
            ".aws/credentials",
            ".npmrc",
            ".netrc",
            ".gem/credentials",
            ".m2/settings.xml",
            ".local/share/uv/credentials/x",
            ".config/gh/hosts.yml",
            ".claude/.credentials.json",
        ];
        for key in keys {
            assert!(!TOOLS.iter().any(|t| Path::new(key).starts_with(t)), "{key}");
        }
    }

    #[test]
    fn a_worktree_shows_the_repository_it_is_of() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().canonicalize().unwrap();
        fs::create_dir_all(d.join("main/.git/worktrees/w")).unwrap();
        fs::create_dir(d.join("w")).unwrap();
        fs::write(d.join("main/.git/worktrees/w/commondir"), "../..\n").unwrap();
        fs::write(d.join("w/.git"), format!("gitdir: {}\n", d.join("main/.git/worktrees/w").display())).unwrap();
        assert_eq!(pointed(&d.join("w/.git")), Some(d.join("main/.git")));
        assert_eq!(pointed(&d.join("main/.git")), None);
    }

    #[test]
    fn tells_when_the_isolation_may_be_why() {
        use Isolation::*;
        let why = |i: Isolation, text: &str| i.may_be_why(text).unwrap_or_default();
        assert!(why(On, "Error: getaddrinfo ENOTFOUND api.x.com").contains("/isolation net"));
        assert!(why(Net, "EROFS: read-only file system, open '/etc/x'").contains("/isolation off"));
        assert_eq!((why(Net, "ENOTFOUND"), why(Off, "EROFS"), why(On, "expected 1 to be 2")), ("", "", ""));
    }
}
