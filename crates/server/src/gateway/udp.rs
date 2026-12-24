//! UDP ports. One socket and one set of handlers serve all devices of a protocol, as in Traccar.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::net::UdpSocket;
use tokio_util::sync::CancellationToken;

use super::engine::{Engine, Output, Source};
use super::{canonical, tcp};

const MAX_DATAGRAM: usize = 65_536;
/// Room for a burst while an earlier message is handled. The system may allow less.
const RECEIVE_BUFFER: usize = 4 * 1024 * 1024;

pub(super) fn bind(address: Option<IpAddr>, port: u16) -> Result<UdpSocket> {
    let socket = tcp::open_socket(address, port, true)?;
    let _ = socket.set_recv_buffer_size(RECEIVE_BUFFER);
    Ok(UdpSocket::from_std(socket.into())?)
}

struct Sender {
    socket: Arc<UdpSocket>,
    /// The socket speaks IPv6 and needs the longer form of an IPv4 address.
    mapped: bool,
}

impl Output for Sender {
    async fn send(&mut self, bytes: &[u8], remote: Option<SocketAddr>) -> Result<()> {
        let Some(remote) = remote else { return Ok(()) };
        let address = match remote.ip() {
            IpAddr::V4(ip) if self.mapped => SocketAddr::new(ip.to_ipv6_mapped().into(), remote.port()),
            _ => remote,
        };
        self.socket.send_to(bytes, address).await?;
        Ok(())
    }
}

pub(super) async fn serve(source: Source, socket: UdpSocket, stop: CancellationToken) {
    let protocol = source.protocol.name;
    let Ok(local) = socket.local_addr() else { return };
    let socket = Arc::new(socket);
    let mut engine = Engine::new(&source, local, true);
    let mut output = Sender { socket: socket.clone(), mapped: local.is_ipv6() };
    let mut buffer = vec![0; MAX_DATAGRAM];
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            Some(command) = engine.commands.recv() => {
                if let Err(error) = engine.command(command, &mut output).await {
                    tracing::warn!(protocol, "cannot send a command: {error:#}");
                }
            }
            received = socket.recv_from(&mut buffer) => {
                let (count, remote) = match received {
                    Ok((count, remote)) => (count, canonical(remote)),
                    Err(error) => {
                        // An earlier answer to a device that has gone comes back as an error here.
                        tracing::debug!(protocol, %error, "cannot receive");
                        tokio::time::sleep(Duration::from_millis(1)).await;
                        continue;
                    }
                };
                if let Err(error) = engine.receive(&buffer[..count], remote, &mut output).await {
                    tracing::warn!(protocol, %remote, "message failed: {error:#}");
                }
            }
        }
    }
}
