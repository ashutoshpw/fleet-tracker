use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use anyhow::{Context as _, Result};
use tokio::net::{UdpSocket, lookup_host};

/// Sends datagrams to a host name that is looked up each time, so a changed address is followed.
pub struct UdpSender {
    host: String,
    /// One socket for IPv4 and one for IPv6, opened when needed.
    sockets: [Option<UdpSocket>; 2],
}

impl UdpSender {
    pub fn new(host: String) -> Self {
        Self { host, sockets: [None, None] }
    }

    pub async fn send(&mut self, port: u16, bytes: &[u8]) -> Result<()> {
        // IPv4 first, as in Java. Nothing tells the sender when nobody listens at the other address.
        let targets: Vec<SocketAddr> = lookup_host((&*self.host, port)).await?.collect();
        let target = *targets.iter().find(|target| target.is_ipv4()).or(targets.first()).context("unknown host")?;
        let (slot, any): (_, IpAddr) = match target {
            SocketAddr::V4(_) => (0, Ipv4Addr::UNSPECIFIED.into()),
            SocketAddr::V6(_) => (1, Ipv6Addr::UNSPECIFIED.into()),
        };
        let slot = &mut self.sockets[slot];
        let socket = match slot {
            Some(socket) => socket,
            None => slot.insert(UdpSocket::bind((any, 0)).await?),
        };
        socket.send_to(bytes, target).await?;
        Ok(())
    }
}
