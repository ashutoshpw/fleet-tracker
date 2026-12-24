//! Position handlers: Traccar's own tests for them, and the branches that those leave out.

mod common;

use std::sync::Arc;

use common::{DEVICE, NOW, Services, World, feed, feed_with, long_ago, mondays, position, with};
use fleet_core::date::Date;
use fleet_core::model::{CellTower, Network, Position, Value, WifiAccessPoint};
use fleet_processing::model::{Attribute, Driver, Geofence, Group};
use fleet_processing::{Available, GPS_EPOCH, Location, adjust_rollover};

/// Whether a position is dropped after an optional earlier one.
#[track_caller]
fn filtered(settings: &[(&str, &str)], last: Option<Position>, next: Position) -> bool {
    let world = Arc::new(World::new(settings));
    if let Some(last) = last {
        world.set_last(last);
    }
    feed(&world, next).filtered
}

fn moving(seconds: i64, speed: f64) -> Position {
    with(position(seconds), |p| p.speed = speed)
}

// Time

#[test]
fn rollover() {
    let now = Date::parse_iso("2025-08-19T00:00:00Z").unwrap();
    let week = 7 * 86_400_000;
    assert_eq!(adjust_rollover(now, now.plus_millis(-1024 * week)), now);
    assert_eq!(adjust_rollover(now, now.plus_millis(-week)), now.plus_millis(-week));
    let epoch = Date::parse_iso("1980-01-06T00:00:00Z").unwrap();
    assert_eq!(epoch.millis(), GPS_EPOCH);
    assert_eq!(adjust_rollover(now, epoch), epoch);
}

#[test]
fn time_override() {
    let next = || {
        with(position(0), |p| {
            p.device_time = Some(Date::new(NOW - 1000));
            p.fix_time = Some(Date::new(NOW - 2000));
        })
    };
    let times = |settings: &[(&str, &str)]| {
        let result = feed(&Arc::new(World::new(settings)), next()).position;
        [result.device_time, result.fix_time].map(|time| time.unwrap().millis() - NOW)
    };
    assert_eq!(times(&[]), [-1000, -2000]);
    assert_eq!(times(&[("time.override", "serverTime")]), [0, 0]);
    assert_eq!(times(&[("time.override", "deviceTime")]), [-1000, -1000]);
    assert_eq!(times(&[("time.override", "deviceTime"), ("time.protocols", "osmand, test")]), [-1000, -1000]);
    assert_eq!(times(&[("time.override", "deviceTime"), ("time.protocols", "osmand,h02")]), [-1000, -2000]);
}

#[test]
fn outdated_reports_take_the_last_location() {
    let world = Arc::new(World::new(&[]));
    let outdated = |seconds: i64| {
        with(Position::new("test"), |p| {
            p.device_id = DEVICE;
            p.server_time = Some(Date::new(NOW + seconds * 1000));
            p.outdated = true;
        })
    };
    let first = feed(&world, outdated(0)).position;
    assert_eq!(first.fix_time, Some(Date::new(GPS_EPOCH)));
    assert_eq!(first.device_time, Some(Date::new(NOW)));
    assert!(!first.valid);

    let known = with(position(5), |p| (p.altitude, p.speed, p.course, p.accuracy) = (1.0, 2.0, 3.0, 4.0));
    feed(&world, known.clone());
    let next = feed(&world, outdated(10)).position;
    assert_eq!((next.latitude, next.longitude, next.valid), (10.0, 10.0, true));
    assert_eq!((next.altitude, next.speed, next.course, next.accuracy), (1.0, 2.0, 3.0, 4.0));
    assert_eq!(next.fix_time, known.fix_time);
    assert_eq!(next.device_time, Some(Date::new(NOW + 10_000)));
}

// Place

