//! Writes decoded positions to the inbox table, as many at a time as have come in.

use std::sync::Arc;

use fleet_core::model::Position;
use tokio::sync::{mpsc, oneshot};

use crate::app::Core;
use crate::db::{self, Backoff, InboxRow};

/// Requests that are written together. Each one holds the positions of one message.
const MAX_REQUESTS: usize = 500;

pub(super) struct Request {
    pub positions: Vec<Position>,
    pub done: Option<oneshot::Sender<()>>,
}

pub(super) async fn run(core: Arc<Core>, mut requests: mpsc::Receiver<Request>) {
    let mut batch = Vec::with_capacity(MAX_REQUESTS);
    while requests.recv_many(&mut batch, MAX_REQUESTS).await > 0 {
        let mut rows = Vec::with_capacity(batch.len());
        let mut waiting = Vec::new();
        for request in batch.drain(..) {
            waiting.extend(request.done);
            for position in request.positions {
                match core.cache.entry(position.device_id) {
                    Some(entry) => rows.push(InboxRow { id: 0, tenant: entry.tenant, position }),
                    None => tracing::warn!(device_id = position.device_id, "dropping a position of a removed device"),
                }
            }
        }
        let rows = store(&core, rows).await;
        for done in waiting {
            let _ = done.send(());
        }
        for row in rows {
            core.admit(row).await;
        }
    }
}

/// Writes rows and returns the ones that are stored. Waits as long as the database is away.
async fn store(core: &Core, mut rows: Vec<InboxRow>) -> Vec<InboxRow> {
    if rows.is_empty() {
        return rows;
    }
    match core.ingest.inbox_ids.take(rows.len()).await {
        Ok(ids) => rows.iter_mut().zip(ids).for_each(|(row, id)| row.id = id),
        Err(error) => {
            tracing::error!(count = rows.len(), "positions are lost, no inbox IDs: {error:#}");
            return Vec::new();
        }
    }
    match insert(core, &rows).await {
        Ok(()) => rows,
        Err(error) if rows.len() == 1 => {
            tracing::error!(device_id = rows[0].position.device_id, %error, "dropping a position that cannot be stored");
            Vec::new()
        }
        // Something is wrong with one of them, which must not hurt the others.
        Err(_) => {
            let mut stored = Vec::with_capacity(rows.len());
            for row in rows {
                match insert(core, std::slice::from_ref(&row)).await {
                    Ok(()) => stored.push(row),
                    Err(error) => {
                        let device_id = row.position.device_id;
                        tracing::error!(device_id, %error, "dropping a position that cannot be stored");
                    }
                }
            }
            stored
        }
    }
}

async fn insert(core: &Core, rows: &[InboxRow]) -> sqlx::Result<()> {
    let mut backoff = Backoff::default();
    let mut repeated = false;
    loop {
        match db::insert_inbox(&core.pool, rows).await {
            Ok(()) => return Ok(()),
            // The connection broke after an earlier try was stored.
            Err(sqlx::Error::Database(error)) if repeated && error.is_unique_violation() => return Ok(()),
            Err(error) if db::is_temporary(&error) => {
                tracing::warn!(%error, count = rows.len(), "cannot store positions, trying again");
                repeated = true;
                backoff.wait().await;
            }
            Err(error) => return Err(error),
        }
    }
}
