// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Trip detection by distance from recent positions (`report.trip.newLogic`, on by default).

use fleet_core::date::Date;
use fleet_core::model::Position;
use fleet_core::util::geo;

use crate::model::{CompactPosition, Event};

const MIN_LEG_DURATION: i64 = 1000;

/// Metres and milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackConfig {
    pub min_distance: f64,
    pub min_duration: i64,
    pub stop_gap: i64,
    pub use_ignition: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackState {
    pub changed: bool,
    pub streak: bool,
    /// Where and when the current trip or stop began.
    pub event_time: Date,
    pub event_latitude: f64,
    pub event_longitude: f64,
    pub events: Vec<Event>,
}

impl TrackState {
    pub fn new(streak: bool, time: Date, latitude: f64, longitude: f64) -> Self {
        Self {
            changed: false,
            streak,
            event_time: time,
            event_latitude: latitude,
            event_longitude: longitude,
            events: Vec::new(),
        }
    }

    pub fn starting_at(streak: bool, position: &CompactPosition) -> Self {
        let state = Self::new(streak, position.fix_time, position.latitude, position.longitude);
        Self { changed: true, ..state }
    }

    fn add_event(&mut self, kind: &str, position: &CompactPosition) {
        let mut event = Event::now(kind, position.device_id);
        event.position_id = position.id;
        event.event_time = Some(position.fix_time);
        self.events.push(event);
        self.event_time = position.fix_time;
        self.event_latitude = position.latitude;
        self.event_longitude = position.longitude;
        self.changed = true;
    }

    /// Java `NewMotionProcessor.updateState`. `track` holds the earlier positions, oldest first.
    pub fn update(&mut self, position: &Position, track: &[CompactPosition], config: &TrackConfig) {
        let current = CompactPosition::from(position);
        self.events.clear();

        if config.use_ignition && position.has_attribute(Position::KEY_IGNITION) {
            let ignition = position.get_bool(Position::KEY_IGNITION);
            if self.streak != ignition {
                self.streak = ignition;
                self.add_event(start_or_stop(ignition), &current);
            }
            return;
        }

        let (Some(oldest), Some(last)) = (track.first(), track.last()) else { return };
        let min_average_speed = config.min_distance / config.min_duration as f64;

        let gap = current.fix_time.millis() - last.fix_time.millis();
        let gap_distance = position.get_f64(Position::KEY_DISTANCE);
        if gap > config.stop_gap
            && gap > 0
            && gap_distance >= config.min_distance
            && gap_distance / gap as f64 > min_average_speed
        {
            if self.streak {
                self.add_event(Event::TYPE_DEVICE_STOPPED, last);
            }
            self.add_event(Event::TYPE_DEVICE_MOVING, last);
            self.add_event(Event::TYPE_DEVICE_STOPPED, &current);
            self.streak = false;
            return;
        }

        if self.streak {
            let away = track.iter().any(|candidate| distance(candidate, &current) >= config.min_distance);
            if away || current.fix_time.millis() - oldest.fix_time.millis() < config.min_duration {
                return;
            }
        } else {
            let from_start =
                geo::distance(self.event_latitude, self.event_longitude, current.latitude, current.longitude);
            if from_start < config.min_distance {
                return;
            }
        }

        // Walk back to the position where the trip or stop really began.
        let moving = !self.streak;
        let (mut begin, mut next) = (current, current);
        for (i, candidate) in track.iter().enumerate().rev() {
            if candidate.fix_time <= self.event_time {
                break;
            }
            let duration = next.fix_time.millis() - candidate.fix_time.millis();
            if duration < MIN_LEG_DURATION {
                continue;
            }
            let leg_moving = distance(candidate, &next) / duration as f64 > min_average_speed;
            let first_start_leg = moving && i == track.len() - 1;
            if !first_start_leg && leg_moving != moving {
                break;
            }
            (begin, next) = (*candidate, *candidate);
        }
        self.streak = moving;
        self.add_event(start_or_stop(moving), &begin);
    }
}

fn start_or_stop(moving: bool) -> &'static str {
    if moving { Event::TYPE_DEVICE_MOVING } else { Event::TYPE_DEVICE_STOPPED }
}

fn distance(from: &CompactPosition, to: &CompactPosition) -> f64 {
    geo::distance(from.latitude, from.longitude, to.latitude, to.longitude)
}
