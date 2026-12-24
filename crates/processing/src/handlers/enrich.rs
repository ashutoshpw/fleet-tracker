// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Handlers that add attributes to a position.

use anyhow::{Context as _, Result, bail};
use fleet_core::date::Date;
use fleet_core::java;
use fleet_core::keys;
use fleet_core::model::{Position, Value};
use fleet_expressions::Object;
use tracing::warn;

use super::Chain;
use crate::settings::Settings;

/// Running time grows while the ignition is on in both positions.
pub(super) fn engine_hours(position: &mut Position, last: Option<&Position>) -> Result<()> {
    let Some(last) = last.filter(|_| !position.has_attribute(Position::KEY_HOURS)) else { return Ok(()) };
    let mut hours = last.get_i64(Position::KEY_HOURS);
    if last.get_bool(Position::KEY_IGNITION) && position.get_bool(Position::KEY_IGNITION) {
        let millis = |time: Option<Date>| time.map(Date::millis).context("no device time");
        hours += millis(position.device_time)? - millis(last.device_time)?;
    }
    if hours != 0 {
        position.set(Position::KEY_HOURS, hours);
    }
    Ok(())
}

/// Stores a computed value. The inner error is a value of the wrong type, which skips only this attribute.
fn store(position: &mut Position, name: &str, kind: Option<&str>, result: &Object) -> Result<Result<(), String>> {
    let wrong = |expected: &str| Ok(Err(format!("{name}: {} is not a {expected}", result.type_name())));
    let number = result.as_f64();
    match name {
        "valid" => match result {
            Object::Bool(value) => position.valid = *value,
            _ => return wrong("boolean"),
        },
        "address" => match result {
            Object::String(value) => position.address = Some(value.to_string()),
            _ => return wrong("string"),
        },
        "latitude" | "longitude" | "altitude" | "speed" | "course" | "accuracy" => {
            let Some(number) = number else { return wrong("number") };
            match name {
                "latitude" => position.set_latitude(number)?,
                "longitude" => position.set_longitude(number)?,
                "altitude" => position.altitude = number,
                "speed" => position.speed = number,
                "course" => position.course = number,
                _ => position.accuracy = number,
            }
        }
        _ => {
            let value = match kind {
                None => bail!("computed attribute {name} has no type"),
                Some("number") if number.is_none() => return wrong("number"),
                Some("boolean") if !matches!(result, Object::Bool(_)) => return wrong("boolean"),
                Some("number" | "boolean") => result.to_value(),
                Some(_) => Value::String(result.to_string()),
            };
            position.attributes.0.insert(name.to_owned(), value);
        }
    }
    Ok(Ok(()))
}

impl Chain<'_> {
    /// Attributes with a priority below zero run early. Higher priorities come first.
    pub(super) fn computed_attributes(&self, position: &mut Position, early: bool) -> Result<()> {
        let mut attributes = self.directory.device_attributes(position.device_id);
        attributes.retain(|attribute| (attribute.priority < 0) == early);
        attributes.sort_by_key(|attribute| (std::cmp::Reverse(attribute.priority), attribute.id));
        for attribute in attributes {
            let Some(name) = &attribute.attribute else { continue };
            match self.computed.compute(&attribute, position, self.directory)? {
                Ok(Object::Null) => {
                    position.remove_attribute(name);
                }
                Ok(result) => {
                    if let Err(error) = store(position, name, attribute.kind.as_deref(), &result)? {
                        warn!(attribute = attribute.id, "Attribute cast error: {error}");
                    }
                }
                Err(error) => warn!(attribute = attribute.id, "Attribute computation error: {error}"),
            }
        }
        Ok(())
    }

    /// A geofence with an unreadable area fails the whole step, as in Traccar.
    pub(super) fn geofences(&self, position: &mut Position) -> Result<()> {
        let mut ids = Vec::new();
        for geofence in self.directory.device_geofences(position.device_id) {
            if geofence.contains_position(position)? {
                ids.push(geofence.id);
            }
        }
        if !ids.is_empty() {
            ids.sort_unstable();
            position.geofence_ids = Some(ids);
        }
        Ok(())
    }

    pub(super) async fn geocoder(&self, position: &mut Position, last: Option<&Position>) {
        let reuse = self.rules.geocoder_reuse_distance;
        if reuse != 0
            && let Some(address) = last.and_then(|last| last.address.as_ref())
            && position.get_f64(Position::KEY_DISTANCE) <= reuse as f64
        {
            position.address = Some(address.clone());
            return;
        }
        match self.lookups.address(position.latitude, position.longitude).await {
            Ok(address) => position.address = Some(address),
            Err(error) => warn!("Geocoding failed: {error:#}"),
        }
    }

    pub(super) async fn speed_limit(&self, position: &mut Position) {
        match self.lookups.speed_limit(position.latitude, position.longitude).await {
            Ok(limit) => position.set(Position::KEY_SPEED_LIMIT, limit),
            Err(error) => warn!("Speed limit provider failed: {error:#}"),
        }
    }

    pub(super) fn motion(&self, position: &mut Position) -> Result<()> {
        if !position.has_attribute(Position::KEY_MOTION) {
            let settings = Settings::of(self.directory, position.device_id)?;
            let threshold = settings.double(&keys::EVENT_MOTION_SPEED_THRESHOLD)?;
            position.set(Position::KEY_MOTION, position.speed > threshold);
        }
        Ok(())
    }

    /// Marks a trip as business or private by the device's calendar.
    pub(super) fn business(&self, position: &mut Position) -> Result<()> {
        if !position.has_attribute(Position::KEY_BUSINESS) {
            let device = self.directory.device(position.device_id).context("device is not in the cache")?;
            if device.calendar_id > 0 {
                let calendar = self.directory.calendar(device.calendar_id).context("calendar is not in the cache")?;
                let business = calendar.check_moment(position.fix_time.context("no fix time")?)?;
                position.set(Position::KEY_BUSINESS, business);
            }
        }
        Ok(())
    }

    pub(super) fn driver(&self, position: &mut Position) {
        if self.rules.use_linked_driver && !position.has_attribute(Position::KEY_DRIVER_UNIQUE_ID) {
            let drivers = self.directory.device_drivers(position.device_id);
            if let Some(driver) = drivers.iter().min_by_key(|driver| driver.id) {
                position.set(Position::KEY_DRIVER_UNIQUE_ID, &driver.unique_id);
            }
        }
    }

    pub(super) fn copy_attributes(&self, position: &mut Position, last: Option<&Position>) -> Result<()> {
        let names = Settings::of(self.directory, position.device_id)?.string(&keys::PROCESSING_COPY_ATTRIBUTES)?;
        let (Some(last), Some(names)) = (last, names) else { return Ok(()) };
        for name in java::split(&names.replace(' ', ","), ",") {
            if let Some(value) = last.attributes.get(name)
                && !position.has_attribute(name)
            {
                position.attributes.0.insert(name.to_owned(), value.clone());
            }
        }
        Ok(())
    }
}
