// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Overspeed detection.

use fleet_core::date::Date;
use fleet_core::model::Position;

use crate::model::{Device, Event};

/// Speeds in knots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedRule {
    pub limit: f64,
    pub multiplier: f64,
    /// Milliseconds.
    pub minimal_duration: i64,
    /// The geofence that sets the limit, or 0.
    pub geofence_id: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverspeedState {
    pub changed: bool,
    pub state: bool,
    pub time: Option<Date>,
    pub geofence_id: i64,
    pub event: Option<Event>,
}

impl OverspeedState {
    pub const ATTRIBUTE_SPEED: &str = "speed";

    pub fn from_device(device: &Device) -> Self {
        Self {
            changed: false,
            state: device.overspeed_state,
            time: device.overspeed_time,
            geofence_id: device.overspeed_geofence_id,
            event: None,
        }
    }

    fn mark(&mut self, state: bool, time: Option<Date>, geofence_id: i64) {
        self.state = state;
        self.time = time;
        self.geofence_id = geofence_id;
        self.changed = true;
    }

    /// Java `OverspeedProcessor.updateState`. Sets `event` once per overspeed.
    pub fn update(&mut self, position: &Position, rule: &SpeedRule) {
        self.event = None;
        if rule.limit == 0.0 {
            if self.state {
                self.mark(false, None, 0);
            }
            return;
        }
        let speeding = position.speed > rule.limit * rule.multiplier;
        if self.state && !speeding {
            self.mark(false, None, 0);
        } else if speeding {
            if !self.state {
                self.mark(true, position.fix_time, rule.geofence_id);
            }
            self.check_event(position, rule);
        }
    }

    fn check_event(&mut self, position: &Position, rule: &SpeedRule) {
        let (Some(start), Some(now)) = (self.time, position.fix_time) else { return };
        if now.millis() - start.millis() < rule.minimal_duration {
            return;
        }
        let mut event = Event::at(Event::TYPE_DEVICE_OVERSPEED, position);
        event.set(Self::ATTRIBUTE_SPEED, position.speed);
        event.set(Position::KEY_SPEED_LIMIT, rule.limit);
        event.geofence_id = self.geofence_id;
        self.mark(true, None, 0);
        self.event = Some(event);
    }
}
