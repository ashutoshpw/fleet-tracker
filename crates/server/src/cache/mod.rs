// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; holds the objects of all tenants instead of a graph of the ones
// in use.

//! Configuration objects, links and live device state in memory.
//!
//! Everything is loaded at the start. Later changes arrive through `LISTEN fleet_changes`, see `listen`.

mod links;
mod listen;
mod load;

pub use links::Table;
pub use listen::{Change, Listener, Source};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard};

use anyhow::Result;
use fleet_core::config::{Config, Key};
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::{Position, Value};
use fleet_processing::directory::Directory;
use fleet_processing::history::{PositionHistory, track_duration};
use fleet_processing::model::{
    Attribute, Calendar, CompactPosition, Device, Driver, Geofence, Group, Maintenance, Notification, Server, User,
};
use fleet_processing::settings::{MAX_GROUP_DEPTH, Settings};
use sqlx::PgPool;

use crate::db::{self, DeviceState, Tenanted};
use crate::stats::Statistics;
use links::Links;

type Objects<T> = HashMap<i64, Arc<T>>;

/// A device and what the server knows about it right now.
pub struct DeviceEntry {
    pub id: i64,
    pub tenant: i64,
    state: Mutex<LiveState>,
}

struct LiveState {
    device: Arc<Device>,
    /// Fix time of the latest position, also before `history` is loaded.
    position_time: Option<Date>,
    history: PositionHistory,
    history_loaded: bool,
}

impl DeviceEntry {
    fn new(tenant: i64, device: Device, position_time: Option<Date>) -> Arc<Self> {
        let state = LiveState {
            device: Arc::new(device),
            position_time,
            history: PositionHistory::default(),
            history_loaded: false,
        };
        Arc::new(Self { id: state.device.id, tenant, state: Mutex::new(state) })
    }

    fn lock(&self) -> MutexGuard<'_, LiveState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn device(&self) -> Arc<Device> {
        self.lock().device.clone()
    }

    /// Changes the device in memory. `then` runs before anyone else can change it again,
    /// and must not use the cache.
    pub fn update<T>(&self, change: impl FnOnce(&mut Device), then: impl FnOnce(&Arc<Device>) -> T) -> T {
        let mut state = self.lock();
        change(Arc::make_mut(&mut state.device));
        then(&state.device)
    }

    /// The row to write for the current motion, overspeed and position state.
    pub fn stored_state(&self) -> DeviceState {
        let state = self.lock();
        DeviceState::new(&state.device, state.position_time)
    }

    /// Takes over configuration columns from the database and keeps the live ones.
    fn refresh(&self, row: Device) {
        let mut state = self.lock();
        let live = &state.device;
        state.device = Arc::new(Device {
            status: live.status.clone(),
            last_update: live.last_update,
            position_id: live.position_id,
            motion_streak: live.motion_streak,
            motion_state: live.motion_state,
            motion_position_id: live.motion_position_id,
            motion_time: live.motion_time,
            motion_distance: live.motion_distance,
            motion_latitude: live.motion_latitude,
            motion_longitude: live.motion_longitude,
            overspeed_state: live.overspeed_state,
            overspeed_time: live.overspeed_time,
            overspeed_geofence_id: live.overspeed_geofence_id,
            ..row
        });
    }
}

#[derive(Default)]
struct Data {
    devices: HashMap<i64, Arc<DeviceEntry>>,
    device_ids: HashMap<String, i64>,
    groups: Objects<Group>,
    geofences: Objects<Geofence>,
    attributes: Objects<Attribute>,
    drivers: Objects<Driver>,
    maintenances: Objects<Maintenance>,
    notifications: Objects<Notification>,
    calendars: Objects<Calendar>,
    users: HashMap<i64, Tenanted<Arc<User>>>,
    /// By tenant.
    servers: Objects<Server>,
    disabled_tenants: HashSet<i64>,
    /// The tenant that owns what belongs to the installation.
    first_tenant: i64,
    links: Links,
    /// Devices with commands in the queue. May name a device whose queue is already empty, never the reverse.
    queued_commands: HashSet<i64>,
}

