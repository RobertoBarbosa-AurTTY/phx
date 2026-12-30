//! The shared copy, in a Postgres database (Neon).
use anyhow::{Context, bail};
use chrono::{DateTime, Utc};
use phx_usage::Row as Usage;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio_postgres::config::{Host, SslMode};
use tokio_postgres::types::{ToSql, Type};
use tokio_postgres::{Client, Config, Row};

#[derive(Clone, Debug)]
pub struct Setting {
    pub key: String,
    /// JSON.
    pub value: String,
    pub updated_at: DateTime<Utc>,
    pub machine: String,
}

/// Without content and hash: it was deleted, which a computer that still has the file must know.
#[derive(Clone, Debug)]
pub struct File {
    pub path: String,
    pub content: Option<String>,
    pub hash: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub machine: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    pub uid: String,
    pub id: i32,
    pub project: String,
    pub title: String,
    pub status: String,
    pub scope: String,
    pub result: String,
    pub created: String,
    pub updated: String,
    pub delivered: Option<String>,
    pub minutes: Option<i32>,
    /// The note as it is, with what the fields above do not have.
    pub content: String,
    pub machine: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct Secret {
    pub name: String,
    pub cipher: String,
    pub hash: String,
    pub updated_at: DateTime<Utc>,
    pub machine: String,
}

type Done<T = ()> = anyhow::Result<T>;

/// What the sync needs of a database; the tests have one in memory.
pub trait Store: Sync {
    fn settings(&self) -> impl Future<Output = Done<Vec<Setting>>> + Send;
    fn put_setting(&self, s: Setting) -> impl Future<Output = Done> + Send;
    fn files(&self) -> impl Future<Output = Done<Vec<File>>> + Send;
    /// Only if the file still has the hash `expected`; false when another computer wrote it meanwhile.
    fn put_file(&self, f: File, expected: Option<&str>) -> impl Future<Output = Done<bool>> + Send;
    fn tickets(&self) -> impl Future<Output = Done<Vec<Ticket>>> + Send;
    fn put_ticket(&self, t: Ticket) -> impl Future<Output = Done> + Send;
    fn secrets(&self) -> impl Future<Output = Done<Vec<Secret>>> + Send;
    fn put_secret(&self, s: Secret) -> impl Future<Output = Done> + Send;
    fn put_usage(&self, rows: &[Usage]) -> impl Future<Output = Done> + Send;
    fn usage(&self, since: DateTime<Utc>) -> impl Future<Output = Done<Vec<Usage>>> + Send;
    /// What each computer used of the free model in a day.
    fn free_usage(&self, day: &str) -> impl Future<Output = Done<Vec<(String, u32)>>> + Send;
    /// Only ever raises it.
    fn raise_free_usage(&self, day: &str, machine: &str, used: u32) -> impl Future<Output = Done> + Send;
    fn touch_machine(&self, name: &str) -> impl Future<Output = Done> + Send;
}

pub struct Postgres(Client);

type Params<'a> = &'a [(&'a (dyn ToSql + Sync), Type)];

impl Postgres {
    /// A connection for one use: the database sleeps while nobody is connected.
    pub async fn connect(url: &str) -> Done<Self> {
        // Its errors never quote the address, which has the password.
        let mut config: Config = url.trim().parse().context("neon.url is not a Postgres address")?;
        let local = |h: &Host| matches!(h, Host::Tcp(name) if name == "127.0.0.1" || name == "localhost");
        if !config.get_hosts().iter().all(local) {
            config.ssl_mode(SslMode::Require);
        }
        config.connect_timeout(Duration::from_secs(15));
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let (client, connection) = config.connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls)).await?;
        // Ends with the client; its error reaches whoever is waiting for an answer.
        tokio::spawn(connection);
        client.batch_execute(TABLES).await?;
        Ok(Self(client))
    }

    /// Typed, so it never makes a named statement: Neon's pooler shares those between clients.
    async fn query(&self, sql: &str, params: Params<'_>) -> Done<Vec<Row>> {
        Ok(self.0.query_typed(sql, params).await?)
    }
}

const TABLES: &str = "
create table if not exists settings (
  key text primary key, value text not null, updated_at timestamptz not null, machine text not null);
create table if not exists files (
  path text primary key, content text, hash text, updated_at timestamptz not null,
  deleted boolean not null default false, machine text not null);
create table if not exists machines (name text primary key, last_sync timestamptz);
create table if not exists tickets (
  uid text primary key, id integer not null, project text not null, title text not null,
  status text not null, scope text not null, result text not null, created text not null,
  updated text not null, delivered text, minutes integer, content text not null,
  machine text not null, updated_at timestamptz not null);
create table if not exists usage (
  id text primary key, at timestamptz not null, machine text not null, project text not null,
  model text not null, provider text not null, tokens_in integer not null, tokens_out integer not null,
  cache_read integer not null, cost_usd double precision, duration_ms integer not null, ok boolean not null);
create index if not exists usage_at on usage (at);
create table if not exists free_usage (
  day text not null, machine text not null, used integer not null, updated_at timestamptz not null,
  primary key (day, machine));
create table if not exists secrets (
  name text primary key, cipher text not null, hash text not null, updated_at timestamptz not null, machine text not null);";

fn small(n: u64) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl Store for Postgres {
    async fn settings(&self) -> Done<Vec<Setting>> {
        let rows = self.query("select key, value, updated_at, machine from settings", &[]).await?;
        let read = |r: &Row| Setting { key: r.get(0), value: r.get(1), updated_at: r.get(2), machine: r.get(3) };
        Ok(rows.iter().map(read).collect())
    }

    async fn put_setting(&self, s: Setting) -> Done {
        let sql = "insert into settings (key, value, updated_at, machine) values ($1, $2, $3, $4)
            on conflict (key) do update set value = excluded.value, updated_at = excluded.updated_at, machine = excluded.machine";
        let t = Type::TEXT;
        let params: Params =
            &[(&s.key, t.clone()), (&s.value, t.clone()), (&s.updated_at, Type::TIMESTAMPTZ), (&s.machine, t)];
        self.query(sql, params).await.map(drop)
    }

    async fn files(&self) -> Done<Vec<File>> {
        let sql = "select path, content, hash, updated_at, machine, deleted from files";
        let read = |r: &Row| {
            let gone: bool = r.get(5);
            File {
                path: r.get(0),
                content: r.get::<_, Option<String>>(1).filter(|_| !gone),
                hash: r.get::<_, Option<String>>(2).filter(|_| !gone),
                updated_at: r.get(3),
                machine: r.get(4),
            }
        };
        Ok(self.query(sql, &[]).await?.iter().map(read).collect())
    }

    async fn put_file(&self, f: File, expected: Option<&str>) -> Done<bool> {
        let sql =
            "insert into files (path, content, hash, updated_at, deleted, machine) values ($1, $2, $3, $4, $5, $6)
            on conflict (path) do update set content = excluded.content, hash = excluded.hash,
              updated_at = excluded.updated_at, deleted = excluded.deleted, machine = excluded.machine
            where files.hash is not distinct from $7 returning path";
        let (t, gone) = (Type::TEXT, f.content.is_none());
        let params: Params = &[
            (&f.path, t.clone()),
            (&f.content, t.clone()),
            (&f.hash, t.clone()),
            (&f.updated_at, Type::TIMESTAMPTZ),
            (&gone, Type::BOOL),
            (&f.machine, t.clone()),
            (&expected, t),
        ];
        Ok(!self.query(sql, params).await?.is_empty())
    }

    async fn tickets(&self) -> Done<Vec<Ticket>> {
        let sql =
            "select uid, id, project, title, status, scope, result, created, updated, delivered, minutes, content,
            machine, updated_at from tickets";
        let read = |r: &Row| Ticket {
            uid: r.get(0),
            id: r.get(1),
            project: r.get(2),
            title: r.get(3),
            status: r.get(4),
            scope: r.get(5),
            result: r.get(6),
            created: r.get(7),
            updated: r.get(8),
            delivered: r.get(9),
            minutes: r.get(10),
            content: r.get(11),
            machine: r.get(12),
            updated_at: r.get(13),
        };
        Ok(self.query(sql, &[]).await?.iter().map(read).collect())
    }

    async fn put_ticket(&self, t: Ticket) -> Done {
        let sql =
            "insert into tickets (uid, id, project, title, status, scope, result, created, updated, delivered, minutes,
              content, machine, updated_at) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
            on conflict (uid) do update set id = excluded.id, project = excluded.project, title = excluded.title,
              status = excluded.status, scope = excluded.scope, result = excluded.result, created = excluded.created,
              updated = excluded.updated, delivered = excluded.delivered, minutes = excluded.minutes,
              content = excluded.content, machine = excluded.machine, updated_at = excluded.updated_at";
        let text = Type::TEXT;
        let params: Params = &[
            (&t.uid, text.clone()),
            (&t.id, Type::INT4),
            (&t.project, text.clone()),
            (&t.title, text.clone()),
            (&t.status, text.clone()),
            (&t.scope, text.clone()),
            (&t.result, text.clone()),
            (&t.created, text.clone()),
            (&t.updated, text.clone()),
            (&t.delivered, text.clone()),
            (&t.minutes, Type::INT4),
            (&t.content, text.clone()),
            (&t.machine, text),
            (&t.updated_at, Type::TIMESTAMPTZ),
        ];
        self.query(sql, params).await.map(drop)
    }

