// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Positions, commands and their attributes, with the JSON form of Traccar's API.

use std::fmt;

use anyhow::{Result, bail};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::date::Date;
use crate::java;

/// An attribute value. Whole numbers keep Java's `Integer` and `Long` apart, because
/// expressions and comparisons treat them differently.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Long(i64),
    Double(f64),
    String(String),
    Json(serde_json::Value),
}

impl Value {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(v) => Some(*v as f64),
            Value::Long(v) => Some(*v as f64),
            Value::Double(v) => Some(*v),
            Value::String(v) => java::parse_double(v).ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v as i64),
            Value::Long(v) => Some(*v),
            Value::Double(v) => Some(*v as i64),
            Value::String(v) => v.parse().ok(),
            _ => None,
        }
    }

    pub fn as_i32(&self) -> Option<i32> {
        match self {
            Value::Int(v) => Some(*v),
            Value::Long(v) => Some(*v as i32),
            Value::Double(v) => Some(*v as i32),
            Value::String(v) => v.parse().ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            other => Some(other.to_string().eq_ignore_ascii_case("true")),
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(v) => Some(v),
            _ => None,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Long(_) | Value::Double(_))
    }
}

/// Formats like Java's `toString()`.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(v) => write!(f, "{v}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::Long(v) => write!(f, "{v}"),
            Value::Double(v) => f.write_str(&java::double_to_string(*v)),
            Value::String(v) => f.write_str(v),
            Value::Json(v) => write!(f, "{v}"),
        }
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Bool(v) => serializer.serialize_bool(*v),
            Value::Int(v) => serializer.serialize_i32(*v),
            Value::Long(v) => serializer.serialize_i64(*v),
            // Jackson writes NaN and infinities as strings, because JSON has no such numbers.
            Value::Double(v) if !v.is_finite() => serializer.serialize_str(&java::double_to_string(*v)),
            Value::Double(v) => serializer.serialize_f64(*v),
            Value::String(v) => serializer.serialize_str(v),
            Value::Json(v) => v.serialize(serializer),
        }
    }
}

impl From<serde_json::Value> for Value {
    fn from(value: serde_json::Value) -> Self {
        match value {
            serde_json::Value::Bool(v) => Value::Bool(v),
            serde_json::Value::String(v) => Value::String(v),
            serde_json::Value::Number(v) => match v.as_i64() {
                Some(v) => i32::try_from(v).map_or(Value::Long(v), Value::Int),
                None => Value::Double(v.as_f64().unwrap_or_default()),
            },
            other => Value::Json(other),
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        serde_json::Value::deserialize(deserializer).map(Value::from)
    }
}

/// Types that can be stored as an attribute. `None` stores nothing.
pub trait IntoValue {
    fn into_value(self) -> Option<Value>;
}

macro_rules! into_value {
    ($($ty:ty => |$v:ident| $value:expr;)*) => {
        $(impl IntoValue for $ty {
            fn into_value(self) -> Option<Value> {
                let $v = self;
                $value
            }
        })*
    };
}

into_value! {
    Value => |v| Some(v);
    bool => |v| Some(Value::Bool(v));
    i8 => |v| Some(Value::Int(v as i32));
    i16 => |v| Some(Value::Int(v as i32));
    u8 => |v| Some(Value::Int(v as i32));
    u16 => |v| Some(Value::Int(v as i32));
    i32 => |v| Some(Value::Int(v));
    i64 => |v| Some(Value::Long(v));
    f32 => |v| Some(Value::Double(v as f64));
    f64 => |v| Some(Value::Double(v));
    &str => |v| (!v.is_empty()).then(|| Value::String(v.to_owned()));
    &String => |v| v.as_str().into_value();
    String => |v| (!v.is_empty()).then_some(Value::String(v));
}

impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Option<Value> {
        self.and_then(IntoValue::into_value)
    }
}

/// Attributes in insertion order.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Attributes(pub IndexMap<String, Value>);

impl<'de> Deserialize<'de> for Attributes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let map = Option::<IndexMap<String, serde_json::Value>>::deserialize(deserializer)?.unwrap_or_default();
        Ok(Self(map.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, v.into())).collect()))
    }
}

