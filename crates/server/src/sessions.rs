// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Which device is behind which connection. The database and events are left to others.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use fleet_core::context::Channel;
use fleet_core::date::Date;
use fleet_core::model::Command;
use fleet_core::session::{DeviceSession, SessionRef};
use indexmap::IndexMap;
use tokio::sync::{mpsc, oneshot};

/// A sender: a TCP connection, or a remote address on a shared UDP socket.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConnectionKey {
    local: SocketAddr,
    remote: Option<SocketAddr>,
    /// Not set for UDP, where one socket serves all devices.
    channel: Option<u64>,
}

impl ConnectionKey {
    pub fn new(channel: &Channel, remote: Option<SocketAddr>) -> Self {
        Self { local: channel.local, remote, channel: (!channel.datagram).then_some(channel.id) }
    }
}

/// A command for a connected device, to be encoded and written by the task that owns the connection.
pub struct Outgoing {
    pub remote: Option<SocketAddr>,
    pub command: Command,
    pub done: oneshot::Sender<Result<(), String>>,
}

/// How to reach an open connection.
#[derive(Clone)]
pub struct ChannelLink {
    /// An HTTP connection can only answer requests, so commands wait in the queue.
    pub live_commands: bool,
    pub commands: mpsc::Sender<Outgoing>,
}

pub struct LiveSession {
    pub device: SessionRef,
    pub key: ConnectionKey,
    pub link: Option<ChannelLink>,
    queue_checked: AtomicBool,
}

impl LiveSession {
    pub fn supports_live_commands(&self) -> bool {
        self.link.as_ref().is_some_and(|link| link.live_commands)
    }

    pub fn is_on(&self, key: &ConnectionKey) -> bool {
        self.key.channel == key.channel && self.key.local == key.local
    }

    pub fn queue_checked(&self) -> bool {
        self.queue_checked.load(Ordering::Relaxed)
    }

    pub fn set_queue_checked(&self) {
        self.queue_checked.store(true, Ordering::Relaxed);
    }

    pub async fn send(&self, command: Command) -> Result<(), String> {
        const CLOSED: &str = "Connection closed";
        let link = self.link.as_ref().ok_or(CLOSED)?;
        let (done, result) = oneshot::channel();
        let outgoing = Outgoing { remote: self.key.remote, command, done };
        link.commands.send(outgoing).await.map_err(|_| CLOSED)?;
        result.await.unwrap_or_else(|_| Err(CLOSED.to_owned()))
    }
}

struct Unknown {
    unique_id: String,
    time: i64,
}

#[derive(Default)]
struct State {
    links: HashMap<u64, ChannelLink>,
    by_device: HashMap<i64, Arc<LiveSession>>,
    by_endpoint: HashMap<ConnectionKey, IndexMap<String, Arc<LiveSession>>>,
    unknown: HashMap<ConnectionKey, Unknown>,
    last_seen: HashMap<i64, i64>,
}

/// Whom a line of traffic belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogOwner {
    Device { id: i64, unique_id: String },
    Unknown { unique_id: String },
}

