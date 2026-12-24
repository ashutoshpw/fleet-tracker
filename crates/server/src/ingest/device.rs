//! Processes the positions of one device, one after the other.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use anyhow::{Result, bail};
use fleet_core::model::Position;
use fleet_processing::directory::Directory as _;
use fleet_processing::model::DeviceAccumulators;
use fleet_processing::{Handled, MotionColumns};
use futures_util::FutureExt as _;
use tokio::sync::oneshot;

use super::{Job, Save, Slot, lock, now};
use crate::app::Core;
use crate::db::{self, Backoff};

/// Works until the device has nothing left to do.
pub(super) async fn run(core: Arc<Core>, device_id: i64, first: Job) {
    let mut next = Some(first);
    while let Some(job) = next {
        match job {
            Job::Position(position, slot) => process(&core, *position, slot).await,
            Job::Accumulators(values, done) => accumulate(&core, values, done).await,
        }
        let mut queues = lock(&core.ingest.queues);
        next = queues.get_mut(&device_id).and_then(|queue| queue.pop_front());
        if next.is_none() {
            queues.remove(&device_id);
        }
    }
}

async fn process(core: &Arc<Core>, position: Position, slot: Slot) {
    let (device_id, inbox_id, tenant) = (position.device_id, slot.inbox_id, slot.tenant);
    let save = match AssertUnwindSafe(prepare(core, position, tenant)).catch_unwind().await {
        Ok(Ok(save)) => save,
        Ok(Err(error)) => {
            tracing::error!(device_id, inbox_id, "dropping a position: {error:#}");
            Save::default()
        }
        // The position would stop the server again after every start, so it has to go.
        Err(_) => {
            tracing::error!(device_id, inbox_id, "dropping a position after a panic");
            Save::default()
        }
    };
    let _ = core.ingest.saves.send(Save { slot: Some(slot), tenant, device_id, ..save }).await;
}

/// Loads the latest positions of the device and of the ones it is compared with.
async fn load_history(core: &Core, device_id: i64) -> Result<()> {
    let linked = core.cache.linked_devices(device_id);
    for id in std::iter::once(device_id).chain(linked.iter().map(|device| device.id)) {
        let mut backoff = Backoff::default();
        while let Err(error) = core.cache.load_history(id).await {
            match error.downcast_ref::<sqlx::Error>() {
                Some(cause) if db::is_temporary(cause) => backoff.wait().await,
                _ => return Err(error),
            }
        }
    }
    Ok(())
}

/// Java `ProcessingHandler`, up to the transaction.
async fn prepare(core: &Arc<Core>, position: Position, tenant: i64) -> Result<Save> {
    let device_id = position.device_id;
    let Some(entry) = core.cache.entry(device_id) else { return Ok(Save::default()) };
    load_history(core, device_id).await?;

    let Handled { mut position, filtered } = core.processor.handle(position).await;
    if filtered {
        return Ok(Save::default());
    }
    // Forwarders see the position before it has an ID, as in Traccar.
    core.forward_position(&position, &entry.device());

    position.id = core.ingest.position_ids.one().await?;
    let analysis = core.processor.analyze(&position);
    let stored = Arc::new(position);
    // An address that is looked up for a notification is shown, but not stored.
    let mut shown = (*stored).clone();
    let events = core.prepare_events(tenant, analysis.events, Some(&mut shown)).await?;
    let shown = Arc::new(shown);

    entry.update(|device| analysis.changes.apply(device), |_| ());
    if analysis.latest {
        core.cache.update_position(&entry, &shown);
    }
    let changed = analysis.latest || !analysis.changes.is_empty();
    let device = changed.then(|| {
        let mut state = entry.stored_state();
        if let Some(MotionColumns::Track { attributes, .. }) = analysis.changes.motion {
            state.attributes = attributes;
        }
        state
    });
    Ok(Save { position: Some(stored), device, events, live: analysis.latest.then_some(shown), ..Save::default() })
}

async fn accumulate(core: &Arc<Core>, values: DeviceAccumulators, done: oneshot::Sender<Result<()>>) {
    match prepare_accumulators(core, &values).await {
        Ok(save) => {
            let _ = core.ingest.saves.send(Save { done: Some(done), ..save }).await;
        }
        Err(error) => {
            let _ = done.send(Err(error));
        }
    }
}

async fn prepare_accumulators(core: &Core, values: &DeviceAccumulators) -> Result<Save> {
    let device_id = values.device_id;
    let Some(entry) = core.cache.entry(device_id) else { bail!("unknown device {device_id}") };
    core.cache.load_history(device_id).await?;
    let Some(latest) = core.cache.last_position(device_id) else { bail!("the device has no position") };
    let mut position = (*latest).clone();
    position.set(Position::KEY_TOTAL_DISTANCE, values.total_distance);
    position.set(Position::KEY_HOURS, values.hours);
    position.server_time = now();
    position.id = core.ingest.position_ids.one().await?;
    let position = Arc::new(position);
    core.cache.update_position(&entry, &position);
    Ok(Save {
        tenant: entry.tenant,
        device_id,
        position: Some(position.clone()),
        device: Some(entry.stored_state()),
        live: Some(position),
        ..Save::default()
    })
}
