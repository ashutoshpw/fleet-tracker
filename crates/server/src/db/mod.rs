//! Access to the shared Postgres database. `packages/db` owns the schema.

mod ids;
mod rows;
mod store;

pub use ids::IdSource;
pub use rows::{FromRow, Tenanted, columns};
pub use store::*;

use std::str::FromStr as _;
use std::time::Duration;

use anyhow::{Context as _, Result};
use fleet_core::date::Date;
use serde::Serialize;
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

/// Opens a pool whose sessions see the rows of every tenant.
pub async fn connect(url: &str, max_connections: u32) -> Result<PgPool> {
    let options =
        PgConnectOptions::from_str(url).context("the database URL is not valid")?.application_name("fleet-server");
    pool_options(max_connections).connect_with(options).await.context("cannot connect to the database")
}

/// Like `connect`, but opens the first connection only when it's needed.
pub fn connect_lazy(url: &str, max_connections: u32) -> Result<PgPool> {
    let options =
        PgConnectOptions::from_str(url).context("the database URL is not valid")?.application_name("fleet-server");
    Ok(pool_options(max_connections).connect_lazy_with(options))
}

fn pool_options(max_connections: u32) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(15))
        // Row-level security shows all tenants to this server only while the setting is on.
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query("SELECT set_config('fleet.system', 'on', false)").execute(connection).await?;
                Ok(())
            })
        })
}

/// Whether trying again later can help, because the database was not reachable or gave up for now.
pub fn is_temporary(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Io(_) | sqlx::Error::Tls(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => true,
        sqlx::Error::Protocol(_) | sqlx::Error::WorkerCrashed => true,
        // Connection trouble, serialization conflicts, lack of resources, and a server that is stopping or starting.
        // Class 25 is a connection that went read-only during a failover.
        sqlx::Error::Database(error) => {
            error.code().is_some_and(|code| ["08", "40", "53", "57", "58", "25"].iter().any(|c| code.starts_with(c)))
        }
        _ => false,
    }
}

/// Waits a little longer after each failure.
#[derive(Debug)]
pub struct Backoff {
    delay: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self { delay: Duration::from_millis(200) }
    }
}

impl Backoff {
    const MAXIMUM: Duration = Duration::from_secs(10);

    pub async fn wait(&mut self) {
        tokio::time::sleep(self.delay).await;
        self.delay = (self.delay * 2).min(Self::MAXIMUM);
    }
}

/// JSON text for a `jsonb` value. Postgres cannot keep the zero character there.
pub fn json_text(value: &impl Serialize) -> String {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    if text.contains("\\u0000") { remove_zero_escapes(&text) } else { text }
}

fn remove_zero_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('\\') {
        out.push_str(&rest[..position]);
        rest = &rest[position..];
        // Every backslash in JSON starts an escape: one more character, or `u` and four digits.
        let length = if rest.as_bytes().get(1) == Some(&b'u') { 6 } else { 2 };
        let (escape, after) = rest.split_at(length.min(rest.len()));
        if escape != "\\u0000" {
            out.push_str(escape);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Text for a `varchar` column with a limit, without the zero character.
pub fn column_text(text: &str, limit: usize) -> String {
    text.chars().filter(|c| *c != '\0').take(limit).collect()
}

/// References are stored as null instead of zero.
pub fn reference(id: i64) -> Option<i64> {
    (id != 0).then_some(id)
}

pub fn timestamp(date: Option<Date>) -> Option<chrono::DateTime<chrono::Utc>> {
    date.map(Date::to_utc)
}

pub fn date(time: Option<chrono::DateTime<chrono::Utc>>) -> Option<Date> {
    time.map(|time| Date::new(time.timestamp_millis()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_has_no_zero_characters() {
        assert_eq!(json_text(&"a\0b\\u0000\n"), r#""ab\\u0000\n""#);
        assert_eq!(json_text(&serde_json::json!({"a\0": 1.0})), r#"{"a":1.0}"#);
        assert_eq!(column_text("a\0bcd", 3), "abc");
    }
}
