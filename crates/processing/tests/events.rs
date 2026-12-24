//! Event handlers: Traccar's own tests for them, and the branches that those leave out.

mod common;

use std::sync::Arc;

use common::{DEVICE, NOW, World, feed, kinds, long_ago, mondays, position, with};
use fleet_core::date::Date;
use fleet_core::model::{Position, Value};
use fleet_processing::model::{Event, Geofence, Maintenance};
use fleet_processing::{MotionColumns, Outcome};

/// What the second of two positions leads to.
fn after(world: World, last: Position, next: Position) -> Outcome {
    let world = Arc::new(world);
    world.set_last(last);
    feed(&world, next)
}

fn first(world: World, next: Position) -> Outcome {
    feed(&Arc::new(world), next)
}

fn speed(seconds: i64, speed: f64) -> Position {
    with(position(seconds), |p| p.speed = speed)
}

fn set(seconds: i64, name: &str, value: impl fleet_core::model::IntoValue) -> Position {
    with(position(seconds), |p| p.set(name, value))
}

// Media, command result, alarm, ignition, driver

#[test]
fn media() {
    let next = with(position(0), |p| {
        p.set(Position::KEY_AUDIO, "a.mp3");
        p.set(Position::KEY_IMAGE, "i.jpg");
    });
    let events = first(World::new(&[]), next).events;
    assert_eq!(kinds(&events), ["media", "media"]);
    assert_eq!(events[0].get_string("media").as_deref(), Some("image"));
    assert_eq!(events[0].get_string("file").as_deref(), Some("i.jpg"));
    assert_eq!(events[1].get_string("media").as_deref(), Some("audio"));
}

#[test]
fn command_result() {
    let events = first(World::new(&[]), set(0, Position::KEY_RESULT, "Test Result")).events;
    assert_eq!(kinds(&events), ["commandResult"]);
    assert_eq!(events[0].get_string(Position::KEY_RESULT).as_deref(), Some("Test Result"));
    assert!(first(World::new(&[]), set(0, Position::KEY_RESULT, 5)).events.is_empty());
}

#[test]
fn late_positions_give_only_media_and_command_results() {
    let late = with(position(-60), |p| {
        p.set(Position::KEY_RESULT, "ok");
        p.set(Position::KEY_ALARM, "sos");
    });
    let outcome = after(World::new(&[]), position(0), late);
    assert_eq!(kinds(&outcome.events), ["commandResult"]);
    assert!(!outcome.latest && outcome.changes.is_empty());
}

#[test]
fn the_latest_position_becomes_the_position_of_the_device() {
    let outcome = after(World::new(&[]), position(0), with(position(0), |p| p.id = 55));
    assert!(outcome.latest);
    assert_eq!(outcome.changes.position_id, Some(55));
}

#[test]
fn alarms() {
    let alarm = |list: &str| set(0, Position::KEY_ALARM, list);
    let events = first(World::new(&[]), alarm(Position::ALARM_GENERAL)).events;
    assert_eq!(kinds(&events), ["alarm"]);
    assert_eq!((events[0].device_id, events[0].event_time), (DEVICE, Some(Date::new(NOW))));

    let names = |outcome: Outcome| -> Vec<String> {
        outcome.events.iter().filter_map(|event| event.get_string(Position::KEY_ALARM)).collect()
    };
    // In the order of a Java HashSet, each of them once.
    let list = "sos,general,lowBattery,powerCut,sos";
    assert_eq!(names(first(World::new(&[]), alarm(list))), ["general", "powerCut", "lowBattery", "sos"]);
    let next = || set(60, Position::KEY_ALARM, "sos,general");
    assert_eq!(names(after(World::new(&[]), alarm("sos,lowBattery"), next())), ["general"]);
    let all = World::new(&[("event.ignoreDuplicateAlerts", "false")]);
    assert_eq!(names(after(all, alarm("sos,lowBattery"), next())), ["general", "sos"]);
}

