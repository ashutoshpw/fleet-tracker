// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! What decoders and encoders may ask of the server.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use fleet_core::config::Config;
use fleet_core::context::{Channel, DeviceInfo, Services, VideoFrame};
use fleet_core::keys;
use fleet_core::model::{Command, Value};
use fleet_core::session::{DeviceSession, SessionRef};
use fleet_processing::directory::Directory as _;
use fleet_processing::model::{Device, Event};

use crate::app::Core;
use crate::cache::DeviceEntry;
use crate::db;
use crate::sessions::ConnectionKey;

const MAX_REJECTED_IDS: usize = 10_000;
/// Size of `tc_devices.uniqueid`. No device has a longer ID, so nothing has to look for one or remember it.
const MAX_ID_LENGTH: usize = 128;
/// Changes of devices clear the list at once. This is only for a change that went unnoticed.
const REJECTION_LIFETIME: Duration = Duration::from_secs(300);

/// IDs that are in no table, so that a device nobody added doesn't cost a query with every message.
#[derive(Default)]
pub struct UnknownIds {
    ids: Mutex<HashMap<String, Instant>>,
}

impl UnknownIds {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Instant>> {
        self.ids.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn contains(&self, id: &str) -> bool {
        self.lock().get(id).is_some_and(|time| time.elapsed() < REJECTION_LIFETIME)
    }

    fn add(&self, id: &str) {
        let mut ids = self.lock();
        if ids.len() >= MAX_REJECTED_IDS {
            ids.retain(|_, time| time.elapsed() < REJECTION_LIFETIME);
            if ids.len() >= MAX_REJECTED_IDS {
                ids.clear();
            }
        }
        ids.insert(id.to_owned(), Instant::now());
    }

    pub fn clear(&self) {
        self.lock().clear();
    }
}

impl Core {
    fn check_enabled(&self, entry: &DeviceEntry) -> Result<()> {
        if self.cache.tenant_disabled(entry.tenant) {
            bail!("Tenant is disabled");
        }
        entry.device().check_disabled()
    }

