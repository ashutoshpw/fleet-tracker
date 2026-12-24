//! Runs tracks through the chain and compares every position, event and device state with those of Traccar's own
//! handlers. `vectors/README.md` says how the file was made.

mod common;

use std::sync::{Arc, Mutex};

use common::{DEVICE, World, feed};
use fleet_core::date::clock;
use fleet_core::model::Position;
use fleet_processing::model::{Calendar, Device};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Seven minutes in every quarter of an hour.
const CALENDAR: &str = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:1\nDTSTART:20200101T000000Z\n\
    DTEND:20200101T000700Z\nRRULE:FREQ=MINUTELY;INTERVAL=15\nEND:VEVENT\nEND:VCALENDAR";

fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).unwrap()
}

fn world(track: &Value) -> World {
    let mut world = World::new(&[]);
    clock::set_fixed(track["now"].as_i64());
    for (key, value) in track["config"].as_object().unwrap() {
        world.config.set(key, value.as_str().unwrap());
    }
    world.server = read(&track["server"]);
    world.geofences = read(&track["geofences"]);
    world.maintenances = read(&track["maintenances"]);
    world.attributes = read(&track["attributes"]);
    world.drivers = read(&track["drivers"]);
    world.calendars = vec![Calendar { id: 1, data: CALENDAR.into(), ..Default::default() }];
    world.devices = Mutex::new([(DEVICE, read::<Device>(&track["device"]))].into());
    if track["linked"].is_object() {
        world.add_device(2);
        world.linked.push(2);
        world.set_last(read(&track["linked"]));
    }
    world
}

/// The hidden columns of a device, as the generator lists them.
fn state(device: &Device) -> Value {
    let millis = |time: Option<fleet_core::date::Date>| time.map_or(0, |time| time.millis());
    json!([
        device.motion_streak,
        device.motion_state,
        device.motion_position_id,
        millis(device.motion_time),
        device.motion_distance,
        device.motion_latitude,
        device.motion_longitude,
        device.overspeed_state,
        millis(device.overspeed_time),
        device.overspeed_geofence_id,
    ])
}

/// Equal, but for the last digits of fractions: Java's sine is not that of the C library.
fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() && b.is_f64() => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-9 * a.abs().max(1.0)
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(key, value)| b.get(key).is_some_and(|other| same(value, other)))
        }
        _ => left == right,
    }
}

#[track_caller]
fn check(actual: Value, expected: &Value, place: &str) {
    assert!(same(&actual, expected), "{place}\n    here {actual}\n Traccar {expected}");
}

#[test]
fn results_match_traccar() {
    let mut steps = 0;
    for (number, line) in include_str!("vectors/tracks.jsonl").lines().enumerate() {
        let track: Value = serde_json::from_str(line).unwrap();
        let world = Arc::new(world(&track));
        for (index, step) in track["steps"].as_array().unwrap().iter().enumerate() {
            steps += 1;
            let place = format!("track {number}, step {}, settings {}", index + 1, track["config"]);
            let mut position: Position = read(&step["in"]);
            position.outdated = step["outdated"] == true;
            position.id = index as i64 + 1;
            let outcome = feed(&world, position);
            check(json!(outcome.filtered), &step["filtered"], &place);
            if !outcome.filtered {
                check(json!(outcome.position), &step["out"], &place);
                check(json!(outcome.events), &step["events"], &place);
                check(state(&world.current_device()), &step["state"], &place);
            }
        }
    }
    assert!(steps > 900);
}