#[test]
fn ignition() {
    let key = Position::KEY_IGNITION;
    assert!(first(World::new(&[]), set(0, key, true)).events.is_empty());
    let change = |old: Option<bool>, new: Option<bool>| {
        let events = after(World::new(&[]), set(0, key, old), set(60, key, new)).events;
        events.first().map(|event| event.kind.clone())
    };
    assert_eq!(change(Some(false), Some(true)).as_deref(), Some("ignitionOn"));
    assert_eq!(change(Some(true), Some(false)).as_deref(), Some("ignitionOff"));
    assert_eq!(change(Some(true), Some(true)), None);
    assert_eq!(change(None, Some(true)), None);
    assert_eq!(change(Some(true), None), None);
}

#[test]
fn driver() {
    let key = Position::KEY_DRIVER_UNIQUE_ID;
    assert_eq!(kinds(&first(World::new(&[]), set(0, key, "A")).events), ["driverChanged"]);
    let events = after(World::new(&[]), set(0, key, "A"), set(60, key, "B")).events;
    assert_eq!(events[0].get_string(key).as_deref(), Some("B"));
    assert!(after(World::new(&[]), set(0, key, "A"), set(60, key, "A")).events.is_empty());
    assert!(after(World::new(&[]), set(0, key, "A"), position(60)).events.is_empty());
}

// Overspeed

#[test]
fn overspeed_limits() {
    let geofence = |id, limit: f64| {
        let mut geofence = Geofence { id, area: Some("CIRCLE (10 10, 100)".into()), ..Default::default() };
        geofence.set("speedLimit", limit);
        geofence
    };
    let run = |settings: &[(&str, &str)], device: f64, geofences: Vec<Geofence>, next: Position| {
        let world = World { geofences, ..World::new(settings) };
        world.change_device(|d| d.set("speedLimit", device));
        let outcome = first(world, next);
        let event = outcome.events.iter().find(|event| event.kind == Event::TYPE_DEVICE_OVERSPEED).cloned();
        event.map(|event| (event.get_f64("speedLimit"), event.geofence_id))
    };
    assert_eq!(run(&[], 0.0, vec![], speed(0, 100.0)), None);
    assert_eq!(run(&[], 50.0, vec![], speed(0, 100.0)), Some((50.0, 0)));
    assert_eq!(run(&[], 50.0, vec![], speed(0, 50.0)), None);
    // The position's own limit beats the device's, and a geofence beats both.
    let reported = || with(speed(0, 100.0), |p| p.set(Position::KEY_SPEED_LIMIT, 30));
    assert_eq!(run(&[], 50.0, vec![], reported()), Some((30.0, 0)));
    let geofences = || vec![geofence(1, 60.0), geofence(2, 80.0), geofence(3, 0.0)];
    assert_eq!(run(&[], 50.0, geofences(), reported()), Some((80.0, 2)));
    assert_eq!(run(&[("event.overspeed.preferLowest", "true")], 50.0, geofences(), reported()), Some((60.0, 1)));
    assert_eq!(run(&[("event.overspeed.thresholdMultiplier", "2")], 50.0, vec![], speed(0, 100.0)), None);
    // The server can set a limit for everyone.
    let mut world = World::new(&[]);
    world.server.set("speedLimit", 20);
    assert_eq!(kinds(&first(world, speed(0, 30.0)).events), [Event::TYPE_DEVICE_OVERSPEED]);
}

#[test]
fn overspeed_state_lives_in_the_device() {
    let world = Arc::new(World::new(&[("event.overspeed.minimalDuration", "15")]));
    world.change_device(|device| device.set("speedLimit", 40));
    assert!(feed(&world, speed(0, 50.0)).events.is_empty());
    let device = world.current_device();
    assert_eq!((device.overspeed_state, device.overspeed_time), (true, Some(Date::new(NOW))));
    assert!(feed(&world, speed(10, 50.0)).events.is_empty());
    assert_eq!(kinds(&feed(&world, speed(20, 50.0)).events), [Event::TYPE_DEVICE_OVERSPEED]);
    assert_eq!(world.current_device().overspeed_time, None);
    assert!(feed(&world, speed(40, 50.0)).events.is_empty());
    let outcome = feed(&world, speed(50, 10.0));
    assert_eq!(outcome.changes.overspeed.map(|columns| columns.state), Some(false));
    assert!(!world.current_device().overspeed_state);
}

