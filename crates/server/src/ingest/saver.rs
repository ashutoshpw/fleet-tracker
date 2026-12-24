//! Stores finished positions, many in one transaction, and then tells everyone who waits for them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use anyhow::anyhow;
use fleet_core::model::Position;
use fleet_processing::model::Event;
use tokio::sync::mpsc;

use super::{Save, lock};
use crate::app::Core;
use crate::db::{self, Backoff, DeviceState, OutboxRow, StatusRow};

const MAX_BATCH: usize = 500;
/// Without positions to store, statuses wait a moment so that many devices share one transaction.
const STATUS_DELAY: Duration = Duration::from_millis(200);

pub(super) async fn run(core: Arc<Core>, mut saves: mpsc::Receiver<Save>) {
    let mut batch = Vec::with_capacity(MAX_BATCH);
    loop {
        tokio::select! {
            count = saves.recv_many(&mut batch, MAX_BATCH) => if count == 0 { return },
            () = async {
                core.ingest.statuses_changed.notified().await;
                tokio::time::sleep(STATUS_DELAY).await;
            } => {}
        }
        write_statuses(&core).await;
        store(&core, std::mem::take(&mut batch)).await;
    }
}

/// Writes the statuses in a transaction of their own, since nothing depends on them.
async fn write_statuses(core: &Core) {
    let mut rows: Vec<StatusRow> = lock(&core.ingest.statuses).drain().map(|(_, row)| row).collect();
    if rows.is_empty() {
        return;
    }
    // One order for all writers of these rows, so that they never wait for each other in a circle.
    rows.sort_by_key(|row| row.device_id);
    let result = async { db::update_statuses(&mut *core.pool.acquire().await?, &rows).await }.await;
    if let Err(error) = result {
        tracing::warn!(%error, "cannot store the status of devices, trying again");
        let mut waiting = lock(&core.ingest.statuses);
        for row in rows {
            waiting.entry(row.device_id).or_insert(row);
        }
        core.ingest.statuses_changed.notify_one();
    }
}

async fn store(core: &Arc<Core>, batch: Vec<Save>) {
    // Batches that still have to be written, the next one last.
    let mut parts = vec![batch];
    while let Some(mut part) = parts.pop() {
        match write(core, &part).await {
            Ok(present) => finish(core, part, &present).await,
            Err(error) if part.len() == 1 => {
                let Some(save) = part.pop() else { continue };
                tracing::error!(device_id = save.device_id, %error, "a position could not be stored");
                discard(core, &save).await;
                if let Some(done) = save.done {
                    let _ = done.send(Err(anyhow!(error)));
                }
            }
            // One of them is at fault. Halving finds it without giving up the others or their order.
            Err(_) => {
                let rest = part.split_off(part.len() / 2);
                parts.push(rest);
                parts.push(part);
            }
        }
    }
}

/// Writes a batch, waiting as long as the database is away. Returns the inbox rows that it took.
async fn write(core: &Core, batch: &[Save]) -> sqlx::Result<HashSet<i64>> {
    let mut backoff = Backoff::default();
    loop {
        match write_once(core, batch).await {
            Err(error) if db::is_temporary(&error) => {
                tracing::warn!(%error, count = batch.len(), "cannot store positions, trying again");
                backoff.wait().await;
            }
            result => return result,
        }
    }
}

/// Whether a save still has to be done. Its inbox row is gone when an earlier try succeeded after all, or when
/// another server was faster.
fn is_due(save: &Save, present: &HashSet<i64>) -> bool {
    save.slot.as_ref().is_none_or(|slot| present.contains(&slot.inbox_id))
}

async fn write_once(core: &Core, batch: &[Save]) -> sqlx::Result<HashSet<i64>> {
    let ids: Vec<i64> = batch.iter().filter_map(|save| save.slot.as_ref()).map(|slot| slot.inbox_id).collect();
    if ids.is_empty() && batch.iter().all(|save| save.position.is_none() && save.events.is_empty()) {
        return Ok(HashSet::new());
    }
    let mut transaction = core.pool.begin().await?;
    let present: HashSet<i64> = db::delete_inbox(&mut transaction, &ids).await?.into_iter().collect();
    let due = || batch.iter().filter(|save| is_due(save, &present));

    let positions: Vec<(i64, &Position)> =
        due().filter_map(|save| Some((save.tenant, save.position.as_deref()?))).collect();
    db::insert_positions(&mut transaction, &positions).await?;

    // The last state of a device covers the ones before it, except for attributes that only one of them has.
    let mut states: HashMap<i64, DeviceState> = HashMap::new();
    for state in due().filter_map(|save| save.device.as_ref()) {
        let attributes = states.remove(&state.id).and_then(|earlier| earlier.attributes);
        let attributes = state.attributes.clone().or(attributes);
        states.insert(state.id, DeviceState { attributes, ..state.clone() });
    }
    let mut states: Vec<&DeviceState> = states.values().collect();
    states.sort_by_key(|state| state.id);
    db::update_devices(&mut transaction, &states).await?;

    let events: Vec<(i64, &Event)> =
        due().flat_map(|save| save.events.iter().map(|event| (save.tenant, &event.event))).collect();
    db::insert_events(&mut transaction, &events).await?;
    let outbox: Vec<&OutboxRow> = due().flat_map(|save| &save.events).flat_map(|event| &event.outbox).collect();
    db::insert_outbox(&mut transaction, &outbox).await?;
    transaction.commit().await?;
    if !outbox.is_empty() {
        core.outbox_filled.notify_one();
    }
    Ok(present)
}

/// Everything that follows once a batch is stored.
async fn finish(core: &Arc<Core>, batch: Vec<Save>, present: &HashSet<i64>) {
    for save in batch {
        if is_due(&save, present) {
            if let Some(position) = &save.position {
                let protocol = position.protocol.as_deref().unwrap_or_default();
                core.statistics.message_stored(save.tenant, save.device_id, protocol);
            }
            for event in save.events {
                core.publish_event(save.tenant, event);
            }
            if let Some(position) = &save.live {
                core.hub.send_position(position);
            }
        }
        if let Some(done) = save.done {
            let _ = done.send(Ok(()));
        }
    }
}

/// Gives up on a position, so that it doesn't come back after every start.
async fn discard(core: &Core, save: &Save) {
    let Some(slot) = &save.slot else { return };
    let result = async { db::delete_inbox(&mut *core.pool.acquire().await?, &[slot.inbox_id]).await }.await;
    if let Err(error) = result {
        tracing::warn!(inbox_id = slot.inbox_id, %error, "cannot remove a position from the inbox");
    }
}
