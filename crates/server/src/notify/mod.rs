// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0.
// Modified: rewritten in Rust; other channels than browsers and commands go through the outbox.

//! What happens with an event: who hears about it, and how.

mod outbox;
mod text;

use std::sync::Arc;

use anyhow::Result;
use fleet_core::model::Position;
use fleet_processing::directory::Directory as _;
use fleet_processing::model::{Event, Notification, User};
use fleet_processing::notifications::{Delivery, recipients, resolve_address};
use serde_json::json;

use crate::app::Core;
use crate::db::OutboxRow;
use text::Subject;

const REQUESTED: &str = "fleet/notification.requested";
const WEB: &str = "web";
const COMMAND: &str = "command";
/// Channels that Traccar knows.
pub const NOTIFICATORS: &str = "web,mail,command,sms,firebase,traccar,telegram,whatsapp,pushover";

/// An event with its ID and everything that has to be sent once it is stored.
#[derive(Debug)]
pub struct PreparedEvent {
    pub event: Event,
    pub outbox: Vec<OutboxRow>,
    position: Option<Arc<Position>>,
    /// Copies for browsers, with the text in the language of each user.
    web: Vec<(i64, Event)>,
    /// Saved commands to send to the device.
    commands: Vec<i64>,
}

impl Core {
    /// Finds out who hears about events. May look up the address of the position for them.
    pub async fn prepare_events(
        &self,
        tenant: i64,
        events: Vec<Event>,
        mut position: Option<&mut Position>,
    ) -> Result<Vec<PreparedEvent>> {
        let ids = self.ingest.event_ids.take(events.len()).await?;
        let mut prepared = Vec::with_capacity(events.len());
        for (mut event, id) in events.into_iter().zip(ids) {
            event.id = id;
            let deliveries = recipients(&event, position.as_deref(), &*self.cache);
            if let Some(position) = position.as_deref_mut().filter(|_| !deliveries.is_empty()) {
                resolve_address(position, &*self.cache, &*self.lookups).await;
            }
            tracing::debug!(device_id = event.device_id, kind = event.kind, notifications = deliveries.len(), "event");
            prepared.push(self.prepare_event(tenant, event, position.as_deref(), &deliveries));
        }
        Ok(prepared)
    }

    fn prepare_event(
        &self,
        tenant: i64,
        event: Event,
        position: Option<&Position>,
        deliveries: &[Delivery],
    ) -> PreparedEvent {
        let mut prepared = PreparedEvent {
            outbox: Vec::new(),
            position: position.filter(|_| self.forwards_events()).cloned().map(Arc::new),
            web: Vec::new(),
            commands: Vec::new(),
            event,
        };
        for Delivery { notification, users, notificators } in deliveries {
            if users.is_empty() {
                continue;
            }
            let mut others = Vec::new();
            for notificator in notificators {
                match notificator.as_str() {
                    WEB => prepared.web.extend(self.web_events(&prepared.event, position, users)),
                    COMMAND if notification.command_id > 0 => {
                        // Once for every user, as in Traccar.
                        prepared.commands.extend(users.iter().map(|_| notification.command_id));
                    }
                    COMMAND => tracing::warn!(notification = notification.id, "saved command not provided"),
                    other => others.push(other),
                }
            }
            if !others.is_empty() && self.inngest.is_some() {
                prepared.outbox.push(request(tenant, &prepared.event, position, notification, users, &others));
            }
        }
        prepared
    }

    /// Java `NotificatorWeb`.
    fn web_events(&self, event: &Event, position: Option<&Position>, users: &[Arc<User>]) -> Vec<(i64, Event)> {
        let Some(device) = self.cache.device(event.device_id) else { return Vec::new() };
        let server = self.cache.server(event.device_id);
        let geofence = self.cache.geofence(event.geofence_id);
        let maintenances = self.cache.device_maintenances(event.device_id);
        let driver_id = event
            .get_string(Position::KEY_DRIVER_UNIQUE_ID)
            .or_else(|| position?.get_string(Position::KEY_DRIVER_UNIQUE_ID));
        let drivers = self.cache.device_drivers(event.device_id);
        let subject = Subject {
            server: server.as_deref(),
            device: &device,
            event,
            position,
            geofence: geofence.as_deref(),
            maintenance: maintenances.iter().find(|item| item.id == event.maintenance_id).map(|item| &**item),
            driver: drivers.iter().find(|driver| Some(&driver.unique_id) == driver_id.as_ref()).map(|item| &**item),
        };
        // Formatting is wasted on users without an open browser.
        let users = users.iter().filter(|user| self.hub.is_connected(user.id));
        users
            .filter_map(|user| match text::digest(&subject, user) {
                Ok(message) => {
                    let mut copy = event.clone();
                    copy.set("message", message);
                    Some((user.id, copy))
                }
                Err(error) => {
                    tracing::warn!(user = user.id, "notification failed: {error:#}");
                    None
                }
            })
            .collect()
    }

    /// Sends what an event leads to, after it was stored.
    pub fn publish_event(self: &Arc<Self>, tenant: i64, prepared: PreparedEvent) {
        let PreparedEvent { event, position, web, commands, .. } = prepared;
        self.forward_event(&event, position);
        for (user, event) in &web {
            self.hub.send_event(*user, event);
        }
        if !commands.is_empty() {
            let core = self.clone();
            tokio::spawn(async move {
                for command in commands {
                    if let Err(error) = core.send_saved_command(tenant, command, event.device_id).await {
                        tracing::warn!(command, device_id = event.device_id, "command notification failed: {error:#}");
                    }
                }
            });
        }
    }
}

/// The message that `packages/jobs` turns into mails, texts and so on.
fn request(
    tenant: i64,
    event: &Event,
    position: Option<&Position>,
    notification: &Notification,
    users: &[Arc<User>],
    notificators: &[&str],
) -> OutboxRow {
    let users: Vec<i64> = users.iter().map(|user| user.id).collect();
    OutboxRow {
        tenant,
        name: REQUESTED,
        payload: json!({
            "tenantId": tenant,
            "eventId": event.id,
            "event": event,
            "position": position,
            "notificationId": notification.id,
            "userIds": users,
            "notificators": notificators,
        }),
    }
}
