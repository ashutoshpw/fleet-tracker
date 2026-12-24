// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Live updates for open browsers.

mod socket;

pub use socket::serve;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use axum::extract::ws::Utf8Bytes;
use fleet_core::model::Position;
use fleet_processing::model::{Device, Event};
use serde::Serialize;
use tokio::sync::mpsc;

use crate::cache::Cache;

/// Messages that may wait for a slow browser. One that falls further behind is disconnected and starts afresh.
const MAX_WAITING: usize = 10_000;

/// A line of device traffic, for browsers that show logs.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRecord {
    pub protocol: String,
    pub unique_id: Option<String>,
    pub device_id: i64,
    pub data: String,
    pub host: String,
}

#[derive(Clone, Debug)]
enum Outgoing {
    Text(Utf8Bytes),
    /// The account or the token is no longer good.
    Refuse,
}

struct Subscriber {
    id: u64,
    token_id: Option<i64>,
    messages: mpsc::Sender<Outgoing>,
    logs: AtomicBool,
    /// Milliseconds since 1970.
    expiration: AtomicI64,
    /// Set when messages were lost, so that the socket closes instead of showing a gap.
    overflowed: AtomicBool,
}

impl Subscriber {
    fn send(&self, message: Outgoing) {
        if let Err(mpsc::error::TrySendError::Full(_)) = self.messages.try_send(message) {
            self.overflowed.store(true, Ordering::Relaxed);
        }
    }
}

pub struct Hub {
    cache: Arc<Cache>,
    subscribers: RwLock<HashMap<i64, Vec<Arc<Subscriber>>>>,
    next_id: AtomicU64,
    log_viewers: AtomicUsize,
    show_unknown_devices: bool,
}

fn message(kind: &str, value: &impl Serialize) -> Option<Outgoing> {
    let text = serde_json::to_string(value).inspect_err(|error| tracing::warn!(%error, "message is not JSON")).ok()?;
    Some(Outgoing::Text(format!("{{\"{kind}\":[{text}]}}").into()))
}

