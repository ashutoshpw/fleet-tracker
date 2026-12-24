//! Tests of the whole server. They need a Postgres where they may create databases, see `support`.

mod commands;
mod demo;
mod live;
mod outside;
mod positions;
mod restart;
mod support;
mod transport;

/// Defines a test with a database of its own, or skips it when there is no Postgres.
macro_rules! database_test {
    ($(async fn $name:ident($database:ident) $body:block)*) => { $(
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn $name() {
            let Some(database) = crate::support::TestDatabase::create().await else { return };
            let $database = &database;
            let limit = std::time::Duration::from_secs(60);
            tokio::time::timeout(limit, async { $body }).await.expect("the test takes too long");
            database.drop().await;
        }
    )* };
}
pub(crate) use database_test;
