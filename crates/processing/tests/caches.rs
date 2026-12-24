//! What a server keeps between positions: history, buffering, settings and preferences.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{DEVICE, NOW, World, position, with};
use fleet_core::config::Config;
use fleet_core::date::{Date, TimeZone};
use fleet_core::model::Position;
use fleet_processing::buffering::Buffering;
use fleet_processing::helper;
use fleet_processing::history::{PositionHistory, track_duration};
use fleet_processing::model::{Server, User};
use fleet_processing::settings::device_password;

fn numbered(seconds: i64, id: i64) -> Arc<Position> {
    Arc::new(with(position(seconds), |p| p.id = id))
}

fn track(history: &PositionHistory) -> Vec<i64> {
    history.track().iter().map(|position| position.id).collect()
}

/// `CacheManagerTest.testReplacePositionWithSameFixTime`, and older positions.
#[test]
fn history_keeps_the_latest_position() {
    let mut history = PositionHistory::default();
    history.update(numbered(0, 1), Some(60_000));
    history.update(numbered(0, 2), Some(60_000));
    assert_eq!(history.latest().map(|position| position.id), Some(2));
    assert_eq!(track(&history), [2]);
    history.update(numbered(-10, 3), Some(60_000));
    assert_eq!(track(&history), [2]);
    let received_earlier = with(position(0), |p| p.server_time = Some(Date::new(NOW - 5000)));
    assert!(!history.append(Arc::new(received_earlier)));
}

#[test]
fn history_keeps_one_position_before_the_duration() {
    let mut history = PositionHistory::default();
    for step in 0..6 {
        history.update(numbered(step * 30, step), Some(60_000));
    }
    // 30 s apart: position 3 is a minute old, and is the last one that is still needed.
    assert_eq!(track(&history), [3, 4, 5]);
    history.update(numbered(1000, 6), Some(60_000));
    assert_eq!(track(&history), [5, 6]);
    history.update(numbered(1010, 7), None);
    assert_eq!(track(&history), [7]);
}

#[test]
fn history_duration() {
    let duration = |settings: &[(&str, &str)]| track_duration(&World::new(settings), DEVICE).unwrap();
    assert_eq!(duration(&[]), Some(180_000));
    assert_eq!(duration(&[("report.trip.minDuration", "10")]), Some(10_000));
    assert_eq!(duration(&[("report.trip.newLogic", "false")]), None);
    assert!(track_duration(&World::new(&[]), 99).is_err());
}

fn ids(released: Vec<(Position, ())>) -> Vec<i64> {
    released.into_iter().map(|(position, ())| position.id).collect()
}

fn accept(buffer: &mut Buffering<()>, seconds: i64, id: i64, now: Instant) {
    assert!(buffer.accept((*numbered(seconds, id)).clone(), (), now).is_none());
}

#[test]
fn buffering_restores_the_order() {
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let mut buffer = Buffering::with_threshold(Duration::from_millis(1000));
    accept(&mut buffer, 20, 2, start);
    accept(&mut buffer, 10, 1, after(500));
    accept(&mut buffer, 30, 3, after(700));
    // Position 1 came in between, so 2 waits as long as 1.
    assert_eq!(buffer.next_release(), Some(after(1500)));
    assert!(buffer.release(after(1499)).is_empty());
    assert_eq!(ids(buffer.release(after(1500))), [1, 2]);
    assert_eq!(buffer.next_release(), Some(after(1700)));
    assert_eq!(ids(buffer.drain()), [3]);
    assert_eq!(buffer.next_release(), None);
}

#[test]
fn buffering_treats_devices_apart() {
    let start = Instant::now();
    let mut buffer = Buffering::with_threshold(Duration::from_millis(1000));
    accept(&mut buffer, 20, 1, start);
    let other = with(position(10), |p| (p.device_id, p.id) = (2, 2));
    buffer.accept(other, (), start + Duration::from_millis(500));
    assert_eq!(ids(buffer.release(start + Duration::from_millis(1000))), [1]);
}

#[test]
fn buffering_can_be_off() {
    let mut config = Config::new();
    config.set("server.buffering.threshold", "0");
    let mut buffer = Buffering::new(&config);
    assert!(buffer.accept(position(0), (), Instant::now()).is_some());
    assert!(Buffering::new(&Config::new()).accept(position(0), (), Instant::now()).is_none());
}

#[test]
fn device_passwords() {
    let mut world = World::new(&[("watch.devicePassword", "protocol")]);
    let password = |world: &World, protocol, default| device_password(world, DEVICE, protocol, default).unwrap();
    assert_eq!(password(&world, Some("watch"), Some("default")).as_deref(), Some("protocol"));
    assert_eq!(password(&world, Some("h02"), Some("default")).as_deref(), Some("default"));
    assert_eq!(password(&world, None, None), None);
    world.server.set("devicePassword", "server");
    assert_eq!(password(&world, None, None), None);
    world.change_device(|device| device.set("devicePassword", "own"));
    assert_eq!(password(&world, Some("watch"), None).as_deref(), Some("own"));
}

#[test]
fn preferences() {
    let (mut server, mut user) = (Server::default(), User::default());
    assert_eq!(helper::distance_unit(&server, &user), "km");
    assert_eq!(helper::speed_unit(&server, &user), "kn");
    assert_eq!(helper::volume_unit(&server, &user), "ltr");
    assert_eq!(helper::time_zone(&server, &user), TimeZone::UTC);
    assert_eq!(helper::language(&server, &user), None);
    server.set("speedUnit", "kmh");
    assert_eq!(helper::speed_unit(&server, &user), "kmh");
    user.set("speedUnit", "mph");
    user.set("timezone", "Asia/Tokyo");
    assert_eq!(helper::speed_unit(&server, &user), "mph");
    assert_eq!(helper::time_zone(&server, &user), TimeZone::get("Asia/Tokyo"));
    server.force_settings = true;
    assert_eq!(helper::speed_unit(&server, &user), "kmh");
    assert_eq!(helper::time_zone(&server, &user), TimeZone::get("Asia/Tokyo"));
}

#[test]
fn user_defaults() {
    let world = World::new(&[("users.defaultDeviceLimit", "7"), ("users.defaultExpirationDays", "2")]);
    let mut user = User::default();
    helper::set_user_defaults(&mut user, &world.config);
    assert_eq!((user.device_limit, user.expiration_time), (7, Some(Date::new(NOW + 2 * 86_400_000))));
    let mut user = User::default();
    helper::set_user_defaults(&mut user, &Config::new());
    assert_eq!((user.device_limit, user.expiration_time), (-1, None));
}

#[test]
fn travelled_distance() {
    let at = |total, odometer: Option<i64>| {
        with(position(0), |p| (p.set("totalDistance", total), p.set("odometer", odometer)).0)
    };
    let (first, last) = (at(100, Some(5000)), at(350, Some(5100)));
    assert_eq!(helper::travelled_distance(&first, &last, true), 100.0);
    assert_eq!(helper::travelled_distance(&first, &last, false), 250.0);
    assert_eq!(helper::travelled_distance(&at(100, None), &last, true), 250.0);
}