impl Hub {
    pub fn new(cache: Arc<Cache>, show_unknown_devices: bool) -> Self {
        Self {
            cache,
            subscribers: RwLock::default(),
            next_id: AtomicU64::new(1),
            log_viewers: AtomicUsize::new(0),
            show_unknown_devices,
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, HashMap<i64, Vec<Arc<Subscriber>>>> {
        self.subscribers.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<i64, Vec<Arc<Subscriber>>>> {
        self.subscribers.write().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, user_id: i64, token_id: Option<i64>, expiration: i64) -> (Arc<Subscriber>, mpsc::Receiver<Outgoing>) {
        let (messages, receiver) = mpsc::channel(MAX_WAITING);
        let subscriber = Arc::new(Subscriber {
            id: self.next_id.fetch_add(1, Ordering::Relaxed),
            token_id,
            messages,
            logs: AtomicBool::new(false),
            expiration: AtomicI64::new(expiration),
            overflowed: AtomicBool::new(false),
        });
        self.write().entry(user_id).or_default().push(subscriber.clone());
        (subscriber, receiver)
    }

    fn remove(&self, user_id: i64, subscriber: &Subscriber) {
        self.set_logs(subscriber, false);
        let mut subscribers = self.write();
        if let Some(list) = subscribers.get_mut(&user_id) {
            list.retain(|item| item.id != subscriber.id);
            if list.is_empty() {
                subscribers.remove(&user_id);
            }
        }
    }

    fn set_logs(&self, subscriber: &Subscriber, enabled: bool) {
        match (subscriber.logs.swap(enabled, Ordering::Relaxed), enabled) {
            (false, true) => self.log_viewers.fetch_add(1, Ordering::Relaxed),
            (true, false) => self.log_viewers.fetch_sub(1, Ordering::Relaxed),
            _ => return,
        };
    }

    pub fn is_connected(&self, user_id: i64) -> bool {
        self.read().contains_key(&user_id)
    }

    pub fn connected(&self) -> usize {
        self.read().values().map(Vec::len).sum()
    }

    /// Users with an open socket who may see a device. Asks the cache before it takes any lock of its own, because
    /// messages are also sent while the cache is locked.
    pub fn viewers(&self, device_id: i64) -> Vec<i64> {
        if self.read().is_empty() {
            return Vec::new();
        }
        let users = self.cache.visible_to(device_id);
        let subscribers = self.read();
        users.into_iter().filter(|user| subscribers.contains_key(user)).collect()
    }

    fn send_to(&self, users: &[i64], key: &str, value: &impl Serialize) {
        if users.is_empty() {
            return;
        }
        let Some(message) = message(key, value) else { return };
        let subscribers = self.read();
        for subscriber in users.iter().filter_map(|user| subscribers.get(user)).flatten() {
            subscriber.send(message.clone());
        }
    }

    /// Takes no lock of the cache, so that it can run while a device is locked.
    pub fn send_device(&self, viewers: &[i64], device: &Device) {
        self.send_to(viewers, "devices", device);
    }

    pub fn send_position(&self, position: &Position) {
        self.send_to(&self.viewers(position.device_id), "positions", position);
    }

    pub fn send_event(&self, user_id: i64, event: &Event) {
        if self.is_connected(user_id) {
            self.send_to(&[user_id], "events", event);
        }
    }

    /// Whether anyone looks at logs, since writing them for nobody is wasted work.
    pub fn wants_logs(&self) -> bool {
        self.log_viewers.load(Ordering::Relaxed) > 0
    }

    /// Shows a line of traffic. Without a device it goes to everyone who may see unknown ones.
    pub fn send_log(&self, record: &LogRecord) {
        let users = if record.device_id != 0 {
            self.viewers(record.device_id)
        } else if self.show_unknown_devices {
            // An unknown device belongs to no tenant. Only the owner of the installation may see its traffic.
            let first_tenant = self.cache.first_tenant();
            let mut users: Vec<i64> = self.read().keys().copied().collect();
            users.retain(|user| self.cache.user(*user).is_some_and(|user| user.tenant == first_tenant));
            users
        } else {
            return;
        };
        let subscribers = self.read();
        let viewers = users.iter().filter_map(|user| subscribers.get(user)).flatten();
        let mut viewers = viewers.filter(|viewer| viewer.logs.load(Ordering::Relaxed)).peekable();
        if viewers.peek().is_some()
            && let Some(message) = message("logs", record)
        {
            viewers.for_each(|viewer| viewer.send(message.clone()));
        }
    }

    pub fn revoke_token(&self, token_id: i64) {
        let subscribers = self.read();
        let matching = subscribers.values().flatten().filter(|subscriber| subscriber.token_id == Some(token_id));
        matching.for_each(|subscriber| subscriber.send(Outgoing::Refuse));
    }

    /// Closes the sockets of a user.
    pub fn disconnect(&self, user_id: i64) {
        if let Some(list) = self.read().get(&user_id) {
            list.iter().for_each(|subscriber| subscriber.send(Outgoing::Refuse));
        }
    }

    /// Looks at a user again who was changed or removed. The expiration only ever moves closer.
    pub fn check_user(&self, user_id: i64) {
        if !self.is_connected(user_id) {
            return;
        }
        match self.cache.user(user_id) {
            Some(user) if !user.value.disabled => {
                if let (Some(time), Some(list)) = (user.value.expiration_time, self.read().get(&user_id)) {
                    list.iter().for_each(|item| {
                        item.expiration.fetch_min(time.millis(), Ordering::Relaxed);
                    });
                }
            }
            _ => self.disconnect(user_id),
        }
    }

    pub fn check_all_users(&self) {
        let users: Vec<i64> = self.read().keys().copied().collect();
        users.into_iter().for_each(|user| self.check_user(user));
    }
}
