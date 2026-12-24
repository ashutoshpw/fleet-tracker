// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Traccar's configuration objects and events, with the JSON names of its API.
//! Fields that Traccar hides from JSON (motion state, password hashes) are skipped here too.

use std::sync::OnceLock;

use anyhow::{Result, anyhow, bail};
use fleet_core::date::Date;
use fleet_core::model::{Attributes, Command, IntoValue, Position, Value};
use fleet_core::util::data;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::calendar::Schedule;
use crate::geofence::Geometry;

/// Attribute access of Java's `ExtendedModel`.
macro_rules! extended {
    ($($ty:ty),*) => {$(
        impl $ty {
            /// Stores an attribute. An absent value or an empty string is ignored.
            pub fn set(&mut self, key: impl Into<String>, value: impl IntoValue) {
                self.attributes.set(key, value);
            }

            pub fn attribute(&self, key: &str) -> Option<&Value> {
                self.attributes.get(key)
            }

            pub fn has_attribute(&self, key: &str) -> bool {
                self.attributes.contains(key)
            }

            pub fn get_string(&self, key: &str) -> Option<String> {
                self.attributes.get_string(key)
            }

            pub fn get_f64(&self, key: &str) -> f64 {
                self.attributes.get_f64(key)
            }

            pub fn get_i64(&self, key: &str) -> i64 {
                self.attributes.get_i64(key)
            }

            pub fn get_bool(&self, key: &str) -> bool {
                self.attributes.get_bool(key)
            }
        }
    )*};
}

extended!(Device, Group, Geofence, Maintenance, Driver, Calendar, Server, User, Notification, Event, Order, Report);
extended!(QueuedCommand);

