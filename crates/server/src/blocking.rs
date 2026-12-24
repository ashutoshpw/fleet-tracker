//! Database work for decoders, which are ordinary functions and cannot wait for a future.

use std::future::Future;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use tokio::runtime::{EnterGuard, Handle};

const TIMEOUT: Duration = Duration::from_secs(30);

/// A small runtime of its own. Connections block one of the main threads while they wait for it, so the work
/// has to go on even when all main threads are blocked.
#[derive(Clone)]
pub struct Blocking {
    handle: Handle,
}

impl Blocking {
    pub fn start() -> Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("fleet-blocking".to_owned()).spawn(move || {
            match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => {
                    let _ = sender.send(Ok(runtime.handle().clone()));
                    runtime.block_on(std::future::pending::<()>());
                }
                Err(error) => {
                    let _ = sender.send(Err(error));
                }
            }
        })?;
        Ok(Self { handle: receiver.recv().context("the helper thread stopped")?? })
    }

    /// Waits for a future from code inside a multi-threaded runtime.
    pub fn run<T: Send + 'static>(&self, work: impl Future<Output = Result<T>> + Send + 'static) -> Result<T> {
        let (sender, receiver) = mpsc::sync_channel(1);
        self.handle.spawn(async move {
            let _ = sender.send(work.await);
        });
        tokio::task::block_in_place(|| receiver.recv_timeout(TIMEOUT)).context("the database did not answer in time")?
    }

    /// Lets things that belong to a runtime be created for this one.
    pub fn enter(&self) -> EnterGuard<'_> {
        self.handle.enter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn works_while_every_main_thread_waits() {
        let blocking = Blocking::start().unwrap();
        let tasks: Vec<_> = (0..64)
            .map(|index| {
                let blocking = blocking.clone();
                tokio::spawn(async move {
                    blocking.run(async move {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                        Ok(index)
                    })
                })
            })
            .collect();
        for (index, task) in tasks.into_iter().enumerate() {
            assert_eq!(task.await.unwrap().unwrap(), index);
        }
    }
}
