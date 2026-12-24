//! Puts the parts of the server together, starts them and stops them in order.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use fancy_regex::Regex;
use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::pipeline::Protocol;
use fleet_processing::model::{Device, Event};
use fleet_processing::{Lookups, Processor};
use fleet_providers::Providers;
use fleet_providers::inngest::InngestClient;
use fleet_providers::sms::{self, SmsClient};
use sqlx::PgPool;
use tokio::sync::{Mutex, Notify, mpsc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::blocking::Blocking;
use crate::cache::{Cache, Change, Listener, Source};
use crate::commands::{AccessToken, PushUrls};
use crate::db::{self, Backoff, StatusRow};
use crate::forward::{CountedLookups, Forwarders};
use crate::gateway::{self, Gateway};
use crate::http;
use crate::ingest::{self, Ingest};
use crate::live::Hub;
use crate::media::MediaStore;
use crate::services::UnknownIds;
use crate::sessions::Sessions;
use crate::settings::Settings;
use crate::stats::Statistics;
use crate::video::VideoStreams;

/// Connections for decoders that need an answer from the database at once.
const BLOCKING_CONNECTIONS: u32 = 4;
/// How long a stop may take for positions that are being processed.
const FINISH_LIMIT: Duration = Duration::from_secs(20);

/// Everything that the parts of the server share.
pub struct Core {
    pub settings: Settings,
    pub config: Arc<Config>,
    pub pool: PgPool,
    pub blocking: Blocking,
    pub blocking_pool: PgPool,
    pub cache: Arc<Cache>,
    pub sessions: Sessions,
    pub statistics: Arc<Statistics>,
    pub hub: Hub,
    pub videos: VideoStreams,
    pub media: MediaStore,
    pub protocols: HashMap<String, Arc<Protocol>>,
    pub processor: Processor,
    pub lookups: Arc<dyn Lookups>,
    pub forwarders: Forwarders,
    pub sms: Option<Arc<dyn SmsClient>>,
    pub inngest: Option<InngestClient>,
    pub ingest: Ingest,
    pub http: reqwest::Client,
    pub push_urls: PushUrls,
    pub firebase_token: Mutex<Option<AccessToken>>,
    pub token_key: Mutex<Option<Vec<u8>>>,
    pub unknown_ids: UnknownIds,
    pub register_pattern: Regex,
    /// Protocols whose devices don't go offline when they disconnect (`status.ignoreOffline`).
    pub connectionless: HashSet<String>,
    /// Tells messages of this database apart from those of another one in the same Inngest account.
    pub outbox_prefix: String,
    pub outbox_filled: Notify,
}

impl Core {
    /// Java `ConnectionManager.updateDevice`: notes a status, and reports a change if that is wanted.
    pub async fn update_status(self: &Arc<Self>, device_id: i64, status: &str, time: Option<Date>) {
        let Some(entry) = self.cache.entry(device_id) else { return };
        self.sessions.set_seen(device_id, status == Device::STATUS_ONLINE);
        let previous = entry.device().status().to_owned();
        let viewers = self.hub.viewers(device_id);
        entry.update(
            |device| {
                device.status = Some(status.to_owned());
                device.last_update = time.or(device.last_update);
            },
            // Noted before the device can change again, so that the last change is also the last one written.
            |device| {
                let last_update = device.last_update;
                self.ingest.save_status(StatusRow { device_id, status: status.to_owned(), last_update });
                self.hub.send_device(&viewers, device);
            },
        );
        if previous != status && self.cache.setting(device_id, &keys::EVENT_STATUS_ENABLE) == Some(true) {
            let kind = match status {
                Device::STATUS_ONLINE => Event::TYPE_DEVICE_ONLINE,
                Device::STATUS_UNKNOWN => Event::TYPE_DEVICE_UNKNOWN,
                _ => Event::TYPE_DEVICE_OFFLINE,
            };
            self.report_events(device_id, vec![Event::now(kind, device_id)]).await;
        }
    }

    /// Java `sweepIdleSessions`: devices that were silent for `status.timeout` seconds are unknown.
    async fn watch_idle_devices(self: Arc<Self>) {
        let timeout = self.config.get_i64(&keys::STATUS_TIMEOUT);
        let period = Duration::from_secs(u64::try_from(timeout / 10).unwrap_or(0).max(1));
        let mut interval = tokio::time::interval(period);
        loop {
            interval.tick().await;
            for device_id in self.sessions.idle_since(Date::now().millis() - timeout * 1000) {
                self.update_status(device_id, Device::STATUS_UNKNOWN, None).await;
                self.sessions.remove_device(device_id);
            }
        }
    }
}

/// A running server.
pub struct App {
    pub core: Arc<Core>,
    pub gateway: Arc<Gateway>,
    pub web_address: SocketAddr,
    /// Ends the HTTP port, open sockets and background work.
    stop: CancellationToken,
    web: JoinHandle<Result<()>>,
    sockets: TaskTracker,
    background: TaskTracker,
}

async fn connect(settings: &Settings, connections: u32) -> Result<(PgPool, Source)> {
    let mut backoff = Backoff::default();
    loop {
        let attempt = async {
            let pool = db::connect(&settings.database_url, connections).await?;
            Ok::<_, anyhow::Error>((pool, Source::connect(&settings.database_url).await?))
        };
        match attempt.await {
            Ok(connected) => return Ok(connected),
            Err(error) if error.downcast_ref::<sqlx::Error>().is_some_and(db::is_temporary) => {
                tracing::warn!("waiting for the database: {error:#}");
                backoff.wait().await;
            }
            Err(error) => return Err(error),
        }
    }
}

fn split_names(text: Option<String>) -> HashSet<String> {
    text.iter().flat_map(|text| text.split([',', ' '])).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

impl App {
    pub async fn start(settings: Settings, protocols: Vec<Protocol>) -> Result<Self> {
        let config = settings.config.clone();
        let connections = u32::try_from(config.get_i32(&keys::DATABASE_MAX_POOL_SIZE)).unwrap_or(0).max(2);
        let (pool, mut source) = connect(&settings, connections).await?;
        source.wait_for_others().await?;
        db::reset_statuses(&pool).await?;

        let statistics = Arc::new(Statistics::default());
        let cache = Cache::load(config.clone(), pool.clone(), statistics.clone()).await?;
        let counter = statistics.clone();
        let providers = Providers::from_config(&config, Some(Arc::new(move || counter.geocoder_request())));
        let lookups: Arc<dyn Lookups> = Arc::new(CountedLookups { providers, statistics: statistics.clone() });
        let (ingest, receivers) = Ingest::new(&pool, &config);
        let pattern = config.get_string(&keys::DATABASE_REGISTER_UNKNOWN_REGEX).unwrap_or_default();
        let blocking = Blocking::start()?;
        let core = Arc::new(Core {
            blocking_pool: {
                let _runtime = blocking.enter();
                db::connect_lazy(&settings.database_url, BLOCKING_CONNECTIONS)?
            },
            blocking,
            sessions: Sessions::default(),
            hub: Hub::new(cache.clone(), config.get_bool(&keys::WEB_SHOW_UNKNOWN_DEVICES)),
            videos: VideoStreams::default(),
            media: MediaStore::new(config.get_string(&keys::MEDIA_PATH).unwrap_or_default()),
            protocols: protocols.into_iter().map(|item| (item.name.to_owned(), Arc::new(item))).collect(),
            processor: Processor::new(cache.clone(), lookups.clone()),
            lookups,
            forwarders: Forwarders::from_config(&config),
            sms: sms::from_config(&config),
            inngest: InngestClient::from_config(&config),
            ingest,
            http: http_client(&config)?,
            push_urls: PushUrls::default(),
            firebase_token: Mutex::default(),
            token_key: Mutex::default(),
            unknown_ids: UnknownIds::default(),
            register_pattern: Regex::new(&format!("^(?:{pattern})$"))
                .context("database.registerUnknown.regex is not a valid pattern")?,
            connectionless: split_names(config.get_string(&keys::STATUS_IGNORE_OFFLINE)),
            outbox_prefix: database_name(&pool).await?,
            outbox_filled: Notify::new(),
            statistics,
            cache,
            pool,
            config,
            settings,
        });
        warn_about_missing_settings(&core);

        let (stop, devices_stop) = (CancellationToken::new(), CancellationToken::new());
        let (background, sockets) = (TaskTracker::new(), TaskTracker::new());
        ingest::start(&core, receivers, &devices_stop);
        core.drain_inbox().await?;

        gateway::prepare_settings(&core).await?;
        let gateway = Arc::new(Gateway::new(core.clone(), devices_stop)?);
        let (changes, received_changes) = mpsc::unbounded_channel();
        background.spawn(Listener::new(core.cache.clone(), source, changes).run(stop.clone()));
        let spawn = |work: std::pin::Pin<Box<dyn Future<Output = ()> + Send>>| {
            let stop = stop.clone();
            background.spawn(async move {
                tokio::select! {
                    () = stop.cancelled() => {}
                    () = work => {}
                }
            });
        };
        spawn(Box::pin(follow_changes(core.clone(), gateway.clone(), received_changes)));
        spawn(Box::pin(core.clone().watch_idle_devices()));
        spawn(Box::pin(core.clone().send_outbox()));

        let listener = http::bind(&core).await?;
        let web_address = listener.local_addr()?;
        let router = http::router(core.clone(), sockets.clone(), stop.clone());
        let web = tokio::spawn(http::serve(listener, router, stop.clone()));
        gateway.apply_settings().await?;
        tracing::info!(%web_address, version = env!("CARGO_PKG_VERSION"), "started");
        Ok(Self { core, gateway, web_address, stop, web, sockets, background })
    }

    /// Closes the device ports, finishes positions under way, then tells browsers and stops.
    pub async fn stop(self) {
        const LIMIT: Duration = Duration::from_secs(5);
        tracing::info!("stopping");
        self.gateway.close().await;
        self.core.finish_positions(FINISH_LIMIT).await;
        self.stop.cancel();
        self.sockets.close();
        self.background.close();
        let finish = async {
            self.sockets.wait().await;
            self.background.wait().await;
            if let Ok(Err(error)) = self.web.await {
                tracing::warn!("the HTTP port failed: {error:#}");
            }
        };
        if tokio::time::timeout(LIMIT, finish).await.is_err() {
            tracing::warn!("some requests did not finish in time");
        }
        self.core.pool.close().await;
        tracing::info!("stopped");
    }

    /// Stops at once, like a crash. For tests of what happens after one.
    #[doc(hidden)]
    pub async fn kill(self) {
        self.core.pool.close().await;
        self.stop.cancel();
        self.gateway.close().await;
    }
}

async fn database_name(pool: &PgPool) -> Result<String> {
    Ok(sqlx::query_scalar("SELECT current_database()::text").fetch_one(pool).await?)
}

fn http_client(config: &Config) -> Result<reqwest::Client> {
    let millis = |key| Duration::from_millis(config.get_i32(key).max(1) as u64);
    let client = reqwest::Client::builder()
        .connect_timeout(millis(&keys::CLIENT_CONNECT_TIMEOUT))
        .timeout(millis(&keys::CLIENT_CONNECT_TIMEOUT) + millis(&keys::CLIENT_READ_TIMEOUT));
    Ok(client.build()?)
}

fn warn_about_missing_settings(core: &Core) {
    if core.settings.internal_secret.is_none() {
        tracing::warn!("FLEET_INTERNAL_SECRET is not set, calls from the API are refused");
    }
    if core.settings.web_origin.is_none() {
        tracing::warn!("FLEET_WEB_ORIGIN is not set, only live updates and media are served");
    }
}

/// Reacts to what others changed in the database.
async fn follow_changes(core: Arc<Core>, gateway: Arc<Gateway>, mut changes: mpsc::UnboundedReceiver<Change>) {
    let mut batch = Vec::new();
    while changes.recv_many(&mut batch, 1_000).await > 0 {
        // One statement may change every row of `tc_protocols`, and each row is announced.
        let ports_changed = batch.iter().any(|change| matches!(change, Change::Protocols | Change::Reset));
        for change in batch.drain(..) {
            match change {
                Change::Reset => {
                    core.unknown_ids.clear();
                    core.hub.check_all_users();
                    let devices = core.cache.device_ids().into_iter();
                    devices.filter(|id| core.cache.has_queued_commands(*id)).for_each(|id| send_queued(&core, id));
                }
                Change::Users(ids) => ids.into_iter().for_each(|id| core.hub.check_user(id)),
                Change::RevokedToken(id) => core.hub.revoke_token(id),
                Change::Devices(_) => core.unknown_ids.clear(),
                Change::QueuedCommand(device_id) => send_queued(&core, device_id),
                Change::Protocols => {}
            }
        }
        if ports_changed && let Err(error) = gateway.apply_settings().await {
            tracing::warn!("cannot change the device ports: {error:#}");
        }
    }
}

fn send_queued(core: &Arc<Core>, device_id: i64) {
    let core = core.clone();
    tokio::spawn(async move { core.send_queued_commands(device_id).await });
}