    /// Java `DeviceLookupService.lookup`: the first ID that belongs to a device.
    fn lookup(&self, unique_ids: &[&str]) -> Result<Option<Arc<DeviceEntry>>> {
        for id in unique_ids {
            let entry = match self.cache.find_device(id) {
                Some(entry) => Some(entry),
                // The database can't even be asked about a zero character.
                None if id.contains('\0') || shorten(id) != *id || self.unknown_ids.contains(id) => None,
                None => {
                    let (cache, unique_id) = (self.cache.clone(), (*id).to_owned());
                    let pool = self.blocking_pool.clone();
                    let entry = self.blocking.run(async move { cache.fetch_device(&pool, &unique_id).await })?;
                    if entry.is_none() {
                        self.unknown_ids.add(id);
                    }
                    entry
                }
            };
            if let Some(entry) = entry {
                if self.check_enabled(&entry).is_err() {
                    bail!("Device is disabled or expired");
                }
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    /// Java `ConnectionManager.addUnknownDevice`. The device goes to the tenant of the default group, or to the
    /// first one.
    fn register(&self, unique_id: &str) -> Option<Arc<DeviceEntry>> {
        let config = &self.config;
        if !config.get_bool(&keys::DATABASE_REGISTER_UNKNOWN) || !self.register_pattern.is_match(unique_id).ok()? {
            return None;
        }
        let unique_id = Device::check_unique_id(unique_id).ok().filter(|id| !id.contains('\0'))?.to_owned();
        let category = config.get_string(&keys::DATABASE_REGISTER_UNKNOWN_DEFAULT_CATEGORY);
        let group = db::reference(config.get_i64(&keys::DATABASE_REGISTER_UNKNOWN_DEFAULT_GROUP_ID));
        let (cache, pool, tenant) = (self.cache.clone(), self.blocking_pool.clone(), self.cache.first_tenant());
        let added = self.blocking.run(async move {
            // Another connection of the same device may be a moment faster.
            let added = sqlx::query(
                "INSERT INTO tc_devices (tenantid, name, uniqueid, category, groupid) \
                 VALUES (coalesce((SELECT tenantid FROM tc_groups WHERE id = $4), $1), $2, $2, $3, $4) \
                 ON CONFLICT (uniqueid) DO NOTHING",
            )
            .bind(tenant)
            .bind(&unique_id)
            .bind(category)
            .bind(group)
            .execute(&pool)
            .await?;
            if added.rows_affected() > 0 {
                tracing::info!(unique_id, "automatically registered a device");
            }
            cache.fetch_device(&pool, &unique_id).await
        });
        added.unwrap_or_else(|error| {
            tracing::warn!(%error, "automatic registration failed");
            None
        })
    }

    /// The device of a connection, if one is known. An error when it may no longer report.
    pub fn connected_device(&self, key: &ConnectionKey) -> Result<Option<SessionRef>> {
        self.known_session(key, &[])
    }

    fn known_session(&self, key: &ConnectionKey, unique_ids: &[&str]) -> Result<Option<SessionRef>> {
        let Some(session) = self.sessions.find(key, unique_ids) else { return Ok(None) };
        let Some(entry) = self.cache.entry(session.device.device_id) else { bail!("Device was removed") };
        self.check_enabled(&entry)?;
        Ok(Some(session.device.clone()))
    }

    /// Takes waiting commands for a device out of the queue and reports that they were sent.
    pub async fn take_commands(self: &Arc<Self>, device_id: i64, count: usize) -> Result<Vec<Command>> {
        if !self.cache.has_queued_commands(device_id) {
            return Ok(Vec::new());
        }
        let commands = take_commands(&self.pool, self, device_id, count).await?;
        self.report_sent(device_id, &commands).await;
        Ok(commands.iter().map(|command| command.value.to_command()).collect())
    }

    async fn report_sent(
        self: &Arc<Self>,
        device_id: i64,
        commands: &[db::Tenanted<fleet_processing::model::QueuedCommand>],
    ) {
        let events = commands.iter().map(|command| {
            let mut event = Event::now(Event::TYPE_QUEUED_COMMAND_SENT, device_id);
            event.set("id", command.value.id);
            event
        });
        self.report_events(device_id, events.collect()).await;
    }
}

async fn take_commands(
    pool: &sqlx::PgPool,
    core: &Core,
    device_id: i64,
    count: usize,
) -> Result<Vec<db::Tenanted<fleet_processing::model::QueuedCommand>>> {
    // Unmark first: a command added after the query marks the device again.
    core.cache.mark_queued_commands(device_id, false);
    let limit = i64::try_from(count).unwrap_or(i64::MAX);
    match db::take_commands(pool, device_id, limit).await {
        Ok(commands) => {
            if commands.len() >= count {
                core.cache.mark_queued_commands(device_id, true);
            }
            Ok(commands)
        }
        Err(error) => {
            core.cache.mark_queued_commands(device_id, true);
            Err(error.into())
        }
    }
}

/// The start of an ID that a sender made up, short enough to keep and to log.
fn shorten(id: &str) -> &str {
    id.char_indices().nth(MAX_ID_LENGTH).map_or(id, |(end, _)| &id[..end])
}

/// `Core` as decoders see it.
pub struct DecoderServices(pub Arc<Core>);

impl Services for DecoderServices {
    fn config(&self) -> &Config {
        &self.0.config
    }

    /// Java `ConnectionManager.getDeviceSession`.
    fn device_session(
        &self,
        _protocol: &str,
        channel: Option<&Channel>,
        remote: Option<SocketAddr>,
        unique_ids: &[&str],
    ) -> Result<Option<SessionRef>> {
        let core = &self.0;
        let Some(channel) = channel else { return Ok(None) };
        let key = ConnectionKey::new(channel, remote);
        let known = core.known_session(&key, unique_ids)?;
        if known.is_some() || unique_ids.is_empty() {
            return Ok(known);
        }
        let entry = core.lookup(unique_ids)?.or_else(|| core.register(unique_ids[0]));
        let Some(entry) = entry else {
            core.sessions.set_unknown(key, shorten(unique_ids[0]));
            let address = remote.map(|remote| remote.ip().to_string()).unwrap_or_default();
            let ids: Vec<_> = unique_ids.iter().map(|id| shorten(id)).collect();
            tracing::warn!(ids = ids.join(" "), address, "unknown device");
            return Ok(None);
        };
        let device = entry.device();
        let session = DeviceSession::new(device.id, device.unique_id.clone(), device.model.clone());
        Ok(Some(core.sessions.start(key, channel.id, session).device.clone()))
    }

    fn lookup_device(&self, unique_ids: &[&str]) -> Result<Option<DeviceInfo>> {
        Ok(self.0.lookup(unique_ids)?.map(|entry| info(&entry.device())))
    }

    fn device(&self, device_id: i64) -> Option<DeviceInfo> {
        Some(info(&*self.0.cache.device(device_id)?))
    }

    fn attribute(&self, device_id: i64, name: &str, server: bool) -> Option<Value> {
        self.0.cache.attribute(device_id, name, server)
    }

    fn write_media(&self, unique_id: &str, data: &[u8], extension: &str) -> Result<Option<String>> {
        let core = &self.0;
        let Some(device) = core.cache.find_device(unique_id) else { return Ok(None) };
        let written =
            tokio::task::block_in_place(|| core.media.write_received(device.tenant, unique_id, data, extension));
        Ok(written.inspect_err(|error| tracing::warn!("saving a media file failed: {error:#}")).ok())
    }

    fn read_queued_commands(&self, device_id: i64, count: usize) -> Result<Vec<Command>> {
        let core = self.0.clone();
        if !core.cache.has_queued_commands(device_id) {
            return Ok(Vec::new());
        }
        let commands = {
            let (core, pool) = (core.clone(), core.blocking_pool.clone());
            core.clone().blocking.run(async move { take_commands(&pool, &core, device_id, count).await })?
        };
        let result = commands.iter().map(|command| command.value.to_command()).collect();
        if !commands.is_empty() {
            tokio::spawn(async move { core.report_sent(device_id, &commands).await });
        }
        Ok(result)
    }

    fn update_notification_token(&self, device_id: i64, token: &str) -> Result<()> {
        const KEY: &str = "notificationTokens";
        let core = &self.0;
        let Some(entry) = core.cache.entry(device_id) else { return Ok(()) };
        if entry.device().get_string(KEY).as_deref() == Some(token) || token.is_empty() {
            return Ok(());
        }
        let (pool, value) = (core.blocking_pool.clone(), serde_json::json!({ KEY: token }));
        core.blocking.run(async move {
            sqlx::query("UPDATE tc_devices SET attributes = attributes || $2::text::jsonb WHERE id = $1")
                .bind(device_id)
                .bind(db::json_text(&value))
                .execute(&pool)
                .await?;
            Ok(())
        })?;
        entry.update(|device| device.set(KEY, token), |_| ());
        Ok(())
    }

    fn video_frame(&self, frame: VideoFrame<'_>) -> Result<()> {
        self.0.videos.add_frame(frame)
    }

    fn video_end(&self, device_id: i64, channel: i32) {
        self.0.videos.remove(device_id, channel);
    }
}

fn info(device: &Device) -> DeviceInfo {
    DeviceInfo { id: device.id, unique_id: device.unique_id.clone(), model: device.model.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_ids_that_no_device_can_have() {
        assert_eq!(shorten("862462030142276"), "862462030142276");
        assert_eq!(shorten(&"é".repeat(60_000)), "é".repeat(MAX_ID_LENGTH));
    }

    #[test]
    fn remembers_a_limited_number_of_unknown_ids() {
        let unknown = UnknownIds::default();
        for index in 0..=MAX_REJECTED_IDS {
            unknown.add(&index.to_string());
        }
        assert!(unknown.contains(&MAX_REJECTED_IDS.to_string()));
        assert!(unknown.lock().len() <= MAX_REJECTED_IDS);
        unknown.clear();
        assert!(!unknown.contains("1"));
    }
}
