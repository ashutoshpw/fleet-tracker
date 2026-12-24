// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Device ports: which protocols listen where, following `tc_protocols`.

mod engine;
mod tcp;
mod tls;
mod udp;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context as _, Result};
use fleet_core::context::Channel;
use fleet_core::keys;
use fleet_core::pipeline::{Protocol, Transport};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use sqlx::Row as _;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::app::Core;
use crate::settings::DevicePorts;

/// A row of `tc_protocols`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Setting {
    protocol: String,
    port: u16,
    transport: String,
}

const DISABLED: &str = "DISABLED";

impl Setting {
    fn opens(&self, transport: Transport) -> bool {
        match self.transport.as_str() {
            "ALL" => true,
            "UDP" => transport == Transport::Udp,
            "TCP" => transport != Transport::Udp,
            _ => false,
        }
    }
}

struct Running {
    port: u16,
    stop: CancellationToken,
    tasks: TaskTracker,
}

/// Counts open connections, all together and by address.
pub(super) struct Limits {
    all: Arc<Semaphore>,
    per_address: usize,
    addresses: Mutex<HashMap<IpAddr, usize>>,
}

/// A place among the open connections. Gives it back when dropped.
pub(super) struct Admission {
    limits: Arc<Limits>,
    address: IpAddr,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

impl Limits {
    fn admit(self: &Arc<Self>, address: IpAddr) -> Option<Admission> {
        let permit = self.all.clone().try_acquire_owned().ok()?;
        let mut addresses = self.addresses.lock().unwrap_or_else(|e| e.into_inner());
        let count = addresses.entry(address).or_default();
        if self.per_address > 0 && *count >= self.per_address {
            return None;
        }
        *count += 1;
        Some(Admission { limits: self.clone(), address, _permit: permit })
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        let mut addresses = self.limits.addresses.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = addresses.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                addresses.remove(&self.address);
            }
        }
    }
}

/// What every listener needs.
#[derive(Clone)]
pub(super) struct Shared {
    core: Arc<Core>,
    limits: Arc<Limits>,
    next_channel: Arc<AtomicU64>,
    tls: Option<tls::Acceptor>,
}

impl Shared {
    fn channel(&self, local: SocketAddr, datagram: bool) -> Channel {
        let id = self.next_channel.fetch_add(1, Ordering::Relaxed);
        Channel { id, local: canonical(local), datagram }
    }
}

/// Sockets for all addresses speak IPv6, and show IPv4 addresses in a longer form.
fn canonical(address: SocketAddr) -> SocketAddr {
    SocketAddr::new(address.ip().to_canonical(), address.port())
}

pub struct Gateway {
    shared: Shared,
    running: tokio::sync::Mutex<HashMap<(String, usize), Running>>,
    stop: CancellationToken,
}

impl Gateway {
    pub fn new(core: Arc<Core>, stop: CancellationToken) -> Result<Self> {
        let settings = &core.settings;
        let limits = Limits {
            all: Arc::new(Semaphore::new(settings.max_connections.min(Semaphore::MAX_PERMITS))),
            per_address: settings.max_connections_per_address,
            addresses: Mutex::default(),
        };
        let tls = settings.tls.as_ref().map(tls::Acceptor::load).transpose()?;
        let shared = Shared { limits: Arc::new(limits), next_channel: Arc::new(AtomicU64::new(1)), tls, core };
        Ok(Self { shared, running: tokio::sync::Mutex::default(), stop })
    }