impl Attributes {
    /// Stores a value. An absent value or an empty string leaves the map unchanged.
    pub fn set(&mut self, key: impl Into<String>, value: impl IntoValue) {
        if let Some(value) = value.into_value() {
            self.0.insert(key.into(), value);
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        self.0.shift_remove(key)
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        self.get(key).map(Value::to_string)
    }

    pub fn get_f64(&self, key: &str) -> f64 {
        self.get(key).and_then(Value::as_f64).unwrap_or_default()
    }

    pub fn get_i32(&self, key: &str) -> i32 {
        self.get(key).and_then(Value::as_i32).unwrap_or_default()
    }

    pub fn get_i64(&self, key: &str) -> i64 {
        self.get(key).and_then(Value::as_i64).unwrap_or_default()
    }

    pub fn get_bool(&self, key: &str) -> bool {
        self.get(key).and_then(Value::as_bool).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

macro_rules! attribute_access {
    ($ty:ty) => {
        impl $ty {
            /// Stores an attribute. An absent value or an empty string is ignored.
            pub fn set(&mut self, key: impl Into<String>, value: impl IntoValue) {
                self.attributes.set(key, value);
            }

            /// Stores a key and value pair such as the result of `obd::decode`.
            pub fn add(&mut self, entry: Option<(String, Value)>) {
                if let Some((key, value)) = entry {
                    self.attributes.0.insert(key, value);
                }
            }

            pub fn has_attribute(&self, key: &str) -> bool {
                self.attributes.contains(key)
            }

            pub fn get_string(&self, key: &str) -> Option<String> {
                self.attributes.get_string(key)
            }

            pub fn get_bool(&self, key: &str) -> bool {
                self.attributes.get_bool(key)
            }

            pub fn remove_attribute(&mut self, key: &str) -> Option<Value> {
                self.attributes.remove(key)
            }
        }
    };
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Position {
    pub id: i64,
    pub attributes: Attributes,
    pub device_id: i64,
    pub protocol: Option<String>,
    pub server_time: Option<Date>,
    pub device_time: Option<Date>,
    pub fix_time: Option<Date>,
    pub valid: bool,
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: f64,
    /// Knots.
    pub speed: f64,
    pub course: f64,
    pub address: Option<String>,
    pub accuracy: f64,
    pub network: Option<Network>,
    pub geofence_ids: Option<Vec<i64>>,
    /// Set when the report carries no location, so the last known one is used.
    #[serde(skip)]
    pub outdated: bool,
}

impl Default for Position {
    fn default() -> Self {
        Self {
            id: 0,
            attributes: Attributes::default(),
            device_id: 0,
            protocol: None,
            server_time: Some(Date::now()),
            device_time: None,
            fix_time: None,
            valid: false,
            latitude: 0.0,
            longitude: 0.0,
            altitude: 0.0,
            speed: 0.0,
            course: 0.0,
            address: None,
            accuracy: 0.0,
            network: None,
            geofence_ids: None,
            outdated: false,
        }
    }
}

attribute_access!(Position);

impl Position {
    pub fn get_f64(&self, key: &str) -> f64 {
        self.attributes.get_f64(key)
    }

    pub fn get_i32(&self, key: &str) -> i32 {
        self.attributes.get_i32(key)
    }

    pub fn get_i64(&self, key: &str) -> i64 {
        self.attributes.get_i64(key)
    }
}

impl Position {
    pub fn new(protocol: &str) -> Self {
        Self { protocol: Some(protocol.to_owned()), ..Self::default() }
    }

    pub fn set_device_id(&mut self, id: i64) {
        self.device_id = id;
    }

    /// Sets both the device time and the fix time.
    pub fn set_time(&mut self, time: impl Into<Option<Date>>) {
        let time = time.into();
        self.device_time = time;
        self.fix_time = time;
    }

    pub fn set_device_time(&mut self, time: impl Into<Option<Date>>) {
        self.device_time = time.into();
    }

    pub fn set_fix_time(&mut self, time: impl Into<Option<Date>>) {
        self.fix_time = time.into();
    }

    pub fn set_valid(&mut self, valid: bool) {
        self.valid = valid;
    }

    pub fn set_latitude(&mut self, latitude: f64) -> Result<()> {
        if !(-90.0..=90.0).contains(&latitude) && !latitude.is_nan() {
            bail!("latitude out of range");
        }
        self.latitude = latitude;
        Ok(())
    }

    pub fn set_longitude(&mut self, longitude: f64) -> Result<()> {
        if !(-180.0..=180.0).contains(&longitude) && !longitude.is_nan() {
            bail!("longitude out of range");
        }
        self.longitude = longitude;
        Ok(())
    }

    pub fn set_altitude(&mut self, altitude: f64) {
        self.altitude = altitude;
    }

    pub fn set_speed(&mut self, knots: f64) {
        self.speed = knots;
    }

    pub fn set_course(&mut self, course: f64) {
        self.course = course;
    }

    pub fn set_accuracy(&mut self, accuracy: f64) {
        self.accuracy = accuracy;
    }

    pub fn set_address(&mut self, address: impl Into<Option<String>>) {
        self.address = address.into();
    }

    pub fn set_network(&mut self, network: impl Into<Option<Network>>) {
        self.network = network.into();
    }

    /// Adds an alarm to the comma-separated list. `None` is ignored.
    pub fn add_alarm<'a>(&mut self, alarm: impl Into<Option<&'a str>>) {
        if let Some(alarm) = alarm.into() {
            match self.get_string(Position::KEY_ALARM) {
                Some(current) => self.set(Position::KEY_ALARM, format!("{current},{alarm}")),
                None => self.set(Position::KEY_ALARM, alarm),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Network {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_mobile_country_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_mobile_network_code: Option<i32>,
    pub radio_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier: Option<String>,
    pub consider_ip: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_towers: Option<Vec<CellTower>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi_access_points: Option<Vec<WifiAccessPoint>>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            home_mobile_country_code: None,
            home_mobile_network_code: None,
            radio_type: "gsm".to_owned(),
            carrier: None,
            consider_ip: false,
            cell_towers: None,
            wifi_access_points: None,
        }
    }
}

impl Network {
    pub fn new() -> Self {
        Self::default()
    }

    /// Java `addCellTower`. Towers are a set, so a repeated one is dropped.
    pub fn add_cell_tower(&mut self, tower: CellTower) {
        let towers = self.cell_towers.get_or_insert_default();
        if !towers.contains(&tower) {
            towers.push(tower);
        }
    }

    pub fn add_wifi_access_point(&mut self, point: WifiAccessPoint) {
        let points = self.wifi_access_points.get_or_insert_default();
        if !points.contains(&point) {
            points.push(point);
        }
    }
}

/// Java `new Network(CellTower...)` with one tower.
impl From<CellTower> for Network {
    fn from(tower: CellTower) -> Self {
        let mut network = Self::new();
        network.add_cell_tower(tower);
        network
    }
}

impl From<WifiAccessPoint> for Network {
    fn from(point: WifiAccessPoint) -> Self {
        let mut network = Self::new();
        network.add_wifi_access_point(point);
        network
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CellTower {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location_area_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_country_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_network_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal_strength: Option<i32>,
}

impl CellTower {
    /// Java `CellTower.from(mcc, mnc, lac, cid)`.
    pub fn new(mcc: i32, mnc: i32, lac: i32, cid: i64) -> Self {
        Self {
            mobile_country_code: Some(mcc),
            mobile_network_code: Some(mnc),
            location_area_code: Some(lac),
            cell_id: Some(cid),
            ..Self::default()
        }
    }

    /// Java `CellTower.from(mcc, mnc, lac, cid, rssi)`.
    pub fn with_signal(mcc: i32, mnc: i32, lac: i32, cid: i64, rssi: i32) -> Self {
        let mut tower = Self::new(mcc, mnc, lac, cid);
        tower.set_signal_strength(rssi);
        tower
    }

    /// A positive strength is stored as negative.
    pub fn set_signal_strength(&mut self, strength: impl Into<Option<i32>>) {
        self.signal_strength = strength.into().map(|v| if v > 0 { -v } else { v });
    }

    /// Splits an operator code such as 310260 into country and network.
    pub fn set_operator(&mut self, operator: i64) -> Result<()> {
        let text = operator.to_string();
        let (country, network) = text.split_at_checked(3).ok_or_else(|| anyhow::anyhow!("short operator code"))?;
        self.mobile_country_code = Some(country.parse()?);
        self.mobile_network_code = Some(network.parse()?);
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WifiAccessPoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mac_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal_strength: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<i32>,
}

impl WifiAccessPoint {
    /// Java `WifiAccessPoint.from(mac, signal)`. A positive strength is stored as negative.
    pub fn new(mac_address: impl Into<String>, signal_strength: i32) -> Self {
        Self {
            mac_address: Some(mac_address.into()),
            signal_strength: Some(if signal_strength > 0 { -signal_strength } else { signal_strength }),
            channel: None,
        }
    }

    pub fn with_channel(mac_address: impl Into<String>, signal_strength: i32, channel: i32) -> Self {
        Self { channel: Some(channel), ..Self::new(mac_address, signal_strength) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Command {
    pub id: i64,
    pub attributes: Attributes,
    pub device_id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub description: Option<String>,
    pub text_channel: bool,
}

attribute_access!(Command);

impl Command {
    pub fn new(device_id: i64, kind: &str) -> Self {
        Self { device_id, kind: kind.to_owned(), ..Self::default() }
    }

    /// Java `getInteger(key)`: 0 for an absent attribute, an error for text that isn't a number.
    pub fn get_i32(&self, key: &str) -> Result<i32> {
        match self.attributes.get(key) {
            Some(Value::String(text)) => java::parse_int(text),
            value => Ok(value.and_then(Value::as_i32).unwrap_or_default()),
        }
    }

    /// Java `getString(key, default)`.
    pub fn get_string_or(&self, key: &str, default: &str) -> String {
        self.get_string(key).unwrap_or_else(|| default.to_owned())
    }

    /// Attribute as text, with `""` for an absent one.
    pub fn text(&self, key: &str) -> String {
        self.get_string(key).unwrap_or_default()
    }
}
