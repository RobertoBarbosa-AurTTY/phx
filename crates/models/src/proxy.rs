//! A proxy on this computer, between Claude Code and an API that speaks like Anthropic's (DeepSeek, SandBase).
//!
//! It holds the API key, so the program, its tools and what they run never see it: they get a token that only works here,
//! while phx runs. It counts what each call used and cost, stops at the free model's daily limit, and prunes old results.
use crate::deepseek;
use crate::free::{self, Quota};
use crate::keys::{self, Key};
use crate::prune::prune;
use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use futures_util::StreamExt;
use phx_base::{jsonl, paths};
use phx_domain::session::ModelTokens;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::sync::OnceCell;

const MAX_BODY: usize = 100 * 1024 * 1024;

pub fn log_file() -> PathBuf {
    paths::state().join("proxy.jsonl")
}

/// One call to a model, a line of the log.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Call {
    pub at: String,
    pub model: String,
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    /// Share of the prompt that came from the cache, 0–100.
    pub cache_hit_pct: f64,
    pub usd: f64,
    pub ms: u64,
    pub status: u16,
    pub pruned: usize,
}

type Keys = Box<dyn Fn() -> Vec<String> + Send + Sync>;

/// The API behind a proxy.
struct Upstream {
    target: String,
    /// The one to use first; the next is tried once when it is refused for its quota.
    keys: Keys,
    /// The free model has a daily limit; DeepSeek has a price.
    quota: Option<Quota>,
    log: Option<PathBuf>,
}

pub struct Proxy {
    pub url: String,
    pub token: String,
    upstream: Upstream,
    client: reqwest::Client,
    /// Old results are cut. For the free model, a setting. For DeepSeek, it starts off and turns on when the cache was found
    /// cold: from then on the whole history is paid in full. Going back and forth would make every prompt miss the cache.
    pruning: AtomicBool,
}

