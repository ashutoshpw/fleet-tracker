// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use async_trait::async_trait;
use chrono::Utc;
use futures_util::future::try_join_all;
use rskafka::BackoffConfig;
use rskafka::client::partition::{Compression, PartitionClient, UnknownTopicHandling};
use rskafka::client::{Client, ClientBuilder};
use rskafka::record::Record;
use rustls::ClientConfig;

use super::queue::{Broker, BrokerForwarder, Message};

/// Messages keyed by device ID, so a device stays on one partition.
/// The address is a list such as `one:9092,two:9092`. A list that starts with `ssl://` uses TLS.
pub struct Kafka {
    brokers: Vec<String>,
    tls: Option<Arc<ClientConfig>>,
    topic: String,
}

impl Kafka {
    pub fn forwarder(url: &str, topic: String) -> Result<BrokerForwarder> {
        let mut brokers = Vec::new();
        let mut tls = None;
        for broker in url.split(',').map(str::trim).filter(|broker| !broker.is_empty()) {
            let (scheme, address) = broker.split_once("://").unwrap_or(("plaintext", broker));
            match &*scheme.to_ascii_lowercase() {
                "ssl" => tls = Some(crate::tls::client_config()?),
                "plaintext" => {}
                other => bail!("unsupported Kafka security {other}"),
            }
            if !address.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) {
                bail!("a Kafka address needs a port");
            }
            brokers.push(address.to_owned());
        }
        if brokers.is_empty() {
            bail!("no Kafka address");
        }
        Ok(BrokerForwarder::new(Self { brokers, tls, topic }))
    }

    async fn partitions(&self, client: &Client) -> Result<Vec<i32>> {
        let topics = client.list_topics().await?;
        let topic = topics.into_iter().find(|topic| topic.name == self.topic);
        Ok(topic.map(|topic| topic.partitions.into_iter().collect()).unwrap_or_default())
    }
}

#[async_trait]
impl Broker for Kafka {
    /// One client for each partition, in order.
    type Connection = Vec<PartitionClient>;
    const NAME: &'static str = "Kafka";
    const SEND_TIMEOUT: Duration = Duration::from_secs(130);

    async fn connect(&self) -> Result<Self::Connection> {
        // Two minutes is how long Java's producer keeps trying to deliver.
        let backoff = BackoffConfig {
            max_backoff: Duration::from_secs(5),
            deadline: Some(Duration::from_secs(120)),
            ..Default::default()
        };
        let mut builder = ClientBuilder::new(self.brokers.clone()).client_id("fleet").backoff_config(backoff);
        if let Some(tls) = &self.tls {
            builder = builder.tls_config(tls.clone());
        }
        let client = builder.build().await?;
        let mut partitions = self.partitions(&client).await?;
        if partitions.is_empty() {
            // Asking for a topic by name makes the broker create it, if its settings allow that.
            client.partition_client(&self.topic, 0, UnknownTopicHandling::Retry).await?;
            partitions = self.partitions(&client).await?;
        }
        if partitions.is_empty() {
            bail!("topic {} does not exist", self.topic);
        }
        let clients = partitions
            .into_iter()
            .map(|partition| client.partition_client(&self.topic, partition, UnknownTopicHandling::Retry));
        Ok(try_join_all(clients).await?)
    }

    async fn publish(&self, partitions: &mut Self::Connection, messages: &[Message]) -> Result<()> {
        let mut records: BTreeMap<usize, Vec<Record>> = BTreeMap::new();
        for message in messages {
            let record = Record {
                key: Some(message.key.clone().into_bytes()),
                value: Some(message.payload.clone().into_bytes()),
                headers: BTreeMap::new(),
                timestamp: Utc::now(),
            };
            records.entry(partition_of(&message.key, partitions.len())).or_default().push(record);
        }
        let partitions = &*partitions;
        let sends = records.into_iter().map(async |(index, records)| {
            let partition = partitions.get(index).context("no such partition")?;
            anyhow::Ok(partition.produce(records, Compression::NoCompression).await?)
        });
        try_join_all(sends).await?;
        Ok(())
    }
}

/// The partition that Java's producer picks for a key.
fn partition_of(key: &str, count: usize) -> usize {
    (murmur2(key.as_bytes()) & 0x7fff_ffff) as usize % count.max(1)
}

/// `org.apache.kafka.common.utils.Utils.murmur2`.
fn murmur2(bytes: &[u8]) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let mut hash = 0x9747_b28c ^ bytes.len() as u32;
    let mut chunks = bytes.chunks_exact(4);
    for chunk in &mut chunks {
        let mut k = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]).wrapping_mul(M);
        k = (k ^ (k >> 24)).wrapping_mul(M);
        hash = hash.wrapping_mul(M) ^ k;
    }
    let rest = chunks.remainder();
    if !rest.is_empty() {
        hash ^= rest.iter().rev().fold(0, |value, &byte| (value << 8) | u32::from(byte));
        hash = hash.wrapping_mul(M);
    }
    hash = (hash ^ (hash >> 13)).wrapping_mul(M);
    hash ^ (hash >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values from Kafka's own `UtilsTest`.
    #[test]
    fn hashes_like_java() {
        for (text, hash) in [
            ("21", -973932308),
            ("foobar", -790332482),
            ("a-little-bit-long-string", -985981536),
            ("a-little-bit-longer-string", -1486304829),
            ("lkjh234lh9fiuh90y23oiuhsafujhadof229phr9h19h89h8", -58897971),
            ("abc", 479470107),
        ] {
            assert_eq!(murmur2(text.as_bytes()) as i32, hash, "{text}");
        }
    }

    #[tokio::test]
    async fn reads_addresses() {
        for (url, valid) in [
            ("localhost:9092", true),
            ("PLAINTEXT://one:9092, two:9092", true),
            ("ssl://one:9093", true),
            ("localhost", false),
            ("sasl_ssl://one:9093", false),
            (" ,", false),
        ] {
            assert_eq!(Kafka::forwarder(url, "positions".into()).is_ok(), valid, "{url}");
        }
    }
}