// Behavior and fuel

#[test]
fn behavior() {
    let settings = [("event.behavior.accelerationThreshold", "3"), ("event.behavior.brakingThreshold", "4")];
    let alarm = |settings: &[(&str, &str)], old, new, seconds| {
        let events = after(World::new(settings), speed(0, old), speed(seconds, new)).events;
        events.first().and_then(|event| event.get_string(Position::KEY_ALARM))
    };
    // 60 knots are 30.9 m/s.
    assert_eq!(alarm(&settings, 0.0, 60.0, 10).as_deref(), Some("hardAcceleration"));
    assert_eq!(alarm(&settings, 0.0, 60.0, 11), None);
    assert_eq!(alarm(&settings, 60.0, 0.0, 7).as_deref(), Some("hardBraking"));
    assert_eq!(alarm(&settings, 60.0, 0.0, 8), None);
    assert_eq!(alarm(&settings, 0.0, 60.0, 0), None);
    assert_eq!(alarm(&[], 0.0, 60.0, 1), None);
}

#[test]
fn fuel() {
    let run = |old: Option<f64>, new: Option<f64>| {
        let world = World::new(&[]);
        world.change_device(|device| {
            device.set("fuelDropThreshold", 10);
            device.set("fuelIncreaseThreshold", 20);
        });
        let events = after(world, set(0, Position::KEY_FUEL, old), set(60, Position::KEY_FUEL, new)).events;
        events.first().map(|event| (event.kind.clone(), event.get_f64("before"), event.get_f64("after")))
    };
    assert_eq!(run(Some(50.0), Some(40.0)), Some(("deviceFuelDrop".into(), 50.0, 40.0)));
    assert_eq!(run(Some(50.0), Some(40.1)), None);
    assert_eq!(run(Some(50.0), Some(70.0)), Some(("deviceFuelIncrease".into(), 50.0, 70.0)));
    assert_eq!(run(Some(50.0), Some(69.0)), None);
    assert_eq!(run(Some(50.0), Some(50.0)), None);
    assert_eq!(run(None, Some(50.0)), None);
    assert_eq!(run(Some(50.0), None), None);
    let unset = after(World::new(&[]), set(0, Position::KEY_FUEL, 50.0), set(60, Position::KEY_FUEL, 1.0));
    assert!(unset.events.is_empty());
}

// Motion

fn north(seconds: i64, metres: f64) -> Position {
    with(position(seconds), |p| p.latitude = 10.0 + metres / 111_195.0)
}

#[test]
fn trips_by_distance() {
    let world = Arc::new(World::new(&[]));
    let mut events = Vec::new();
    // Two minutes at rest, three minutes at 20 km/h, then at rest again.
    let drive = [0.0, 0.0, 0.0, 330.0, 660.0, 1000.0, 1000.0, 1000.0, 1000.0, 1000.0];
    for (minute, metres) in drive.into_iter().enumerate() {
        let next = with(north(minute as i64 * 60, metres), |p| p.id = minute as i64 + 1);
        events.extend(feed(&world, next).events);
    }
    assert_eq!(kinds(&events), [Event::TYPE_DEVICE_MOVING, Event::TYPE_DEVICE_STOPPED]);
    assert_eq!((events[0].position_id, events[0].event_time), (3, Some(Date::new(NOW + 120_000))));
    assert_eq!((events[1].position_id, events[1].event_time), (6, Some(Date::new(NOW + 300_000))));
    let device = world.current_device();
    assert!(!device.motion_streak);
    assert_eq!(device.motion_time, Some(Date::new(NOW + 300_000)));
}

