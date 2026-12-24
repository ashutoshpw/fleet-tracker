// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use async_trait::async_trait;
use percent_encoding::percent_decode_str;
use rumqttc::v5::mqttbytes::QoS;
use rumqttc::v5::mqttbytes::v5::{Packet, PubAckReason};
use rumqttc::v5::{AsyncClient, Event, MqttOptions};
use rumqttc::{TlsConfiguration, Transport};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use url::Url;

use super::queue::{BATCH, Broker, BrokerForwarder, Message};

/// MQTT 5, at least once. `mqtts://`, `ssl://` and `tls://` use TLS.
pub struct Mqtt {
    host: String,
    port: u16,
    credentials: Option<(String, String)>,
    tls: Option<TlsConfiguration>,
    topic: String,
}

impl Mqtt {
    pub fn forwarder(url: &str, topic: String) -> Result<BrokerForwarder> {
        let url = Url::parse(url)?;
        let tls = matches!(url.scheme(), "mqtts" | "ssl" | "tls");
        let decode = |text: &str| percent_decode_str(text).decode_utf8_lossy().into_owned();
        let credentials = match (url.username(), url.password()) {
            ("", None) => None,
            (_, None) => bail!("MQTT credentials have to be in the form username:password"),
            (user, Some(password)) => Some((decode(user), decode(password))),
        };
        let tls_config = tls.then(crate::tls::client_config).transpose()?;
        Ok(BrokerForwarder::new(Self {
            host: url.host_str().context("no host name")?.trim_matches(['[', ']']).to_owned(),
            port: url.port_or_known_default().unwrap_or(if tls { 8883 } else { 1883 }),
            credentials,
            tls: tls_config.map(TlsConfiguration::Rustls),
            topic,
        }))
    }
}

pub struct Connection {
    client: AsyncClient,
    /// One entry for each accepted message, or the reason why the connection ended.
    acknowledgements: mpsc::UnboundedReceiver<Result<()>>,
    task: JoinHandle<()>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[async_trait]
impl Broker for Mqtt {
    type Connection = Connection;
    const NAME: &'static str = "MQTT";

    async fn connect(&self) -> Result<Connection> {
        let mut options = MqttOptions::new(format!("fleet-{}", uuid::Uuid::new_v4()), &self.host, self.port);
        options.set_keep_alive(Duration::from_secs(60));
        if let Some((user, password)) = &self.credentials {
            options.set_credentials(user, password);
        }
        if let Some(tls) = &self.tls {
            options.set_transport(Transport::tls_with_config(tls.clone()));
        }
        let (client, mut events) = AsyncClient::new(options, BATCH);
        // The first event is the broker's answer to the connection request.
        events.poll().await?;

        let (sender, acknowledgements) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            loop {
                let result = match events.poll().await {
                    Ok(Event::Incoming(Packet::PubAck(ack))) => match ack.reason {
                        PubAckReason::Success | PubAckReason::NoMatchingSubscribers => Ok(()),
                        reason => Err(anyhow!("the broker refused a message: {reason:?}")),
                    },
                    Ok(_) => continue,
                    Err(error) => Err(error.into()),
                };
                let failed = result.is_err();
                if sender.send(result).is_err() || failed {
                    return;
                }
            }
        });
        Ok(Connection { client, acknowledgements, task })
    }

    async fn publish(&self, connection: &mut Connection, messages: &[Message]) -> Result<()> {
        if connection.task.is_finished() {
            bail!("the broker closed the connection");
        }
        for message in messages {
            let payload = message.payload.clone().into_bytes();
            connection.client.publish(&*self.topic, QoS::AtLeastOnce, false, payload).await?;
        }
        for _ in messages {
            connection.acknowledgements.recv().await.context("the connection has ended")??;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reads_addresses() {
        for (url, valid) in [
            ("mqtt://localhost", true),
            ("tcp://user:p%40ss@[::1]:1884", true),
            ("mqtts://broker.example.com", true),
            ("mqtt://user@localhost", false),
            ("localhost", false),
        ] {
            assert_eq!(Mqtt::forwarder(url, "positions".into()).is_ok(), valid, "{url}");
        }
    }
}