impl Data {
    fn put_device(&mut self, tenant: i64, device: Device, position_time: Option<Date>) {
        let id = device.id;
        let unique_id = device.unique_id.clone();
        if let Some(entry) = self.devices.get(&id) {
            self.device_ids.remove(&entry.device().unique_id);
            if entry.tenant == tenant {
                entry.refresh(device);
                self.device_ids.insert(unique_id, id);
                return;
            }
        }
        self.devices.insert(id, DeviceEntry::new(tenant, device, position_time));
        self.device_ids.insert(unique_id, id);
    }

    fn remove_device(&mut self, id: i64) {
        if let Some(entry) = self.devices.remove(&id) {
            let unique_id = entry.device().unique_id.clone();
            if self.device_ids.get(&unique_id) == Some(&id) {
                self.device_ids.remove(&unique_id);
            }
        }
        self.queued_commands.remove(&id);
    }

    /// The device's group and every group above it, up to `depth`.
    fn groups_of(&self, device_id: i64, depth: usize) -> Vec<i64> {
        let mut groups = Vec::new();
        let mut next = self.devices.get(&device_id).map_or(0, |entry| entry.device().group_id);
        while next > 0 && groups.len() < depth && !groups.contains(&next) {
            let Some(group) = self.groups.get(&next) else { break };
            groups.push(next);
            next = group.group_id;
        }
        groups
    }

    /// IDs linked to a device directly or through its groups.
    fn linked(&self, device_id: i64, device_table: Table, group_table: Table) -> BTreeSet<i64> {
        let mut ids: BTreeSet<i64> = self.links.of(device_table, device_id).collect();
        for group in self.groups_of(device_id, usize::MAX) {
            ids.extend(self.links.of(group_table, group));
        }
        ids
    }

    fn device_users(&self, device_id: i64, depth: usize) -> BTreeSet<i64> {
        let mut ids: BTreeSet<i64> = self.links.owners(Table::UserDevice, device_id).collect();
        for group in self.groups_of(device_id, depth) {
            ids.extend(self.links.owners(Table::UserGroup, group));
        }
        ids
    }
}

fn pick<T>(ids: impl IntoIterator<Item = i64>, objects: &Objects<T>) -> Vec<Arc<T>> {
    ids.into_iter().filter_map(|id| objects.get(&id).cloned()).collect()
}

pub struct Cache {
    config: Arc<Config>,
    pool: PgPool,
    data: RwLock<Data>,
    statistics: Arc<Statistics>,
}

impl Cache {
    pub async fn load(config: Arc<Config>, pool: PgPool, statistics: Arc<Statistics>) -> Result<Arc<Self>> {
        let data = load::everything(&pool).await?;
        tracing::info!(
            devices = data.devices.len(),
            users = data.users.len(),
            geofences = data.geofences.len(),
            notifications = data.notifications.len(),
            "configuration loaded"
        );
        Ok(Arc::new(Self { config, pool, data: RwLock::new(data), statistics }))
    }

    fn read(&self) -> RwLockReadGuard<'_, Data> {
        self.data.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Data> {
        self.data.write().unwrap_or_else(|e| e.into_inner())
    }

    pub fn entry(&self, device_id: i64) -> Option<Arc<DeviceEntry>> {
        self.read().devices.get(&device_id).cloned()
    }

    pub fn find_device(&self, unique_id: &str) -> Option<Arc<DeviceEntry>> {
        let data = self.read();
        data.devices.get(data.device_ids.get(unique_id)?).cloned()
    }

    pub fn tenant_disabled(&self, tenant: i64) -> bool {
        self.read().disabled_tenants.contains(&tenant)
    }

    pub fn first_tenant(&self) -> i64 {
        self.read().first_tenant
    }

