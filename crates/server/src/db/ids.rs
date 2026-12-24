use std::collections::VecDeque;

use anyhow::Result;
use sqlx::PgPool;
use tokio::sync::Mutex;

use super::{Backoff, is_temporary};

/// Hands out row IDs before the rows are written. Events and notifications refer to a position by its ID while
/// it is still on its way to the database.
pub struct IdSource {
    pool: PgPool,
    sequence: &'static str,
    block: i32,
    ids: Mutex<VecDeque<i64>>,
}

impl IdSource {
    pub fn new(pool: PgPool, sequence: &'static str, block: i32) -> Self {
        Self { pool, sequence, block, ids: Mutex::default() }
    }

    /// The next `count` IDs in rising order. Waits while the database is away.
    pub async fn take(&self, count: usize) -> Result<Vec<i64>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut ids = self.ids.lock().await;
        let mut backoff = Backoff::default();
        while ids.len() < count {
            let missing = self.block.max((count - ids.len()) as i32);
            let query = sqlx::query_scalar::<_, i64>("SELECT nextval($1::regclass) FROM generate_series(1, $2)")
                .bind(self.sequence)
                .bind(missing);
            match query.fetch_all(&self.pool).await {
                Ok(block) => ids.extend(block),
                Err(error) if is_temporary(&error) => {
                    tracing::warn!(%error, "waiting for the database");
                    backoff.wait().await;
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(ids.drain(..count).collect())
    }

    pub async fn one(&self) -> Result<i64> {
        Ok(self.take(1).await?[0])
    }
}
