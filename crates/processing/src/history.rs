// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! The recent positions of one device, as Java's `CacheManager` keeps them.

use std::collections::VecDeque;
use std::sync::Arc;

use anyhow::Result;
use fleet_core::keys;
use fleet_core::model::Position;

use crate::directory::Directory;
use crate::model::CompactPosition;
use crate::settings::Settings;

/// Latest position plus the track that trip detection looks back on.
///
/// Fill it after a start with `append`, oldest first. With `track_duration` returning `Some(ms)`, load the positions
/// whose fix time is within that many milliseconds before the latest one, and the one before them. Otherwise load
/// only the latest.
#[derive(Clone, Debug, Default)]
pub struct PositionHistory {
    latest: Option<Arc<Position>>,
    track: VecDeque<CompactPosition>,
}

/// How far back the track must reach, in milliseconds. `None` when `report.trip.newLogic` is off.
pub fn track_duration(directory: &dyn Directory, device_id: i64) -> Result<Option<i64>> {
    if !directory.config().get_bool(&keys::REPORT_TRIP_NEW_LOGIC) {
        return Ok(None);
    }
    let seconds = Settings::of(directory, device_id)?.whole(&keys::REPORT_TRIP_MIN_DURATION)?;
    Ok(seconds.map(|seconds| seconds.wrapping_mul(1000)))
}

impl PositionHistory {
    pub fn latest(&self) -> Option<&Arc<Position>> {
        self.latest.as_ref()
    }

    /// Oldest first.
    pub fn track(&self) -> Vec<CompactPosition> {
        self.track.iter().copied().collect()
    }

    /// Adds a position unless it is older than the latest. One with the same fix time replaces it.
    pub fn append(&mut self, position: Arc<Position>) -> bool {
        if let Some(previous) = &self.latest {
            if position.fix_time < previous.fix_time {
                return false;
            }
            if position.fix_time == previous.fix_time {
                if position.server_time < previous.server_time {
                    return false;
                }
                self.track.pop_back();
            }
        }
        self.track.push_back(CompactPosition::from(&*position));
        self.latest = Some(position);
        true
    }

    /// Java `updatePosition`: adds a position and drops what `track_duration` no longer needs.
    pub fn update(&mut self, position: Arc<Position>, duration: Option<i64>) {
        if !self.append(position) {
            return;
        }
        let Some(duration) = duration else {
            while self.track.len() > 1 {
                self.track.pop_front();
            }
            return;
        };
        let last = self.track.back().map_or(0, |position| position.fix_time.millis());
        let old = self.track.iter().skip(1).take_while(|position| last - position.fix_time.millis() >= duration);
        let count = old.count();
        self.track.drain(..count);
    }
}
