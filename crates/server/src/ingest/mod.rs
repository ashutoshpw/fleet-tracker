// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; positions wait in a database table until they are processed.

//! The way of a position from its decoder into `tc_positions`:
//!
//! 1. `inbox` writes it to `fleet_position_inbox`, many at a time. From here on a restart loses nothing.
//! 2. It may wait a moment for earlier ones, see `server.buffering.threshold`.
//! 3. `device` runs it through the handlers, one position of a device after the other.
//! 4. `saver` stores the results of many devices in one transaction and removes them from the inbox.
//! 5. `saver` then tells browsers, notifications and forwarders.

mod device;
mod inbox;
mod saver;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::model::Position;
use fleet_processing::buffering::Buffering;
use fleet_processing::model::DeviceAccumulators;
use sqlx::PgPool;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::app::Core;
use crate::db::{self, DeviceState, IdSource, InboxRow, StatusRow};
use crate::notify::PreparedEvent;

/// Positions that are in memory between the inbox and their transaction. More than that wait at their connections.
const MAX_IN_FLIGHT: u32 = 50_000;
const DRAIN_PAGE: i64 = 5_000;

/// What travels with a position until it is stored.
#[derive(Debug)]
struct Slot {
    inbox_id: i64,
    tenant: i64,
    _permit: OwnedSemaphorePermit,
}

/// Work on one device, done strictly in order.
enum Job {
    Position(Box<Position>, Slot),
    Accumulators(DeviceAccumulators, oneshot::Sender<Result<()>>),
}

/// A finished position, to be written in one transaction with everything that follows from it.
#[derive(Default)]
struct Save {
    slot: Option<Slot>,
    tenant: i64,
    device_id: i64,
    position: Option<Arc<Position>>,
    device: Option<DeviceState>,
    events: Vec<PreparedEvent>,
    /// The position for browsers, when it is the latest one.
    live: Option<Arc<Position>>,
    done: Option<oneshot::Sender<Result<()>>>,
}

pub struct Ingest {
    inbox: mpsc::Sender<inbox::Request>,
    saves: mpsc::Sender<Save>,
    inbox_ids: IdSource,
    position_ids: IdSource,
    pub event_ids: IdSource,
    in_flight: Arc<Semaphore>,
    buffering: Mutex<Buffering<Slot>>,
    buffered: AtomicUsize,
    buffer_filled: Notify,
    /// Waiting jobs of the devices that are being worked on.
    queues: Mutex<HashMap<i64, VecDeque<Job>>>,
    statuses: Mutex<HashMap<i64, StatusRow>>,
    statuses_changed: Notify,
}

/// Receiving ends of the queues, for the tasks that `start` runs.
pub struct Receivers {
    inbox: mpsc::Receiver<inbox::Request>,
    saves: mpsc::Receiver<Save>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ingest {
    pub fn new(pool: &PgPool, config: &Config) -> (Self, Receivers) {
        let (inbox, inbox_receiver) = mpsc::channel(1_000);
        let (saves, saves_receiver) = mpsc::channel(5_000);
        let ingest = Self {
            inbox,
            saves,
            inbox_ids: IdSource::new(pool.clone(), "fleet_position_inbox_id_seq", 500),
            position_ids: IdSource::new(pool.clone(), "tc_positions_id_seq", 500),
            event_ids: IdSource::new(pool.clone(), "tc_events_id_seq", 50),
            in_flight: Arc::new(Semaphore::new(MAX_IN_FLIGHT as usize)),
            buffering: Mutex::new(Buffering::new(config)),
            buffered: AtomicUsize::new(0),
            buffer_filled: Notify::new(),
            queues: Mutex::default(),
            statuses: Mutex::default(),
            statuses_changed: Notify::new(),
        };
        (ingest, Receivers { inbox: inbox_receiver, saves: saves_receiver })
    }

    /// Notes the status of a device. Only the last one before the next transaction is written.
    pub fn save_status(&self, row: StatusRow) {
        lock(&self.statuses).insert(row.device_id, row);
        self.statuses_changed.notify_one();
    }

    /// Positions between the inbox and their transaction.
    pub fn in_flight(&self) -> usize {
        MAX_IN_FLIGHT as usize - self.in_flight.available_permits()
    }
}

/// Starts the tasks behind the queues. They end with the process.
pub fn start(core: &Arc<Core>, receivers: Receivers, stop: &CancellationToken) {
    tokio::spawn(inbox::run(core.clone(), receivers.inbox));
    tokio::spawn(saver::run(core.clone(), receivers.saves));
    let (core, stop) = (core.clone(), stop.clone());
    tokio::spawn(async move {
        tokio::select! {
            () = stop.cancelled() => {}
            () = core.release_buffered() => {}
        }
    });
}

impl Core {
    /// Stores positions in the order given. With `wait`, returns once a crash can no longer lose them.
    /// Otherwise waits only when too much is on its way already.
    pub async fn store_positions(self: &Arc<Self>, positions: Vec<Position>, wait: bool) -> Result<()> {
        if positions.is_empty() {
            return Ok(());
        }
        let (done, stored) = oneshot::channel();
        let request = inbox::Request { positions, done: wait.then_some(done) };
        self.ingest.inbox.send(request).await.map_err(|_| anyhow!("the server is stopping"))?;
        if wait {
            stored.await.map_err(|_| anyhow!("the position was not stored"))?;
        }
        Ok(())
    }

