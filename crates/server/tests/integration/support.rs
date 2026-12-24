//! A database and a server of their own for each test.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use fleet_core::pipeline::Protocol;
use fleet_server::app::App;
use fleet_server::settings::Settings;
use futures_util::StreamExt as _;
use serde_json::Value as Json;
use sha2::{Digest as _, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection as _, PgConnection, PgPool};
use tokio::net::TcpStream;
use tokio::sync::{OnceCell, mpsc};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tracing_subscriber::EnvFilter;

pub const SECRET: &str = "internal-test-secret";
const DEFAULT_ADMIN_URL: &str = "postgres://fleet_super:fleet@localhost:5433/postgres";

/// Owns the databases. An ordinary role, as on a managed Postgres, so that row-level security counts.
const ROLE: &str = "fleet_server_test";

static NEXT: AtomicU32 = AtomicU32::new(1);
static TEMPLATE: OnceCell<Option<Template>> = OnceCell::const_new();

/// A migrated database that every test copies. It stays for the next run, until the migrations change.
#[derive(Clone)]
struct Template {
    admin: PgConnectOptions,
    name: String,
}

async fn execute(connection: &mut PgConnection, statement: String) {
    let result = sqlx::raw_sql(&statement).execute(connection).await;
    result.unwrap_or_else(|error| panic!("{statement}: {error}"));
}

async fn databases(connection: &mut PgConnection, pattern: String) -> Vec<String> {
    let query = "SELECT datname::text FROM pg_database WHERE datname LIKE $1";
    sqlx::query_scalar(query).bind(pattern).fetch_all(connection).await.unwrap()
}

/// `None` without a Postgres where databases can be created.
async fn template() -> Option<Template> {
    let given = std::env::var("TEST_DATABASE_URL").ok();
    let admin: PgConnectOptions = given.as_deref().unwrap_or(DEFAULT_ADMIN_URL).parse().unwrap();
    let mut connection = match PgConnection::connect_with(&admin).await {
        Ok(connection) => connection,
        Err(error) if given.is_none() => {
            eprintln!("Database tests are skipped, set TEST_DATABASE_URL to run them: {error}");
            return None;
        }
        Err(error) => panic!("cannot reach TEST_DATABASE_URL: {error}"),
    };
    execute(&mut connection, "SELECT pg_advisory_lock(7233819)".to_owned()).await;

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/db/migrations");
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "sql"));
    files.sort();
    let migrations: Vec<String> = files.iter().map(|file| std::fs::read_to_string(file).unwrap()).collect();
    let name = format!("{ROLE}_{}", &hex::encode(Sha256::digest(migrations.concat()))[..8]);

    // Copies of tests that failed, and templates of older migrations.
    for old in databases(&mut connection, format!("{ROLE}%")).await {
        if old != name {
            let _ = sqlx::raw_sql(&format!("DROP DATABASE {old}")).execute(&mut connection).await;
        }
    }
    if databases(&mut connection, name.clone()).await.is_empty() {
        let role = format!(
            "DO $$ BEGIN CREATE ROLE {ROLE} LOGIN PASSWORD 'test' NOSUPERUSER NOBYPASSRLS; \
             EXCEPTION WHEN duplicate_object THEN NULL; END $$"
        );
        execute(&mut connection, role).await;
        execute(&mut connection, format!("CREATE DATABASE {name}_new OWNER {ROLE}")).await;
        let owner = admin.clone().username(ROLE).password("test").database(&format!("{name}_new"));
        let mut migrating = PgConnection::connect_with(&owner).await.unwrap();
        for file in &migrations {
            // A transaction each, as the migration command does.
            execute(&mut migrating, format!("BEGIN; {file}; COMMIT")).await;
        }
        migrating.close().await.unwrap();
        execute(&mut connection, format!("ALTER DATABASE {name}_new RENAME TO {name}")).await;
    }
    Some(Template { admin, name })
}

pub struct TestDatabase {
    admin: PgConnectOptions,
    name: String,
    pub url: String,
    /// Sees all tenants.
    pub pool: PgPool,
}

