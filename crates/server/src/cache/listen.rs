//! Follows changes that others make in the database.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use fleet_processing::model::{Server, User};
use serde::Deserialize;
use serde_json::Value as Json;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::links::{self, Table};
use super::{Cache, load};
use crate::db::{self, Backoff};

const CHANNEL: &str = "fleet_changes";
/// How often to test the connection, and to read the tenants, which have no change notification.
const CHECK_INTERVAL: Duration = Duration::from_secs(30);
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// What other parts of the server may have to react to. Sent after the cache has the new state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Some changes may have been missed, so everything was read again.
    Reset,
    Users(Vec<i64>),
    RevokedToken(i64),
    Devices(Vec<i64>),
    Protocols,
    /// A command waits for this device.
    QueuedCommand(i64),
}

#[derive(Debug, Deserialize)]
struct Notice {
    table: String,
    op: String,
    id: Option<Json>,
    ids: Option<Json>,
}

/// A connection that receives notifications.
pub struct Source {
    pool: PgPool,
    listener: PgListener,
}

impl Source {
    /// Starts listening. Load the cache afterwards, so that no change gets lost in between.
    pub async fn connect(url: &str) -> Result<Self> {
        // A pool of its own keeps the listening connection open for good.
        let pool = db::connect(url, 1).await?;
        let listener = Self::listen(&pool).await?;
        Ok(Self { pool, listener })
    }

    async fn listen(pool: &PgPool) -> sqlx::Result<PgListener> {
        let mut listener = PgListener::connect_with(pool).await?;
        listener.listen(CHANNEL).await?;
        Ok(listener)
    }

    /// Waits until no other server works on this database, for example the old version during an update.
    /// Goes on after a while in any case: two servers are safe, but devices may then reach the wrong one.
    pub async fn wait_for_others(&mut self) -> Result<()> {
        const LOCK: i64 = 7_233_810;
        for _ in 0..30 {
            let query = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)").bind(LOCK);
            if query.fetch_one(&mut self.listener).await? {
                return Ok(());
            }
            tracing::info!("waiting for another server to stop");
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        tracing::warn!("another server is using this database");
        Ok(())
    }

    async fn reconnect(&mut self) {
        let mut backoff = Backoff::default();
        loop {
            match Self::listen(&self.pool).await {
                Ok(listener) => {
                    self.listener = listener;
                    return;
                }
                Err(error) => tracing::warn!(%error, "cannot listen for changes"),
            }
            backoff.wait().await;
        }
    }

    /// Whether the connection still works. A connection that a firewall forgot looks alive but stays silent.
    async fn is_alive(&mut self) -> bool {
        let check = sqlx::query("SELECT 1").execute(&mut self.listener);
        matches!(tokio::time::timeout(CHECK_TIMEOUT, check).await, Ok(Ok(_)))
    }
}

pub struct Listener {
    cache: Arc<Cache>,
    source: Source,
    changes: mpsc::UnboundedSender<Change>,
}

impl Listener {
    pub fn new(cache: Arc<Cache>, source: Source, changes: mpsc::UnboundedSender<Change>) -> Self {
        Self { cache, source, changes }
    }

    pub async fn run(mut self, stop: CancellationToken) {
        tokio::select! {
            () = stop.cancelled() => {}
            () = self.follow() => {}
        }
    }

    async fn follow(&mut self) {
        let mut check = tokio::time::interval(CHECK_INTERVAL);
        loop {
            let received = tokio::select! {
                _ = check.tick() => {
                    if let Err(error) = self.refresh_tenants().await {
                        tracing::warn!(%error, "cannot read the tenants");
                    }
                    if !self.source.is_alive().await {
                        self.recover().await;
                    }
                    continue;
                }
                received = self.source.listener.try_recv() => received,
            };
            let first = match received {
                Ok(Some(notification)) => notification,
                Ok(None) => {
                    self.recover().await;
                    continue;
                }
                Err(error) => {
                    tracing::warn!(%error, "listening for changes failed");
                    self.recover().await;
                    continue;
                }
            };
            let mut notices: Vec<Notice> = parse(first.payload()).into_iter().collect();
            // An import sends one notification per row, so take what has already arrived.
            while let Some(notification) = self.source.listener.next_buffered() {
                notices.extend(parse(notification.payload()));
            }
            if let Err(error) = self.apply(notices).await {
                tracing::warn!(%error, "cannot apply changes, reading everything again");
                self.reset().await;
            }
        }
    }

    /// Changes made while nobody listened are not repeated, so listen first and then read everything.
    async fn recover(&mut self) {
        tracing::warn!("connecting again to follow changes");
        self.source.reconnect().await;
        self.reset().await;
    }

    async fn refresh_tenants(&self) -> Result<()> {
        let mut data = super::Data::default();
        load::read_tenants(&mut *self.cache.pool.acquire().await?, &mut data).await?;
        let mut current = self.cache.write();
        current.disabled_tenants = data.disabled_tenants;
        current.first_tenant = data.first_tenant;
        Ok(())
    }

