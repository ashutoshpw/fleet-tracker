// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Rules that drop invalid or excessive positions.

use anyhow::{Context as _, Result};
use fleet_core::date::Date;
use fleet_core::java;
use fleet_core::keys;
use fleet_core::model::{Position, Value};
use fleet_core::util::units;
use tracing::info;

use super::Chain;
use crate::settings::Settings;

fn millis(time: Option<Date>) -> Result<i64> {
    time.map(Date::millis).context("position has no time")
}

/// Java `Objects.equals` for boxed values: doubles compare by their bits.
fn same_value(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (Some(Value::Double(a)), Some(Value::Double(b))) => a.is_nan() && b.is_nan() || a.to_bits() == b.to_bits(),
        _ => left == right,
    }
}

/// A limit that is set and above zero.
fn limit(settings: &Settings, key: &fleet_core::config::Key) -> Result<Option<i64>> {
    Ok(settings.whole(key)?.filter(|limit| *limit > 0))
}

impl Chain<'_> {
    /// Java `FilterHandler`. Whether the position must be dropped.
    pub(super) fn filter(&self, position: &Position, last: Option<&Position>) -> Result<bool> {
        let settings = Settings::of(self.directory, position.device_id)?;
        let mut reasons = Vec::new();
        let mut add = |reason, matches| {
            if matches {
                reasons.push(reason);
            }
        };
        let now = Date::now().millis();

        // Filter out invalid data.
        let out_of_range = position.latitude > 90.0
            || position.longitude > 180.0
            || position.latitude < -90.0
            || position.longitude < -180.0;
        add("Invalid", settings.bool(&keys::FILTER_INVALID)? && (!position.valid || out_of_range));
        add("Zero", settings.bool(&keys::FILTER_ZERO)? && position.latitude == 0.0 && position.longitude == 0.0);
        add("Outdated", settings.bool(&keys::FILTER_OUTDATED)? && position.outdated);
        if let Some(seconds) = limit(&settings, &keys::FILTER_FUTURE)? {
            let limit = now.wrapping_add(seconds.wrapping_mul(1000));
            add("Future", millis(position.fix_time)? > limit || millis(position.device_time)? > limit);
        }
        if let Some(seconds) = limit(&settings, &keys::FILTER_PAST)? {
            let limit = now.wrapping_sub(seconds.wrapping_mul(1000));
            add("Past", millis(position.fix_time)? < limit || millis(position.device_time)? < limit);
        }
        if let Some(accuracy) = limit(&settings, &keys::FILTER_ACCURACY)? {
            add("Accuracy", position.accuracy > accuracy as f64);
        }
        let approximate = settings.bool(&keys::FILTER_APPROXIMATE)?;
        add("Approximate", approximate && position.get_bool(Position::KEY_APPROXIMATE));

        // Filter out excessive data.
        let keep = || {
            Ok::<_, anyhow::Error>(
                skip_limit(&settings, position, last)? || skip_attributes(&settings, position, last)?,
            )
        };
        add("Duplicate", settings.bool(&keys::FILTER_DUPLICATE)? && is_duplicate(position, last) && !keep()?);
        add("Static", settings.bool(&keys::FILTER_STATIC)? && position.speed == 0.0 && !keep()?);
        let distance = position.get_f64(Position::KEY_DISTANCE);
        if let (Some(minimum), Some(_)) = (limit(&settings, &keys::FILTER_DISTANCE)?, last) {
            add("Distance", distance < minimum as f64 && !keep()?);
        }
        if let (Some(maximum), Some(last)) = (limit(&settings, &keys::FILTER_MAX_SPEED)?, last) {
            let time = (millis(position.fix_time)? - millis(last.fix_time)?) as f64;
            add("MaxSpeed", time > 0.0 && units::knots_from_mps(distance / (time / 1000.0)) > maximum as f64);
        }
        if let (Some(seconds), Some(last)) = (limit(&settings, &keys::FILTER_MIN_PERIOD)?, last) {
            let time = millis(position.fix_time)? - millis(last.fix_time)?;
            add("MinPeriod", time > 0 && time < seconds * 1000);
        }
        add("DailyLimit", self.over_daily_limit(&settings, position, last)?);
        let device = self.directory.device(position.device_id).context("device is not in the cache")?;
        if device.calendar_id > 0 && settings.bool(&keys::FILTER_CALENDAR)? {
            let calendar = self.directory.calendar(device.calendar_id).context("calendar is not in the cache")?;
            add("Calendar", !calendar.check_moment(position.fix_time.context("position has no time")?)?);
        }

        if !reasons.is_empty() {
            info!("Position filtered by {} filters from device: {}", reasons.join(" "), device.unique_id);
        }
        Ok(!reasons.is_empty())
    }

    fn over_daily_limit(&self, settings: &Settings, position: &Position, last: Option<&Position>) -> Result<bool> {
        let global = self.rules.global_daily_limit as i64;
        let device_full = limit(settings, &keys::FILTER_DAILY_LIMIT)?
            .is_some_and(|limit| self.directory.stored_today(Some(position.device_id)) >= limit);
        if !device_full && !(global > 0 && self.directory.stored_today(None) >= global) {
            return Ok(false);
        }
        let interval = millis(position.fix_time)? - last.map_or(Ok(0), |last| millis(last.fix_time))?;
        let allowed = settings.whole(&keys::FILTER_DAILY_LIMIT_INTERVAL)?;
        Ok(allowed.is_none_or(|seconds| interval < seconds * 1000))
    }
}

/// Same fix time as the last position and no attribute that the last one lacks.
fn is_duplicate(position: &Position, last: Option<&Position>) -> bool {
    last.is_some_and(|last| {
        position.fix_time == last.fix_time && position.attributes.0.keys().all(|key| last.has_attribute(key))
    })
}

/// After this many seconds, one position passes the filters for excessive data.
fn skip_limit(settings: &Settings, position: &Position, last: Option<&Position>) -> Result<bool> {
    let (Some(seconds), Some(last)) = (limit(settings, &keys::FILTER_SKIP_LIMIT)?, last) else { return Ok(false) };
    Ok(millis(position.server_time)? - millis(last.server_time)? > seconds.wrapping_mul(1000))
}

/// A change in one of these attributes lets a position pass the filters for excessive data.
fn skip_attributes(settings: &Settings, position: &Position, last: Option<&Position>) -> Result<bool> {
    let list = settings.string(&keys::FILTER_SKIP_ATTRIBUTES)?.unwrap_or_default();
    Ok(java::split(&list.replace(' ', ","), ",").into_iter().any(|name| {
        let value = position.attributes.get(name);
        value.is_some() && !same_value(value, last.and_then(|last| last.attributes.get(name)))
    }))
}