#[test]
fn trips_by_distance_take_over_old_attributes() {
    let world = Arc::new(World::new(&[]));
    world.change_device(|device| {
        device.set("motionTime", NOW - 60_000);
        device.set("motionLat", 10.0);
        device.set("motionLon", 10.0);
        device.set("other", "stays");
    });
    let outcome = feed(&world, position(0));
    let Some(MotionColumns::Track { time, attributes: Some(attributes), .. }) = outcome.changes.motion else {
        panic!("{:?}", outcome.changes)
    };
    assert_eq!(time, Date::new(NOW - 60_000));
    assert_eq!(attributes.0.keys().collect::<Vec<_>>(), ["other"]);
    let device = world.current_device();
    assert!(!device.has_attribute("motionTime") && device.has_attribute("other"));
    assert_eq!(feed(&world, position(60)).changes.motion, None);
}

#[test]
fn trips_by_flag() {
    let world = Arc::new(World::new(&[("report.trip.newLogic", "false")]));
    let flagged = |seconds, motion: bool| {
        with(position(seconds), |p| {
            p.set(Position::KEY_MOTION, motion);
            p.set(Position::KEY_DISTANCE, 0);
            p.id = seconds;
        })
    };
    let kind = |outcome: Outcome| outcome.events.first().map(|event| (event.kind.clone(), event.position_id));
    assert_eq!(kind(feed(&world, flagged(1, false))), None);
    assert_eq!(kind(feed(&world, flagged(60, true))), None);
    let device = world.current_device();
    assert_eq!((device.motion_state, device.motion_streak, device.motion_position_id), (true, false, 60));
    assert_eq!(kind(feed(&world, flagged(360, true))), Some((Event::TYPE_DEVICE_MOVING.into(), 60)));
    assert!(world.current_device().motion_streak);
    // An hour without data ends the trip at the last position.
    assert_eq!(kind(feed(&world, flagged(3960, true))), Some((Event::TYPE_DEVICE_STOPPED.into(), 360)));
    assert!(!world.current_device().motion_streak);
}

// Geofences

fn circle(id: i64, latitude: f64, calendar_id: i64) -> Geofence {
    let area = Some(format!("CIRCLE ({latitude} 10, 100)"));
    Geofence { id, area, calendar_id, ..Default::default() }
}

fn geofence_events(
    settings: &[(&str, &str)],
    geofences: Vec<Geofence>,
    last: Position,
    next: Position,
) -> Vec<(String, i64)> {
    let world = Arc::new(World { geofences, calendars: vec![mondays(1), long_ago(2)], ..World::new(settings) });
    feed(&world, last);
    let events = feed(&world, next).events;
    events.into_iter().filter(|event| event.geofence_id != 0).map(|event| (event.kind, event.geofence_id)).collect()
}

#[test]
fn geofence_enter_and_exit() {
    let geofences = || vec![circle(1, 10.0, 0), circle(2, 10.01, 0)];
    let events = geofence_events(&[], geofences(), north(0, 0.0), north(60, 1112.0));
    assert_eq!(events, [("geofenceExit".into(), 1), ("geofenceEnter".into(), 2)]);
    assert!(geofence_events(&[], geofences(), north(0, 0.0), north(60, 10.0)).is_empty());

    let world = Arc::new(World { geofences: geofences(), ..World::new(&[]) });
    assert_eq!(kinds(&feed(&world, position(0)).events), ["geofenceEnter"]);
}

#[test]
fn geofence_calendars() {
    // 1 is open on Mondays and 2 never again. A calendar that is gone does not count.
    let geofences = vec![circle(1, 10.01, 1), circle(2, 10.01, 2), circle(3, 10.01, 9)];
    let events = geofence_events(&[], geofences, north(0, 0.0), north(60, 1112.0));
    assert_eq!(events, [("geofenceEnter".into(), 1), ("geofenceEnter".into(), 3)]);
}

#[test]
fn geofence_crossing() {
    let run = |settings: &[(&str, &str)], calendar_id| {
        geofence_events(settings, vec![circle(1, 10.005, calendar_id)], north(0, 0.0), north(60, 1112.0))
    };
    let on = [("event.geofence.segmentCrossing", "true")];
    assert_eq!(run(&on, 0), [("geofenceCrossed".into(), 1)]);
    assert!(run(&on, 2).is_empty());
    assert!(run(&[], 0).is_empty());
}