#[test]
fn hemispheres() {
    let place = |settings: &[(&str, &str)]| {
        let next = with(position(0), |p| (p.latitude, p.longitude) = (-10.0, 20.0));
        let result = feed(&Arc::new(World::new(settings)), next).position;
        (result.latitude, result.longitude)
    };
    assert_eq!(place(&[]), (-10.0, 20.0));
    assert_eq!(place(&[("location.latitudeHemisphere", "N")]), (10.0, 20.0));
    assert_eq!(place(&[("location.latitudeHemisphere", "s"), ("location.longitudeHemisphere", "W")]), (-10.0, -20.0));
    assert_eq!(place(&[("location.latitudeHemisphere", "x"), ("location.longitudeHemisphere", "e")]), (-10.0, 20.0));
}

fn network() -> Network {
    let mut network = Network::new();
    network.add_cell_tower(CellTower::new(262, 1, 100, 200));
    network
}

fn without_fix(seconds: i64, network: Network) -> Position {
    with(position(seconds), |p| {
        (p.outdated, p.valid, p.fix_time, p.speed) = (true, false, None, 5.0);
        p.network = Some(network);
    })
}

fn locating() -> Arc<Services> {
    let location = Location { latitude: 50.0, longitude: 8.0, accuracy: 300.0 };
    let available = Available { geolocation: true, ..Default::default() };
    Arc::new(Services { available, location: Some(location), ..Default::default() })
}

#[test]
fn geolocation_fills_in_a_place() {
    let world = Arc::new(World::new(&[]));
    let services = locating();
    let result = feed_with(&world, &services, without_fix(0, network())).position;
    assert_eq!((result.latitude, result.longitude, result.accuracy), (50.0, 8.0, 300.0));
    assert_eq!((result.valid, result.speed), (true, 0.0));
    assert_eq!(result.fix_time, result.device_time);
    assert!(result.get_bool(Position::KEY_APPROXIMATE));
    assert_eq!(services.asked(), ["locate"]);

    // Positions with a fix or without a network are left alone.
    feed_with(&world, &services, position(10));
    feed_with(&world, &services, with(without_fix(20, network()), |p| p.network = None));
    assert_eq!(services.asked(), ["locate"]);
}

#[test]
fn geolocation_options() {
    let count = |settings: &[(&str, &str)], positions: Vec<Position>| {
        let world = Arc::new(World::new(settings));
        let services = locating();
        for next in positions {
            feed_with(&world, &services, next);
        }
        services.asked().len()
    };
    let twice = || vec![without_fix(0, network()), without_fix(10, network())];
    assert_eq!(count(&[], twice()), 2);
    assert_eq!(count(&[("geolocation.reuse", "true")], twice()), 1);

    let wifi = |mut network: Network| {
        network.add_wifi_access_point(WifiAccessPoint::new("00:11:22:33:44:55", -50));
        network
    };
    let require_wifi = [("geolocation.requireWifi", "true")];
    assert_eq!(count(&require_wifi, twice()), 0);
    assert_eq!(count(&require_wifi, vec![without_fix(0, wifi(network()))]), 1);

    let invalid = || vec![with(position(0), |p| (p.valid, p.network) = (false, Some(network())))];
    assert_eq!(count(&[], invalid()), 0);
    assert_eq!(count(&[("geolocation.processInvalidPositions", "true")], invalid()), 1);
}

#[test]
fn failed_geolocation_keeps_the_position() {
    let available = Available { geolocation: true, ..Default::default() };
    let services = Arc::new(Services { available, ..Default::default() });
    let outcome = feed_with(&Arc::new(World::new(&[])), &services, without_fix(0, network()));
    assert!(!outcome.filtered && !outcome.position.valid);
    assert_eq!(outcome.position.fix_time, Some(Date::new(GPS_EPOCH)));
}

