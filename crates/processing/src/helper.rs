// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Small helpers around positions and users that other parts of the server share.

use fleet_core::config::Config;
use fleet_core::date::{Date, TimeZone};
use fleet_core::keys;
use fleet_core::model::Position;

use crate::model::{Server, User};

/// Java `PositionUtil.calculateDistance`: metres between two positions of one device, by odometer if asked and known.
pub fn travelled_distance(first: &Position, last: &Position, use_odometer: bool) -> f64 {
    let read = |key| (first.get_f64(key), last.get_f64(key));
    let (start, end) = read(Position::KEY_ODOMETER);
    if use_odometer && start != 0.0 && end != 0.0 {
        return end - start;
    }
    let (start, end) = read(Position::KEY_TOTAL_DISTANCE);
    end - start
}

/// A user's preference, or the server's when the user has none or the server forces its own.
pub fn preference(server: &Server, user: &User, key: &str) -> Option<String> {
    let (server_value, user_value) = (server.get_string(key), user.get_string(key));
    if server.force_settings { server_value.or(user_value) } else { user_value.or(server_value) }
}

pub fn distance_unit(server: &Server, user: &User) -> String {
    preference(server, user, "distanceUnit").unwrap_or_else(|| "km".to_owned())
}

pub fn speed_unit(server: &Server, user: &User) -> String {
    preference(server, user, "speedUnit").unwrap_or_else(|| "kn".to_owned())
}

pub fn volume_unit(server: &Server, user: &User) -> String {
    preference(server, user, "volumeUnit").unwrap_or_else(|| "ltr".to_owned())
}

/// UTC when neither the user nor the server names a zone, where Java takes the machine's own.
pub fn time_zone(server: &Server, user: &User) -> TimeZone {
    preference(server, user, "timezone").map_or(TimeZone::UTC, |name| TimeZone::get(&name))
}

pub fn language(server: &Server, user: &User) -> Option<String> {
    preference(server, user, "language")
}

/// Java `UserUtil.setUserDefaults`: the device limit and expiration of a new user.
pub fn set_user_defaults(user: &mut User, config: &Config) {
    user.device_limit = config.get_i32(&keys::USERS_DEFAULT_DEVICE_LIMIT);
    let days = config.get_i32(&keys::USERS_DEFAULT_EXPIRATION_DAYS);
    if days > 0 {
        user.expiration_time = Some(Date::now().plus_millis(days as i64 * 86_400_000));
    }
}
