//! The scope lock of the attacker, at the request layer. A request is sent only when its host is in scope:
//! loopback is always allowed (you test a local copy); any other host must be BOTH listed by the user AND
//! marked authorized (they confirmed written authorization IN WRITING). Nothing else is ever sent. This is
//! phx's "scope locked by the network" promise — the UI and the CLI must not offer a way around it.
use reqwest::Url;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Scope {
    /// Hosts the user authorized: "host" or "host:port". Loopback needs no entry.
    pub targets: Vec<String>,
    /// The user confirmed written authorization for the non-loopback targets above.
    pub authorized: bool,
}

const LOOPBACK: [&str; 5] = ["localhost", "127.0.0.1", "0.0.0.0", "::1", "[::1]"];

pub fn is_loopback(host: &str) -> bool {
    LOOPBACK.contains(&host.to_lowercase().as_str())
}

/// "host:port" of a URL, with the default port filled in from the scheme.
pub fn host_port(u: &Url) -> String {
    let port = u
        .port()
        .map(|p| p.to_string())
        .unwrap_or_else(|| if u.scheme() == "https" { "443".into() } else { "80".into() });
    format!("{}:{port}", u.host_str().unwrap_or_default().to_lowercase())
}

/// Whether this request may be sent. Loopback is always in scope; every other host must be listed in
/// `targets` (by host or host:port) and the scope must be authorized. Never panics.
pub fn in_scope(raw_url: &str, scope: &Scope) -> Result<Url, String> {
    let url = Url::parse(raw_url).map_err(|_| "The URL is not valid.".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(format!("Only http and https are sent, not {}.", url.scheme()));
    }
    let host = url.host_str().unwrap_or_default().to_lowercase();
    if is_loopback(&host) {
        return Ok(url);
    }
    let hp = host_port(&url);
    let listed = scope.targets.iter().any(|t| {
        let want = t.trim().to_lowercase();
        want == host || want == hp
    });
    if !listed {
        return Err(format!("{hp} is not in scope. Add it to the scope first."));
    }
    if !scope.authorized {
        return Err(format!(
            "{hp} is outside loopback: turn the scope to \"authorized\" only with the owner's written authorization."
        ));
    }
    Ok(url)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reflection {
    /// The payload came back exactly as sent: the response did not escape it.
    pub raw: bool,
    /// It came back HTML-escaped: reflected, but neutralized.
    pub escaped: bool,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// Looks for a payload in a response body: raw and unescaped is a real reflection to confirm; escaped means
/// the app neutralized it. A lead, never a verdict on its own.
pub fn reflects(payload: &str, body: &str) -> Reflection {
    let p = payload.trim();
    if p.chars().count() < 3 {
        return Reflection { raw: false, escaped: false };
    }
    let raw = body.contains(p);
    let escaped = html_escape(p);
    Reflection { raw, escaped: !raw && escaped != p && body.contains(&escaped) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_is_always_in_scope_and_others_need_authorization() {
        let empty = Scope::default();
        assert!(in_scope("http://127.0.0.1:3000/x", &empty).is_ok());
        assert!(in_scope("http://localhost/x", &empty).is_ok());
        assert!(in_scope("ftp://127.0.0.1/x", &empty).is_err());
        // Listed but not authorized, then authorized.
        let listed = Scope { targets: vec!["site.test:443".into()], authorized: false };
        assert!(in_scope("https://site.test/x", &listed).is_err());
        let ok = Scope { targets: vec!["site.test".into()], authorized: true };
        assert!(in_scope("https://site.test/x", &ok).is_ok());
        assert!(in_scope("https://other.test/x", &ok).is_err());
    }

    #[test]
    fn reflects_tells_raw_from_escaped() {
        assert!(reflects("<svg/onload=1>", "a <svg/onload=1> b").raw);
        let r = reflects("<svg/onload=1>", "a &lt;svg/onload=1&gt; b");
        assert!(r.escaped && !r.raw);
        assert!(!reflects("ab", "abc").raw); // too short to trust
    }
}