#[test]
fn map_matcher_moves_to_the_road() {
    let available = Available { map_matcher: true, ..Default::default() };
    let services = Arc::new(Services { available, road: Some((10.5, 10.6)), ..Default::default() });
    let result = feed_with(&Arc::new(World::new(&[])), &services, position(0)).position;
    assert_eq!((result.latitude, result.longitude), (10.5, 10.6));
    let services = Arc::new(Services { available, ..Default::default() });
    let result = feed_with(&Arc::new(World::new(&[])), &services, position(0)).position;
    assert_eq!((result.latitude, result.longitude), (10.0, 10.0));
}

// Distance

#[test]
fn distance_of_a_first_position() {
    let world = Arc::new(World::new(&[]));
    let result = feed(&world, position(0)).position;
    assert_eq!(result.attributes.get(Position::KEY_DISTANCE), Some(&Value::Double(0.0)));
    assert_eq!(result.attributes.get(Position::KEY_TOTAL_DISTANCE), Some(&Value::Double(0.0)));

    let world = Arc::new(World::new(&[]));
    let result = feed(&world, with(position(0), |p| p.set(Position::KEY_DISTANCE, 100))).position;
    assert_eq!(result.attributes.get(Position::KEY_DISTANCE), Some(&Value::Double(100.0)));
    assert_eq!(result.attributes.get(Position::KEY_TOTAL_DISTANCE), Some(&Value::Double(100.0)));
}

#[test]
fn distance_adds_up() {
    let world = Arc::new(World::new(&[]));
    let north = |seconds, latitude| with(position(seconds), |p| p.latitude = latitude);
    feed(&world, north(0, 10.0));
    let second = feed(&world, north(60, 10.01)).position;
    assert!((second.get_f64(Position::KEY_DISTANCE) - 1112.0).abs() < 3.0);
    let third = feed(&world, north(120, 10.02)).position;
    assert!((third.get_f64(Position::KEY_TOTAL_DISTANCE) - 2224.0).abs() < 6.0);
}

#[test]
fn coordinates_filter() {
    let place = |settings: &[(&str, &str)], next: Position| {
        let world = Arc::new(World::new(settings));
        feed(&world, position(0));
        let result = feed(&world, next).position;
        (result.latitude, result.valid, result.get_f64(Position::KEY_DISTANCE) > 0.0)
    };
    let north = |latitude, valid| with(position(60), |p| (p.latitude, p.valid) = (latitude, valid));
    let on = ("coordinates.filter", "true");
    let limits = [on, ("coordinates.minError", "50"), ("coordinates.maxError", "50000")];
    // About 11 m, 1.1 km and 111 km.
    assert_eq!(place(&limits, north(10.0001, true)), (10.0, true, false));
    assert_eq!(place(&limits, north(10.01, true)), (10.01, true, true));
    assert_eq!(place(&limits, north(11.0, true)), (10.0, true, false));
    assert_eq!(place(&limits[1..], north(11.0, true)), (11.0, true, true));
    assert_eq!(place(&limits, north(10.01, false)), (10.01, false, true));
    assert_eq!(place(&[on, ("coordinates.filterInvalid", "true")], north(10.01, false)), (10.0, true, false));
}

// Filters

#[test]
fn filters_of_traccar_test() {
    let all = [
        ("filter.invalid", "true"),
        ("filter.zero", "true"),
        ("filter.duplicate", "true"),
        ("filter.approximate", "true"),
        ("filter.static", "true"),
        ("filter.distance", "10"),
        ("filter.maxSpeed", "500"),
        ("filter.skipLimit", "10"),
        ("filter.skipAttributes", "alarm,result"),
    ];
    assert!(!filtered(&all, None, moving(0, 10.0)));
    assert!(!filtered(&[], None, moving(0, 10.0)));
    let far_future = || with(moving(0, 10.0), |p| p.set_time(Date::new(i64::MAX)));
    assert!(filtered(&all, None, far_future()));
    assert!(filtered(&[], None, far_future()));
    let invalid = || with(moving(0, 10.0), |p| p.valid = false);
    assert!(filtered(&all, None, invalid()));
    assert!(!filtered(&[], None, invalid()));
    assert!(!filtered(&all, None, with(moving(0, 0.0), |p| p.add_alarm(Position::ALARM_GENERAL))));
    assert!(filtered(&all, None, moving(0, 0.0)));
}

