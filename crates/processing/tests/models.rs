//! JSON of the models, compared with what Traccar's own classes print, and the rules in the models.

mod common;

use common::{NOW, position, with};
use fleet_core::date::Date;
use fleet_core::date::clock;
use fleet_core::model::{Command, Position};
use fleet_processing::model::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads JSON and prints it again.
fn copy<T: DeserializeOwned + Serialize>(json: &str) -> String {
    serde_json::to_string(&serde_json::from_str::<T>(json).unwrap()).unwrap()
}

#[test]
fn json_is_that_of_traccar() {
    for line in include_str!("vectors/models.jsonl").lines() {
        let (class, json) = line.strip_prefix(r#"{"class":""#).unwrap().split_once(r#"","json":"#).unwrap();
        let json = json.strip_suffix('}').unwrap();
        // These cannot be null in the database, so they are not optional here.
        let json = match class {
            "Device" | "Driver" => json.replace(r#""uniqueId":null"#, r#""uniqueId":"""#),
            "QueuedCommand" => json.replace(r#""type":null"#, r#""type":"""#),
            "Calendar" => json.replace(r#""data":null"#, r#""data":"""#),
            _ => json.to_owned(),
        };
        let copied = match class {
            "Attribute" => copy::<Attribute>(&json),
            "Calendar" => copy::<Calendar>(&json),
            "Device" => copy::<Device>(&json),
            "DeviceAccumulators" => copy::<DeviceAccumulators>(&json),
            "Driver" => copy::<Driver>(&json),
            "Event" => copy::<Event>(&json),
            "Geofence" => copy::<Geofence>(&json),
            "Group" => copy::<Group>(&json),
            "Maintenance" => copy::<Maintenance>(&json),
            "Notification" => copy::<Notification>(&json),
            "Order" => copy::<Order>(&json),
            "QueuedCommand" => copy::<QueuedCommand>(&json),
            "Report" => copy::<Report>(&json),
            "Server" => copy::<Server>(&json),
            "User" => copy::<User>(&json),
            other => panic!("no model for {other}"),
        };
        assert_eq!(copied, json, "{class}");
    }
}

#[test]
fn disabled_and_expired_accounts() {
    clock::set_fixed(Some(NOW));
    let user = |disabled, expires: Option<i64>| {
        let expiration_time = expires.map(|seconds| Date::new(NOW + seconds * 1000));
        User { disabled, expiration_time, ..Default::default() }.check_disabled().map_err(|error| error.to_string())
    };
    assert_eq!(user(false, None), Ok(()));
    assert_eq!(user(false, Some(1)), Ok(()));
    assert_eq!(user(true, None), Err("User is disabled".into()));
    assert_eq!(user(false, Some(-1)), Err("User has expired".into()));
    assert!(Device { disabled: true, ..Default::default() }.check_disabled().is_err());
    assert!(User { user_limit: -1, ..Default::default() }.is_manager());
    assert!(!User::default().is_manager());
}

#[test]
fn unique_ids() {
    assert_eq!(Device::check_unique_id(" 123 ").unwrap(), "123");
    for id in ["", " ", ".", "..", "a/b", "a\\b", "../x"] {
        assert!(Device::check_unique_id(id).is_err(), "{id:?}");
    }
}

#[test]
fn geofence_floor_and_ceiling() {
    let mut geofence = Geofence { area: Some("CIRCLE (10 10, 100)".into()), ..Default::default() };
    geofence.set("floor", 100);
    geofence.set("ceiling", 200);
    let at = |altitude| with(position(0), |p| p.altitude = altitude);
    let inside = |altitude| geofence.contains_position(&at(altitude)).unwrap();
    assert!([100.0, 150.0, 200.0].into_iter().all(inside));
    assert!(![99.0, 201.0].into_iter().any(inside));
    // A segment counts when either end is in range.
    let crosses = |from, to| {
        let end = with(at(to), |p| p.latitude = 10.0001);
        geofence.contains_segment(&at(from), &end).unwrap()
    };
    assert!(crosses(50.0, 150.0));
    assert!(!crosses(50.0, 60.0));
    assert!(!crosses(250.0, 260.0));
}

#[test]
fn polyline_width() {
    let mut geofence = Geofence { area: Some("LINESTRING (10 9.99, 10 10.01)".into()), ..Default::default() };
    // 22 m and 33 m away.
    let north = |latitude| with(position(0), |p| p.latitude = latitude);
    assert!(geofence.contains_position(&north(10.0002)).unwrap());
    assert!(!geofence.contains_position(&north(10.0003)).unwrap());
    geofence = Geofence { area: geofence.area, ..Default::default() };
    geofence.set("polylineDistance", 40);
    assert!(geofence.contains_position(&north(10.0003)).unwrap());
}

#[test]
fn queued_commands_keep_the_command() {
    let mut command = Command::new(5, "custom");
    command.set("data", "x");
    command.text_channel = true;
    let queued = QueuedCommand::from(&command);
    let back = queued.to_command();
    assert_eq!((back.device_id, back.kind.as_str(), back.text_channel), (5, "custom", true));
    assert_eq!(back.attributes, command.attributes);
}

#[test]
fn compact_positions() {
    let position = with(position(5), |p: &mut Position| p.id = 3);
    let compact = CompactPosition::from(&position);
    assert_eq!((compact.id, compact.device_id, compact.latitude), (3, 1, 10.0));
    assert_eq!(compact.fix_time, Date::new(NOW + 5000));
}
