// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::sync::Arc;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use fleet_core::model::{Attributes, Position, Value};
use fleet_core::util::units;
use url::Url;

use super::queue::{Broker, Message, Queue};
use super::udp::UdpSender;
use super::{Delivery, PositionData, PositionForwarder};
use crate::java::fixed;

/// Wialon IPS 1.0 extended data messages over UDP. Answers are not read.
pub struct WialonForwarder {
    queue: Queue,
}

impl WialonForwarder {
    pub fn new(url: &str) -> Result<Self> {
        let url = Url::parse(url)?;
        let host = url.host_str().context("no host name")?.trim_matches(['[', ']']).to_owned();
        let port = url.port_or_known_default().context("no port")?;
        Ok(Self { queue: Queue::start(Wialon { host, port }) })
    }
}

impl PositionForwarder for WialonForwarder {
    fn forward(&self, data: Arc<PositionData>) -> Delivery {
        match format_message(&data) {
            Ok(message) => self.queue.push(String::new(), message),
            Err(error) => Box::pin(async { Err(error) }),
        }
    }
}

struct Wialon {
    host: String,
    port: u16,
}

#[async_trait]
impl Broker for Wialon {
    type Connection = UdpSender;
    const NAME: &'static str = "Wialon";

    async fn connect(&self) -> Result<UdpSender> {
        Ok(UdpSender::new(self.host.clone()))
    }

    async fn publish(&self, sender: &mut UdpSender, messages: &[Message]) -> Result<()> {
        for message in messages {
            sender.send(self.port, message.payload.as_bytes()).await?;
        }
        Ok(())
    }
}

fn format_message(data: &PositionData) -> Result<String> {
    let position = &*data.position;
    let time = position.fix_time.context("the position has no fix time")?.to_utc();
    // Minutes are not padded to two digits, as in Traccar.
    let degrees = |value: f64, width: usize, positive, negative| {
        let side = if value >= 0.0 { positive } else { negative };
        format!("{:0width$}{};{side}", value.abs() as i32, fixed(value.abs() % 1.0 * 60.0, 5))
    };
    let message = format!(
        "{}#D#{};{};{};{};{};{};NA;NA;NA;NA;;{};{}\r\n",
        data.device.unique_id,
        time.format("%d%m%y;%H%M%S"),
        degrees(position.latitude, 2, 'N', 'S'),
        degrees(position.longitude, 3, 'E', 'W'),
        units::kph_from_knots(position.speed) as i32,
        position.course as i32,
        position.altitude as i32,
        position.get_string(Position::KEY_DRIVER_UNIQUE_ID).unwrap_or_else(|| "NA".to_owned()),
        format_attributes(&position.attributes),
    );
    Ok(message.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect())
}

fn format_attributes(attributes: &Attributes) -> String {
    if attributes.is_empty() {
        return "NA".to_owned();
    }
    let parts = attributes.0.iter().map(|(name, value)| {
        let kind = match value {
            Value::Double(_) => 2,
            Value::Int(_) | Value::Long(_) => 1,
            _ => 3,
        };
        format!("{name}:{kind}:{value}")
    });
    parts.collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use tokio::net::UdpSocket;

    use super::*;
    use crate::forward::testing::position_data;
    use crate::testing::cases;

    #[tokio::test]
    async fn matches_traccar() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let url = format!("udp://localhost:{}", server.local_addr().unwrap().port());
        let forwarder = WialonForwarder::new(&url).unwrap();
        let mut buffer = [0; 4096];
        for case in cases("positionForwarders").iter().filter(|case| case["config"]["forward.type"] == "wialon") {
            forwarder.forward(Arc::new(position_data(case))).await.unwrap();
            let length = server.recv(&mut buffer).await.unwrap();
            assert_eq!(std::str::from_utf8(&buffer[..length]).unwrap(), case["expected"]["datagram"]);
        }
    }

    #[test]
    fn needs_a_port() {
        assert!(WialonForwarder::new("udp://localhost").is_err());
        assert!(WialonForwarder::new("localhost").is_err());
    }
}
