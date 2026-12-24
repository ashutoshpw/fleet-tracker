//! Which notifications match an event, who gets them, and how.

mod common;

use std::sync::Arc;

use common::{NOW, Services, World, long_ago, mondays, position, with};
use fleet_core::date::Date;
use fleet_processing::Available;
use fleet_processing::model::{Event, Notification, User};
use fleet_processing::notifications::{Delivery, recipients, resolve_address};

fn notification(id: i64, kind: &str) -> Notification {
    Notification { id, kind: Some(kind.into()), notificators: Some("web,mail".into()), ..Default::default() }
}

fn event(kind: &str) -> Event {
    Event { kind: kind.into(), device_id: 1, event_time: Some(Date::new(NOW)), ..Default::default() }
}

fn world(settings: &[(&str, &str)], notifications: Vec<Notification>) -> World {
    let user = |id| User { id, ..Default::default() };
    World { notifications, users: vec![user(2), user(1)], ..World::new(settings) }
}

fn matching(world: &World, event: &Event) -> Vec<i64> {
    recipients(event, None, world).iter().map(|delivery| delivery.notification.id).collect()
}

fn with_attribute(mut notification: Notification, name: &str, value: &str) -> Notification {
    notification.set(name, value);
    notification
}

#[test]
fn type_must_match() {
    let world =
        world(&[], vec![notification(3, "geofenceExit"), notification(2, "ignitionOn"), notification(1, "ignitionOn")]);
    assert_eq!(matching(&world, &event("ignitionOn")), [1, 2]);
    assert!(matching(&world, &event("ignitionOff")).is_empty());
}

#[test]
fn alarms_must_be_listed() {
    let list = |id, alarms| with_attribute(notification(id, "alarm"), "alarms", alarms);
    let world = world(&[], vec![list(1, "sos,general"), list(2, "general"), list(3, "sosX"), notification(4, "alarm")]);
    let mut alarm = event("alarm");
    alarm.set("alarm", "sos");
    assert_eq!(matching(&world, &alarm), [1]);
    assert!(matching(&world, &event("alarm")).is_empty());
}

#[test]
fn geofences_can_be_listed() {
    let list = |id, geofences| with_attribute(notification(id, "geofenceEnter"), "geofenceIds", geofences);
    let world = world(&[], vec![list(1, "7,8"), list(2, "9"), notification(3, "geofenceEnter"), list(4, "x,7")]);
    let enter = Event { geofence_id: 7, ..event("geofenceEnter") };
    assert_eq!(matching(&world, &enter), [1, 3]);
}

#[test]
fn calendars_limit_notifications() {
    let during = |id, calendar_id| Notification { calendar_id, ..notification(id, "media") };
    let mut world = world(&[], vec![during(1, 1), during(2, 2), during(3, 0), during(4, 99)]);
    world.calendars = vec![mondays(1), long_ago(2)];
    assert_eq!(matching(&world, &event("media")), [1, 3, 4]);
    // The time of the event counts, not the current time.
    let sunday = Event { event_time: Some(Date::new(NOW - 600_000 - 4 * 3_600_000)), ..event("media") };
    world.config.set("notificator.timeThreshold", "100000000");
    assert_eq!(matching(&world, &sunday), [3, 4]);
}

#[test]
fn old_events_are_silent() {
    let world = |settings: &[(&str, &str)]| world(settings, vec![notification(1, "media")]);
    let old = |millis| Event { event_time: Some(Date::new(NOW - millis)), ..event("media") };
    assert_eq!(matching(&world(&[]), &old(900_000)), [1]);
    assert!(matching(&world(&[]), &old(900_001)).is_empty());
    assert!(matching(&world(&[("notificator.timeThreshold", "1000")]), &old(1001)).is_empty());
}

fn users(delivery: &Delivery) -> Vec<i64> {
    delivery.users.iter().map(|user| user.id).collect()
}

#[test]
fn blocked_and_disabled_users_hear_nothing() {
    let deliveries = recipients(&event("media"), None, &world(&[], vec![notification(1, "media")]));
    assert_eq!(users(&deliveries[0]), [1, 2]);

    let blocking = world(&[("notification.block.users", "2,5")], vec![notification(1, "media")]);
    assert_eq!(users(&recipients(&event("media"), None, &blocking)[0]), [1]);

    let mut world = world(&[], vec![notification(1, "media")]);
    world.users.iter_mut().for_each(|user| user.disabled = user.id == 1);
    assert_eq!(users(&recipients(&event("media"), None, &world)[0]), [2]);
}

#[test]
fn only_enabled_notificators_are_used() {
    let run = |settings: &[(&str, &str)], names: Option<&str>| {
        let notification = Notification { notificators: names.map(str::to_owned), ..notification(1, "media") };
        recipients(&event("media"), None, &world(settings, vec![notification])).remove(0).notificators
    };
    assert_eq!(run(&[], Some("web,mail")), ["mail", "web"]);
    assert_eq!(run(&[], Some("web, sms ,mail,web")), ["mail", "web"]);
    assert_eq!(run(&[("notificator.types", "sms,web")], Some("web,sms,mail")), ["web", "sms"]);
    assert!(run(&[], None).is_empty());
    assert!(run(&[], Some("")).is_empty());
}

#[test]
fn addresses_on_request() {
    let run = |settings: &[(&str, &str)], geocoder, known: Option<&str>| {
        let services = Services {
            available: Available { geocoder, ..Default::default() },
            address: Some("Street 1".into()),
            ..Default::default()
        };
        let mut position = with(position(0), |p| p.address = known.map(str::to_owned));
        let world = Arc::new(World::new(settings));
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        runtime.block_on(resolve_address(&mut position, &*world, &services));
        position.address
    };
    assert_eq!(run(&[], true, None).as_deref(), Some("Street 1"));
    assert_eq!(run(&[], true, Some("Known")).as_deref(), Some("Known"));
    assert_eq!(run(&[], false, None), None);
    assert_eq!(run(&[("geocoder.onRequest", "false")], true, None), None);
}