    async fn secrets(&self) -> Done<Vec<Secret>> {
        let rows = self.query("select name, cipher, hash, updated_at, machine from secrets", &[]).await?;
        let read = |r: &Row| Secret {
            name: r.get(0),
            cipher: r.get(1),
            hash: r.get(2),
            updated_at: r.get(3),
            machine: r.get(4),
        };
        Ok(rows.iter().map(read).collect())
    }

    async fn put_secret(&self, s: Secret) -> Done {
        let sql = "insert into secrets (name, cipher, hash, updated_at, machine) values ($1, $2, $3, $4, $5)
            on conflict (name) do update set cipher = excluded.cipher, hash = excluded.hash,
              updated_at = excluded.updated_at, machine = excluded.machine";
        let t = Type::TEXT;
        let params: Params = &[
            (&s.name, t.clone()),
            (&s.cipher, t.clone()),
            (&s.hash, t.clone()),
            (&s.updated_at, Type::TIMESTAMPTZ),
            (&s.machine, t),
        ];
        self.query(sql, params).await.map(drop)
    }

    async fn put_usage(&self, rows: &[Usage]) -> Done {
        let sql =
            "insert into usage (id, at, machine, project, model, provider, tokens_in, tokens_out, cache_read, cost_usd,
              duration_ms, ok) values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) on conflict (id) do nothing";
        for r in rows {
            // A line that is not whole is left out, or it would stop the others for ever.
            let Ok(at) = r.at.parse::<DateTime<Utc>>() else { continue };
            if r.id.is_empty() {
                continue;
            }
            let t = Type::TEXT;
            let params: Params = &[
                (&r.id, t.clone()),
                (&at, Type::TIMESTAMPTZ),
                (&r.machine, t.clone()),
                (&r.project, t.clone()),
                (&r.model, t.clone()),
                (&r.provider, t),
                (&small(r.tokens_in), Type::INT4),
                (&small(r.tokens_out), Type::INT4),
                (&small(r.cache_read), Type::INT4),
                (&r.cost_usd, Type::FLOAT8),
                (&small(r.duration_ms), Type::INT4),
                (&r.ok, Type::BOOL),
            ];
            self.query(sql, params).await?;
        }
        Ok(())
    }

    async fn usage(&self, since: DateTime<Utc>) -> Done<Vec<Usage>> {
        let sql = "select id, at, machine, project, model, provider, tokens_in, tokens_out, cache_read, cost_usd,
            duration_ms, ok from usage where at >= $1 order by at";
        let n = |r: &Row, i: usize| u64::try_from(r.get::<_, i32>(i)).unwrap_or(0);
        let read = |r: &Row| Usage {
            id: r.get(0),
            at: r.get::<_, DateTime<Utc>>(1).to_rfc3339(),
            machine: r.get(2),
            project: r.get(3),
            model: r.get(4),
            provider: r.get(5),
            tokens_in: n(r, 6),
            tokens_out: n(r, 7),
            cache_read: n(r, 8),
            cost_usd: r.get(9),
            duration_ms: n(r, 10),
            ok: r.get(11),
        };
        Ok(self.query(sql, &[(&since, Type::TIMESTAMPTZ)]).await?.iter().map(read).collect())
    }

    async fn free_usage(&self, day: &str) -> Done<Vec<(String, u32)>> {
        let rows = self.query("select machine, used from free_usage where day = $1", &[(&day, Type::TEXT)]).await?;
        Ok(rows.iter().map(|r| (r.get(0), u32::try_from(r.get::<_, i32>(1)).unwrap_or(0))).collect())
    }

    async fn raise_free_usage(&self, day: &str, machine: &str, used: u32) -> Done {
        let sql = "insert into free_usage (day, machine, used, updated_at) values ($1, $2, $3, now())
            on conflict (day, machine) do update set used = excluded.used, updated_at = now()
            where free_usage.used < excluded.used";
        let used = small(used.into());
        self.query(sql, &[(&day, Type::TEXT), (&machine, Type::TEXT), (&used, Type::INT4)]).await.map(drop)
    }

    async fn touch_machine(&self, name: &str) -> Done {
        let sql = "insert into machines (name, last_sync) values ($1, now())
            on conflict (name) do update set last_sync = excluded.last_sync";
        self.query(sql, &[(&name, Type::TEXT)]).await.map(drop)
    }
}

/// The address of the database, from the file the user puts it in.
pub fn url() -> Done<String> {
    let file = phx_base::paths::config().join("neon.url");
    let url =
        std::fs::read_to_string(&file).with_context(|| format!("could not read {}", phx_base::paths::tilde(&file)))?;
    if url.trim().is_empty() {
        bail!("neon.url is empty");
    }
    Ok(url.trim().into())
}
