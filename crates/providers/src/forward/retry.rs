// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use fleet_core::config::Config;
use fleet_core::keys;

use super::{PositionData, PositionForwarder, positions_from_config};

/// A position that can't be sent in this form, however often it is tried.
#[derive(Debug)]
pub struct Unsendable(pub String);

impl std::fmt::Display for Unsendable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unsendable {}

/// Position forwarding with the `forward.retry.*` settings: Java's `PositionForwardingHandler`.
#[derive(Clone)]
pub struct PositionForwarding {
    forwarder: Arc<dyn PositionForwarder>,
    retry: Retry,
    /// Positions that are being sent or wait for another try.
    pending: Arc<AtomicI32>,
}

#[derive(Clone, Copy, Debug)]
struct Retry {
    enabled: bool,
    delay: Duration,
    count: u32,
    limit: i32,
}

impl PositionForwarding {
    /// Call it inside a tokio runtime.
    pub fn from_config(config: &Config) -> Option<Self> {
        positions_from_config(config).map(|forwarder| Self::new(config, forwarder))
    }

    fn new(config: &Config, forwarder: Arc<dyn PositionForwarder>) -> Self {
        let retry = Retry {
            enabled: config.get_bool(&keys::FORWARD_RETRY_ENABLE),
            delay: Duration::from_millis(config.get_i32(&keys::FORWARD_RETRY_DELAY).max(0) as u64),
            count: config.get_i32(&keys::FORWARD_RETRY_COUNT).max(0) as u32,
            limit: config.get_i32(&keys::FORWARD_RETRY_LIMIT),
        };
        Self { forwarder, retry, pending: Arc::default() }
    }

    /// Positions that are being sent or wait for another try.
    pub fn pending(&self) -> i32 {
        self.pending.load(Ordering::Relaxed)
    }

    /// Starts sending and returns at once. Failures are logged.
    pub fn send(&self, data: Arc<PositionData>) {
        self.pending.fetch_add(1, Ordering::Relaxed);
        // Called here and not in the task, so that brokers see positions in order.
        let mut delivery = self.forwarder.forward(data.clone());
        let this = self.clone();
        tokio::spawn(async move {
            let mut retries = 0;
            while let Err(error) = delivery.await {
                let again = this.retry.enabled
                    && this.pending() <= this.retry.limit
                    && retries < this.retry.count
                    && !error.is::<Unsendable>();
                if !again {
                    let pending = this.pending.fetch_sub(1, Ordering::Relaxed) - 1;
                    tracing::warn!("Position forwarding failed: {pending} pending: {error:#}");
                    return;
                }
                tracing::warn!("Position forwarding failed: {} pending: {error:#}", this.pending());
                tokio::time::sleep(this.retry.delay.saturating_mul(1u32.checked_shl(retries).unwrap_or(u32::MAX)))
                    .await;
                retries += 1;
                delivery = this.forwarder.forward(data.clone());
            }
            this.pending.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use anyhow::anyhow;
    use tokio::time::Instant;

    use super::super::Delivery;
    use super::*;
    use crate::forward::testing::position_data;
    use crate::testing::cases;

    #[derive(Clone)]
    struct Flaky {
        failures: u32,
        unsendable: bool,
        start: Instant,
        attempts: Arc<Mutex<Vec<u64>>>,
    }

    impl PositionForwarder for Flaky {
        fn forward(&self, _: Arc<PositionData>) -> Delivery {
            let mut attempts = self.attempts.lock().unwrap();
            attempts.push(self.start.elapsed().as_millis() as u64);
            let fails = attempts.len() <= self.failures as usize;
            let error = if self.unsendable { Unsendable("no".into()).into() } else { anyhow!("busy") };
            Box::pin(async move { if fails { Err(error) } else { Ok(()) } })
        }
    }

    /// The moments of all attempts, in milliseconds.
    async fn attempts(settings: &[(&str, &str)], failures: u32, unsendable: bool) -> Vec<u64> {
        let mut config = Config::new();
        settings.iter().for_each(|(key, value)| config.set(&format!("forward.retry.{key}"), *value));
        let flaky = Flaky { failures, unsendable, start: Instant::now(), attempts: Arc::default() };
        let forwarding = PositionForwarding::new(&config, Arc::new(flaky.clone()));
        forwarding.send(Arc::new(position_data(&cases("positionForwarders")[0])));
        assert_eq!(forwarding.pending(), 1);
        tokio::time::sleep(Duration::from_secs(1000)).await;
        assert_eq!(forwarding.pending(), 0);
        flaky.attempts.lock().unwrap().clone()
    }

    #[tokio::test(start_paused = true)]
    async fn waits_twice_as_long_each_time() {
        let on = ("enable", "true");
        assert_eq!(attempts(&[], 9, false).await, [0]);
        assert_eq!(attempts(&[on], 0, false).await, [0]);
        assert_eq!(attempts(&[on], 3, false).await, [0, 100, 300, 700]);
        assert_eq!(attempts(&[on, ("delay", "10"), ("count", "2")], 9, false).await, [0, 10, 30]);
        assert_eq!(attempts(&[on, ("limit", "0")], 9, false).await, [0]);
        assert_eq!(attempts(&[on], 9, true).await, [0]);
    }
}
