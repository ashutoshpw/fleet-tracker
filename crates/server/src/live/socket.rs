// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, close_code};
use fleet_core::date::Date;
use fleet_core::keys;
use serde_json::Value as Json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{Outgoing, Subscriber};
use crate::app::Core;
use crate::db;
use crate::http::Login;

/// Traccar sends an empty message this often, so that proxies keep the connection open.
const KEEPALIVE: Duration = Duration::from_secs(55);
const SEND_TIMEOUT: Duration = Duration::from_secs(30);
/// Longer waits are split, because the clock of the computer may be set in between.
const LONGEST_WAIT: Duration = Duration::from_secs(3600);

/// Why a connection ends.
enum End {
    /// The other side left, or can't be reached.
    Gone,
    Refused,
    TooSlow,
    Stopping,
    Idle,
}

/// Serves one browser until it leaves, or until its account or token is no longer good.
pub async fn serve(core: Arc<Core>, mut socket: WebSocket, login: Login, stop: CancellationToken) {
    let user_id = login.user_id;
    let expiration = login.expiration.map_or(i64::MAX, Date::millis);
    // Subscribing before the positions are read loses none. The queue holds what happens meanwhile.
    let (subscriber, mut messages) = core.hub.add(user_id, login.token_id, expiration);
    core.hub.check_user(user_id);
    let end = run(&core, &mut socket, &subscriber, &mut messages, user_id, &stop).await;
    core.hub.remove(user_id, &subscriber);
    let (code, reason) = match end {
        End::Gone => return,
        End::Refused => (close_code::POLICY, ""),
        End::TooSlow => (close_code::AGAIN, "too slow"),
        End::Stopping => (close_code::RESTART, ""),
        End::Idle => (close_code::AWAY, "idle"),
    };
    let frame = CloseFrame { code, reason: Utf8Bytes::from_static(reason) };
    let _ = tokio::time::timeout(SEND_TIMEOUT, socket.send(Message::Close(Some(frame)))).await;
}

async fn send(socket: &mut WebSocket, text: Utf8Bytes) -> Result<(), End> {
    match tokio::time::timeout(SEND_TIMEOUT, socket.send(Message::Text(text))).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(End::Gone),
    }
}

async fn run(
    core: &Core,
    socket: &mut WebSocket,
    subscriber: &Subscriber,
    messages: &mut mpsc::Receiver<Outgoing>,
    user_id: i64,
    stop: &CancellationToken,
) -> End {
    let positions = match db::read_latest_positions(&core.pool, user_id).await {
        Ok(positions) => positions,
        Err(error) => {
            tracing::warn!(%error, "cannot read positions for a browser");
            return End::TooSlow;
        }
    };
    let first = serde_json::json!({ "positions": positions }).to_string();
    drop(positions);
    if let Err(end) = send(socket, first.into()).await {
        return end;
    }

    let idle = Duration::from_millis(core.config.get_i64(&keys::WEB_TIMEOUT).max(1) as u64);
    let mut keepalive = tokio::time::interval_at(tokio::time::Instant::now() + KEEPALIVE, KEEPALIVE);
    let mut active = tokio::time::Instant::now();
    loop {
        let left = subscriber.expiration.load(Ordering::Relaxed).saturating_sub(Date::now().millis());
        if left <= 0 {
            return End::Refused;
        }
        if subscriber.overflowed.load(Ordering::Relaxed) {
            return End::TooSlow;
        }
        let expired = tokio::time::sleep(Duration::from_millis(left as u64).min(LONGEST_WAIT));
        let result = tokio::select! {
            () = stop.cancelled() => Err(End::Stopping),
            () = expired => Ok(()),
            () = tokio::time::sleep_until(active + idle) => Err(End::Idle),
            message = messages.recv() => match message {
                Some(Outgoing::Text(text)) => send(socket, text).await,
                Some(Outgoing::Refuse) => Err(End::Refused),
                None => Err(End::Stopping),
            },
            _ = keepalive.tick() => send(socket, Utf8Bytes::from_static("{}")).await,
            received = socket.recv() => match received {
                Some(Ok(message)) => {
                    if let Message::Text(text) = &message {
                        read_request(core, subscriber, text);
                    }
                    if matches!(message, Message::Close(_)) { Err(End::Gone) } else { Ok(()) }
                }
                _ => Err(End::Gone),
            },
        };
        match result {
            Ok(()) => active = tokio::time::Instant::now(),
            Err(end) => return end,
        }
    }
}

/// The only request is `{"logs": true}`, or false.
fn read_request(core: &Core, subscriber: &Subscriber, text: &str) {
    match serde_json::from_str::<Json>(text) {
        Ok(json) => {
            if let Some(logs) = json.get("logs").filter(|logs| !logs.is_null()) {
                core.hub.set_logs(subscriber, logs.as_bool().unwrap_or(false));
            }
        }
        Err(error) => tracing::warn!(%error, "cannot read a message from a browser"),
    }
}