impl TestDatabase {
    pub async fn create() -> Option<Self> {
        let Template { admin, name: template } = TEMPLATE.get_or_init(template).await.clone()?;
        let name = format!("{template}_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let mut connection = PgConnection::connect_with(&admin).await.unwrap();
        // Copies must not overlap.
        static COPY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let guard = COPY.lock().await;
        execute(&mut connection, format!("CREATE DATABASE {name} OWNER {ROLE} TEMPLATE {template}")).await;
        drop(guard);
        let url = format!("postgres://{ROLE}:test@{}:{}/{name}", admin.get_host(), admin.get_port());
        let options: PgConnectOptions = url.parse().unwrap();
        let pool = PgPoolOptions::new().max_connections(3).connect_with(options.options([("fleet.system", "on")]));
        Some(Self { pool: pool.await.unwrap(), admin, name, url })
    }

    /// Runs statements as the first tenant, so that `tenantid` can be left out.
    pub async fn run(&self, statements: &str) {
        self.run_as(1, statements).await;
    }

    pub async fn run_as(&self, tenant: i64, statements: &str) {
        let mut transaction = self.pool.begin().await.unwrap();
        execute(&mut transaction, format!("SET LOCAL fleet.tenant_id = '{tenant}'; {statements}")).await;
        transaction.commit().await.unwrap();
    }

    pub async fn count(&self, query: &str) -> i64 {
        sqlx::query_scalar(query).fetch_one(&self.pool).await.unwrap()
    }

    /// Rows as JSON.
    pub async fn rows(&self, query: &str) -> Vec<Json> {
        let query = format!("SELECT to_jsonb(row) FROM ({query}) AS row");
        sqlx::query_scalar(&query).fetch_all(&self.pool).await.unwrap()
    }

    pub async fn wait_for(&self, query: &str, expected: i64) {
        let mut last = 0;
        for _ in 0..200 {
            last = self.count(query).await;
            if last == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{query}: {last}, not {expected}");
    }

    /// A signed-in browser of a user. Returns its cookie.
    pub async fn sign_in(&self, tenant: i64, user: i64) -> String {
        let id = format!("session-{user}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        sqlx::query(
            "INSERT INTO fleet_sessions (idhash, userid, tenantid, expiresat) VALUES ($1, $2, $3, now() + '1 hour')",
        )
        .bind(hex::encode(Sha256::digest(&id)))
        .bind(user)
        .bind(tenant)
        .execute(&self.pool)
        .await
        .unwrap();
        format!("JSESSIONID={id}")
    }

    pub async fn drop(self) {
        self.pool.close().await;
        let mut connection = PgConnection::connect_with(&self.admin).await.unwrap();
        execute(&mut connection, format!("DROP DATABASE {} WITH (FORCE)", self.name)).await;
    }
}

/// The real protocols and the made-up one.
pub fn protocols() -> Vec<Protocol> {
    let mut protocols = fleet_protocols::all();
    protocols.push(crate::demo::protocol());
    protocols
}

/// A request that a stub received.
pub struct Received {
    pub path: String,
    pub authorization: Option<String>,
    pub body: String,
}

/// Some service on the internet, which accepts everything and passes it on.
pub async fn web_stub() -> (String, mpsc::UnboundedReceiver<Received>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/stub", listener.local_addr().unwrap());
    let accept = async move |request: axum::extract::Request| {
        let path = request.uri().to_string();
        let authorization = request.headers().get("authorization").map(|value| value.to_str().unwrap().to_owned());
        let body = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        let _ = sender.send(Received { path, authorization, body });
        axum::Json(serde_json::json!({ "ids": ["1"], "status": 200 }))
    };
    let router = axum::Router::new().fallback(accept);
    tokio::spawn(async move { axum::serve(listener, router).await });
    (url, receiver)
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

pub struct Fleet {
    pub app: App,
    pub device_port: u16,
    pub client: reqwest::Client,
    _media: tempfile::TempDir,
}

impl Fleet {
    pub async fn start(database: &TestDatabase, variables: &[(&str, &str)]) -> Self {
        Self::start_with(database, protocols(), variables).await
    }

    pub async fn start_with(database: &TestDatabase, protocols: Vec<Protocol>, variables: &[(&str, &str)]) -> Self {
        // `RUST_LOG=fleet=debug` shows what a server does.
        let _ = tracing_subscriber::fmt().with_env_filter(EnvFilter::from_default_env()).with_test_writer().try_init();
        let media = tempfile::tempdir().unwrap();
        let device_port = free_port();
        let mut all = vec![
            ("DATABASE_URL".to_owned(), database.url.clone()),
            ("WEB_PORT".to_owned(), "0".to_owned()),
            ("WEB_ADDRESS".to_owned(), "127.0.0.1".to_owned()),
            ("OSMAND_PORT".to_owned(), device_port.to_string()),
            ("MEDIA_PATH".to_owned(), media.path().to_str().unwrap().to_owned()),
            ("FLEET_INTERNAL_SECRET".to_owned(), SECRET.to_owned()),
            ("SERVER_BUFFERING_THRESHOLD".to_owned(), "0".to_owned()),
            ("DATABASE_MAX_POOL_SIZE".to_owned(), "5".to_owned()),
        ];
        all.extend(variables.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
        let settings = Settings::from_parts(None, all).unwrap();
        let app = App::start(settings, protocols).await.unwrap();
        Self { app, device_port, client: reqwest::Client::builder().no_proxy().build().unwrap(), _media: media }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.app.web_address)
    }

    /// Sends a position as the OsmAnd app does. Returns the status of the answer.
    pub async fn osmand(&self, query: &str) -> u16 {
        let url = format!("http://127.0.0.1:{}/?{query}", self.device_port);
        self.client.post(url).send().await.unwrap().status().as_u16()
    }

    pub fn internal(&self, method: &str, path: &str) -> reqwest::RequestBuilder {
        self.client.request(method.parse().unwrap(), self.url(path)).bearer_auth(SECRET)
    }

    pub async fn internal_json(&self, method: &str, path: &str, body: Option<Json>) -> (u16, Json) {
        let mut request = self.internal(method, path);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        (response.status().as_u16(), response.json().await.unwrap_or(Json::Null))
    }

    pub async fn browser(&self, cookie: &str) -> Browser {
        let mut request = format!("ws://{}/api/socket", self.app.web_address).into_client_request().unwrap();
        request.headers_mut().insert("cookie", cookie.parse().unwrap());
        let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        Browser(socket)
    }
}

/// An open live connection.
pub struct Browser(pub WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Browser {
    /// The next message, or `None` when nothing comes within `limit`.
    pub async fn next(&mut self, limit: Duration) -> Option<Message> {
        tokio::time::timeout(limit, self.0.next()).await.ok()?.map(Result::unwrap)
    }

    /// Reads until a message has `key`, and returns that part.
    pub async fn wait_for(&mut self, key: &str) -> Json {
        let limit = tokio::time::Instant::now() + Duration::from_secs(10);
        while let Some(message) = self.next(limit - tokio::time::Instant::now()).await {
            if let Message::Text(text) = message {
                let mut message: Json = serde_json::from_str(&text).unwrap();
                if let Some(part) = message.get_mut(key) {
                    return part.take();
                }
            }
        }
        panic!("no message with {key}");
    }
}