    /// Processes what a previous run left in the inbox. Call it before any device can connect, so that newer
    /// positions stay behind the older ones.
    pub async fn drain_inbox(self: &Arc<Self>) -> Result<()> {
        let (mut last, mut count) = (0, 0);
        loop {
            let rows = db::read_inbox(&self.pool, last, DRAIN_PAGE).await?;
            let Some(row) = rows.last() else { break };
            last = row.id;
            count += rows.len();
            for row in rows {
                self.admit(row).await;
            }
        }
        if count > 0 {
            tracing::info!(count, "continuing with positions from before the restart");
        }
        Ok(())
    }

    /// Passes a position on that is safe in the inbox.
    async fn admit(self: &Arc<Self>, row: InboxRow) {
        let Ok(permit) = self.ingest.in_flight.clone().acquire_owned().await else { return };
        let slot = Slot { inbox_id: row.id, tenant: row.tenant, _permit: permit };
        let ready = {
            let mut buffering = lock(&self.ingest.buffering);
            let ready = buffering.accept(row.position, slot, Instant::now());
            if ready.is_none() && self.ingest.buffered.fetch_add(1, Ordering::Relaxed) == 0 {
                self.ingest.buffer_filled.notify_one();
            }
            ready
        };
        if let Some((position, slot)) = ready {
            self.dispatch(position.device_id, Job::Position(Box::new(position), slot));
        }
    }

    async fn release_buffered(self: Arc<Self>) {
        /// Releasing in small groups costs less than waking up for every position.
        const STEP: Duration = Duration::from_millis(10);
        loop {
            let next = lock(&self.ingest.buffering).next_release();
            match next {
                Some(time) => tokio::time::sleep_until(tokio::time::Instant::from_std(time) + STEP).await,
                None => self.ingest.buffer_filled.notified().await,
            }
            // Dispatching while the lock is held keeps the order.
            let mut buffering = lock(&self.ingest.buffering);
            let released = buffering.release(Instant::now());
            self.ingest.buffered.fetch_sub(released.len(), Ordering::Relaxed);
            for (position, slot) in released {
                self.dispatch(position.device_id, Job::Position(Box::new(position), slot));
            }
        }
    }

    fn dispatch(self: &Arc<Self>, device_id: i64, job: Job) {
        let mut queues = lock(&self.ingest.queues);
        if let Some(queue) = queues.get_mut(&device_id) {
            queue.push_back(job);
        } else {
            queues.insert(device_id, VecDeque::new());
            tokio::spawn(device::run(self.clone(), device_id, job));
        }
    }

    /// Java `DeviceResource.updateAccumulators`: repeats the latest position with other totals.
    pub async fn update_accumulators(self: &Arc<Self>, values: DeviceAccumulators) -> Result<()> {
        let (done, result) = oneshot::channel();
        self.dispatch(values.device_id, Job::Accumulators(values, done));
        result.await.map_err(|_| anyhow!("the accumulators were not stored"))?
    }

    /// Finishes what is under way, after the listeners are closed. What is left stays in the inbox for the next start.
    pub async fn finish_positions(&self, limit: Duration) {
        let finish = async {
            let (done, stored) = oneshot::channel();
            let _ = self.ingest.inbox.send(inbox::Request { positions: Vec::new(), done: Some(done) }).await;
            let _ = stored.await;
            // Positions that wait for earlier ones are safe in the inbox.
            let waiting = lock(&self.ingest.buffering).drain();
            drop(waiting);
            let _ = self.ingest.in_flight.acquire_many(MAX_IN_FLIGHT).await;
            let (done, saved) = oneshot::channel();
            let _ = self.ingest.saves.send(Save { done: Some(done), ..Save::default() }).await;
            let _ = saved.await;
        };
        if tokio::time::timeout(limit, finish).await.is_err() {
            tracing::warn!("stopping with positions in the inbox, the next start continues with them");
        }
    }

    /// Stores events that belong to no position, such as a change of status, and sends their notifications.
    pub async fn report_events(self: &Arc<Self>, device_id: i64, events: Vec<fleet_processing::model::Event>) {
        let Some(entry) = self.cache.entry(device_id).filter(|_| !events.is_empty()) else { return };
        match self.prepare_events(entry.tenant, events, None).await {
            Ok(events) => {
                let save = Save { tenant: entry.tenant, device_id, events, ..Save::default() };
                let _ = self.ingest.saves.send(save).await;
            }
            Err(error) => tracing::warn!(device_id, "events were not stored: {error:#}"),
        }
    }
}

/// Java `new Date()` in a position that is stored again.
fn now() -> Option<Date> {
    Some(Date::now())
}