impl Proxy {
    async fn start(upstream: Upstream) -> io::Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        // A redirect would take the key to another address.
        let client =
            reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().map_err(io::Error::other)?;
        let proxy = Arc::new(Self {
            url: format!("http://{}", listener.local_addr()?),
            token: format!("phx-{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
            upstream,
            client,
            pruning: AtomicBool::new(false),
        });
        let app = Router::new().fallback(handle).with_state(proxy.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Ok(proxy)
    }

    /// The environment for `claude` that sends everything here. Claude's own key must not go along.
    fn environment(&self, model: &str) -> Vec<(&'static str, String)> {
        let mut env = vec![
            ("ANTHROPIC_BASE_URL", self.url.clone()),
            ("ANTHROPIC_AUTH_TOKEN", self.token.clone()),
            ("ANTHROPIC_API_KEY", String::new()),
            ("ANTHROPIC_MODEL", model.to_string()),
        ];
        for tier in ["ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL"]
        {
            env.push((tier, model.to_string()));
        }
        env
    }

    fn admits(&self, headers: &HeaderMap) -> bool {
        let of = |name: HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
        let given = of(header::AUTHORIZATION).and_then(|v| v.strip_prefix("Bearer "));
        let given = given.or_else(|| of(HeaderName::from_static("x-api-key")));
        // A page in a browser may reach this port through a name of its own.
        let here = of(header::HOST).is_some_and(|host| self.url.strip_prefix("http://") == Some(host));
        here && given == Some(&self.token)
    }
}

/// Starts when it is first needed, and serves every tab.
pub async fn deepseek_env(model: &str) -> io::Result<Vec<(&'static str, String)>> {
    static PROXY: OnceCell<Arc<Proxy>> = OnceCell::const_new();
    let start = || Proxy::start(paid(Some(log_file())));
    let name = deepseek::api_name(model);
    let mut env = PROXY.get_or_try_init(start).await?.environment(&name);
    env.push(("CLAUDE_CODE_SUBAGENT_MODEL", name));
    Ok(env)
}

/// For code handed to DeepSeek, whose cost is logged apart.
pub(crate) async fn delegation_env(model: &str) -> io::Result<Vec<(&'static str, String)>> {
    let mut env = Proxy::start(paid(None)).await?.environment(model);
    env.push(("CLAUDE_CODE_SUBAGENT_MODEL", model.into()));
    Ok(env)
}

fn paid(log: Option<PathBuf>) -> Upstream {
    Upstream {
        target: deepseek::API.into(),
        keys: Box::new(|| Key::Deepseek.read().into_iter().collect()),
        quota: None,
        log,
    }
}

pub async fn free_env(model: &str, prune: bool) -> io::Result<Vec<(&'static str, String)>> {
    static PROXY: OnceCell<Arc<Proxy>> = OnceCell::const_new();
    let start = || {
        let keys = Box::new(|| keys::free_keys(Quota::default().used()));
        Proxy::start(Upstream { target: free::API.into(), keys, quota: Some(Quota::default()), log: None })
    };
    let proxy = PROXY.get_or_try_init(start).await?;
    proxy.pruning.store(prune, Ordering::Relaxed);
    Ok(proxy.environment(free::api_name(model)))
}

fn refuse(status: StatusCode, kind: &str, message: &str) -> Response {
    let body = json!({ "type": "error", "error": { "type": kind, "message": message } }).to_string();
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn handle(State(proxy): State<Arc<Proxy>>, request: Request) -> Response {
    if !proxy.admits(request.headers()) {
        return refuse(StatusCode::UNAUTHORIZED, "authentication_error", "this proxy only serves phx");
    }
    match forward(proxy, request).await {
        Ok(response) => response,
        // Without the address: `reqwest` puts it in its message.
        Err(e) => {
            refuse(StatusCode::BAD_GATEWAY, "api_error", &format!("could not reach the model: {}", e.without_url()))
        }
    }
}

async fn forward(proxy: Arc<Proxy>, request: Request) -> Result<Response, reqwest::Error> {
    let (parts, body) = request.into_parts();
    let Ok(mut body) = to_bytes(body, MAX_BODY).await else {
        return Ok(refuse(StatusCode::PAYLOAD_TOO_LARGE, "invalid_request_error", "the request is too large"));
    };
    // What the providers count and charge.
    let calls_model = parts.method == "POST" && parts.uri.path().contains("messages");
    let keys = (proxy.upstream.keys)();
    if keys.is_empty() {
        return Ok(refuse(StatusCode::BAD_REQUEST, "invalid_request_error", "phx has no key for this model"));
    }
    if calls_model && proxy.upstream.quota.as_ref().is_some_and(|q| !q.take()) {
        // Not a 429, which would be tried again.
        return Ok(refuse(StatusCode::BAD_REQUEST, "invalid_request_error", &free::limit_reached()));
    }
    let mut call = Call { at: Utc::now().to_rfc3339(), ..Call::default() };
    let pruning = proxy.pruning.load(Ordering::Relaxed);
    if calls_model && let Ok(mut parsed) = serde_json::from_slice::<Value>(&body) {
        call.model = parsed["model"].as_str().unwrap_or_default().into();
        if pruning {
            call.pruned = prune(&mut parsed);
        }
        if call.pruned > 0 {
            body = Bytes::from(parsed.to_string());
        }
    }
    let path = parts.uri.path_and_query().map_or("", |p| p.as_str());
    let url = format!("{}{path}", proxy.upstream.target);
    let mut headers = parts.headers;
    for name in ["host", "content-length", "connection", "accept-encoding", "authorization", "x-api-key"] {
        headers.remove(name);
    }
    let send = |key: &str| {
        proxy
            .client
            .request(parts.method.clone(), &url)
            .headers(headers.clone())
            .bearer_auth(key)
            .body(body.clone())
            .send()
    };
    let started = Instant::now();
    let mut answer = send(&keys[0]).await?;
    if let (429, Some(other)) = (answer.status().as_u16(), keys.get(1)) {
        answer = send(other).await?;
    }
    let status = answer.status();
    let mut out = Response::builder().status(status);
    for (name, value) in answer.headers() {
        if !["content-encoding", "content-length", "transfer-encoding", "connection"].contains(&name.as_str()) {
            out = out.header(name, value);
        }
    }
    call.status = status.as_u16();
    let mut meter = calls_model.then(|| Meter { proxy: proxy.clone(), call, started, pruning, line: vec![] });
    // The bytes pass as they come: the answer is not held back.
    let stream = answer.bytes_stream().inspect(move |chunk| {
        if let (Some(meter), Ok(chunk)) = (&mut meter, chunk) {
            meter.read(chunk);
        }
    });
    Ok(out.body(Body::from_stream(stream)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response()))
}

/// Reads what a call used while its answer passes, and records it at the end, also when the user stops the answer.
struct Meter {
    proxy: Arc<Proxy>,
    call: Call,
    started: Instant,
    pruning: bool,
    /// The line of the stream not complete yet.
    line: Vec<u8>,
}

impl Meter {
    fn read(&mut self, chunk: &[u8]) {
        for part in chunk.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                self.take_line();
            }
        }
    }

