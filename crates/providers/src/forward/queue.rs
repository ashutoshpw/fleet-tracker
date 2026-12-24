//! A queue in front of a message broker. It keeps messages in order, connects when the first one arrives,
//! reconnects after a failure and never holds up the caller.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use async_trait::async_trait;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use super::{Delivery, EventData, EventForwarder, PositionData, PositionForwarder};

/// Waiting messages. More are refused, so an unreachable broker can't fill the memory.
const CAPACITY: usize = 1000;
/// Messages sent together when several are waiting.
pub const BATCH: usize = 100;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Message {
    pub key: String,
    pub payload: String,
}

#[async_trait]
pub trait Broker: Send + Sync + 'static {
    type Connection: Send;
    const NAME: &'static str;
    const SEND_TIMEOUT: Duration = Duration::from_secs(30);

    async fn connect(&self) -> Result<Self::Connection>;

    /// Returns once the broker has accepted all messages. After an error the connection isn't used again.
    async fn publish(&self, connection: &mut Self::Connection, messages: &[Message]) -> Result<()>;
}

struct Entry {
    message: Message,
    done: oneshot::Sender<Result<(), Arc<anyhow::Error>>>,
}

pub struct Queue {
    sender: mpsc::Sender<Entry>,
}

impl Queue {
    pub fn start(broker: impl Broker) -> Self {
        let (sender, receiver) = mpsc::channel(CAPACITY);
        tokio::spawn(run(broker, receiver));
        Self { sender }
    }

    /// Queues a message right away. The returned future tells how it went.
    pub fn push(&self, key: String, payload: String) -> Delivery {
        let (done, result) = oneshot::channel();
        let queued = self.sender.try_send(Entry { message: Message { key, payload }, done });
        Box::pin(async move {
            queued.map_err(|_| anyhow!("too many messages are waiting"))?;
            result.await.context("the queue has stopped")?.map_err(|error| anyhow!("{error:#}"))
        })
    }
}

async fn run<B: Broker>(broker: B, mut receiver: mpsc::Receiver<Entry>) {
    let mut connection = None;
    let mut entries = Vec::with_capacity(BATCH);
    while receiver.recv_many(&mut entries, BATCH).await > 0 {
        let (messages, waiting): (Vec<_>, Vec<_>) =
            entries.drain(..).map(|Entry { message, done }| (message, done)).unzip();
        let result = deliver(&broker, &mut connection, &messages).await.map_err(Arc::new);
        for done in waiting {
            // Nobody has to wait for the result.
            let _ = done.send(result.clone());
        }
    }
}

/// An old connection may have died unnoticed, so its failure is worth a second try on a new one.
async fn deliver<B: Broker>(broker: &B, connection: &mut Option<B::Connection>, messages: &[Message]) -> Result<()> {
    if let Some(open) = connection.as_mut() {
        match send(broker, open, messages).await {
            Ok(()) => return Ok(()),
            Err(error) => {
                tracing::info!("{} connection lost, connecting again: {error:#}", B::NAME);
                *connection = None;
            }
        }
    }
    let connect = timeout(CONNECT_TIMEOUT, broker.connect()).await;
    let mut open = connect
        .map_err(|_| anyhow!("no answer"))
        .and_then(|result| result)
        .with_context(|| format!("{} connection failed", B::NAME))?;
    send(broker, &mut open, messages).await.with_context(|| format!("{} publish failed", B::NAME))?;
    *connection = Some(open);
    Ok(())
}

async fn send<B: Broker>(broker: &B, connection: &mut B::Connection, messages: &[Message]) -> Result<()> {
    timeout(B::SEND_TIMEOUT, broker.publish(connection, messages)).await.context("no confirmation")?
}

/// Positions and events as JSON, with the device as the key.
pub struct BrokerForwarder {
    queue: Queue,
}

impl BrokerForwarder {
    pub fn new(broker: impl Broker) -> Self {
        Self { queue: Queue::start(broker) }
    }

    fn push(&self, device_id: i64, payload: Result<String>) -> Delivery {
        match payload {
            Ok(payload) => self.queue.push(device_id.to_string(), payload),
            Err(error) => Box::pin(async { Err(error) }),
        }
    }
}

impl PositionForwarder for BrokerForwarder {
    fn forward(&self, data: Arc<PositionData>) -> Delivery {
        self.push(data.device.id, data.to_json())
    }
}

impl EventForwarder for BrokerForwarder {
    fn forward(&self, data: EventData) -> Delivery {
        self.push(data.event.device_id, data.to_json())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Clone, Default)]
    struct Fake {
        log: Arc<Mutex<Vec<String>>>,
        /// Outcomes of the next steps; everything after them works.
        failures: Arc<Mutex<Vec<bool>>>,
    }

    impl Fake {
        fn step(&self, line: String) -> Result<()> {
            let mut failures = self.failures.lock().unwrap();
            let fails = !failures.is_empty() && failures.remove(0);
            self.log.lock().unwrap().push(format!("{line}{}", if fails { " failed" } else { "" }));
            if fails { Err(anyhow!("broken")) } else { Ok(()) }
        }
    }

    #[async_trait]
    impl Broker for Fake {
        type Connection = ();
        const NAME: &'static str = "Fake";

        async fn connect(&self) -> Result<()> {
            self.step("connect".into())
        }

        async fn publish(&self, _: &mut (), messages: &[Message]) -> Result<()> {
            self.step(messages.iter().map(|message| &*message.payload).collect::<Vec<_>>().join(" "))
        }
    }

    #[tokio::test]
    async fn batches_in_order_and_connects_again() {
        let fake = Fake::default();
        let queue = Queue::start(fake.clone());
        let push = |payload: &str| queue.push("1".into(), payload.into());

        let deliveries = [push("a"), push("b"), push("c")];
        for delivery in deliveries.into_iter().rev() {
            delivery.await.unwrap();
        }
        *fake.failures.lock().unwrap() = vec![true];
        push("d").await.unwrap();
        *fake.failures.lock().unwrap() = vec![true, true];
        assert_eq!(push("e").await.unwrap_err().to_string(), "Fake connection failed: broken");
        *fake.failures.lock().unwrap() = vec![false, true];
        assert_eq!(push("f").await.unwrap_err().to_string(), "Fake publish failed: broken");
        push("g").await.unwrap();

        let expected = [
            "connect",
            "a b c",
            "d failed",
            "connect",
            "d",
            "e failed",
            "connect failed",
            "connect",
            "f failed",
            "connect",
            "g",
        ];
        assert_eq!(*fake.log.lock().unwrap(), expected);
    }

    #[tokio::test]
    async fn refuses_more_than_it_can_hold() {
        let queue = Queue::start(Fake::default());
        // The worker can't run before this task waits.
        let mut deliveries: Vec<_> = (0..=CAPACITY).map(|n| queue.push("1".into(), n.to_string())).collect();
        let last = deliveries.pop().unwrap().await;
        assert_eq!(last.unwrap_err().to_string(), "too many messages are waiting");
        for delivery in deliveries {
            delivery.await.unwrap();
        }
    }
}