#[derive(Default)]
pub struct Sessions {
    state: Mutex<State>,
}

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn open(&self, channel: u64, link: ChannelLink) {
        self.lock().links.insert(channel, link);
    }

    pub fn device(&self, device_id: i64) -> Option<Arc<LiveSession>> {
        self.lock().by_device.get(&device_id).cloned()
    }

    /// The session of a connection: for one of the given IDs, or any session when there are none.
    pub fn find(&self, key: &ConnectionKey, unique_ids: &[&str]) -> Option<Arc<LiveSession>> {
        let state = self.lock();
        let sessions = state.by_endpoint.get(key)?;
        if unique_ids.is_empty() {
            return sessions.values().next().cloned();
        }
        unique_ids.iter().find_map(|id| sessions.get(*id)).cloned()
    }

    /// Starts a session. A device has one at a time, so an older one ends.
    pub fn start(&self, key: ConnectionKey, channel: u64, device: DeviceSession) -> Arc<LiveSession> {
        let mut state = self.lock();
        state.unknown.remove(&key);
        let id = device.device_id;
        if let Some(old) = state.by_device.remove(&id) {
            state.leave_endpoint(&old);
        }
        let session = Arc::new(LiveSession {
            link: state.links.get(&channel).cloned(),
            key: key.clone(),
            queue_checked: AtomicBool::new(false),
            device: Arc::new(device),
        });
        state.by_endpoint.entry(key).or_default().insert(session.device.unique_id.clone(), session.clone());
        state.by_device.insert(id, session.clone());
        session
    }

    pub fn set_unknown(&self, key: ConnectionKey, unique_id: &str) {
        let unknown = Unknown { unique_id: unique_id.to_owned(), time: Date::now().millis() };
        self.lock().unknown.insert(key, unknown);
    }

    /// Ends the sessions of a closed connection. Returns the devices that have not moved to another one.
    pub fn close(&self, channel: u64, key: &ConnectionKey) -> Vec<i64> {
        let mut state = self.lock();
        state.links.remove(&channel);
        state.unknown.remove(key);
        let Some(sessions) = state.by_endpoint.remove(key) else { return Vec::new() };
        let mut gone = Vec::new();
        for session in sessions.into_values() {
            let id = session.device.device_id;
            if state.by_device.get(&id).is_some_and(|current| Arc::ptr_eq(current, &session)) {
                state.by_device.remove(&id);
                gone.push(id);
            }
        }
        gone
    }

    /// Ends the session of one device but leaves its connection open.
    pub fn remove_device(&self, device_id: i64) {
        let mut state = self.lock();
        state.last_seen.remove(&device_id);
        if let Some(session) = state.by_device.remove(&device_id) {
            state.leave_endpoint(&session);
        }
    }

    pub fn set_seen(&self, device_id: i64, online: bool) {
        let mut state = self.lock();
        if online {
            state.last_seen.insert(device_id, Date::now().millis());
        } else {
            state.last_seen.remove(&device_id);
        }
    }

    /// Devices that sent nothing since `cutoff`. Forgets unknown devices of that age.
    pub fn idle_since(&self, cutoff: i64) -> Vec<i64> {
        let mut state = self.lock();
        state.unknown.retain(|_, unknown| unknown.time >= cutoff);
        state.last_seen.iter().filter(|(_, time)| **time < cutoff).map(|(id, _)| *id).collect()
    }

    pub fn log_owner(&self, key: &ConnectionKey) -> Option<LogOwner> {
        let state = self.lock();
        match state.by_endpoint.get(key).filter(|sessions| !sessions.is_empty()) {
            Some(sessions) if sessions.len() == 1 => {
                let device = &sessions[0].device;
                Some(LogOwner::Device { id: device.device_id, unique_id: device.unique_id.clone() })
            }
            // A gateway with many devices behind it. Traccar leaves these out.
            Some(_) => None,
            None => {
                let unknown = state.unknown.get(key)?;
                Some(LogOwner::Unknown { unique_id: unknown.unique_id.clone() })
            }
        }
    }

    pub fn connections(&self) -> usize {
        self.lock().links.len()
    }
}

impl State {
    fn leave_endpoint(&mut self, session: &LiveSession) {
        if let Some(sessions) = self.by_endpoint.get_mut(&session.key) {
            sessions.shift_remove(&session.device.unique_id);
            if sessions.is_empty() {
                self.by_endpoint.remove(&session.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64, datagram: bool) -> Channel {
        Channel { id, local: "127.0.0.1:5000".parse().unwrap(), datagram }
    }

    fn remote(port: u16) -> Option<SocketAddr> {
        Some(SocketAddr::from(([10, 0, 0, 1], port)))
    }

    fn device(id: i64, unique_id: &str) -> DeviceSession {
        DeviceSession::new(id, unique_id, None)
    }

    #[test]
    fn a_device_has_one_session_at_a_time() {
        let sessions = Sessions::default();
        let first = ConnectionKey::new(&channel(1, false), remote(1));
        let second = ConnectionKey::new(&channel(2, false), remote(2));
        sessions.start(first.clone(), 1, device(5, "a"));
        sessions.start(first.clone(), 1, device(6, "b"));
        assert_eq!(sessions.log_owner(&first), None);
        sessions.start(second.clone(), 2, device(5, "a"));

        assert!(sessions.find(&first, &["a"]).is_none());
        assert_eq!(sessions.find(&first, &[]).unwrap().device.device_id, 6);
        assert_eq!(sessions.close(1, &first), [6]);
        assert!(sessions.device(5).unwrap().is_on(&second));
        assert_eq!(sessions.close(2, &second), [5]);
        assert!(sessions.device(5).is_none());
    }

    #[test]
    fn udp_senders_are_told_apart_by_address() {
        let sessions = Sessions::default();
        let one = ConnectionKey::new(&channel(1, true), remote(1));
        let two = ConnectionKey::new(&channel(1, true), remote(2));
        sessions.start(one.clone(), 1, device(5, "a"));
        assert!(sessions.find(&two, &[]).is_none());
        sessions.set_unknown(two.clone(), "x");
        assert_eq!(sessions.log_owner(&two), Some(LogOwner::Unknown { unique_id: "x".to_owned() }));
        assert_eq!(sessions.log_owner(&one), Some(LogOwner::Device { id: 5, unique_id: "a".to_owned() }));
        sessions.remove_device(5);
        assert!(sessions.find(&one, &[]).is_none());
    }

    #[test]
    fn finds_idle_devices() {
        let sessions = Sessions::default();
        sessions.set_seen(5, true);
        sessions.set_seen(6, true);
        sessions.set_seen(6, false);
        let now = Date::now().millis();
        assert!(sessions.idle_since(now - 1000).is_empty());
        assert_eq!(sessions.idle_since(now + 1000), [5]);
    }
}
