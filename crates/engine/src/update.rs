//! `/update`: the latest release of phx takes the place of this program. A phx installed by a package is the package's to
//! update, so it only says that there is a newer one.
use anyhow::{Context, bail, ensure};
use phx_base::{paths, shell};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const PROGRAMS: [&str; 2] = ["phx", "phx-desktop"];

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

impl Release {
    fn version(&self) -> &str {
        self.tag_name.trim_start_matches('v')
    }
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// 0.10.2 is after 0.9.0.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let read = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(read)
}

/// Where to ask for the latest release, and with what.
fn source() -> anyhow::Result<(reqwest::Client, String)> {
    let api = REPOSITORY.replace("https://github.com/", "https://api.github.com/repos/");
    let client = reqwest::Client::builder().https_only(true).user_agent("phx").build()?;
    Ok((client, format!("{api}/releases/latest")))
}

/// The version that is out, when it is newer than this one. It installs nothing.
pub async fn available() -> anyhow::Result<Option<String>> {
    let (client, latest) = source()?;
    Ok(newer(&client, &latest, crate::VERSION).await?.map(|r| r.version().into()))
}

/// The version installed; None when this is the latest. The one running goes on until phx starts again.
pub async fn run() -> anyhow::Result<Option<String>> {
    let (client, latest) = source()?;
    from(&client, &latest, crate::VERSION, &paths::program()).await
}

async fn newer(client: &reqwest::Client, latest: &str, current: &str) -> anyhow::Result<Option<Release>> {
    let release: Release = match client.get(latest).timeout(Duration::from_secs(20)).send().await {
        Ok(r) if r.status() == 404 => return Ok(None),
        r => r.and_then(|r| r.error_for_status()).context("could not ask for the latest version")?.json().await?,
    };
    let out = numbers(release.version()).context("the latest release has a strange version")?;
    Ok((out > numbers(current).unwrap_or_default()).then_some(release))
}

async fn from(client: &reqwest::Client, latest: &str, current: &str, program: &Path) -> anyhow::Result<Option<String>> {
    let get = async |url: &str| client.get(url).timeout(Duration::from_secs(300)).send().await?.error_for_status();
    let Some(release) = newer(client, latest, current).await? else { return Ok(None) };
    let version = release.version();
    let folder = program.parent().context("phx is nowhere")?;
    // In the same folder, so that each program is replaced at once.
    let Ok(work) = tempfile::Builder::new().prefix(".phx-update-").tempdir_in(folder) else {
        bail!("phx {version} is out. This one is in {}: update it the way it was installed", folder.display());
    };
    let name = format!("phx-{version}-{}-linux.tar.gz", std::env::consts::ARCH);
    let find = |name: &str| {
        let found = release.assets.iter().find(|a| a.name == name);
        found.map(|a| a.browser_download_url.as_str()).with_context(|| format!("the release {version} has no {name}"))
    };
    let sum = get(find(&format!("{name}.sha256"))?).await.context("could not download it")?.text().await?;
    let file =
        get(find(&name)?).await.context("could not download it")?.bytes().await.context("could not download it")?;
    let got: String = Sha256::digest(&file).iter().map(|b| format!("{b:02x}")).collect();
    ensure!(sum.split_whitespace().next() == Some(&got), "what was downloaded is damaged: nothing was changed");

    let archive = work.path().join("phx.tar.gz");
    tokio::fs::write(&archive, file).await?;
    let mut tar = shell::command("tar");
    tar.arg("-xzf").arg(&archive).arg("-C").arg(work.path()).args(PROGRAMS).stdin(Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(60), tar.output()).await.context("tar took too long")??;
    ensure!(out.status.success(), "could not open what was downloaded: nothing was changed");
    // Both speak to the same files: they are always of the same version.
    for name in PROGRAMS.iter().filter(|n| folder.join(n).exists()) {
        std::fs::rename(work.path().join(name), folder.join(name))
            .with_context(|| format!("could not replace {name}"))?;
    }
    Ok(Some(version.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Answers each path with its bytes.
    async fn serve(make: impl FnOnce(&str) -> HashMap<String, Vec<u8>>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let files = make(&url);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut asked = vec![0; 4096];
                let n = socket.read(&mut asked).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&asked[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let body = files.get(&path).cloned().unwrap_or_default();
                let head = format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n", body.len());
                let _ = socket.write_all(&[head.as_bytes(), &body].concat()).await;
            }
        });
        url
    }

    #[tokio::test]
    async fn a_newer_release_takes_the_place_of_this_one_only_when_it_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (new, bin) = (dir.path().join("new"), dir.path().join("bin"));
        for folder in [&new, &bin] {
            fs::create_dir(folder).unwrap();
        }
        fs::write(new.join("phx"), "new").unwrap();
        fs::write(new.join("phx-desktop"), "new").unwrap();
        // Only the terminal is installed.
        fs::write(bin.join("phx"), "old").unwrap();
        let tar = std::process::Command::new("tar").args(["-czC"]).arg(&new).args(PROGRAMS).output().unwrap().stdout;
        let sum: String = Sha256::digest(&tar).iter().map(|b| format!("{b:02x}")).collect();
        let name = format!("phx-0.10.0-{}-linux.tar.gz", std::env::consts::ARCH);
        let url = serve(|url| {
            let asset = |name: &str, path: &str| serde_json::json!({"name": name, "browser_download_url": format!("{url}{path}")});
            let release = |sum: &str| {
                let assets = [asset(&name, "/tar"), asset(&format!("{name}.sha256"), sum)];
                serde_json::json!({"tag_name": "v0.10.0", "assets": assets}).to_string().into_bytes()
            };
            HashMap::from([
                ("/good".into(), release("/sum")),
                ("/bad".into(), release("/other")),
                ("/tar".into(), tar),
                ("/sum".into(), format!("{sum}  {name}\n").into_bytes()),
                ("/other".into(), b"00  x".to_vec()),
            ])
        })
        .await;
        let client = reqwest::Client::new();
        let run = async |path: &str, current: &str| {
            from(&client, &format!("{url}{path}"), current, &bin.join("phx")).await.map_err(|e| e.to_string())
        };
        let now = || fs::read_to_string(bin.join("phx")).unwrap();
        let look = async |current: &str| {
            newer(&client, &format!("{url}/good"), current).await.unwrap().map(|r| r.version().to_string())
        };
        assert_eq!((look("0.10.0").await, look("0.9.0").await), (None, Some("0.10.0".into())));
        assert_eq!(now(), "old", "looking installs nothing");
        assert_eq!(run("/good", "0.10.0").await, Ok(None));
        assert!(run("/bad", "0.9.0").await.unwrap_err().contains("damaged"));
        assert_eq!(now(), "old");
        assert_eq!(run("/good", "0.9.0").await, Ok(Some("0.10.0".into())));
        assert_eq!(now(), "new");
        assert_eq!(fs::read_dir(&bin).unwrap().count(), 1);
    }
}
