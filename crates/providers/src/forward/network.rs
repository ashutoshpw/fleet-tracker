// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result};
use fleet_core::config::Config;
use fleet_core::keys;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::udp::UdpSender;

/// Chunks that may wait for one destination.
const CAPACITY: usize = 1024;

/// Copies what devices send to the same port of another server (`server.forward`).
/// Each device connection gets a connection of its own. Answers of the other server are ignored.
#[derive(Clone)]
pub struct NetworkForwarder {
    inner: Arc<Inner>,
}

struct Inner {
    destination: String,
    /// `None` means all protocols.
    protocols: Option<Vec<String>>,
    connect_timeout: Duration,
    write_timeout: Duration,
    connections: Mutex<HashMap<SocketAddr, mpsc::Sender<Vec<u8>>>>,
    datagrams: mpsc::Sender<(u16, Vec<u8>)>,
}

impl NetworkForwarder {
    /// Call it inside a tokio runtime.
    pub fn from_config(config: &Config) -> Option<Self> {
        let destination = config.get_string(&keys::SERVER_FORWARD)?;
        let protocols = config.get_string(&keys::SERVER_FORWARD_PROTOCOLS);
        let millis = |key| Duration::from_millis(config.get_i32(key).max(1) as u64);
        let (datagrams, mut receiver) = mpsc::channel::<(u16, Vec<u8>)>(CAPACITY);
        let mut sender = UdpSender::new(destination.clone());
        tokio::spawn(async move {
            while let Some((port, bytes)) = receiver.recv().await {
                if let Err(error) = sender.send(port, &bytes).await {
                    tracing::warn!("Network forwarding error: {error:#}");
                }
            }
        });
        Some(Self {
            inner: Arc::new(Inner {
                destination,
                protocols: protocols.map(|names| names.split([',', ' ']).map(str::to_owned).collect()),
                connect_timeout: millis(&keys::SERVER_FORWARD_CONNECT_TIMEOUT),
                write_timeout: millis(&keys::SERVER_FORWARD_WRITE_TIMEOUT),
                connections: Mutex::default(),
                datagrams,
            }),
        })
    }

    /// Whether data of this protocol is forwarded (`server.forward.protocols`).
    pub fn accepts(&self, protocol: &str) -> bool {
        self.inner.protocols.as_ref().is_none_or(|names| names.iter().any(|name| name == protocol))
    }

    /// Queues bytes exactly as they arrived. `port` is the local port of the device's connection.
    pub fn forward(&self, source: SocketAddr, port: u16, datagram: bool, data: &[u8]) {
        if datagram {
            if self.inner.datagrams.try_send((port, data.to_vec())).is_err() {
                tracing::warn!("Network forwarding error: too many datagrams are waiting");
            }
            return;
        }
        let mut connections = self.lock();
        let open = connections.get(&source).filter(|sender| !sender.is_closed());
        let sender = match open {
            Some(sender) => sender.clone(),
            None => {
                let sender = self.open(source, port);
                connections.insert(source, sender.clone());
                sender
            }
        };
        if sender.try_send(data.to_vec()).is_err() {
            // A gap would garble the stream, so it starts afresh with the next data.
            tracing::warn!("Network forwarding error: too much data is waiting");
            connections.remove(&source);
        }
    }

    /// The device's connection has ended. What is already queued still goes out.
    pub fn disconnect(&self, source: SocketAddr) {
        self.lock().remove(&source);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<SocketAddr, mpsc::Sender<Vec<u8>>>> {
        self.inner.connections.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self, source: SocketAddr, port: u16) -> mpsc::Sender<Vec<u8>> {
        let (sender, receiver) = mpsc::channel(CAPACITY);
        let (this, own) = (self.clone(), sender.downgrade());
        tokio::spawn(async move {
            if let Err(error) = this.inner.relay(port, receiver).await {
                tracing::warn!("Network forwarding error: {error:#}");
            }
            // The device may have a newer connection by now.
            let mut connections = this.lock();
            if let Some(own) = own.upgrade()
                && connections.get(&source).is_some_and(|current| current.same_channel(&own))
            {
                connections.remove(&source);
            }
        });
        sender
    }
}

impl Inner {
    /// Ends when the device disconnects, the other server closes or a step takes too long.
    async fn relay(&self, port: u16, mut receiver: mpsc::Receiver<Vec<u8>>) -> Result<()> {
        let connect = TcpStream::connect((&*self.destination, port));
        let stream = timeout(self.connect_timeout, connect).await.context("connection timed out")??;
        let (mut reader, mut writer) = stream.into_split();
        let mut answers = [0; 1024];
        loop {
            tokio::select! {
                data = receiver.recv() => {
                    let Some(data) = data else { return Ok(()) };
                    timeout(self.write_timeout, writer.write_all(&data)).await.context("write timed out")??;
                }
                read = reader.read(&mut answers) => {
                    if read? == 0 {
                        return Ok(());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::net::{TcpListener, UdpSocket};

    use super::*;

    fn forwarder(settings: &[(&str, &str)]) -> NetworkForwarder {
        let mut config = Config::new();
        config.set("server.forward", "127.0.0.1");
        settings.iter().for_each(|(key, value)| config.set(key, *value));
        NetworkForwarder::from_config(&config).unwrap()
    }

    async fn read(stream: &mut TcpStream, length: usize) -> String {
        let mut buffer = vec![0; length];
        timeout(Duration::from_secs(5), stream.read_exact(&mut buffer)).await.unwrap().unwrap();
        String::from_utf8(buffer).unwrap()
    }

    #[tokio::test]
    async fn copies_streams_one_for_one() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let forwarder = forwarder(&[]);
        let (one, two) = ("10.0.0.1:1000".parse().unwrap(), "10.0.0.2:1000".parse().unwrap());

        forwarder.forward(one, port, false, b"ab");
        forwarder.forward(one, port, false, b"cd");
        let (mut first, _) = listener.accept().await.unwrap();
        assert_eq!(read(&mut first, 4).await, "abcd");
        first.write_all(b"ignored").await.unwrap();

        forwarder.forward(two, port, false, b"xy");
        let (mut second, _) = listener.accept().await.unwrap();
        assert_eq!(read(&mut second, 2).await, "xy");

        // The device leaves: the rest arrives, then the copy closes too.
        forwarder.forward(one, port, false, b"ef");
        forwarder.disconnect(one);
        assert_eq!(read(&mut first, 2).await, "ef");
        assert_eq!(first.read(&mut [0; 1]).await.unwrap(), 0);

        // The other server closes: the next data opens a new connection.
        drop(second);
        while !forwarder.lock().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        forwarder.forward(two, port, false, b"zz");
        let (mut third, _) = listener.accept().await.unwrap();
        assert_eq!(read(&mut third, 2).await, "zz");
    }

    #[tokio::test]
    async fn copies_datagrams() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        forwarder(&[]).forward("10.0.0.1:1000".parse().unwrap(), port, true, b"abc");
        let mut buffer = [0; 10];
        let length = timeout(Duration::from_secs(5), server.recv(&mut buffer)).await.unwrap().unwrap();
        assert_eq!(&buffer[..length], b"abc");
    }

    #[tokio::test]
    async fn picks_protocols() {
        assert!(forwarder(&[]).accepts("gt06"));
        let some = forwarder(&[("server.forward.protocols", "osmand, gt06")]);
        assert!(some.accepts("gt06") && some.accepts("osmand") && !some.accepts("h02"));
        assert!(NetworkForwarder::from_config(&Config::new()).is_none());
    }
}