#[test]
fn filters_for_bad_data() {
    let place = |latitude, longitude| with(position(0), |p| (p.latitude, p.longitude) = (latitude, longitude));
    for (latitude, longitude) in [(90.1, 0.0), (-90.1, 0.0), (0.0, 180.1), (0.0, -180.1)] {
        assert!(filtered(&[("filter.invalid", "true")], None, place(latitude, longitude)));
    }
    assert!(filtered(&[("filter.zero", "true")], None, place(0.0, 0.0)));
    assert!(!filtered(&[("filter.zero", "true")], None, place(0.0, 1.0)));

    let outdated = || with(position(0), |p| p.outdated = true);
    assert!(filtered(&[("filter.outdated", "true")], None, outdated()));
    assert!(!filtered(&[("filter.outdated", "true")], None, position(0)));

    let accurate = |accuracy| with(position(0), |p| p.accuracy = accuracy);
    assert!(filtered(&[("filter.accuracy", "50")], None, accurate(50.5)));
    assert!(!filtered(&[("filter.accuracy", "50")], None, accurate(50.0)));

    let approximate = || with(position(0), |p| p.set(Position::KEY_APPROXIMATE, true));
    assert!(filtered(&[("filter.approximate", "true")], None, approximate()));
    assert!(!filtered(&[], None, approximate()));
}

#[test]
fn filters_for_time() {
    assert!(filtered(&[], None, position(86_401)));
    assert!(!filtered(&[], None, position(86_400)));
    assert!(!filtered(&[("filter.future", "0")], None, position(999_999)));
    assert!(filtered(&[("filter.past", "60")], None, position(-61)));
    assert!(!filtered(&[("filter.past", "60")], None, position(-60)));
    // Either time counts.
    let future_device = with(position(0), |p| p.device_time = Some(Date::new(NOW + 90_000_000)));
    assert!(filtered(&[], None, future_device));
}

#[test]
fn filters_for_excessive_data() {
    let duplicate = [("filter.duplicate", "true")];
    assert!(!filtered(&duplicate, None, position(0)));
    // The chain itself adds the distance before the filter, so the last position needs one as well.
    let known = || with(position(0), |p| (p.set("distance", 0.0), p.set("totalDistance", 0.0)).0);
    assert!(filtered(&duplicate, Some(known()), position(0)));
    assert!(!filtered(&duplicate, Some(known()), position(1)));
    assert!(!filtered(&duplicate, Some(known()), with(position(0), |p| p.set("batteryLevel", 50))));

    assert!(filtered(&[("filter.static", "true")], None, moving(0, 0.0)));
    assert!(!filtered(&[("filter.static", "true")], None, moving(0, 0.1)));

    let north = |seconds, latitude| with(position(seconds), |p| p.latitude = latitude);
    assert!(filtered(&[("filter.distance", "50")], Some(position(0)), north(60, 10.0001)));
    assert!(!filtered(&[("filter.distance", "50")], Some(position(0)), north(60, 10.01)));
    assert!(!filtered(&[("filter.distance", "50")], None, position(0)));

    // 1.1 km in a minute are 36 knots.
    assert!(filtered(&[("filter.maxSpeed", "35")], Some(position(0)), north(60, 10.01)));
    assert!(!filtered(&[("filter.maxSpeed", "37")], Some(position(0)), north(60, 10.01)));
    assert!(!filtered(&[("filter.maxSpeed", "1")], Some(position(0)), north(0, 10.01)));

    let period = [("filter.minPeriod", "30")];
    assert!(filtered(&period, Some(position(0)), position(29)));
    assert!(!filtered(&period, Some(position(0)), position(30)));
    assert!(!filtered(&period, Some(position(0)), position(0)));
    assert!(!filtered(&period, Some(position(0)), position(-5)));
}