/// Java `Disableable.checkDisabled`.
fn check_disabled(kind: &str, disabled: bool, expiration: Option<Date>) -> Result<()> {
    if disabled {
        bail!("{kind} is disabled");
    }
    if expiration.is_some_and(|time| Date::now() > time) {
        bail!("{kind} has expired");
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Device {
    pub id: i64,
    pub attributes: Attributes,
    pub group_id: i64,
    pub calendar_id: i64,
    pub name: Option<String>,
    pub unique_id: String,
    #[serde(serialize_with = "status_or_offline")]
    pub status: Option<String>,
    pub last_update: Option<Date>,
    pub position_id: i64,
    pub phone: Option<String>,
    pub model: Option<String>,
    pub contact: Option<String>,
    pub category: Option<String>,
    pub disabled: bool,
    pub expiration_time: Option<Date>,
    #[serde(skip)]
    pub motion_streak: bool,
    #[serde(skip)]
    pub motion_state: bool,
    #[serde(skip)]
    pub motion_position_id: i64,
    #[serde(skip)]
    pub motion_time: Option<Date>,
    #[serde(skip)]
    pub motion_distance: f64,
    #[serde(skip)]
    pub motion_latitude: f64,
    #[serde(skip)]
    pub motion_longitude: f64,
    #[serde(skip)]
    pub overspeed_state: bool,
    #[serde(skip)]
    pub overspeed_time: Option<Date>,
    #[serde(skip)]
    pub overspeed_geofence_id: i64,
}

fn status_or_offline<S: Serializer>(status: &Option<String>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(status.as_deref().unwrap_or(Device::STATUS_OFFLINE))
}

impl Device {
    pub const STATUS_UNKNOWN: &str = "unknown";
    pub const STATUS_ONLINE: &str = "online";
    pub const STATUS_OFFLINE: &str = "offline";

    /// Java `getStatus()`: a device without a status is offline.
    pub fn status(&self) -> &str {
        self.status.as_deref().unwrap_or(Self::STATUS_OFFLINE)
    }

    /// Java `setUniqueId`: trims, and refuses identifiers that are not safe as a folder name.
    pub fn check_unique_id(unique_id: &str) -> Result<&str> {
        let unique_id = unique_id.trim();
        if unique_id.contains(['/', '\\']) || matches!(unique_id, "" | "." | "..") {
            bail!("Invalid device identifier");
        }
        Ok(unique_id)
    }

    pub fn check_disabled(&self) -> Result<()> {
        check_disabled("Device", self.disabled, self.expiration_time)
    }
}

/// Body of `PUT /api/devices/{id}/accumulators`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceAccumulators {
    pub device_id: i64,
    pub total_distance: Option<f64>,
    pub hours: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    pub id: i64,
    pub attributes: Attributes,
    pub group_id: i64,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Geofence {
    pub id: i64,
    pub attributes: Attributes,
    pub calendar_id: i64,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Well-known text: `CIRCLE`, `POLYGON` or `LINESTRING`, latitude first.
    pub area: Option<String>,
    /// Parsed `area`. Leave it empty; it fills on first use. Build a new object to change the area.
    #[serde(skip)]
    pub geometry: OnceLock<Result<Geometry, String>>,
}

impl PartialEq for Geofence {
    fn eq(&self, other: &Self) -> bool {
        (self.id, self.calendar_id, &self.attributes) == (other.id, other.calendar_id, &other.attributes)
            && (&self.name, &self.description, &self.area) == (&other.name, &other.description, &other.area)
    }
}

impl Geofence {
    pub const DEFAULT_POLYLINE_DISTANCE: f64 = 25.0;

    pub fn geometry(&self) -> Result<&Geometry> {
        let geometry = self.geometry.get_or_init(|| {
            let distance = match self.attribute("polylineDistance") {
                Some(_) => self.get_f64("polylineDistance"),
                None => Self::DEFAULT_POLYLINE_DISTANCE,
            };
            Geometry::parse(self.area.as_deref().unwrap_or_default(), distance).map_err(|error| error.to_string())
        });
        geometry.as_ref().map_err(|error| anyhow!("geofence {}: {error}", self.id))
    }

    pub fn contains_position(&self, position: &Position) -> Result<bool> {
        let floor = self.get_f64("floor");
        if floor != 0.0 && position.altitude < floor {
            return Ok(false);
        }
        let ceiling = self.get_f64("ceiling");
        if ceiling != 0.0 && position.altitude > ceiling {
            return Ok(false);
        }
        Ok(self.geometry()?.contains_point(position.latitude, position.longitude))
    }

    pub fn contains_segment(&self, from: &Position, to: &Position) -> Result<bool> {
        let floor = self.get_f64("floor");
        if floor != 0.0 && from.altitude < floor && to.altitude < floor {
            return Ok(false);
        }
        let ceiling = self.get_f64("ceiling");
        if ceiling != 0.0 && from.altitude > ceiling && to.altitude > ceiling {
            return Ok(false);
        }
        Ok(self.geometry()?.intersects_segment(from.latitude, from.longitude, to.latitude, to.longitude))
    }
}

/// A computed attribute.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Attribute {
    pub id: i64,
    pub description: Option<String>,
    pub attribute: Option<String>,
    pub expression: Option<String>,
    /// `number`, `boolean` or `string`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Below zero: computed before everything else.
    pub priority: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Maintenance {
    pub id: i64,
    pub attributes: Attributes,
    pub name: Option<String>,
    /// The position attribute that is watched, or `serverTime`, `deviceTime`, `fixTime`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub start: f64,
    pub period: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Driver {
    pub id: i64,
    pub attributes: Attributes,
    pub name: Option<String>,
    pub unique_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Calendar {
    pub id: i64,
    pub attributes: Attributes,
    pub name: Option<String>,
    /// iCalendar text. Base64 in JSON.
    #[serde(serialize_with = "to_base64", deserialize_with = "from_base64")]
    pub data: Vec<u8>,
    /// Parsed `data`. Leave it empty; it fills on first use. Build a new object to change the data.
    #[serde(skip)]
    pub schedule: OnceLock<Result<Schedule, String>>,
}

impl PartialEq for Calendar {
    fn eq(&self, other: &Self) -> bool {
        (self.id, &self.name, &self.data, &self.attributes) == (other.id, &other.name, &other.data, &other.attributes)
    }
}

fn to_base64<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&data::print_base64(bytes))
}

fn from_base64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?.unwrap_or_default();
    data::parse_base64(&text).map_err(de::Error::custom)
}

impl Calendar {
    pub fn schedule(&self) -> Result<&Schedule> {
        let schedule = self.schedule.get_or_init(|| Schedule::parse(&self.data).map_err(|error| error.to_string()));
        schedule.as_ref().map_err(|error| anyhow!("calendar {}: {error}", self.id))
    }

    /// Whether the moment is inside any of the calendar's events.
    pub fn check_moment(&self, date: Date) -> Result<bool> {
        Ok(!self.schedule()?.find_periods(date)?.is_empty())
    }
}

/// `tc_servers` row plus the values that Traccar adds to its answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Server {
    pub id: i64,
    pub attributes: Attributes,
    pub registration: bool,
    pub readonly: bool,
    pub device_readonly: bool,
    pub map: Option<String>,
    pub bing_key: Option<String>,
    pub map_url: Option<String>,
    pub overlay_url: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub zoom: i32,
    pub force_settings: bool,
    pub coordinate_format: Option<String>,
    pub limit_commands: bool,
    pub disable_reports: bool,
    pub fixed_email: bool,
    pub poi_layer: Option<String>,
    pub announcement: Option<String>,
    pub email_enabled: bool,
    pub geocoder_enabled: bool,
    pub text_enabled: bool,
    pub storage_space: Option<Vec<i64>>,
    pub new_server: bool,
    pub open_id_enabled: bool,
    pub open_id_force: bool,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct User {
    pub id: i64,
    pub attributes: Attributes,
    pub name: Option<String>,
    pub login: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub readonly: bool,
    pub administrator: bool,
    pub map: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub zoom: i32,
    pub coordinate_format: Option<String>,
    pub disabled: bool,
    pub expiration_time: Option<Date>,
    pub device_limit: i32,
    pub user_limit: i32,
    pub device_readonly: bool,
    pub limit_commands: bool,
    pub disable_reports: bool,
    pub fixed_email: bool,
    pub poi_layer: Option<String>,
    pub totp_key: Option<String>,
    pub temporary: bool,
    /// Always `null` in answers, as in Traccar.
    #[serde(skip_deserializing)]
    pub password: (),
    #[serde(skip)]
    pub hashed_password: Option<String>,
    #[serde(skip)]
    pub salt: Option<String>,
}

impl User {
    /// Java `getManager()`.
    pub fn is_manager(&self) -> bool {
        self.user_limit != 0
    }

    pub fn check_disabled(&self) -> Result<()> {
        check_disabled("User", self.disabled, self.expiration_time)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Notification {
    pub id: i64,
    pub attributes: Attributes,
    pub description: Option<String>,
    pub calendar_id: i64,
    pub always: bool,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub command_id: i64,
    /// Comma-separated, such as `web,mail`.
    pub notificators: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Event {
    pub id: i64,
    pub attributes: Attributes,
    pub device_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub event_time: Option<Date>,
    pub position_id: i64,
    pub geofence_id: i64,
    pub maintenance_id: i64,
}

impl Event {
    pub const ALL_EVENTS: &str = "allEvents";
    pub const TYPE_COMMAND_RESULT: &str = "commandResult";
    pub const TYPE_DEVICE_ONLINE: &str = "deviceOnline";
    pub const TYPE_DEVICE_UNKNOWN: &str = "deviceUnknown";
    pub const TYPE_DEVICE_OFFLINE: &str = "deviceOffline";
    pub const TYPE_DEVICE_INACTIVE: &str = "deviceInactive";
    pub const TYPE_QUEUED_COMMAND_SENT: &str = "queuedCommandSent";
    pub const TYPE_DEVICE_MOVING: &str = "deviceMoving";
    pub const TYPE_DEVICE_STOPPED: &str = "deviceStopped";
    pub const TYPE_DEVICE_OVERSPEED: &str = "deviceOverspeed";
    pub const TYPE_DEVICE_FUEL_DROP: &str = "deviceFuelDrop";
    pub const TYPE_DEVICE_FUEL_INCREASE: &str = "deviceFuelIncrease";
    pub const TYPE_GEOFENCE_ENTER: &str = "geofenceEnter";
    pub const TYPE_GEOFENCE_EXIT: &str = "geofenceExit";
    pub const TYPE_GEOFENCE_CROSSED: &str = "geofenceCrossed";
    pub const TYPE_PROXIMITY_ENTER: &str = "proximityEnter";
    pub const TYPE_PROXIMITY_EXIT: &str = "proximityExit";
    pub const TYPE_UNACCOMPANIED_MOTION: &str = "unaccompaniedMotion";
    pub const TYPE_ALARM: &str = "alarm";
    pub const TYPE_IGNITION_ON: &str = "ignitionOn";
    pub const TYPE_IGNITION_OFF: &str = "ignitionOff";
    pub const TYPE_MAINTENANCE: &str = "maintenance";
    pub const TYPE_DRIVER_CHANGED: &str = "driverChanged";
    pub const TYPE_MEDIA: &str = "media";

    /// Java `new Event(type, position)`: happens at the position's device time.
    pub fn at(kind: &str, position: &Position) -> Self {
        Self {
            kind: kind.to_owned(),
            position_id: position.id,
            device_id: position.device_id,
            event_time: position.device_time,
            ..Self::default()
        }
    }

    /// Java `new Event(type, deviceId)`: happens now.
    pub fn now(kind: &str, device_id: i64) -> Self {
        Self { kind: kind.to_owned(), device_id, event_time: Some(Date::now()), ..Self::default() }
    }
}

/// A row of `tc_commands_queue`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueuedCommand {
    pub id: i64,
    pub attributes: Attributes,
    pub device_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub text_channel: bool,
}

impl From<&Command> for QueuedCommand {
    fn from(command: &Command) -> Self {
        Self {
            id: 0,
            attributes: command.attributes.clone(),
            device_id: command.device_id,
            kind: command.kind.clone(),
            text_channel: command.text_channel,
        }
    }
}

impl QueuedCommand {
    pub fn to_command(&self) -> Command {
        Command {
            id: 0,
            attributes: self.attributes.clone(),
            device_id: self.device_id,
            kind: self.kind.clone(),
            description: Some(String::new()),
            text_channel: self.text_channel,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Order {
    pub id: i64,
    pub attributes: Attributes,
    pub unique_id: Option<String>,
    pub description: Option<String>,
    pub from_address: Option<String>,
    pub to_address: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    pub id: i64,
    pub attributes: Attributes,
    pub calendar_id: i64,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub description: Option<String>,
}

/// The part of a position that trip detection needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompactPosition {
    pub id: i64,
    pub device_id: i64,
    pub fix_time: Date,
    pub latitude: f64,
    pub longitude: f64,
}

impl From<&Position> for CompactPosition {
    fn from(position: &Position) -> Self {
        Self {
            id: position.id,
            device_id: position.device_id,
            fix_time: position.fix_time.unwrap_or(Date::new(0)),
            latitude: position.latitude,
            longitude: position.longitude,
        }
    }
}
