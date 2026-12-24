//! Hands the messages in `fleet_outbox` over to Inngest.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value as Json, json};
use sqlx::Row as _;

use crate::app::Core;

const BATCH: i64 = 100;
/// Rows of other writers, and rows whose next try is due, are found by looking from time to time.
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const MAX_DELAY_SECONDS: f64 = 900.0;
/// About a day. After that a notification is of no use to anyone.
const MAX_ATTEMPTS: i32 = 100;
const MAX_ERROR_LENGTH: usize = 1000;

impl Core {
    pub async fn send_outbox(self: Arc<Self>) {
        loop {
            match self.send_outbox_batch().await {
                Ok(count) if count == BATCH as usize => continue,
                Ok(_) => {}
                Err(error) => tracing::warn!("cannot read the outbox: {error:#}"),
            }
            let _ = tokio::time::timeout(POLL_INTERVAL, self.outbox_filled.notified()).await;
        }
    }

    /// Sends the rows that are due, and returns how many there were.
    async fn send_outbox_batch(&self) -> Result<usize> {
        let Some(inngest) = &self.inngest else { return Ok(0) };
        let rows = sqlx::query(
            "SELECT id, name, payload, attempts FROM fleet_outbox WHERE nextattemptat <= now() ORDER BY id LIMIT $1",
        )
        .bind(BATCH)
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(0);
        }
        let mut ids = Vec::with_capacity(rows.len());
        let mut events = Vec::with_capacity(rows.len());
        for row in &rows {
            let id: i64 = row.try_get("id")?;
            let (name, data): (String, Json) = (row.try_get("name")?, row.try_get("payload")?);
            ids.push(id);
            // Inngest drops an event whose ID it has seen, so sending one twice does no harm.
            events.push(json!({ "id": format!("{}-{id}", self.outbox_prefix), "name": name, "data": data }));
        }
        match inngest.send(&events).await {
            Ok(_) => {
                sqlx::query("DELETE FROM fleet_outbox WHERE id = ANY($1)").bind(&ids).execute(&self.pool).await?;
            }
            Err(error) => {
                tracing::warn!(count = ids.len(), "Inngest did not take the messages: {error:#}");
                self.postpone(&ids, &format!("{error:#}")).await?;
            }
        }
        Ok(rows.len())
    }

    async fn postpone(&self, ids: &[i64], error: &str) -> Result<()> {
        sqlx::query(
            "UPDATE fleet_outbox SET attempts = attempts + 1, lasterror = $2, \
             nextattemptat = now() + make_interval(secs => least($3, 5 * power(2, least(attempts, 20)))) \
             WHERE id = ANY($1)",
        )
        .bind(ids)
        .bind(error.chars().take(MAX_ERROR_LENGTH).collect::<String>())
        .bind(MAX_DELAY_SECONDS)
        .execute(&self.pool)
        .await?;
        let dropped = sqlx::query("DELETE FROM fleet_outbox WHERE id = ANY($1) AND attempts >= $2")
            .bind(ids)
            .bind(MAX_ATTEMPTS)
            .execute(&self.pool)
            .await?;
        if dropped.rows_affected() > 0 {
            tracing::error!(count = dropped.rows_affected(), "gave up on messages for Inngest");
        }
        Ok(())
    }
}