#[test]
fn skip_limit_and_attributes_let_positions_through() {
    let settings = [("filter.static", "true"), ("filter.skipLimit", "600"), ("filter.skipAttributes", "alarm io1,x")];
    let last = || with(position(0), |p| (p.set("io1", 1), p.set("x", 2.0)).0);
    assert!(filtered(&settings, Some(last()), position(600)));
    assert!(!filtered(&settings, Some(last()), position(601)));
    let next = |name: &'static str, value: Value| with(position(60), |p| p.set(name, value));
    assert!(filtered(&settings, Some(last()), next("io1", Value::Int(1))));
    assert!(!filtered(&settings, Some(last()), next("io1", Value::Int(2))));
    // Java compares boxed values, so another type is another value.
    assert!(!filtered(&settings, Some(last()), next("io1", Value::Long(1))));
    assert!(!filtered(&settings, Some(last()), next("alarm", Value::String("sos".into()))));
    assert!(filtered(&settings, Some(last()), next("other", Value::Int(1))));
}

#[test]
fn daily_limits() {
    let limited = |settings: &[(&str, &str)], today, total, last: Option<Position>| {
        let world = World { stored_today: today, stored_today_total: total, ..World::new(settings) };
        if let Some(last) = last {
            world.set_last(last);
        }
        feed(&Arc::new(world), position(60)).filtered
    };
    let device = ("filter.dailyLimit", "10");
    assert!(!limited(&[device], 9, 0, None));
    assert!(limited(&[device], 10, 0, None));
    let global = ("filter.globalDailyLimit", "100");
    assert!(!limited(&[global], 0, 99, None));
    assert!(limited(&[global], 0, 100, None));
    let interval = ("filter.dailyLimitInterval", "60");
    assert!(!limited(&[device, interval], 10, 0, Some(position(0))));
    assert!(limited(&[device, interval], 10, 0, Some(position(1))));
}

#[test]
fn calendar_filter() {
    let run = |calendar_id, settings: &[(&str, &str)]| {
        let world = World { calendars: vec![mondays(1), long_ago(2)], ..World::new(settings) };
        world.change_device(|device| device.calendar_id = calendar_id);
        feed(&Arc::new(world), position(0)).filtered
    };
    let on = [("filter.calendar", "true")];
    assert!(!run(1, &on));
    assert!(run(2, &on));
    assert!(!run(0, &on));
    assert!(!run(2, &[]));
}

#[test]
fn filtering_can_be_switched_off() {
    assert!(!filtered(&[("filter.enable", "false"), ("filter.static", "true")], None, position(999_999)));
}

#[test]
fn a_filtered_position_changes_nothing() {
    let world = Arc::new(World::new(&[("filter.static", "true")]));
    let outcome = feed(&world, with(position(0), |p| p.set(Position::KEY_RESULT, "ok")));
    assert!(outcome.filtered && !outcome.latest && outcome.events.is_empty() && outcome.changes.is_empty());
}

#[test]
fn settings_come_from_device_groups_server_and_configuration() {
    let speeds = |change: &dyn Fn(&mut World)| {
        let mut world = World::new(&[("filter.accuracy", "40")]);
        world.groups = vec![
            Group { id: 1, group_id: 2, ..Default::default() },
            Group { id: 2, group_id: 3, ..Default::default() },
            Group { id: 3, group_id: 4, ..Default::default() },
            Group { id: 4, ..Default::default() },
        ];
        world.change_device(|device| device.group_id = 1);
        change(&mut world);
        let world = Arc::new(world);
        let passes = |accuracy| !feed(&world, with(position(0), |p| p.accuracy = accuracy)).filtered;
        (1..).map(|step| step as f64 * 10.0).take_while(|accuracy| passes(*accuracy)).last()
    };
    assert_eq!(speeds(&|_| {}), Some(40.0));
    // The third group still counts, the fourth is too far up. The server is not asked for this setting.
    assert_eq!(speeds(&|world| world.groups[3].set("filter.accuracy", 90)), Some(40.0));
    assert_eq!(speeds(&|world| world.server.set("filter.accuracy", 90)), Some(40.0));
    assert_eq!(speeds(&|world| world.groups[2].set("filter.accuracy", 30)), Some(30.0));
    let device_wins = |world: &mut World| {
        world.groups[0].set("filter.accuracy", 30);
        world.change_device(|device| device.set("filter.accuracy", "20"));
    };
    assert_eq!(speeds(&device_wins), Some(20.0));
}

