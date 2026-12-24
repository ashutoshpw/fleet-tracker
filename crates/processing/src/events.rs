// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Event handlers in the order of Java's `ProcessingHandler`.
//!
//! A handler that fails loses the events it had not reported yet; the others still run, as in Traccar.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::java;
use fleet_core::keys;
use fleet_core::model::{Position, Value};
use fleet_core::util::{geo, units};
use tracing::warn;

use crate::directory::Directory;
use crate::java_order;
use crate::model::{CompactPosition, Device, Event, Geofence};
use crate::processor::{Analysis, DeviceChanges, MotionColumns};
use crate::settings::Settings;
use crate::state::motion::{MotionState, TripsConfig};
use crate::state::overspeed::{OverspeedState, SpeedRule};
use crate::state::track::{TrackConfig, TrackState};

/// Event settings that come only from the configuration.
pub(crate) struct EventRules {
    overspeed_minimal_duration: i64,
    overspeed_prefer_lowest: bool,
    overspeed_multiplier: f64,
    acceleration_threshold: f64,
    braking_threshold: f64,
    segment_crossing: bool,
    ignore_duplicate_alarms: bool,
    new_trip_logic: bool,
}

impl EventRules {
    pub fn new(config: &Config) -> Self {
        Self {
            overspeed_minimal_duration: config.get_i64(&keys::EVENT_OVERSPEED_MINIMAL_DURATION).wrapping_mul(1000),
            overspeed_prefer_lowest: config.get_bool(&keys::EVENT_OVERSPEED_PREFER_LOWEST),
            overspeed_multiplier: config.get_f64(&keys::EVENT_OVERSPEED_THRESHOLD_MULTIPLIER),
            acceleration_threshold: config.get_f64(&keys::EVENT_BEHAVIOR_ACCELERATION_THRESHOLD),
            braking_threshold: config.get_f64(&keys::EVENT_BEHAVIOR_BRAKING_THRESHOLD),
            segment_crossing: config.get_bool(&keys::EVENT_GEOFENCE_SEGMENT_CROSSING),
            ignore_duplicate_alarms: config.get_bool(&keys::EVENT_IGNORE_DUPLICATE_ALERTS),
            new_trip_logic: config.get_bool(&keys::REPORT_TRIP_NEW_LOGIC),
        }
    }
}

pub(crate) fn analyze(directory: &dyn Directory, rules: &EventRules, position: &Position) -> Analysis {
    let last = directory.last_position(position.device_id);
    let last = last.as_deref();
    let latest = last.is_none_or(|last| position.fix_time >= last.fix_time);
    let mut detector =
        Detector { directory, rules, position, last, events: Vec::new(), changes: DeviceChanges::default() };

    detector.run("Media", Detector::media);
    detector.run("CommandResult", Detector::command_result);
    // The rest compares with the last position, so it skips positions that arrive late.
    if latest {
        detector.run("Overspeed", Detector::overspeed);
        detector.run("Behavior", Detector::behavior);
        detector.run("Fuel", Detector::fuel);
        detector.run("Motion", Detector::motion);
        detector.run("Geofence", Detector::geofences);
        detector.run("Proximity", Detector::proximity);
        detector.run("Alarm", Detector::alarms);
        detector.run("Ignition", Detector::ignition);
        detector.run("Maintenance", Detector::maintenance);
        detector.run("Driver", Detector::driver);
        detector.changes.position_id = Some(position.id);
    }
    Analysis { latest, changes: detector.changes, events: detector.events }
}

struct Detector<'a> {
    directory: &'a dyn Directory,
    rules: &'a EventRules,
    position: &'a Position,
    last: Option<&'a Position>,
    events: Vec<Event>,
    changes: DeviceChanges,
}

fn millis(time: Option<Date>) -> Result<i64> {
    time.map(Date::millis).context("position has no time")
}