    pub fn user(&self, id: i64) -> Option<Tenanted<Arc<User>>> {
        self.read().users.get(&id).cloned()
    }

    pub fn tenant_server(&self, tenant: i64) -> Option<Arc<Server>> {
        self.read().servers.get(&tenant).cloned()
    }

    /// Users who may see a device, by the rule of the REST API: groups count up to three levels above it.
    pub fn visible_to(&self, device_id: i64) -> BTreeSet<i64> {
        self.read().device_users(device_id, MAX_GROUP_DEPTH)
    }

    pub fn device_ids(&self) -> Vec<i64> {
        self.read().devices.keys().copied().collect()
    }

    pub fn has_queued_commands(&self, device_id: i64) -> bool {
        self.read().queued_commands.contains(&device_id)
    }

    pub fn mark_queued_commands(&self, device_id: i64, waiting: bool) {
        let mut data = self.write();
        if waiting {
            data.queued_commands.insert(device_id);
        } else {
            data.queued_commands.remove(&device_id);
        }
    }

    /// Java `AttributeUtil.lookup` for decoders, which know only the name of a key.
    pub fn attribute(&self, device_id: i64, name: &str, server: bool) -> Option<Value> {
        let data = self.read();
        let entry = data.devices.get(&device_id)?;
        if let Some(value) = entry.device().attribute(name) {
            return Some(value.clone());
        }
        for group in data.groups_of(device_id, MAX_GROUP_DEPTH) {
            if let Some(value) = data.groups.get(&group).and_then(|group| group.attribute(name)) {
                return Some(value.clone());
            }
        }
        data.servers.get(&entry.tenant).filter(|_| server)?.attribute(name).cloned()
    }

    pub fn setting(&self, device_id: i64, key: &Key) -> Option<bool> {
        Settings::of(self, device_id).and_then(|settings| settings.bool(key)).ok()
    }

    /// Reads a device that was added a moment ago and has not been announced yet.
    pub async fn fetch_device(&self, pool: &PgPool, unique_id: &str) -> Result<Option<Arc<DeviceEntry>>> {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM tc_devices WHERE uniqueid = $1")
            .bind(unique_id)
            .fetch_optional(pool)
            .await?;
        let Some(id) = id else { return Ok(None) };
        load::devices(self, pool, &[id]).await?;
        Ok(self.entry(id))
    }

    /// Loads the latest positions of a device on first use, as far back as trip detection needs them.
    pub async fn load_history(&self, device_id: i64) -> Result<()> {
        let Some(entry) = self.entry(device_id) else { return Ok(()) };
        let (position_id, position_time) = {
            let mut state = entry.lock();
            if state.history_loaded {
                return Ok(());
            }
            if state.device.position_id == 0 {
                state.history_loaded = true;
                return Ok(());
            }
            (state.device.position_id, state.position_time)
        };
        let latest = db::read_position(&self.pool, device_id, position_id, position_time).await?;
        let mut positions = Vec::new();
        if let Some(latest) = latest {
            match (track_duration(self, device_id).unwrap_or_default(), latest.fix_time) {
                (Some(duration), Some(to)) => {
                    let period = self.config.get_i64(&keys::DATABASE_POSITION_PERIOD);
                    let minimum = (period > 0).then(|| Date::now().plus_millis(-period * 1000));
                    let from = to.plus_millis(-duration);
                    positions = db::read_track(&self.pool, device_id, from, to, minimum).await?;
                    if !positions.iter().any(|position| position.id == latest.id) {
                        positions.push(latest);
                    }
                }
                _ => positions.push(latest),
            }
        }
        let mut state = entry.lock();
        if !state.history_loaded {
            for position in positions {
                state.history.append(Arc::new(position));
            }
            state.history_loaded = true;
        }
        Ok(())
    }