    /// Reads everything again. Live device state stays as it is in memory.
    async fn reset(&self) {
        let mut backoff = Backoff::default();
        let mut fresh = loop {
            match load::everything(&self.cache.pool).await {
                Ok(data) => break data,
                Err(error) => {
                    tracing::warn!(%error, "cannot read the configuration");
                    backoff.wait().await;
                }
            }
        };
        {
            let mut current = self.cache.write();
            for (id, entry) in &mut fresh.devices {
                if let Some(known) = current.devices.get(id).filter(|known| known.tenant == entry.tenant) {
                    known.refresh((*entry.device()).clone());
                    *entry = known.clone();
                }
            }
            *current = fresh;
        }
        let _ = self.changes.send(Change::Reset);
    }

    async fn apply(&self, notices: Vec<Notice>) -> Result<()> {
        let mut objects: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
        let mut changed_links = Vec::new();
        let mut reactions = Vec::new();
        for notice in notices {
            if let Some(ids) = &notice.ids {
                if let Some(link) = links::parse(&notice.table, ids) {
                    // The database announces only the new values of a changed link.
                    if notice.op == "UPDATE" {
                        self.reset().await;
                        return Ok(());
                    }
                    changed_links.push((notice.op != "DELETE", link));
                }
            } else if let Some(id) = notice.id.as_ref().and_then(Json::as_i64) {
                match notice.table.as_str() {
                    "tc_revoked_tokens" if notice.op == "INSERT" => reactions.push(Change::RevokedToken(id)),
                    "tc_commands_queue" => {
                        objects.entry(notice.table).or_default().insert(id);
                    }
                    _ => {
                        objects.entry(notice.table).or_default().insert(id);
                    }
                }
            }
        }

        for (table, ids) in objects {
            let ids: Vec<i64> = ids.into_iter().collect();
            self.refresh(&table, ids, &mut reactions).await?;
        }
        {
            let mut data = self.cache.write();
            for (added, (table, owner, property)) in changed_links {
                if added {
                    data.links.add(table, owner, property);
                } else {
                    data.links.remove(table, owner, property);
                }
                if table == Table::UserDevice || table == Table::UserGroup {
                    tracing::debug!(user = owner, ?table, property, added, "access changed");
                }
            }
        }
        for reaction in reactions {
            let _ = self.changes.send(reaction);
        }
        Ok(())
    }

    async fn refresh(&self, table: &str, ids: Vec<i64>, reactions: &mut Vec<Change>) -> Result<()> {
        let cache = &*self.cache;
        match table {
            "tc_devices" => {
                load::devices(cache, &cache.pool, &ids).await?;
                reactions.push(Change::Devices(ids));
            }
            "tc_groups" => load::refresh(cache, &ids, |data| &mut data.groups).await?,
            "tc_geofences" => load::refresh(cache, &ids, |data| &mut data.geofences).await?,
            "tc_attributes" => load::refresh(cache, &ids, |data| &mut data.attributes).await?,
            "tc_drivers" => load::refresh(cache, &ids, |data| &mut data.drivers).await?,
            "tc_maintenances" => load::refresh(cache, &ids, |data| &mut data.maintenances).await?,
            "tc_notifications" => load::refresh(cache, &ids, |data| &mut data.notifications).await?,
            "tc_calendars" => load::refresh(cache, &ids, |data| &mut data.calendars).await?,
            "tc_users" => {
                let rows = db::read_objects::<User>(&mut *cache.pool.acquire().await?, Some(&ids)).await?;
                {
                    let mut data = cache.write();
                    for id in &ids {
                        data.users.remove(id);
                    }
                    for row in rows {
                        let user = db::Tenanted { tenant: row.tenant, value: Arc::new(row.value) };
                        data.users.insert(user.value.id, user);
                    }
                }
                reactions.push(Change::Users(ids));
            }
            "tc_servers" => {
                let rows = db::read_objects::<Server>(&mut *cache.pool.acquire().await?, Some(&ids)).await?;
                let mut data = cache.write();
                data.servers.retain(|_, server| !ids.contains(&server.id));
                data.servers.extend(rows.into_iter().map(|row| (row.tenant, Arc::new(row.value))));
            }
            "tc_protocols" => reactions.push(Change::Protocols),
            "tc_commands_queue" => {
                let devices: Vec<i64> =
                    sqlx::query_scalar("SELECT DISTINCT deviceid FROM tc_commands_queue WHERE id = ANY($1)")
                        .bind(&ids)
                        .fetch_all(&cache.pool)
                        .await?;
                for device in devices {
                    cache.mark_queued_commands(device, true);
                    reactions.push(Change::QueuedCommand(device));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn parse(payload: &str) -> Option<Notice> {
    match serde_json::from_str(payload) {
        Ok(notice) => Some(notice),
        Err(error) => {
            tracing::warn!(%error, "unreadable change notification");
            None
        }
    }
}