// Attributes

fn attribute(id: i64, name: &str, expression: &str, kind: &str, priority: i32) -> Attribute {
    Attribute {
        id,
        attribute: Some(name.into()),
        expression: Some(expression.into()),
        kind: Some(kind.into()),
        priority,
        ..Default::default()
    }
}

fn computed(attributes: Vec<Attribute>, next: Position) -> Position {
    feed(&Arc::new(World { attributes, ..World::new(&[]) }), next).position
}

#[test]
fn computed_attributes_by_type() {
    let next = with(position(0), |p| (p.set("adc1", 128), p.set("old", 1), p.speed = 5.0).2);
    let result = computed(
        vec![
            attribute(1, "number", "adc1 * 2", "number", 0),
            attribute(2, "boolean", "adc1 > 100", "boolean", 0),
            attribute(3, "string", "adc1 / 2.0", "string", 0),
            attribute(4, "old", "null", "string", 0),
            attribute(5, "wrongNumber", "'x'", "number", 0),
            attribute(6, "wrongBoolean", "1", "boolean", 0),
            attribute(7, "broken", "adc1 +", "number", 0),
            attribute(8, "missing", "adc7", "number", 0),
        ],
        next,
    );
    assert_eq!(result.attributes.get("number"), Some(&Value::Int(256)));
    assert_eq!(result.attributes.get("boolean"), Some(&Value::Bool(true)));
    assert_eq!(result.attributes.get("string"), Some(&Value::String("64.0".into())));
    for name in ["old", "wrongNumber", "wrongBoolean", "broken", "missing"] {
        assert!(!result.has_attribute(name), "{name}");
    }
}

#[test]
fn computed_attributes_change_fields() {
    let result = computed(
        vec![
            attribute(1, "valid", "false", "boolean", 0),
            attribute(2, "latitude", "latitude + 1", "number", 0),
            attribute(3, "longitude", "300", "number", 0),
            attribute(4, "speed", "100", "number", 0),
        ],
        position(0),
    );
    // An impossible longitude ends the step, as Java's exception does.
    assert_eq!((result.valid, result.latitude, result.longitude, result.speed), (false, 11.0, 10.0, 0.0));
    let result = computed(
        vec![
            attribute(1, "address", "'Street ' + 1", "string", 0),
            attribute(2, "altitude", "1", "number", 0),
            attribute(3, "course", "2.5", "number", 0),
            attribute(4, "accuracy", "3L", "number", 0),
            attribute(5, "valid", "'no'", "boolean", 0),
        ],
        position(0),
    );
    assert_eq!(result.address.as_deref(), Some("Street 1"));
    assert_eq!((result.altitude, result.course, result.accuracy, result.valid), (1.0, 2.5, 3.0, true));
}

#[test]
fn computed_attributes_run_by_priority() {
    let append =
        |id, letter: &str, priority| attribute(id, "log", &format!("(log ?? '') + '{letter}'"), "string", priority);
    let result = computed(
        vec![append(1, "a", 1), append(2, "b", 5), append(3, "c", -5), append(4, "d", -1), append(5, "e", 0)],
        position(0),
    );
    assert_eq!(result.get_string("log").as_deref(), Some("dcbae"));

    // Early attributes run before the filter, the others after it.
    let run = |priority| {
        let attributes = vec![attribute(1, "valid", "false", "boolean", priority)];
        feed(&Arc::new(World { attributes, ..World::new(&[("filter.invalid", "true")]) }), position(0)).filtered
    };
    assert!(run(-1));
    assert!(!run(0));
}