    /// Opens and closes ports as `tc_protocols` says.
    pub async fn apply_settings(&self) -> Result<()> {
        let settings = read_settings(&self.shared.core).await?;
        let mut running = self.running.lock().await;
        for setting in settings {
            let Some(protocol) = self.shared.core.protocols.get(setting.protocol.as_str()) else { continue };
            for (index, connector) in protocol.connectors.iter().enumerate() {
                let key = (setting.protocol.clone(), index);
                let enabled =
                    setting.port > 0 && setting.opens(connector.transport) && self.has_target(protocol, index);
                if let Some(current) = running.get(&key) {
                    if enabled && current.port == setting.port {
                        continue;
                    }
                    current.close().await;
                    running.remove(&key);
                }
                if enabled && !self.stop.is_cancelled() {
                    match self.start(protocol, index, setting.port).await {
                        Ok(started) => {
                            running.insert(key, started);
                        }
                        Err(error) => {
                            tracing::warn!(protocol = protocol.name, port = setting.port, "port disabled: {error:#}");
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// A protocol that connects to a server needs to know which one.
    fn has_target(&self, protocol: &Protocol, connector: usize) -> bool {
        protocol.connectors[connector].transport != Transport::Client
            || self.shared.core.config.has(&keys::PROTOCOL_ADDRESS.with_prefix(protocol.name))
    }

    async fn start(&self, protocol: &Arc<Protocol>, connector: usize, port: u16) -> Result<Running> {
        let config = &self.shared.core.config;
        let addresses = config.get_string(&keys::PROTOCOL_ADDRESS.with_prefix(protocol.name));
        let secure = config.get_bool(&keys::PROTOCOL_SSL.with_prefix(protocol.name));
        let transport = protocol.connectors[connector].transport;
        let running = Running { port, stop: self.stop.child_token(), tasks: TaskTracker::new() };
        let source = engine::Source { shared: self.shared.clone(), protocol: protocol.clone(), connector };

        if transport == Transport::Client {
            let host = addresses.context("the protocol has no .address to connect to")?;
            running.tasks.spawn(tcp::connect(source, host, port, secure, running.stop.clone()));
            return Ok(running);
        }
        let addresses = addresses.map_or_else(
            || Ok(vec![None]),
            |text| {
                let parts = text.split(',').map(|part| part.trim().parse::<IpAddr>().map(Some));
                parts.collect::<Result<Vec<_>, _>>().context("the protocol's .address is not an IP address")
            },
        )?;
        for address in addresses {
            if transport == Transport::Udp {
                let socket = udp::bind(address, port)?;
                running.tasks.spawn(udp::serve(source.clone(), socket, running.stop.clone()));
            } else {
                let acceptor = match (secure, &self.shared.tls) {
                    (true, None) => anyhow::bail!("{}.ssl needs FLEET_TLS_CERT and FLEET_TLS_KEY", protocol.name),
                    (true, Some(acceptor)) => Some(acceptor.clone()),
                    (false, _) => None,
                };
                let listener = tcp::bind(address, port)?;
                let serve = tcp::serve(source.clone(), listener, acceptor, running.stop.clone(), running.tasks.clone());
                running.tasks.spawn(serve);
            }
        }
        tracing::info!(protocol = protocol.name, port, ?transport, "listening");
        Ok(running)
    }

    /// Closes all ports and connections.
    pub async fn close(&self) {
        self.stop.cancel();
        for running in self.running.lock().await.values() {
            running.close().await;
        }
    }

    /// Ports that are open, for tests and logs.
    pub async fn open_ports(&self) -> Vec<(String, u16)> {
        let running = self.running.lock().await;
        let mut ports: Vec<_> = running.iter().map(|((name, _), running)| (name.clone(), running.port)).collect();
        ports.sort();
        ports.dedup();
        ports
    }
}

impl Running {
    async fn close(&self) {
        const LIMIT: Duration = Duration::from_secs(10);
        self.stop.cancel();
        self.tasks.close();
        if tokio::time::timeout(LIMIT, self.tasks.wait()).await.is_err() {
            tracing::warn!(port = self.port, "connections did not close in time");
        }
    }
}

async fn read_settings(core: &Core) -> Result<Vec<Setting>> {
    let rows =
        sqlx::query("SELECT protocol, port, transport FROM tc_protocols ORDER BY id").fetch_all(&core.pool).await?;
    rows.iter()
        .map(|row| {
            Ok(Setting {
                protocol: row.try_get("protocol")?,
                port: u16::try_from(row.try_get::<i32, _>("port")?).unwrap_or(0),
                transport: row.try_get("transport")?,
            })
        })
        .collect()
}

/// Protocols that the configuration names, on top of OsmAnd.
fn initial_transport(core: &Core, protocol: &str, enabled: Option<&HashSet<&str>>, default: &str) -> String {
    let config = &core.config;
    let named =
        enabled.is_some_and(|names| names.contains(protocol)) || config.has(&keys::PROTOCOL_PORT.with_prefix(protocol));
    let open = config.protocol_port(protocol) > 0
        && match core.settings.device_ports {
            DevicePorts::All => enabled.is_none_or(|names| names.contains(protocol)),
            DevicePorts::Named => named || (protocol == "osmand" && enabled.is_none()),
        };
    if open { default.to_owned() } else { DISABLED.to_owned() }
}

/// Java `ServerManager`: gives every protocol a row in `tc_protocols`, which people may change later.
///
/// When the settings for device ports are not the ones of the last start, all rows are filled in again.
/// Otherwise what people chose stays.
pub async fn prepare_settings(core: &Core) -> Result<()> {
    /// Remembers the settings, in the attributes of the first tenant.
    const FINGERPRINT: &str = "devicePorts";
    let config = &core.config;
    let default = config.get_string(&keys::PROTOCOLS_DEFAULT_TRANSPORT).unwrap_or_default().to_uppercase();
    let default = if ["TCP", "UDP", "ALL", DISABLED].contains(&default.as_str()) { default } else { "ALL".to_owned() };
    let enabled = config.get_string(&keys::PROTOCOLS_ENABLE);
    let enabled: Option<HashSet<&str>> = enabled.as_deref().map(|names| names.split([',', ' ']).collect());

    let mut names: Vec<&str> = core.protocols.keys().map(String::as_str).collect();
    names.sort_unstable();
    let rows: Vec<Setting> = names
        .iter()
        .map(|name| Setting {
            protocol: (*name).to_owned(),
            port: u16::try_from(config.protocol_port(name)).unwrap_or(0),
            transport: initial_transport(core, name, enabled.as_ref(), &default),
        })
        .collect();
    // Only what someone configured counts. A new version with more protocols must not reset the choices.
    let has_port = |row: &&Setting| config.has(&keys::PROTOCOL_PORT.with_prefix(&row.protocol));
    let ports: Vec<_> = rows.iter().filter(has_port).map(|row| (&row.protocol, row.port)).collect();
    let configured = (core.settings.device_ports, config.get_string(&keys::PROTOCOLS_ENABLE), &default, ports);
    let fingerprint = hex::encode(Sha256::digest(format!("{configured:?}")));

    let mut transaction = core.pool.begin().await?;
    let (tenant, stored): (i64, Option<String>) =
        sqlx::query_as("SELECT id, attributes ->> $1 FROM fleet_tenants ORDER BY id LIMIT 1 FOR UPDATE")
            .bind(FINGERPRINT)
            .fetch_optional(&mut *transaction)
            .await?
            .context("the database has no tenant, run the migrations of packages/db")?;
    sqlx::query("DELETE FROM tc_protocols WHERE NOT protocol = ANY($1)")
        .bind(&names)
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "INSERT INTO tc_protocols (tenantid, protocol, port, transport) \
         SELECT $1, protocol, port, transport FROM unnest($2::text[], $3::int[], $4::text[]) \
         AS t (protocol, port, transport) ON CONFLICT (protocol) DO UPDATE \
         SET port = excluded.port, transport = excluded.transport WHERE $5",
    )
    .bind(tenant)
    .bind(rows.iter().map(|row| row.protocol.clone()).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| i32::from(row.port)).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.transport.clone()).collect::<Vec<_>>())
    .bind(stored.as_deref() != Some(&fingerprint))
    .execute(&mut *transaction)
    .await?;
    sqlx::query("UPDATE fleet_tenants SET attributes = attributes || $2::text::jsonb WHERE id = $1")
        .bind(tenant)
        .bind(json!({ FINGERPRINT: fingerprint }).to_string())
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(())
}
