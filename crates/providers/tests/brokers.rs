//! Forwarding through real brokers. `tests/brokers.sh` starts them in Docker one by one and runs these tests.
//! Without Docker: start a broker on the ports and with the users of that script, and set `FLEET_TEST_RESTART`.

use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use fleet_core::config::Config;
use fleet_core::model::Position;
use fleet_processing::model::{Device, Event};
use fleet_providers::forward::{
    EventData, EventForwarder, PositionData, PositionForwarder, events_from_config, positions_from_config,
};
use futures_util::StreamExt;
use futures_util::future::try_join_all;
use serde_json::Value;
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(60);

fn config(prefix: &str, values: &[(&str, &str)]) -> Config {
    let mut config = Config::new();
    values.iter().for_each(|(key, value)| config.set(&format!("{prefix}.{key}"), *value));
    config
}

fn positions(kind: &str, url: &str) -> Arc<dyn PositionForwarder> {
    positions_from_config(&config("forward", &[("type", kind), ("url", url)])).unwrap()
}

fn events(kind: &str, url: &str) -> Arc<dyn EventForwarder> {
    events_from_config(&config("event.forward", &[("type", kind), ("url", url)])).unwrap()
}

fn device(id: i64) -> Arc<Device> {
    Arc::new(Device { id, name: Some("Van".into()), unique_id: format!("dev{id}"), ..Device::default() })
}

/// Sends numbered positions of three devices and waits for all confirmations.
async fn send(forwarder: &dyn PositionForwarder, numbers: std::ops::Range<i64>) {
    let deliveries: Vec<_> = numbers
        .map(|id| {
            let position = Position { id, device_id: id % 3, ..Position::new("test") };
            let data = PositionData { position: Arc::new(position), device: device(id % 3), url: None };
            forwarder.forward(Arc::new(data))
        })
        .collect();
    timeout(PATIENCE, try_join_all(deliveries)).await.unwrap().unwrap();
}

async fn send_event(forwarder: &dyn EventForwarder) {
    let event = Arc::new(Event { id: 9, ..Event::now(Event::TYPE_IGNITION_ON, 2) });
    let data = EventData { event, position: None, device: Some(device(2)), geofence: None, maintenance: None };
    timeout(PATIENCE, forwarder.forward(data)).await.unwrap().unwrap();
}

fn position_id(payload: &[u8]) -> i64 {
    let json: Value = serde_json::from_slice(payload).unwrap();
    assert_eq!(json["device"]["id"], json["position"]["deviceId"]);
    json["position"]["id"].as_i64().unwrap()
}

/// Repeats after a lost connection are fine, gaps and wrong order are not.
fn assert_complete(ids: Vec<i64>, expected: std::ops::Range<i64>) {
    let mut seen = BTreeSet::new();
    let first: Vec<i64> = ids.into_iter().filter(|id| seen.insert(*id)).collect();
    assert_eq!(first, expected.collect::<Vec<_>>());
}

/// Runs `$FLEET_TEST_RESTART <name>`, or restarts the container of `tests/brokers.sh`.
fn restart(name: &str) {
    let command = std::env::var("FLEET_TEST_RESTART").unwrap_or_else(|_| "docker restart".to_owned());
    let status = Command::new("sh").arg("-c").arg(format!("{command} fleet-test-{name}")).status().unwrap();
    assert!(status.success());
    std::thread::sleep(Duration::from_secs(8));
}