// Proximity

#[test]
fn proximity() {
    let run = |settings: &[(&str, f64)], from: f64, to: f64, change: fn(&mut Position)| {
        let world = Arc::new(World { linked: vec![2, 3], ..World::new(&[]) });
        world.add_device(2);
        world.add_device(3);
        world.set_last(with(position(0), |p| p.device_id = 2));
        world.change_device(|device| settings.iter().for_each(|(name, value)| device.set(*name, *value)));
        feed(&world, north(0, from));
        let events = feed(&world, with(north(60, to), change)).events;
        let events =
            events.iter().filter(|event| event.kind.contains("roximity") || event.kind.contains("naccompanied"));
        events.map(|event| (event.kind.clone(), event.get_i64("linkedDeviceId"))).collect::<Vec<_>>()
    };
    let near = [("proximityEnterDistance", 100.0), ("proximityExitDistance", 200.0)];
    assert_eq!(run(&near, 500.0, 50.0, |_| {}), [("proximityEnter".into(), 2)]);
    assert_eq!(run(&near, 50.0, 500.0, |_| {}), [("proximityExit".into(), 2)]);
    assert!(run(&near, 50.0, 150.0, |_| {}).is_empty());
    assert!(run(&near, 500.0, 150.0, |_| {}).is_empty());
    assert!(run(&[], 500.0, 50.0, |_| {}).is_empty());

    let alone = [("unaccompaniedDistance", 100.0)];
    let start = |p: &mut Position| p.set(Position::KEY_MOTION, true);
    assert_eq!(run(&alone, 500.0, 600.0, start), [("unaccompaniedMotion".into(), 0)]);
    assert!(run(&alone, 50.0, 60.0, start).is_empty());
    assert!(run(&alone, 500.0, 600.0, |_| {}).is_empty());
}

// Maintenance

#[test]
fn maintenance() {
    let run = |old: f64, new: f64| {
        let kind = Some(Position::KEY_TOTAL_DISTANCE.to_owned());
        let maintenance = Maintenance { id: 6, kind, start: 10_000.0, period: 2000.0, ..Default::default() };
        let world = World { maintenances: vec![maintenance], ..World::new(&[]) };
        let last = with(position(0), |p| p.set(Position::KEY_TOTAL_DISTANCE, old));
        let next = with(position(60), |p| p.set(Position::KEY_DISTANCE, new - old));
        after(world, last, next).events
    };
    assert!(run(1999.0, 2001.0).is_empty());
    assert!(run(3999.0, 4001.0).is_empty());
    let events = run(9999.0, 10_001.0);
    assert_eq!(kinds(&events), ["maintenance"]);
    assert_eq!(events[0].maintenance_id, 6);
    assert_eq!(events[0].attributes.get(Position::KEY_TOTAL_DISTANCE), Some(&Value::Double(10_001.0)));
    assert_eq!(run(11_999.0, 12_001.0).len(), 1);
    assert!(run(10_001.0, 11_999.0).is_empty());
    assert!(run(0.0, 12_001.0).is_empty());
}

#[test]
fn maintenance_by_time_and_without_period() {
    let run = |kind: &str, start: f64, period: f64| {
        let maintenance = Maintenance { id: 1, kind: Some(kind.into()), start, period, ..Default::default() };
        let world = World { maintenances: vec![maintenance], ..World::new(&[]) };
        after(world, position(0), position(60)).events.len()
    };
    for kind in ["fixTime", "deviceTime", "serverTime"] {
        assert_eq!(run(kind, NOW as f64 + 30_000.0, 86_400_000.0), 1, "{kind}");
        assert_eq!(run(kind, NOW as f64 + 90_000.0, 86_400_000.0), 0, "{kind}");
        assert_eq!(run(kind, NOW as f64 + 30_000.0, 0.0), 0, "{kind}");
    }
}
