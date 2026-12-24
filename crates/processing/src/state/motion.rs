// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Trip detection by movement flag and minimum durations (`report.trip.newLogic` off).

use anyhow::Result;
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::Position;

use crate::model::{Device, Event};
use crate::settings::Settings;

/// Durations in milliseconds, distances in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TripsConfig {
    pub minimal_trip_distance: f64,
    pub minimal_trip_duration: i64,
    pub minimal_parking_duration: i64,
    pub minimal_no_data_duration: i64,
    pub use_ignition: bool,
    pub ignore_odometer: bool,
}

impl TripsConfig {
    pub fn from_settings(settings: &Settings) -> Result<Self> {
        let millis = |key| Ok::<_, anyhow::Error>(settings.whole(key)?.unwrap_or_default().wrapping_mul(1000));
        Ok(Self {
            minimal_trip_distance: settings.whole(&keys::REPORT_TRIP_MINIMAL_TRIP_DISTANCE)?.unwrap_or_default() as f64,
            minimal_trip_duration: millis(&keys::REPORT_TRIP_MINIMAL_TRIP_DURATION)?,
            minimal_parking_duration: millis(&keys::REPORT_TRIP_MINIMAL_PARKING_DURATION)?,
            minimal_no_data_duration: millis(&keys::REPORT_TRIP_MINIMAL_NO_DATA_DURATION)?,
            use_ignition: settings.bool(&keys::REPORT_TRIP_USE_IGNITION)?,
            ignore_odometer: settings.bool(&keys::REPORT_IGNORE_ODOMETER)?,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MotionState {
    pub changed: bool,
    pub streak: bool,
    pub state: bool,
    pub position_id: i64,
    pub time: Option<Date>,
    pub distance: f64,
    pub event: Option<Event>,
}

impl MotionState {
    pub fn from_device(device: &Device) -> Self {
        Self {
            changed: false,
            streak: device.motion_streak,
            state: device.motion_state,
            position_id: device.motion_position_id,
            time: device.motion_time,
            distance: device.motion_distance,
            event: None,
        }
    }

    fn mark(&mut self, position_id: i64, time: Option<Date>, distance: f64) {
        self.position_id = position_id;
        self.time = time;
        self.distance = distance;
        self.changed = true;
    }

    /// Java `MotionProcessor.updateState`. Sets `event` when a trip starts or ends.
    pub fn update(&mut self, last: Option<&Position>, position: &Position, moving: bool, config: &TripsConfig) {
        self.event = None;
        let now = millis(position.fix_time);
        if let Some(last) = last
            && now - millis(last.fix_time) >= config.minimal_no_data_duration
            && self.streak
        {
            self.streak = false;
            self.state = false;
            self.mark(0, None, 0.0);
            self.event = Some(Event::at(Event::TYPE_DEVICE_STOPPED, last));
            return;
        }
        let total_distance = position.get_f64(Position::KEY_TOTAL_DISTANCE);
        if self.state != moving {
            self.state = moving;
            if self.streak == moving {
                self.mark(0, None, 0.0);
            } else {
                self.mark(position.id, position.fix_time, total_distance);
            }
            return;
        }
        let Some(start) = self.time else { return };
        let duration = now - start.millis();
        let confirmed = if moving {
            duration >= config.minimal_trip_duration || total_distance - self.distance >= config.minimal_trip_distance
        } else {
            let ignition_off = config.use_ignition
                && position.has_attribute(Position::KEY_IGNITION)
                && !position.get_bool(Position::KEY_IGNITION);
            duration >= config.minimal_parking_duration || ignition_off
        };
        if confirmed {
            let kind = if moving { Event::TYPE_DEVICE_MOVING } else { Event::TYPE_DEVICE_STOPPED };
            let mut event = Event::now(kind, position.device_id);
            event.position_id = self.position_id;
            event.event_time = self.time;
            self.streak = moving;
            self.mark(0, None, 0.0);
            self.event = Some(event);
        }
    }
}

fn millis(time: Option<Date>) -> i64 {
    time.map_or(0, Date::millis)
}
