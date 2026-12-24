// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use redis::aio::MultiplexedConnection;
use redis::{Client, ConnectionInfo, IntoConnectionInfo, TlsCertificates};

use super::queue::{Broker, Message, Queue};
use super::{Delivery, PositionData, PositionForwarder};
use crate::java::to_json;

/// Pushes each position to the front of the list `positions.<uniqueId>`. `rediss://` uses TLS.
pub struct RedisForwarder {
    queue: Queue,
}

impl RedisForwarder {
    pub fn new(url: &str) -> Result<Self> {
        crate::tls::install_provider();
        let server: ConnectionInfo = url.into_connection_info()?;
        let secure = matches!(server.addr(), redis::ConnectionAddr::TcpTls { .. });
        let client = match crate::tls::extra_roots() {
            Some(roots) if secure => {
                Client::build_with_tls(server, TlsCertificates { client_tls: None, root_cert: Some(roots.into()) })?
            }
            _ => Client::open(server)?,
        };
        Ok(Self { queue: Queue::start(Redis { client }) })
    }
}

impl PositionForwarder for RedisForwarder {
    fn forward(&self, data: Arc<PositionData>) -> Delivery {
        match to_json(&*data.position) {
            Ok(payload) => self.queue.push(format!("positions.{}", data.device.unique_id), payload),
            Err(error) => Box::pin(async { Err(error) }),
        }
    }
}

struct Redis {
    client: Client,
}

#[async_trait]
impl Broker for Redis {
    type Connection = MultiplexedConnection;
    const NAME: &'static str = "Redis";

    async fn connect(&self) -> Result<Self::Connection> {
        Ok(self.client.get_multiplexed_async_connection().await?)
    }

    async fn publish(&self, connection: &mut Self::Connection, messages: &[Message]) -> Result<()> {
        let mut pipeline = redis::pipe();
        for message in messages {
            pipeline.lpush(&message.key, &message.payload).ignore();
        }
        pipeline.query_async::<()>(connection).await?;
        Ok(())
    }
}
