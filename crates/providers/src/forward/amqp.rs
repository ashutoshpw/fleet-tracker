// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use anyhow::{Result, bail};
use async_trait::async_trait;
use futures_util::future::try_join_all;
use lapin::options::{BasicPublishOptions, ConfirmSelectOptions, ExchangeDeclareOptions};
use lapin::tcp::OwnedTLSConfig;
use lapin::types::FieldTable;
use lapin::uri::AMQPUri;
use lapin::{BasicProperties, Channel, Connection, ConnectionProperties, ExchangeKind};

use super::queue::{Broker, BrokerForwarder, Message};

/// Persistent messages to a durable topic exchange. `amqps://` uses TLS.
pub struct Amqp {
    url: String,
    exchange: String,
    topic: String,
}

impl Amqp {
    pub fn forwarder(url: String, exchange: String, topic: String) -> Result<BrokerForwarder> {
        if let Err(error) = url.parse::<AMQPUri>() {
            bail!("{error}");
        }
        crate::tls::install_provider();
        Ok(BrokerForwarder::new(Self { url, exchange, topic }))
    }
}

#[async_trait]
impl Broker for Amqp {
    /// The connection lives as long as this pair.
    type Connection = (Connection, Channel);
    const NAME: &'static str = "AMQP";

    async fn connect(&self) -> Result<Self::Connection> {
        let tls = OwnedTLSConfig { identity: None, cert_chain: crate::tls::extra_roots() };
        let connection = Connection::connect_with_config(
            &self.url,
            ConnectionProperties::default(),
            tls,
            lapin::runtime::default_runtime()?,
        )
        .await?;
        let channel = connection.create_channel().await?;
        channel.confirm_select(ConfirmSelectOptions::default()).await?;
        let options = ExchangeDeclareOptions { durable: true, ..Default::default() };
        channel.exchange_declare((&*self.exchange).into(), ExchangeKind::Topic, options, FieldTable::default()).await?;
        Ok((connection, channel))
    }

    async fn publish(&self, (_, channel): &mut Self::Connection, messages: &[Message]) -> Result<()> {
        let properties =
            BasicProperties::default().with_content_type("text/plain".into()).with_delivery_mode(2).with_priority(0);
        let mut confirmations = Vec::with_capacity(messages.len());
        for message in messages {
            let confirmation = channel.basic_publish(
                (&*self.exchange).into(),
                (&*self.topic).into(),
                BasicPublishOptions::default(),
                message.payload.as_bytes(),
                properties.clone(),
            );
            confirmations.push(confirmation.await?);
        }
        if try_join_all(confirmations).await?.iter().any(|confirmation| confirmation.is_nack()) {
            bail!("the broker refused a message");
        }
        Ok(())
    }
}
