// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Holds positions for a moment, so that those which arrive out of order are processed in order.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::Position;

/// Java's `BufferingManager` without its timer: ask `next_release` when to call `release`.
///
/// `T` travels with a position, for example a handle to acknowledge it.
#[derive(Debug)]
pub struct Buffering<T> {
    threshold: Duration,
    devices: HashMap<i64, Vec<Held<T>>>,
}

#[derive(Debug)]
struct Held<T> {
    position: Position,
    context: T,
    release_at: Instant,
}

fn compare_times(left: Option<Date>, right: Option<Date>) -> Ordering {
    left.zip(right).map_or(Ordering::Equal, |(left, right)| left.cmp(&right))
}

fn compare(left: &Position, right: &Position) -> Ordering {
    compare_times(left.fix_time, right.fix_time)
        .then_with(|| compare_times(left.device_time, right.device_time))
        .then_with(|| compare_times(left.server_time, right.server_time))
}

impl<T> Buffering<T> {
    /// `server.buffering.threshold` milliseconds, 3000 by default.
    pub fn new(config: &Config) -> Self {
        let threshold = config.get_i64(&keys::SERVER_BUFFERING_THRESHOLD);
        Self::with_threshold(Duration::from_millis(threshold.try_into().unwrap_or(0)))
    }

    pub fn with_threshold(threshold: Duration) -> Self {
        Self { threshold, devices: HashMap::new() }
    }

    /// Takes a position. It comes straight back when buffering is off. An earlier position than those already
    /// held makes them wait again.
    pub fn accept(&mut self, position: Position, context: T, now: Instant) -> Option<(Position, T)> {
        if self.threshold.is_zero() {
            return Some((position, context));
        }
        let release_at = now + self.threshold;
        let queue = self.devices.entry(position.device_id).or_default();
        let index = queue.partition_point(|held| compare(&held.position, &position) != Ordering::Greater);
        for held in &mut queue[index..] {
            held.release_at = release_at;
        }
        queue.insert(index, Held { position, context, release_at });
        None
    }

    /// When `release` next has something to return.
    pub fn next_release(&self) -> Option<Instant> {
        self.devices.values().flatten().map(|held| held.release_at).min()
    }

    /// Positions whose time is up, in order for each device.
    pub fn release(&mut self, now: Instant) -> Vec<(Position, T)> {
        self.take(|held| held.release_at <= now)
    }

    /// Everything that is held, for a shutdown.
    pub fn drain(&mut self) -> Vec<(Position, T)> {
        self.take(|_| true)
    }

    fn take(&mut self, ready: impl Fn(&Held<T>) -> bool) -> Vec<(Position, T)> {
        let mut released = Vec::new();
        self.devices.retain(|_, queue| {
            let (done, waiting): (Vec<_>, Vec<_>) = std::mem::take(queue).into_iter().partition(&ready);
            released.extend(done.into_iter().map(|held| (held.release_at, held.position, held.context)));
            *queue = waiting;
            !queue.is_empty()
        });
        released.sort_by_key(|(release_at, ..)| *release_at);
        released.into_iter().map(|(_, position, context)| (position, context)).collect()
    }
}