    /// Makes a position the latest one of its device, unless the device has a newer one.
    pub fn update_position(&self, entry: &DeviceEntry, position: &Arc<Position>) {
        // Read before locking, because the setting may come from the device itself.
        let duration = track_duration(self, entry.id).unwrap_or_default();
        let mut state = entry.lock();
        if state.history.latest().is_some_and(|latest| position.fix_time < latest.fix_time) {
            return;
        }
        Arc::make_mut(&mut state.device).position_id = position.id;
        state.position_time = position.fix_time;
        state.history.update(position.clone(), duration);
    }
}

impl Directory for Cache {
    fn config(&self) -> &Config {
        &self.config
    }

    fn server(&self, device_id: i64) -> Option<Arc<Server>> {
        let data = self.read();
        let tenant = data.devices.get(&device_id)?.tenant;
        data.servers.get(&tenant).cloned()
    }

    fn device(&self, id: i64) -> Option<Arc<Device>> {
        Some(self.entry(id)?.device())
    }

    fn group(&self, id: i64) -> Option<Arc<Group>> {
        self.read().groups.get(&id).cloned()
    }

    fn geofence(&self, id: i64) -> Option<Arc<Geofence>> {
        self.read().geofences.get(&id).cloned()
    }

    fn calendar(&self, id: i64) -> Option<Arc<Calendar>> {
        self.read().calendars.get(&id).cloned()
    }

    fn last_position(&self, device_id: i64) -> Option<Arc<Position>> {
        self.entry(device_id)?.lock().history.latest().cloned()
    }

    fn recent_positions(&self, device_id: i64) -> Vec<CompactPosition> {
        self.entry(device_id).map_or_else(Vec::new, |entry| entry.lock().history.track())
    }

    fn device_geofences(&self, device_id: i64) -> Vec<Arc<Geofence>> {
        let data = self.read();
        pick(data.linked(device_id, Table::DeviceGeofence, Table::GroupGeofence), &data.geofences)
    }

    fn device_drivers(&self, device_id: i64) -> Vec<Arc<Driver>> {
        let data = self.read();
        pick(data.linked(device_id, Table::DeviceDriver, Table::GroupDriver), &data.drivers)
    }

    fn device_maintenances(&self, device_id: i64) -> Vec<Arc<Maintenance>> {
        let data = self.read();
        pick(data.linked(device_id, Table::DeviceMaintenance, Table::GroupMaintenance), &data.maintenances)
    }

    fn device_attributes(&self, device_id: i64) -> Vec<Arc<Attribute>> {
        let data = self.read();
        pick(data.linked(device_id, Table::DeviceAttribute, Table::GroupAttribute), &data.attributes)
    }

    fn linked_devices(&self, device_id: i64) -> Vec<Arc<Device>> {
        let data = self.read();
        let ids = data.links.of(Table::DeviceDevice, device_id);
        ids.filter_map(|id| data.devices.get(&id)).map(|entry| entry.device()).collect()
    }

    fn device_notifications(&self, device_id: i64) -> Vec<Arc<Notification>> {
        let data = self.read();
        let direct = data.linked(device_id, Table::DeviceNotification, Table::GroupNotification);
        let mut ids = direct.clone();
        for user in data.device_users(device_id, usize::MAX) {
            ids.extend(data.links.of(Table::UserNotification, user));
        }
        let mut notifications = pick(ids, &data.notifications);
        notifications.retain(|notification| notification.always || direct.contains(&notification.id));
        notifications
    }

    fn notification_users(&self, notification_id: i64, device_id: i64) -> Vec<Arc<User>> {
        let data = self.read();
        let users = data.device_users(device_id, usize::MAX);
        let owners = data.links.owners(Table::UserNotification, notification_id).filter(|id| users.contains(id));
        owners.filter_map(|id| data.users.get(&id)).map(|user| user.value.clone()).collect()
    }

    fn stored_today(&self, device_id: Option<i64>) -> i64 {
        self.statistics.stored_today(device_id)
    }
}
