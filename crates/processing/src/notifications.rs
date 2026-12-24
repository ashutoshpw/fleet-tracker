// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Which users hear about an event, and through which channels.

use std::sync::Arc;

use anyhow::Result;
use fleet_core::date::Date;
use fleet_core::java;
use fleet_core::keys;
use fleet_core::model::Position;
use tracing::{info, warn};

use crate::directory::{Directory, Lookups};
use crate::java_order;
use crate::model::{Event, Notification, User};

/// One notification of an event. Send it to every user through every notificator.
#[derive(Clone, Debug)]
pub struct Delivery {
    pub notification: Arc<Notification>,
    /// Without blocked and disabled users. May be empty.
    pub users: Vec<Arc<User>>,
    /// Channels that `notificator.types` enables, such as `web` and `mail`.
    pub notificators: Vec<String>,
}

/// Java `NotificationManager.updateEvent`, up to the sending. Call it for every stored event.
///
/// The result is empty for an event older than `notificator.timeThreshold`. `_position` is the position that
/// the event is reported with, if any.
pub fn recipients(event: &Event, _position: Option<&Position>, directory: &dyn Directory) -> Vec<Delivery> {
    let config = directory.config();
    let time = event.event_time.unwrap_or(Date::new(0));
    if Date::now().millis() - time.millis() > config.get_i64(&keys::NOTIFICATOR_TIME_THRESHOLD) {
        info!(device = event.device_id, "Skipping notifications for old event");
        return Vec::new();
    }
    let blocked = config.get_string(&keys::NOTIFICATION_BLOCK_USERS).unwrap_or_default();
    let blocked: Vec<i64> = blocked.split(',').filter_map(|id| id.parse().ok()).collect();
    let enabled = config.get_string(&keys::NOTIFICATOR_TYPES).unwrap_or_default();
    let enabled = java::split(&enabled, ",");

    let mut notifications = directory.device_notifications(event.device_id);
    notifications.sort_by_key(|notification| notification.id);
    notifications.retain(|notification| match matches(notification, event, time, directory) {
        Ok(matches) => matches,
        Err(error) => {
            warn!(notification = notification.id, "Notification rule is not readable: {error:#}");
            false
        }
    });

    let deliveries = notifications.into_iter().map(|notification| {
        let mut users = directory.notification_users(notification.id, event.device_id);
        users.sort_by_key(|user| user.id);
        users.retain(|user| {
            let allowed = !user.disabled && !blocked.contains(&user.id);
            if !allowed {
                info!(user = user.id, "User notification blocked");
            }
            allowed
        });
        let notificators = notificators(&notification, &enabled);
        Delivery { notification, users, notificators }
    });
    deliveries.collect()
}

fn matches(notification: &Notification, event: &Event, time: Date, directory: &dyn Directory) -> Result<bool> {
    if notification.kind.as_deref() != Some(&event.kind) {
        return Ok(false);
    }
    if event.kind == Event::TYPE_ALARM {
        let alarm = event.get_string(Position::KEY_ALARM);
        let alarms = notification.get_string("alarms");
        if !alarms
            .is_some_and(|alarms| java::split(&alarms, ",").into_iter().any(|name| Some(name) == alarm.as_deref()))
        {
            return Ok(false);
        }
    }
    if let Some(ids) = notification.get_string("geofenceIds") {
        let ids = java::split(&ids, ",").into_iter().map(java::parse_long).collect::<Result<Vec<_>>>()?;
        if !ids.contains(&event.geofence_id) {
            return Ok(false);
        }
    }
    let calendar_id = notification.calendar_id;
    let calendar = if calendar_id != 0 { directory.calendar(calendar_id) } else { None };
    calendar.map_or(Ok(true), |calendar| calendar.check_moment(time))
}

fn notificators(notification: &Notification, enabled: &[&str]) -> Vec<String> {
    let names = notification.notificators.as_deref().unwrap_or_default();
    let names = java_order::grown_string_set(java::split(names, ",").into_iter().map(str::trim));
    let usable = names.into_iter().filter(|name| {
        let usable = enabled.contains(name);
        if !usable && !name.is_empty() {
            warn!(notification = notification.id, "Notificator {name} is not enabled");
        }
        usable
    });
    usable.map(str::to_owned).collect()
}

/// Fills in the address of a position that is about to be mentioned in a notification, when
/// `geocoder.onRequest` is on. Call it when `recipients` returned anything, even without users.
pub async fn resolve_address(position: &mut Position, directory: &dyn Directory, lookups: &dyn Lookups) {
    if position.address.is_some()
        || !lookups.available().geocoder
        || !directory.config().get_bool(&keys::GEOCODER_ON_REQUEST)
    {
        return;
    }
    match lookups.address(position.latitude, position.longitude).await {
        Ok(address) => position.address = Some(address),
        Err(error) => warn!("Geocoding failed: {error:#}"),
    }
}
