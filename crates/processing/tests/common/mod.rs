//! A small world for tests: devices, what is linked to them, and services that answer as told.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::date::clock;
use fleet_core::model::{Network, Position};
use fleet_processing::history::{PositionHistory, track_duration};
use fleet_processing::model::{
    Attribute, Calendar, CompactPosition, Device, Driver, Event, Geofence, Group, Maintenance, Notification, Server,
    User,
};
use fleet_processing::{Available, Directory, Location, Lookups, Outcome, Processor};

/// 2024-01-01T12:00:00Z, a Monday.
pub const NOW: i64 = 1_704_110_400_000;

pub const DEVICE: i64 = 1;

#[derive(Default)]
pub struct World {
    pub config: Config,
    pub server: Server,
    pub devices: Mutex<HashMap<i64, Device>>,
    pub groups: Vec<Group>,
    pub geofences: Vec<Geofence>,
    pub calendars: Vec<Calendar>,
    pub drivers: Vec<Driver>,
    pub maintenances: Vec<Maintenance>,
    pub attributes: Vec<Attribute>,
    pub linked: Vec<i64>,
    pub notifications: Vec<Notification>,
    pub users: Vec<User>,
    pub history: Mutex<HashMap<i64, PositionHistory>>,
    pub stored_today: i64,
    pub stored_today_total: i64,
}

impl World {
    /// One device with ID 1, at a fixed moment.
    pub fn new(settings: &[(&str, &str)]) -> Self {
        clock::set_fixed(Some(NOW));
        let mut config = Config::new();
        for (key, value) in settings {
            config.set(key, *value);
        }
        let device = Device { id: DEVICE, unique_id: "device-1".into(), ..Default::default() };
        Self { config, devices: Mutex::new(HashMap::from([(DEVICE, device)])), ..Default::default() }
    }

    pub fn change_device(&self, change: impl FnOnce(&mut Device)) {
        change(self.devices.lock().unwrap().get_mut(&DEVICE).unwrap());
    }

    pub fn current_device(&self) -> Device {
        self.devices.lock().unwrap()[&DEVICE].clone()
    }

    pub fn add_device(&self, id: i64) {
        let device = Device { id, unique_id: format!("device-{id}"), ..Default::default() };
        self.devices.lock().unwrap().insert(id, device);
    }

    /// Makes a position the latest of its device.
    pub fn set_last(&self, position: Position) {
        let duration = track_duration(self, position.device_id).unwrap();
        self.history.lock().unwrap().entry(position.device_id).or_default().update(Arc::new(position), duration);
    }
}

fn shared<T: Clone>(items: &[T]) -> Vec<Arc<T>> {
    items.iter().cloned().map(Arc::new).collect()
}

impl Directory for World {
    fn config(&self) -> &Config {
        &self.config
    }

    fn server(&self, _device_id: i64) -> Option<Arc<Server>> {
        Some(Arc::new(self.server.clone()))
    }

    fn device(&self, id: i64) -> Option<Arc<Device>> {
        self.devices.lock().unwrap().get(&id).cloned().map(Arc::new)
    }

    fn group(&self, id: i64) -> Option<Arc<Group>> {
        self.groups.iter().find(|group| group.id == id).cloned().map(Arc::new)
    }

    fn geofence(&self, id: i64) -> Option<Arc<Geofence>> {
        self.geofences.iter().find(|geofence| geofence.id == id).cloned().map(Arc::new)
    }

    fn calendar(&self, id: i64) -> Option<Arc<Calendar>> {
        self.calendars.iter().find(|calendar| calendar.id == id).cloned().map(Arc::new)
    }

    fn last_position(&self, device_id: i64) -> Option<Arc<Position>> {
        self.history.lock().unwrap().get(&device_id).and_then(|history| history.latest().cloned())
    }

    fn recent_positions(&self, device_id: i64) -> Vec<CompactPosition> {
        self.history.lock().unwrap().get(&device_id).map(PositionHistory::track).unwrap_or_default()
    }

    fn device_geofences(&self, _device_id: i64) -> Vec<Arc<Geofence>> {
        shared(&self.geofences)
    }

    fn device_drivers(&self, _device_id: i64) -> Vec<Arc<Driver>> {
        shared(&self.drivers)
    }

    fn device_maintenances(&self, _device_id: i64) -> Vec<Arc<Maintenance>> {
        shared(&self.maintenances)
    }