    /// A `data:` of the stream, or the whole answer when it is not one.
    fn take_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        let line = line.trim_ascii();
        let Ok(event) = serde_json::from_slice::<Value>(line.strip_prefix(b"data:").unwrap_or(line)) else { return };
        for message in [&event, &event["message"]] {
            if let Some(model) = message["model"].as_str() {
                self.call.model = model.into();
            }
            let usage = &message["usage"];
            let set = |field: &mut u64, key: &str| *field = usage[key].as_u64().unwrap_or(*field);
            set(&mut self.call.input, "input_tokens");
            set(&mut self.call.output, "output_tokens");
            set(&mut self.call.cache_read, "cache_read_input_tokens");
            set(&mut self.call.cache_write, "cache_creation_input_tokens");
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.take_line();
        let upstream = &self.proxy.upstream;
        let call = &mut self.call;
        let prompt = call.input + call.cache_read + call.cache_write;
        if upstream.quota.is_none() {
            if prompt > 0 && call.cache_read == 0 && !self.pruning {
                self.proxy.pruning.store(true, Ordering::Relaxed);
            }
            let tokens = ModelTokens {
                input_tokens: call.input,
                output_tokens: call.output,
                cache_read_input_tokens: call.cache_read,
                cache_creation_input_tokens: call.cache_write,
            };
            call.usd = deepseek::price(&call.model, Utc::now()).cost(&tokens);
        }
        if prompt > 0 {
            call.cache_hit_pct = (call.cache_read as f64 / prompt as f64 * 1000.0).round() / 10.0;
        }
        call.ms = self.started.elapsed().as_millis() as u64;
        if let Some(log) = &upstream.log {
            // Only a record: an answer never fails because of it.
            let _ = jsonl::append(log, call);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prune::tests::conversation;
    use std::path::Path;
    use std::sync::Mutex;

    type Seen = Arc<Mutex<Vec<(String, Value)>>>;

    /// An API that keeps what it was asked (key and body). `spent` is refused with 429; `cached` tokens come from the cache.
    async fn api(cached: u64) -> (String, Seen) {
        let seen: Seen = Seen::default();
        let kept = seen.clone();
        let app = Router::new().fallback(move |request: Request| {
            let kept = kept.clone();
            async move {
                let key = request.headers()["authorization"].to_str().unwrap().replace("Bearer ", "");
                assert!(!request.headers().contains_key("x-api-key"));
                let body = to_bytes(request.into_body(), MAX_BODY).await.unwrap();
                kept.lock().unwrap().push((key.clone(), serde_json::from_slice(&body).unwrap_or_default()));
                if key == "spent" {
                    return (StatusCode::TOO_MANY_REQUESTS, String::new());
                }
                let start = json!({"type": "message_start", "message": {"model": "deepseek-flash", "usage": {"input_tokens": 100, "cache_read_input_tokens": cached}}});
                (StatusCode::OK, format!("event: x\ndata: {start}\n\ndata: {{\"type\":\"message_delta\",\"usage\":{{\"output_tokens\":7}}}}\n\ndata: [DONE]\n\n"))
            }
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, seen)
    }

    async fn proxy(target: &str, keys: &[&str], quota: Option<&Path>, log: Option<PathBuf>) -> Arc<Proxy> {
        let keys: Vec<String> = keys.iter().map(ToString::to_string).collect();
        let quota = quota.map(|f| Quota::at(f.into()));
        Proxy::start(Upstream { target: target.into(), keys: Box::new(move || keys.clone()), quota, log })
            .await
            .unwrap()
    }

    async fn ask(p: &Proxy, body: &Value) -> (u16, String) {
        let request =
            reqwest::Client::new().post(format!("{}/v1/messages?beta=1", p.url)).header("x-api-key", &p.token);
        let r = request.body(body.to_string()).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }

    #[tokio::test]
    async fn only_who_has_the_token_gets_in() {
        let (url, seen) = api(0).await;
        let p = proxy(&url, &["real"], None, None).await;
        let client = reqwest::Client::new();
        let messages = format!("{}/v1/messages", p.url);
        let none = client.post(&messages).send().await.unwrap();
        let wrong = client.post(&messages).bearer_auth("phx-guess").send().await.unwrap();
        let rebound = client.post(&messages).bearer_auth(&p.token).header("host", "evil.example").send().await.unwrap();
        assert_eq!([none.status(), wrong.status(), rebound.status()].map(|s| s.as_u16()), [401, 401, 401]);
        assert!(seen.lock().unwrap().is_empty());
        assert!(p.environment("m").iter().all(|(_, v)| v != "real"), "the key does not leave the proxy");
    }

    #[tokio::test]
    async fn puts_the_key_passes_the_answer_and_records_the_cost() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log.jsonl");
        let (url, seen) = api(300).await;
        let p = proxy(&url, &["real"], None, Some(log.clone())).await;
        let body = conversation(3, 5000);
        let (status, text) = ask(&p, &body).await;
        assert!(status == 200 && text.ends_with("data: [DONE]\n\n"));
        assert_eq!(seen.lock().unwrap()[0], ("real".to_string(), body), "a warm cache is not broken");
        let calls: Vec<Call> = jsonl::read(&log);
        assert_eq!((calls[0].input, calls[0].cache_read, calls[0].output, calls[0].cache_hit_pct), (100, 300, 7, 75.0));
        assert!(calls[0].usd > 0.0);
    }

    #[tokio::test]
    async fn prunes_from_the_first_cold_cache_on() {
        let (url, seen) = api(0).await;
        let p = proxy(&url, &["real"], None, None).await;
        let body = conversation(3, 5000);
        ask(&p, &body).await;
        ask(&p, &body).await;
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].1, body);
        assert!(seen[1].1.to_string().contains("[pruned: Read"));
    }

    #[tokio::test]
    async fn a_spent_key_gives_way_to_the_other_once() {
        let (url, seen) = api(0).await;
        let p = proxy(&url, &["spent", "good"], None, None).await;
        assert_eq!(ask(&p, &json!({})).await.0, 200);
        assert_eq!(seen.lock().unwrap().iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), ["spent", "good"]);
        let p = proxy(&url, &["spent"], None, None).await;
        assert_eq!(ask(&p, &json!({})).await.0, 429);
    }

    #[tokio::test]
    async fn past_the_daily_limit_nothing_goes_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("q.json");
        let (url, seen) = api(0).await;
        let p = proxy(&url, &["real"], Some(&file), None).await;
        assert_eq!(ask(&p, &json!({})).await.0, 200);
        assert_eq!(Quota::at(file.clone()).used(), 1);
        std::fs::write(&file, json!({"day": free::utc_day(), "used": 400}).to_string()).unwrap();
        let (status, text) = ask(&p, &json!({})).await;
        assert!(status == 400 && text.contains("free daily limit reached"));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
