// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Position handlers in the order of Java's `ProcessingHandler`.
//!
//! A handler that fails leaves the position as far as it got, and the chain goes on, as in Traccar.

mod enrich;
mod filter;
mod locate;

use anyhow::Result;
use fleet_core::config::Config;
use fleet_core::keys;
use fleet_core::model::Position;
use tracing::warn;

use crate::computed::ComputedAttributes;
use crate::directory::{Directory, Lookups};
use crate::processor::Handled;

pub use locate::{GPS_EPOCH, adjust_rollover};

/// Handler settings that come only from the configuration.
pub(crate) struct HandlerRules {
    time_protocols: Option<Vec<String>>,
    latitude_factor: f64,
    longitude_factor: f64,
    geolocation_invalid: bool,
    geolocation_reuse: bool,
    geolocation_require_wifi: bool,
    coordinates_filter: bool,
    coordinates_filter_invalid: bool,
    coordinates_min_error: i32,
    coordinates_max_error: i32,
    filter: bool,
    global_daily_limit: i32,
    geocoder_ignore_positions: bool,
    geocoder_reuse_distance: i32,
    use_linked_driver: bool,
    copy_attributes: bool,
}

impl HandlerRules {
    pub fn new(config: &Config) -> Self {
        let factor = |key, positive: &str, negative: &str| match config.get_string(key) {
            Some(value) if value.eq_ignore_ascii_case(positive) => 1.0,
            Some(value) if value.eq_ignore_ascii_case(negative) => -1.0,
            _ => 0.0,
        };
        let protocols = config.get_string(&keys::TIME_PROTOCOLS);
        Self {
            time_protocols: protocols.map(|list| list.split([',', ' ']).map(str::to_owned).collect()),
            latitude_factor: factor(&keys::LOCATION_LATITUDE_HEMISPHERE, "N", "S"),
            longitude_factor: factor(&keys::LOCATION_LONGITUDE_HEMISPHERE, "E", "W"),
            geolocation_invalid: config.get_bool(&keys::GEOLOCATION_PROCESS_INVALID_POSITIONS),
            geolocation_reuse: config.get_bool(&keys::GEOLOCATION_REUSE),
            geolocation_require_wifi: config.get_bool(&keys::GEOLOCATION_REQUIRE_WIFI),
            coordinates_filter: config.get_bool(&keys::COORDINATES_FILTER),
            coordinates_filter_invalid: config.get_bool(&keys::COORDINATES_FILTER_INVALID),
            coordinates_min_error: config.get_i32(&keys::COORDINATES_MIN_ERROR),
            coordinates_max_error: config.get_i32(&keys::COORDINATES_MAX_ERROR),
            filter: config.get_bool(&keys::FILTER_ENABLE),
            global_daily_limit: config.get_i32(&keys::FILTER_GLOBAL_DAILY_LIMIT),
            geocoder_ignore_positions: config.get_bool(&keys::GEOCODER_IGNORE_POSITIONS),
            geocoder_reuse_distance: config.get_i32(&keys::GEOCODER_REUSE_DISTANCE),
            use_linked_driver: config.get_bool(&keys::PROCESSING_USE_LINKED_DRIVER),
            copy_attributes: config.get_bool(&keys::PROCESSING_COPY_ATTRIBUTES_ENABLE),
        }
    }
}

pub(crate) struct Chain<'a> {
    pub directory: &'a dyn Directory,
    pub lookups: &'a dyn Lookups,
    pub computed: &'a ComputedAttributes,
    pub rules: &'a HandlerRules,
}

impl Chain<'_> {
    pub async fn run(&self, mut position: Position) -> Handled {
        let last = self.directory.last_position(position.device_id);
        let last = last.as_deref();
        let available = self.lookups.available();
        let p = &mut position;

        check("ComputedAttributes", self.computed_attributes(p, true));
        check("Outdated", locate::outdated(p, last));
        check("Time", self.time(p));
        if available.geolocation {
            self.geolocation(p, last).await;
        }
        check("Hemisphere", self.hemisphere(p));
        if available.map_matcher {
            check("MapMatcher", self.match_point(p).await);
        }
        self.distance(p, last);
        if self.rules.filter {
            let filtered = self.filter(p, last);
            if check("Filter", filtered).unwrap_or(false) {
                return Handled { position, filtered: true };
            }
        }
        check("Geofence", self.geofences(p));
        if available.geocoder && !self.rules.geocoder_ignore_positions {
            self.geocoder(p, last).await;
        }
        if available.speed_limit {
            self.speed_limit(p).await;
        }
        check("Motion", self.motion(p));
        check("Business", self.business(p));
        check("ComputedAttributes", self.computed_attributes(p, false));
        self.driver(p);
        if self.rules.copy_attributes {
            check("CopyAttributes", self.copy_attributes(p, last));
        }
        check("EngineHours", enrich::engine_hours(p, last));
        Handled { position, filtered: false }
    }
}

fn check<T>(handler: &str, result: Result<T>) -> Option<T> {
    result.inspect_err(|error| warn!(handler, "Position handler failed: {error:#}")).ok()
}