    fn device_attributes(&self, _device_id: i64) -> Vec<Arc<Attribute>> {
        shared(&self.attributes)
    }

    fn linked_devices(&self, _device_id: i64) -> Vec<Arc<Device>> {
        self.linked.iter().filter_map(|id| self.device(*id)).collect()
    }

    fn device_notifications(&self, _device_id: i64) -> Vec<Arc<Notification>> {
        shared(&self.notifications)
    }

    fn notification_users(&self, _notification_id: i64, _device_id: i64) -> Vec<Arc<User>> {
        shared(&self.users)
    }

    fn stored_today(&self, device_id: Option<i64>) -> i64 {
        if device_id.is_some() { self.stored_today } else { self.stored_today_total }
    }
}

/// Services that count questions. A missing answer is a failed request.
#[derive(Default)]
pub struct Services {
    pub available: Available,
    pub address: Option<String>,
    pub location: Option<Location>,
    pub limit: Option<f64>,
    pub road: Option<(f64, f64)>,
    pub questions: Mutex<Vec<&'static str>>,
}

impl Services {
    pub fn asked(&self) -> Vec<&'static str> {
        self.questions.lock().unwrap().clone()
    }

    fn answer<T>(&self, question: &'static str, answer: Option<T>) -> anyhow::Result<T> {
        self.questions.lock().unwrap().push(question);
        answer.ok_or_else(|| anyhow::anyhow!("no answer"))
    }
}

#[async_trait]
impl Lookups for Services {
    fn available(&self) -> Available {
        self.available
    }

    async fn address(&self, _latitude: f64, _longitude: f64) -> anyhow::Result<String> {
        self.answer("address", self.address.clone())
    }

    async fn locate(&self, _network: &Network) -> anyhow::Result<Location> {
        self.answer("locate", self.location)
    }

    async fn speed_limit(&self, _latitude: f64, _longitude: f64) -> anyhow::Result<f64> {
        self.answer("limit", self.limit)
    }

    async fn match_point(&self, _latitude: f64, _longitude: f64) -> anyhow::Result<(f64, f64)> {
        self.answer("road", self.road)
    }
}

/// Runs a position through the whole chain, and updates the world as a server would.
pub fn feed_with(world: &Arc<World>, services: &Arc<Services>, position: Position) -> Outcome {
    let processor = Processor::new(world.clone(), services.clone());
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let outcome = runtime.block_on(processor.process(position));
    outcome.changes.apply(world.devices.lock().unwrap().get_mut(&DEVICE).unwrap());
    if !outcome.filtered {
        world.set_last(outcome.position.clone());
    }
    outcome
}

pub fn feed(world: &Arc<World>, position: Position) -> Outcome {
    feed_with(world, &Arc::default(), position)
}

/// A valid position of device 1, some seconds after `NOW`.
pub fn position(seconds: i64) -> Position {
    let mut position = Position::new("test");
    position.device_id = DEVICE;
    position.server_time = Some(Date::new(NOW + seconds * 1000));
    position.set_time(Date::new(NOW + seconds * 1000));
    position.valid = true;
    position.latitude = 10.0;
    position.longitude = 10.0;
    position
}

pub fn with(mut position: Position, change: impl FnOnce(&mut Position)) -> Position {
    change(&mut position);
    position
}

pub fn kinds(events: &[Event]) -> Vec<&str> {
    events.iter().map(|event| event.kind.as_str()).collect()
}

/// `2017-01-01 00:02:00` in UTC.
pub fn time(text: &str) -> Date {
    Date::parse_iso(&format!("{}Z", text.replace(' ', "T"))).unwrap()
}

/// Every Monday from 8 to 18, UTC.
pub fn mondays(id: i64) -> Calendar {
    calendar(id, "DTSTART:20240101T080000Z\nDTEND:20240101T180000Z\nRRULE:FREQ=WEEKLY")
}

/// A single day that is long gone.
pub fn long_ago(id: i64) -> Calendar {
    calendar(id, "DTSTART:20100101T080000Z\nDTEND:20100101T180000Z")
}

fn calendar(id: i64, event: &str) -> Calendar {
    let data = format!("BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:1\n{event}\nEND:VEVENT\nEND:VCALENDAR");
    Calendar { id, data: data.into_bytes(), ..Default::default() }
}
