// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Copies of positions, events and raw device data for other systems.

mod amqp;
mod data;
mod http;
mod kafka;
mod mqtt;
mod network;
mod queue;
mod redis;
mod retry;
#[cfg(test)]
mod testing;
mod udp;
mod wialon;

use std::sync::Arc;

use anyhow::Result;
use fleet_core::config::{Config, Key};
use fleet_core::keys;
use futures_util::future::BoxFuture;

pub use data::{EventData, PositionData};
pub use network::NetworkForwarder;
pub use retry::PositionForwarding;

use self::amqp::Amqp;
use self::http::{EventJson, PositionJson, PositionUrl};
use self::kafka::Kafka;
use self::mqtt::Mqtt;
use self::redis::RedisForwarder;
use self::wialon::WialonForwarder;
use crate::http::Http;

/// The result of one delivery. Run it on a task; dropping it doesn't take back what is already queued.
pub type Delivery = BoxFuture<'static, Result<()>>;

pub trait PositionForwarder: Send + Sync {
    /// Message brokers receive positions in the order of the calls, whenever the returned futures run.
    fn forward(&self, data: Arc<PositionData>) -> Delivery;
}

pub trait EventForwarder: Send + Sync {
    fn forward(&self, data: EventData) -> Delivery;
}

/// The position forwarder of the `forward.*` settings. [`PositionForwarding`] adds the retries.
/// Call it inside a tokio runtime.
pub fn positions_from_config(config: &Config) -> Option<Arc<dyn PositionForwarder>> {
    let url = config.has(&keys::FORWARD_URL).then(|| config.get_string(&keys::FORWARD_URL))??;
    let kind = config.get_string(&keys::FORWARD_TYPE).unwrap_or_default();
    let topic = config.get_string(&keys::FORWARD_TOPIC).unwrap_or_default();
    Some(match &*kind {
        "json" => Arc::new(PositionJson::new(config, url, Http::new(config)?)),
        "amqp" => Arc::new(accept(
            &keys::FORWARD_URL,
            Amqp::forwarder(url, exchange(config, &keys::FORWARD_EXCHANGE), topic),
        )?),
        "kafka" => Arc::new(accept(&keys::FORWARD_URL, Kafka::forwarder(&url, topic))?),
        "mqtt" => Arc::new(accept(&keys::FORWARD_URL, Mqtt::forwarder(&url, topic))?),
        "redis" => Arc::new(accept(&keys::FORWARD_URL, RedisForwarder::new(&url))?),
        "wialon" => Arc::new(accept(&keys::FORWARD_URL, WialonForwarder::new(&url))?),
        _ => Arc::new(PositionUrl::new(config, url, Http::new(config)?)),
    })
}

/// The event forwarder of the `event.forward.*` settings. Call it inside a tokio runtime.
pub fn events_from_config(config: &Config) -> Option<Arc<dyn EventForwarder>> {
    let url = config.has(&keys::EVENT_FORWARD_URL).then(|| config.get_string(&keys::EVENT_FORWARD_URL))??;
    let kind = config.get_string(&keys::EVENT_FORWARD_TYPE).unwrap_or_default();
    let topic = config.get_string(&keys::EVENT_FORWARD_TOPIC).unwrap_or_default();
    let key = &keys::EVENT_FORWARD_URL;
    Some(match &*kind {
        "amqp" => Arc::new(accept(key, Amqp::forwarder(url, exchange(config, &keys::EVENT_FORWARD_EXCHANGE), topic))?),
        "kafka" => Arc::new(accept(key, Kafka::forwarder(&url, topic))?),
        "mqtt" => Arc::new(accept(key, Mqtt::forwarder(&url, topic))?),
        _ => Arc::new(EventJson::new(config, url, Http::new(config)?)),
    })
}

fn exchange(config: &Config, key: &Key) -> String {
    config.get_string(key).unwrap_or_default()
}

/// Logs why an address can't be used. The address itself may hold a password, so it isn't logged.
fn accept<T>(key: &Key, result: Result<T>) -> Option<T> {
    result.inspect_err(|error| tracing::error!("{} can't be used, forwarding is off: {error:#}", key.name)).ok()
}