#[test]
fn computed_attributes_see_device_and_last_position() {
    let expressions = || {
        vec![
            attribute(1, "device", "tankSize ?: 'none'", "string", 0),
            attribute(2, "last", "(lastSpeed ?: 'none') + '/' + (lastFuel ?: 'none')", "string", 0),
        ]
    };
    let run = |settings: &[(&str, &str)]| {
        let world = Arc::new(World { attributes: expressions(), ..World::new(settings) });
        world.change_device(|device| device.set("tankSize", 60));
        world.set_last(with(position(0), |p| (p.speed = 7.0, p.set("fuel", 30)).1));
        let result = feed(&world, position(60)).position;
        (result.get_string("device").unwrap(), result.get_string("last").unwrap())
    };
    assert_eq!(run(&[]), ("none".into(), "none/none".into()));
    let settings = [
        ("processing.computedAttributes.deviceAttributes", "true"),
        ("processing.computedAttributes.lastAttributes", "true"),
    ];
    assert_eq!(run(&settings), ("60".into(), "7.0/30".into()));
}

#[test]
fn geofences_of_a_position() {
    let circle = |id, area: &str| Geofence { id, area: Some(area.into()), ..Default::default() };
    let run = |geofences: Vec<Geofence>, next: Position| {
        feed(&Arc::new(World { geofences, ..World::new(&[]) }), next).position.geofence_ids
    };
    let around = || circle(7, "CIRCLE (10 10, 100)");
    let elsewhere = || circle(5, "CIRCLE (20 20, 100)");
    let polygon = || circle(3, "POLYGON ((9 9, 9 11, 11 11, 11 9))");
    assert_eq!(run(vec![around(), elsewhere(), polygon()], position(0)), Some(vec![3, 7]));
    assert_eq!(run(vec![elsewhere()], position(0)), None);
    // As in Traccar, one unreadable area fails the step for the device.
    assert_eq!(run(vec![around(), circle(9, "CIRCLE")], position(0)), None);
}

#[test]
fn geocoder() {
    let run = |settings: &[(&str, &str)], address: Option<&str>| {
        let world = Arc::new(World::new(settings));
        let available = Available { geocoder: true, ..Default::default() };
        let services = Arc::new(Services { available, address: address.map(str::to_owned), ..Default::default() });
        let near = with(position(60), |p| p.latitude = 10.0001);
        let far = with(position(120), |p| p.latitude = 10.1);
        let addresses: Vec<_> = [position(0), near, far]
            .into_iter()
            .map(|next| feed_with(&world, &services, next).position.address)
            .collect();
        (services.asked().len(), addresses[0].clone())
    };
    let street = Some("Street 1".to_owned());
    assert_eq!(run(&[], Some("Street 1")), (0, None));
    let on = ("geocoder.ignorePositions", "false");
    assert_eq!(run(&[on], Some("Street 1")), (3, street.clone()));
    assert_eq!(run(&[on, ("geocoder.reuseDistance", "50")], Some("Street 1")), (2, street));
    assert_eq!(run(&[on], None), (3, None));
}

#[test]
fn speed_limit_lookup() {
    let run = |limit| {
        let available = Available { speed_limit: true, ..Default::default() };
        let services = Arc::new(Services { available, limit, ..Default::default() });
        let result = feed_with(&Arc::new(World::new(&[])), &services, position(0)).position;
        result.attributes.get(Position::KEY_SPEED_LIMIT).cloned()
    };
    assert_eq!(run(Some(27.0)), Some(Value::Double(27.0)));
    assert_eq!(run(None), None);
}