#[tokio::test]
#[ignore = "needs Redis, see tests/brokers.sh"]
async fn redis() {
    let read = async |url: &str| -> Vec<i64> {
        // The certificate check is what the forwarder is tested for, so reading always goes the plain way.
        assert!(url.starts_with("redis://"));
        let mut connection = redis::Client::open(url).unwrap().get_multiplexed_async_connection().await.unwrap();
        let mut ids = Vec::new();
        for device in 0..3 {
            let values: Vec<String> = redis::cmd("LRANGE")
                .arg(format!("positions.dev{device}"))
                .arg(0)
                .arg(-1)
                .query_async(&mut connection)
                .await
                .unwrap();
            let json = |value: &String| serde_json::from_str::<Value>(value).unwrap();
            let list: Vec<i64> = values.iter().map(|value| json(value)["id"].as_i64().unwrap()).collect();
            assert!(list.is_sorted_by(|a, b| a > b), "newest first");
            ids.extend(list);
        }
        ids.sort();
        ids
    };
    let plain = "redis://localhost:16379";
    let forwarder = positions("redis", plain);
    send(&*forwarder, 0..250).await;
    assert_complete(read(plain).await, 0..250);
    // Redis starts empty again, because the script switches saving off.
    restart("redis");
    send(&*forwarder, 250..260).await;
    assert_complete(read(plain).await, 250..260);
    send(&*positions("redis", "rediss://localhost:16380"), 260..270).await;
    assert_complete(read(plain).await, 250..270);
}

#[tokio::test]
#[ignore = "needs RabbitMQ, see tests/brokers.sh"]
async fn amqp() {
    use lapin::options::{BasicAckOptions, BasicConsumeOptions, QueueBindOptions, QueueDeclareOptions};
    use lapin::types::FieldTable;
    use lapin::{Connection, ConnectionProperties};

    let plain = "amqp://fleet:p%40ss@localhost:15672/fleet";
    let forwarder = positions("amqp", plain);
    // The forwarder creates the exchange, so the first message is only for that.
    send(&*forwarder, 0..1).await;

    let bind = async |routing_key: &str, queue: &str| {
        let connection = Connection::connect(plain, ConnectionProperties::default()).await.unwrap();
        let channel = connection.create_channel().await.unwrap();
        let durable = QueueDeclareOptions { durable: true, ..Default::default() };
        channel.queue_declare(queue.into(), durable, FieldTable::default()).await.unwrap();
        let bind = QueueBindOptions::default();
        channel
            .queue_bind(queue.into(), "traccar".into(), routing_key.into(), bind, FieldTable::default())
            .await
            .unwrap();
        (connection, channel)
    };
    let read = async |routing_key: &str, queue: &str, count: usize| {
        let (_connection, channel) = bind(routing_key, queue).await;
        let options = BasicConsumeOptions::default();
        let mut consumer =
            channel.basic_consume(queue.into(), "test".into(), options, FieldTable::default()).await.unwrap();
        let mut payloads = Vec::new();
        for _ in 0..count {
            let delivery = timeout(PATIENCE, consumer.next()).await.unwrap().unwrap().unwrap();
            assert_eq!(delivery.properties.content_type().as_ref().unwrap().as_str(), "text/plain");
            assert_eq!(*delivery.properties.delivery_mode(), Some(2));
            delivery.ack(BasicAckOptions::default()).await.unwrap();
            payloads.push(delivery.data.clone());
        }
        payloads
    };

    drop(bind("positions", "all").await);
    drop(bind("events", "events").await);
    send(&*forwarder, 1..250).await;
    // Persistent messages in a durable queue survive.
    restart("rabbitmq");
    tokio::time::sleep(Duration::from_secs(10)).await;
    send(&*forwarder, 250..260).await;
    send(&*positions("amqp", "amqps://fleet:p%40ss@localhost:15671/fleet"), 260..270).await;
    let payloads = read("positions", "all", 269).await;
    assert_complete(payloads.iter().map(|payload| position_id(payload)).collect(), 1..270);

    send_event(&*events("amqp", plain)).await;
    let payload = read("events", "events", 1).await.remove(0);
    assert_eq!(serde_json::from_slice::<Value>(&payload).unwrap()["event"]["type"], "ignitionOn");
}