impl Detector<'_> {
    fn run(&mut self, handler: &str, detect: fn(&mut Self) -> Result<()>) {
        if let Err(error) = detect(self) {
            warn!(handler, "Event handler failed: {error:#}");
        }
    }

    fn event(&self, kind: &str) -> Event {
        Event::at(kind, self.position)
    }

    /// Reports an event that has no more to say than its type.
    fn report(&mut self, kind: &str) {
        self.events.push(self.event(kind));
    }

    fn device(&self) -> Option<Arc<Device>> {
        self.directory.device(self.position.device_id)
    }

    fn settings(&self) -> Result<Settings<'_>> {
        Settings::of(self.directory, self.position.device_id)
    }

    fn media(&mut self) -> Result<()> {
        for kind in [Position::KEY_IMAGE, Position::KEY_VIDEO, Position::KEY_AUDIO] {
            if let Some(file) = self.position.get_string(kind) {
                let mut event = self.event(Event::TYPE_MEDIA);
                event.set("media", kind);
                event.set("file", file);
                self.events.push(event);
            }
        }
        Ok(())
    }

    fn command_result(&mut self) -> Result<()> {
        match self.position.attributes.get(Position::KEY_RESULT) {
            None => {}
            Some(Value::String(result)) => {
                let mut event = self.event(Event::TYPE_COMMAND_RESULT);
                event.set(Position::KEY_RESULT, result);
                self.events.push(event);
            }
            Some(other) => bail!("command result is not text: {other}"),
        }
        Ok(())
    }

    fn overspeed(&mut self) -> Result<()> {
        let Some(device) = self.device() else { return Ok(()) };
        let mut limit = self.settings()?.double(&keys::EVENT_OVERSPEED_LIMIT)?;
        let reported = self.position.get_f64(Position::KEY_SPEED_LIMIT);
        if reported > 0.0 {
            limit = reported;
        }

        let (mut geofence_limit, mut geofence_id) = (0.0, 0);
        for id in self.position.geofence_ids.iter().flatten() {
            let Some(geofence) = self.directory.geofence(*id) else { continue };
            let current = geofence.get_f64(&keys::EVENT_OVERSPEED_LIMIT.name);
            let better = match self.rules.overspeed_prefer_lowest {
                true => current < geofence_limit,
                false => current > geofence_limit,
            };
            if current > 0.0 && (geofence_limit == 0.0 || better) {
                (geofence_limit, geofence_id) = (current, *id);
            }
        }
        if geofence_limit > 0.0 {
            limit = geofence_limit;
        }

        let mut state = OverspeedState::from_device(&device);
        let rule = SpeedRule {
            limit,
            multiplier: self.rules.overspeed_multiplier,
            minimal_duration: self.rules.overspeed_minimal_duration,
            geofence_id,
        };
        state.update(self.position, &rule);
        self.events.extend(state.event.take());
        if state.changed {
            self.changes.overspeed = Some(state.into());
        }
        Ok(())
    }

    fn behavior(&mut self) -> Result<()> {
        let Some(last) = self.last else { return Ok(()) };
        let time = millis(self.position.fix_time)? - millis(last.fix_time)?;
        if time == 0 {
            return Ok(());
        }
        let acceleration = units::mps_from_knots(self.position.speed - last.speed) * 1000.0 / time as f64;
        let (speed_up, brake) = (self.rules.acceleration_threshold, self.rules.braking_threshold);
        let alarm = if speed_up != 0.0 && acceleration >= speed_up {
            Position::ALARM_ACCELERATION
        } else if brake != 0.0 && acceleration <= -brake {
            Position::ALARM_BRAKING
        } else {
            return Ok(());
        };
        let mut event = self.event(Event::TYPE_ALARM);
        event.set(Position::KEY_ALARM, alarm);
        self.events.push(event);
        Ok(())
    }

    fn fuel(&mut self) -> Result<()> {
        let Some(last) = self.last.filter(|last| last.has_attribute(Position::KEY_FUEL)) else { return Ok(()) };
        if self.device().is_none() || !self.position.has_attribute(Position::KEY_FUEL) {
            return Ok(());
        }
        let (before, after) = (last.get_f64(Position::KEY_FUEL), self.position.get_f64(Position::KEY_FUEL));
        let change = after - before;
        let (key, kind) = if change > 0.0 {
            (&keys::EVENT_FUEL_INCREASE_THRESHOLD, Event::TYPE_DEVICE_FUEL_INCREASE)
        } else if change < 0.0 {
            (&keys::EVENT_FUEL_DROP_THRESHOLD, Event::TYPE_DEVICE_FUEL_DROP)
        } else {
            return Ok(());
        };
        let threshold = self.settings()?.double(key)?;
        if threshold > 0.0 && change.abs() >= threshold {
            let mut event = self.event(kind);
            event.set("before", before);
            event.set("after", after);
            self.events.push(event);
        }
        Ok(())
    }

    fn motion(&mut self) -> Result<()> {
        let Some(device) = self.device() else { return Ok(()) };
        if self.rules.new_trip_logic { self.track_motion(&device) } else { self.flag_motion(&device) }
    }

    fn track_motion(&mut self, device: &Device) -> Result<()> {
        let settings = self.settings()?;
        let config = TrackConfig {
            min_distance: settings.whole(&keys::REPORT_TRIP_MIN_DISTANCE)?.unwrap_or_default() as f64,
            min_duration: settings.whole(&keys::REPORT_TRIP_MIN_DURATION)?.unwrap_or_default().wrapping_mul(1000),
            stop_gap: settings.whole(&keys::REPORT_TRIP_STOP_GAP)?.unwrap_or_default().wrapping_mul(1000),
            use_ignition: settings.bool(&keys::REPORT_TRIP_USE_IGNITION)?,
        };
        let mut attributes = None;
        let mut state = if device.has_attribute("motionTime") {
            // An earlier Traccar kept the state in attributes.
            let mut rest = device.attributes.clone();
            let mut take = |key| {
                let value = rest.remove(key).filter(Value::is_number);
                value.with_context(|| format!("device attribute {key} is not a number"))
            };
            let time = Date::new(take("motionTime")?.as_i64().unwrap_or_default());
            let latitude = take("motionLat")?.as_f64().unwrap_or_default();
            let longitude = take("motionLon")?.as_f64().unwrap_or_default();
            attributes = Some(rest);
            TrackState { changed: true, ..TrackState::new(device.motion_streak, time, latitude, longitude) }
        } else if let Some(time) = device.motion_time {
            TrackState::new(device.motion_streak, time, device.motion_latitude, device.motion_longitude)
        } else {
            TrackState::starting_at(device.motion_streak, &CompactPosition::from(self.position))
        };
        state.update(self.position, &self.directory.recent_positions(device.id), &config);
        if state.changed {
            self.changes.motion = Some(MotionColumns::from_track(&state, attributes));
        }
        self.events.append(&mut state.events);
        Ok(())
    }

    fn flag_motion(&mut self, device: &Device) -> Result<()> {
        let config = TripsConfig::from_settings(&self.settings()?)?;
        let mut state = MotionState::from_device(device);
        state.update(self.last, self.position, self.position.get_bool(Position::KEY_MOTION), &config);
        self.events.extend(state.event.take());
        if state.changed {
            self.changes.motion = Some(state.into());
        }
        Ok(())
    }

    /// Reports a geofence event unless the geofence's calendar excludes the moment.
    fn geofence_event(&mut self, kind: &str, geofence: Option<&Geofence>) -> Result<()> {
        let Some(geofence) = geofence else { return Ok(()) };
        let calendar = Some(geofence.calendar_id).filter(|id| *id != 0).and_then(|id| self.directory.calendar(id));
        let allowed = match calendar {
            Some(calendar) => calendar.check_moment(self.position.fix_time.context("position has no time")?)?,
            None => true,
        };
        if allowed {
            let mut event = self.event(kind);
            event.geofence_id = geofence.id;
            self.events.push(event);
        }
        Ok(())
    }

    fn geofences(&mut self) -> Result<()> {
        let old = self.last.and_then(|last| last.geofence_ids.as_deref()).unwrap_or_default();
        let new = self.position.geofence_ids.as_deref().unwrap_or_default();

        if let Some(last) = self.last.filter(|_| self.rules.segment_crossing) {
            let mut geofences = self.directory.device_geofences(self.position.device_id);
            geofences.sort_by_key(|geofence| geofence.id);
            for geofence in geofences {
                if !old.contains(&geofence.id)
                    && !new.contains(&geofence.id)
                    && geofence.contains_segment(last, self.position)?
                {
                    self.geofence_event(Event::TYPE_GEOFENCE_CROSSED, Some(&geofence))?;
                }
            }
        }
        for id in java_order::grown_long_set(old).into_iter().filter(|id| !new.contains(id)) {
            self.geofence_event(Event::TYPE_GEOFENCE_EXIT, self.directory.geofence(id).as_deref())?;
        }
        for id in java_order::grown_long_set(new).into_iter().filter(|id| !old.contains(id)) {
            self.geofence_event(Event::TYPE_GEOFENCE_ENTER, self.directory.geofence(id).as_deref())?;
        }
        Ok(())
    }

    fn proximity(&mut self) -> Result<()> {
        let mut linked = self.directory.linked_devices(self.position.device_id);
        if linked.is_empty() {
            return Ok(());
        }
        linked.sort_by_key(|device| device.id);
        let settings = self.settings()?;
        let enter = settings.double(&keys::EVENT_PROXIMITY_ENTER_DISTANCE)?;
        let exit = settings.double(&keys::EVENT_PROXIMITY_EXIT_DISTANCE)?;
        let unaccompanied = settings.double(&keys::EVENT_UNACCOMPANIED_DISTANCE)?;
        let Some(last) = self.last else { return Ok(()) };
        let started = !last.get_bool(Position::KEY_MOTION) && self.position.get_bool(Position::KEY_MOTION);
        let check_unaccompanied = unaccompanied > 0.0 && started;
        if enter <= 0.0 && exit <= 0.0 && !check_unaccompanied {
            return Ok(());
        }
        let bound = enter.max(exit).max(unaccompanied);
        let bounds = (geo::latitude_delta(bound), geo::longitude_delta(bound, self.position.latitude));

        let mut accompanied = false;
        for device in linked {
            let Some(other) = self.directory.last_position(device.id) else { continue };
            let new = bounded_distance(self.position, &other, bounds);
            let old = bounded_distance(last, &other, bounds);
            let kind = if enter > 0.0 && old > enter && new <= enter {
                Some(Event::TYPE_PROXIMITY_ENTER)
            } else if exit > 0.0 && old <= exit && new > exit {
                Some(Event::TYPE_PROXIMITY_EXIT)
            } else {
                None
            };
            if let Some(kind) = kind {
                let mut event = self.event(kind);
                event.set("linkedDeviceId", device.id);
                self.events.push(event);
            }
            accompanied |= new <= unaccompanied;
        }
        if check_unaccompanied && !accompanied {
            self.report(Event::TYPE_UNACCOMPANIED_MOTION);
        }
        Ok(())
    }

    fn alarms(&mut self) -> Result<()> {
        let Some(list) = self.position.get_string(Position::KEY_ALARM) else { return Ok(()) };
        let known = self.last.filter(|_| self.rules.ignore_duplicate_alarms);
        let known = known.and_then(|last| last.get_string(Position::KEY_ALARM)).unwrap_or_default();
        let known = java::split(&known, ",");
        for alarm in java_order::string_set(&java::split(&list, ",")) {
            if !known.contains(&alarm) || known == [""] {
                let mut event = self.event(Event::TYPE_ALARM);
                event.set(Position::KEY_ALARM, alarm);
                self.events.push(event);
            }
        }
        Ok(())
    }

    fn ignition(&mut self) -> Result<()> {
        let key = Position::KEY_IGNITION;
        let Some(last) = self.last.filter(|last| last.has_attribute(key)) else { return Ok(()) };
        if self.device().is_some() && self.position.has_attribute(key) {
            match (last.get_bool(key), self.position.get_bool(key)) {
                (false, true) => self.report(Event::TYPE_IGNITION_ON),
                (true, false) => self.report(Event::TYPE_IGNITION_OFF),
                _ => {}
            }
        }
        Ok(())
    }

    fn maintenance(&mut self) -> Result<()> {
        let Some(last) = self.last else { return Ok(()) };
        let mut maintenances = self.directory.device_maintenances(self.position.device_id);
        maintenances.sort_by_key(|maintenance| maintenance.id);
        for maintenance in maintenances {
            let (start, period) = (maintenance.start, maintenance.period);
            if period == 0.0 {
                continue;
            }
            let kind = maintenance.kind.as_deref().context("maintenance has no type")?;
            let (old, new) = (maintained_value(last, kind)?, maintained_value(self.position, kind)?);
            if old == 0.0 || new == 0.0 || new < start {
                continue;
            }
            let count = |value: f64| ((value - start) / period) as i64;
            if old < start || count(old) < count(new) {
                let mut event = self.event(Event::TYPE_MAINTENANCE);
                event.maintenance_id = maintenance.id;
                event.set(kind, new);
                self.events.push(event);
            }
        }
        Ok(())
    }

    fn driver(&mut self) -> Result<()> {
        let key = Position::KEY_DRIVER_UNIQUE_ID;
        let Some(driver) = self.position.get_string(key) else { return Ok(()) };
        if self.last.and_then(|last| last.get_string(key)).as_ref() != Some(&driver) {
            let mut event = self.event(Event::TYPE_DRIVER_CHANGED);
            event.set(key, driver);
            self.events.push(event);
        }
        Ok(())
    }
}

fn maintained_value(position: &Position, kind: &str) -> Result<f64> {
    Ok(match kind {
        "serverTime" => millis(position.server_time)? as f64,
        "deviceTime" => millis(position.device_time)? as f64,
        "fixTime" => millis(position.fix_time)? as f64,
        _ => position.get_f64(kind),
    })
}

/// Infinite when the positions are clearly further apart than the bounds, in degrees.
fn bounded_distance(from: &Position, to: &Position, bounds: (f64, f64)) -> f64 {
    if (from.latitude - to.latitude).abs() > bounds.0 || (from.longitude - to.longitude).abs() > bounds.1 {
        return f64::INFINITY;
    }
    geo::distance(from.latitude, from.longitude, to.latitude, to.longitude)
}