#[test]
fn motion() {
    let run = |settings: &[(&str, &str)], next| {
        feed(&Arc::new(World::new(settings)), next).position.attributes.get(Position::KEY_MOTION).cloned()
    };
    assert_eq!(run(&[], position(0)), Some(Value::Bool(false)));
    assert_eq!(run(&[], moving(0, 0.02)), Some(Value::Bool(true)));
    assert_eq!(run(&[("event.motion.speedThreshold", "5")], moving(0, 5.0)), Some(Value::Bool(false)));
    let reported = with(position(0), |p| p.set(Position::KEY_MOTION, true));
    assert_eq!(run(&[], reported), Some(Value::Bool(true)));
}

#[test]
fn business_calendar() {
    let run = |calendar_id, next| {
        let world = World { calendars: vec![mondays(1), long_ago(2)], ..World::new(&[]) };
        world.change_device(|device| device.calendar_id = calendar_id);
        feed(&Arc::new(world), next).position.attributes.get(Position::KEY_BUSINESS).cloned()
    };
    assert_eq!(run(0, position(0)), None);
    assert_eq!(run(1, position(0)), Some(Value::Bool(true)));
    assert_eq!(run(2, position(0)), Some(Value::Bool(false)));
    assert_eq!(run(2, with(position(0), |p| p.set(Position::KEY_BUSINESS, true))), Some(Value::Bool(true)));
}

#[test]
fn linked_driver() {
    let run = |settings: &[(&str, &str)], next| {
        let driver = |id, unique_id: &str| Driver { id, unique_id: unique_id.into(), ..Default::default() };
        let world = World { drivers: vec![driver(8, "B"), driver(4, "A")], ..World::new(settings) };
        feed(&Arc::new(world), next).position.get_string(Position::KEY_DRIVER_UNIQUE_ID)
    };
    let on = [("processing.useLinkedDriver", "true")];
    assert_eq!(run(&[], position(0)), None);
    assert_eq!(run(&on, position(0)).as_deref(), Some("A"));
    let reported = with(position(0), |p| p.set(Position::KEY_DRIVER_UNIQUE_ID, "C"));
    assert_eq!(run(&on, reported).as_deref(), Some("C"));
}

#[test]
fn copied_attributes() {
    let run = |settings: &[(&str, &str)]| {
        let world = Arc::new(World::new(settings));
        world.set_last(with(position(0), |p| (p.set("a", 1), p.set("b", 2), p.set("c", 3)).0));
        let next = feed(&world, with(position(60), |p| p.set("b", 9))).position;
        ["a", "b", "c"].map(|name| next.attributes.get(name).and_then(Value::as_i64))
    };
    let on = ("processing.copyAttributes.enable", "true");
    assert_eq!(run(&[on]), [None, Some(9), None]);
    assert_eq!(run(&[on, ("processing.copyAttributes", "a b,x")]), [Some(1), Some(9), None]);
    assert_eq!(run(&[("processing.copyAttributes", "a")]), [None, Some(9), None]);
}

#[test]
fn engine_hours() {
    let run = |last: Option<(bool, i64)>, ignition: bool, reported: Option<i64>| {
        let world = Arc::new(World::new(&[]));
        if let Some((ignition, hours)) = last {
            world.set_last(with(position(0), |p| {
                p.set(Position::KEY_IGNITION, ignition);
                p.set(Position::KEY_HOURS, hours);
            }));
        }
        let next = with(position(60), |p| {
            p.set(Position::KEY_IGNITION, ignition);
            p.set(Position::KEY_HOURS, reported);
        });
        feed(&world, next).position.attributes.get(Position::KEY_HOURS).and_then(Value::as_i64)
    };
    assert_eq!(run(None, true, None), None);
    assert_eq!(run(Some((true, 1000)), true, None), Some(61_000));
    assert_eq!(run(Some((true, 1000)), false, None), Some(1000));
    assert_eq!(run(Some((false, 0)), true, None), None);
    assert_eq!(run(Some((true, 1000)), true, Some(5)), Some(5));
}