#[tokio::test]
#[ignore = "needs Mosquitto, see tests/brokers.sh"]
async fn mqtt() {
    use rumqttc::v5::mqttbytes::QoS;
    use rumqttc::v5::mqttbytes::v5::Packet;
    use rumqttc::v5::{AsyncClient, Event, MqttOptions};

    let read = async |topic: &str| {
        let mut options = MqttOptions::new(format!("reader-{topic}"), "localhost", 11883);
        options.set_credentials("fleet", "p@ss");
        let (client, mut events) = AsyncClient::new(options, 10);
        client.subscribe(topic, QoS::AtLeastOnce).await.unwrap();
        while !matches!(events.poll().await.unwrap(), Event::Incoming(Packet::SubAck(_))) {}
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            let _client = client;
            while let Ok(event) = events.poll().await {
                if let Event::Incoming(Packet::Publish(message)) = event {
                    let _ = sender.send(message.payload);
                }
            }
        });
        receiver
    };

    let plain = "mqtt://fleet:p%40ss@localhost:11883";
    let forwarder = positions("mqtt", plain);
    let mut receiver = read("positions").await;
    send(&*forwarder, 0..250).await;
    let mut ids = Vec::new();
    for _ in 0..250 {
        ids.push(position_id(&timeout(PATIENCE, receiver.recv()).await.unwrap().unwrap()));
    }
    assert_complete(ids, 0..250);

    restart("mosquitto");
    let mut receiver = read("positions").await;
    send(&*forwarder, 250..260).await;
    send(&*positions("mqtt", "mqtts://fleet:p%40ss@localhost:18883"), 260..270).await;
    let mut ids = Vec::new();
    while let Ok(Some(payload)) = timeout(Duration::from_secs(2), receiver.recv()).await {
        ids.push(position_id(&payload));
    }
    assert_complete(ids, 250..270);

    let mut receiver = read("events").await;
    send_event(&*events("mqtt", plain)).await;
    let payload = timeout(PATIENCE, receiver.recv()).await.unwrap().unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&payload).unwrap()["event"]["type"], "ignitionOn");

    let refused = positions("mqtt", "mqtt://fleet:wrong@localhost:11883");
    let data = PositionData { position: Arc::new(Position::new("test")), device: device(1), url: None };
    assert!(timeout(PATIENCE, refused.forward(Arc::new(data))).await.unwrap().is_err());
}

#[tokio::test]
#[ignore = "needs Kafka, see tests/brokers.sh"]
async fn kafka() {
    use rskafka::client::ClientBuilder;
    use rskafka::client::partition::UnknownTopicHandling;

    let read = async |topic: &str| {
        let client = ClientBuilder::new(vec!["localhost:19092".into()]).build().await.unwrap();
        let topics = client.list_topics().await.unwrap();
        let partitions = topics.into_iter().find(|found| found.name == topic).unwrap().partitions;
        let mut records = Vec::new();
        for partition in partitions {
            let handling = UnknownTopicHandling::Retry;
            let partition = client.partition_client(topic, partition, handling).await.unwrap();
            let mut offset = 0;
            loop {
                let (batch, end) = partition.fetch_records(offset, 1..1_000_000, 100).await.unwrap();
                records.extend(batch.iter().map(|record| record.record.clone()));
                offset += batch.len() as i64;
                if offset >= end {
                    break;
                }
            }
        }
        records
    };
    let ids = |records: &[rskafka::record::Record], device: i64| -> Vec<i64> {
        let own = records.iter().filter(|record| record.key == Some(device.to_string().into_bytes()));
        own.map(|record| position_id(record.value.as_ref().unwrap())).collect()
    };

    let plain = "localhost:19092";
    let forwarder = positions("kafka", plain);
    send(&*forwarder, 0..250).await;
    restart("kafka");
    send(&*forwarder, 250..260).await;
    send(&*positions("kafka", "ssl://localhost:19093"), 260..270).await;
    let records = read("positions").await;
    for device in 0..3 {
        // The order counts within a device, because each device stays on one partition.
        let mut seen = BTreeSet::new();
        let ids: Vec<i64> = ids(&records, device).into_iter().filter(|id| seen.insert(*id)).collect();
        assert_eq!(ids, (0..270).filter(|id| id % 3 == device).collect::<Vec<_>>());
    }

    send_event(&*events("kafka", plain)).await;
    let payload = read("events").await.remove(0).value.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&payload).unwrap()["event"]["type"], "ignitionOn");
}
