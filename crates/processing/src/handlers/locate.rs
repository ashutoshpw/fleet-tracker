// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Handlers that settle when and where a position is.

use anyhow::{Context as _, Result};
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::Position;
use fleet_core::util::geo;
use tracing::warn;

use super::Chain;
use crate::directory::Location;
use crate::settings::Settings;

/// 1980-01-06, in milliseconds. The fix time of a device that has never had a fix.
pub const GPS_EPOCH: i64 = 315_964_800_000;

const DAY: i64 = 86_400_000;
const ROLLOVER_CYCLE: i64 = 1024 * 7 * DAY;
const ROLLOVER_THRESHOLD: i64 = ROLLOVER_CYCLE - 90 * DAY;

/// A report without a location takes the last known one.
pub(super) fn outdated(position: &mut Position, last: Option<&Position>) -> Result<()> {
    if !position.outdated {
        return Ok(());
    }
    if let Some(last) = last {
        position.fix_time = last.fix_time;
        position.valid = last.valid;
        position.latitude = last.latitude;
        position.longitude = last.longitude;
        position.altitude = last.altitude;
        position.speed = last.speed;
        position.course = last.course;
        position.accuracy = last.accuracy;
    } else {
        position.fix_time = Some(Date::new(GPS_EPOCH));
    }
    position.device_time = position.device_time.or(position.server_time);
    Ok(())
}

/// GPS receivers with a week counter of 10 bits report times 1024 weeks in the past.
pub fn adjust_rollover(now: Date, time: Date) -> Date {
    let mut millis = time.millis();
    while millis > GPS_EPOCH && now.millis() - millis > ROLLOVER_THRESHOLD {
        millis += ROLLOVER_CYCLE;
    }
    Date::new(millis)
}

impl Chain<'_> {
    pub(super) fn time(&self, position: &mut Position) -> Result<()> {
        let now = Date::now();
        position.device_time = Some(adjust_rollover(now, position.device_time.context("no device time")?));
        position.fix_time = Some(adjust_rollover(now, position.fix_time.context("no fix time")?));

        let settings = Settings::of(self.directory, position.device_id)?;
        let Some(source) = settings.string(&keys::TIME_OVERRIDE)? else { return Ok(()) };
        if let Some(protocols) = &self.rules.time_protocols
            && !position.protocol.as_ref().is_some_and(|protocol| protocols.contains(protocol))
        {
            return Ok(());
        }
        if source == "serverTime" {
            position.device_time = position.server_time;
        }
        position.fix_time = position.device_time;
        Ok(())
    }

    pub(super) async fn geolocation(&self, position: &mut Position, last: Option<&Position>) {
        if !position.outdated && !(self.rules.geolocation_invalid && !position.valid) {
            return;
        }
        let Some(network) = &position.network else { return };
        if self.rules.geolocation_require_wifi && network.wifi_access_points.is_none() {
            return;
        }
        let known = last.filter(|last| self.rules.geolocation_reuse && last.network.as_ref() == Some(network));
        let location = match known {
            Some(last) => Location { latitude: last.latitude, longitude: last.longitude, accuracy: last.accuracy },
            None => match self.lookups.locate(network).await {
                Ok(location) => location,
                Err(error) => {
                    warn!("Geolocation network error: {error:#}");
                    return;
                }
            },
        };
        position.set(Position::KEY_APPROXIMATE, true);
        position.valid = true;
        position.fix_time = position.device_time;
        if let Err(error) = set_point(position, location.latitude, location.longitude) {
            warn!("Geolocation answer is not usable: {error:#}");
            return;
        }
        position.accuracy = location.accuracy;
        position.altitude = 0.0;
        position.speed = 0.0;
        position.course = 0.0;
    }

    pub(super) fn hemisphere(&self, position: &mut Position) -> Result<()> {
        if self.rules.latitude_factor != 0.0 {
            position.set_latitude(position.latitude.abs() * self.rules.latitude_factor)?;
        }
        if self.rules.longitude_factor != 0.0 {
            position.set_longitude(position.longitude.abs() * self.rules.longitude_factor)?;
        }
        Ok(())
    }

    pub(super) async fn match_point(&self, position: &mut Position) -> Result<()> {
        let (latitude, longitude) = self.lookups.match_point(position.latitude, position.longitude).await?;
        set_point(position, latitude, longitude)
    }

    pub(super) fn distance(&self, position: &mut Position, last: Option<&Position>) {
        let reported = position.has_attribute(Position::KEY_DISTANCE);
        let mut distance = position.get_f64(Position::KEY_DISTANCE);
        let mut total = 0.0;
        if let Some(last) = last {
            total = last.get_f64(Position::KEY_TOTAL_DISTANCE);
            if !reported {
                distance = geo::distance(position.latitude, position.longitude, last.latitude, last.longitude);
            }
            if self.rules.coordinates_filter && last.latitude != 0.0 && last.longitude != 0.0 {
                let (min, max) = (self.rules.coordinates_min_error, self.rules.coordinates_max_error);
                let too_near = min != 0 && distance <= min as f64;
                let too_far = max != 0 && distance >= max as f64;
                if self.rules.coordinates_filter_invalid && !position.valid || too_near || too_far {
                    position.valid = last.valid;
                    position.latitude = last.latitude;
                    position.longitude = last.longitude;
                    distance = 0.0;
                }
            }
        }
        position.set(Position::KEY_DISTANCE, distance);
        position.set(Position::KEY_TOTAL_DISTANCE, total + distance);
    }
}

fn set_point(position: &mut Position, latitude: f64, longitude: f64) -> Result<()> {
    position.set_latitude(latitude)?;
    position.set_longitude(longitude)
}
