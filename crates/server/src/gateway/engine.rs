// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; one task owns a connection and its handlers.

//! Runs the bytes of a connection through its protocol and acts on the result.

use std::future::Future;
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use fleet_core::context::{Channel, Context};
use fleet_core::date::Date;
use fleet_core::keys;
use fleet_core::model::{Command, Position};
use fleet_core::pipeline::{Event, Pipeline, Protocol, Received};
use fleet_processing::model::Device;
use tokio::sync::mpsc;

use super::Shared;
use crate::app::Core;
use crate::live::LogRecord;
use crate::services::DecoderServices;
use crate::sessions::{ChannelLink, ConnectionKey, LogOwner, Outgoing};

/// Commands that may wait for a connection that is busy.
const MAX_COMMANDS: usize = 100;
/// Video fills the log with nothing of interest after its first messages.
const VIDEO_PROTOCOL: &str = "jt1078";
const VIDEO_LOG_LIMIT: usize = 50;

/// Where connections of one port come from.
#[derive(Clone)]
pub(super) struct Source {
    pub shared: Shared,
    pub protocol: Arc<Protocol>,
    pub connector: usize,
}

/// Sends bytes to a device.
pub(super) trait Output: Send {
    fn send(&mut self, bytes: &[u8], remote: Option<SocketAddr>) -> impl Future<Output = Result<()>> + Send;
}

/// The handlers of one TCP connection or one UDP socket.
pub(super) struct Engine {
    pub core: Arc<Core>,
    pub channel: Channel,
    pub commands: mpsc::Receiver<Outgoing>,
    protocol: Arc<Protocol>,
    pipeline: Pipeline,
    context: Context,
    delay_replies: bool,
    save_empty: bool,
    add_address: bool,
    logged: usize,
}

/// A decoder with a mistake may panic on odd input. That ends its connection, never the server.
fn guard<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
        Err(anyhow!("the protocol handler panicked: {}", text.unwrap_or("no message")))
    })
}

impl Engine {
    pub fn new(source: &Source, local: SocketAddr, datagram: bool) -> Self {
        let core = source.shared.core.clone();
        let channel = source.shared.channel(local, datagram);
        let config = &core.config;
        let pipeline = source.protocol.connectors[source.connector].pipeline(config);
        let services = Arc::new(DecoderServices(core.clone()));
        let context = Context::new(source.protocol.name, services, Some(channel.clone()));
        let (sender, commands) = mpsc::channel(MAX_COMMANDS);
        core.sessions.open(channel.id, ChannelLink { live_commands: !pipeline.is_http(), commands: sender });
        Self {
            delay_replies: config.get_bool(&keys::SERVER_DELAY_ACKNOWLEDGEMENT) && !datagram,
            save_empty: config.get_bool(&keys::DATABASE_SAVE_EMPTY),
            add_address: config.get_bool(&keys::PROCESSING_REMOTE_ADDRESS_ENABLE) && !datagram,
            protocol: source.protocol.clone(),
            core,
            channel,
            commands,
            pipeline,
            context,
            logged: 0,
        }
    }

    fn key(&self, remote: Option<SocketAddr>) -> ConnectionKey {
        ConnectionKey::new(&self.channel, remote)
    }

    /// Handles received bytes. After an error a connection has to be closed.
    pub async fn receive(&mut self, bytes: &[u8], remote: SocketAddr, output: &mut impl Output) -> Result<()> {
        if let Some(forwarder) = &self.core.forwarders.network
            && forwarder.accepts(self.protocol.name)
        {
            forwarder.forward(remote, self.channel.local.port(), self.channel.datagram, bytes);
        }
        self.log(false, bytes, Some(remote));
        self.context.set_remote_address(Some(remote));
        let mut events = Vec::new();
        let result = guard(|| self.pipeline.receive(&mut self.context, bytes, &mut events));
        let handled = self.handle(events, Some(remote), output).await;
        self.show_log(bytes, remote);
        result.and(handled)
    }

    /// Whether the decoder asked to end the connection.
    pub fn is_closed(&self) -> bool {
        self.context.is_closed()
    }

    /// Sends replies and stores positions, in the order of the decoder. A device that is gone before it gets its
    /// reply has still reported its positions, so a failed reply counts only at the end.
    async fn handle(&mut self, events: Vec<Event>, remote: Option<SocketAddr>, output: &mut impl Output) -> Result<()> {
        // With `server.delayAcknowledgement` a device hears back only when its positions are safe.
        let mut held = Vec::new();
        let mut sent = Ok(());
        for event in events {
            match event {
                Event::Send(bytes) => {
                    held.push(bytes);
                    if self.delay_replies {
                        continue;
                    }
                }
                Event::Received(received) => held.extend(self.received(received, remote).await?),
            }
            self.send_all(&mut held, remote, output, &mut sent).await;
        }
        self.send_all(&mut held, remote, output, &mut sent).await;
        sent
    }

    /// Sends what was held, unless something went wrong before.
    async fn send_all(
        &mut self,
        held: &mut Vec<Vec<u8>>,
        remote: Option<SocketAddr>,
        output: &mut impl Output,
        sent: &mut Result<()>,
    ) {
        for bytes in held.drain(..) {
            if sent.is_ok() {
                *sent = self.send(&bytes, remote, output).await;
            }
        }
    }

    async fn send(&mut self, bytes: &[u8], remote: Option<SocketAddr>, output: &mut impl Output) -> Result<()> {
        self.log(true, bytes, remote);
        output.send(bytes, remote).await
    }

    /// Java `BaseProtocolDecoder.onMessageEvent` and the handlers after it. Returns encoded commands for the device.
    async fn received(&mut self, received: Received, remote: Option<SocketAddr>) -> Result<Vec<Vec<u8>>> {
        let core = self.core.clone();
        let mut devices: Vec<i64> = Vec::new();
        for position in received.positions.iter().flatten() {
            if !devices.contains(&position.device_id) {
                devices.push(position.device_id);
            }
        }
        let is_empty = received.positions.is_none();
        let current = if devices.is_empty() { core.connected_device(&self.key(remote))? } else { None };
        devices.extend(current.iter().map(|session| session.device_id));

        let tenant = devices.first().and_then(|id| core.cache.entry(*id)).map_or(0, |entry| entry.tenant);
        core.statistics.message_received(tenant);
        let mut commands = Vec::new();
        for device_id in devices {
            core.update_status(device_id, Device::STATUS_ONLINE, Some(Date::now())).await;
            commands.extend(self.queued_commands(device_id, remote).await?);
        }

        let mut positions = received.positions.unwrap_or_default();
        if let Some(session) = current.filter(|_| is_empty && self.save_empty) {
            let mut position = self.context.new_position(&session);
            self.context.last_location(&mut position, None);
            positions.push(position);
        }
        if let Some(remote) = remote.filter(|_| self.add_address) {
            positions.iter_mut().for_each(|position| position.set(Position::KEY_IP, remote.ip().to_string()));
        }
        core.store_positions(positions, self.delay_replies).await?;
        Ok(commands)
    }

    /// Java `BaseProtocolDecoder.sendQueuedCommands`.
    async fn queued_commands(&mut self, device_id: i64, remote: Option<SocketAddr>) -> Result<Vec<Vec<u8>>> {
        if self.pipeline.sends_queued_commands() {
            return Ok(Vec::new());
        }
        let session = self.core.sessions.device(device_id);
        let live = session.filter(|session| session.is_on(&self.key(remote)) && session.supports_live_commands());
        if live.as_ref().is_some_and(|session| session.queue_checked()) {
            return Ok(Vec::new());
        }
        let mut encoded = Vec::new();
        for command in self.core.take_commands(device_id, usize::MAX).await? {
            let kind = command.kind.clone();
            match self.encode(command) {
                Ok(bytes) => encoded.extend(bytes),
                Err(error) => tracing::warn!(device_id, kind, "queued command was not sent: {error:#}"),
            }
        }
        if let Some(session) = live {
            session.set_queue_checked();
        }
        Ok(encoded)
    }

    fn encode(&mut self, mut command: Command) -> Result<Option<Vec<u8>>> {
        guard(|| self.pipeline.send_command(&mut self.context, &self.protocol, &mut command))
    }

    /// Sends a command that someone gave just now.
    pub async fn command(&mut self, outgoing: Outgoing, output: &mut impl Output) -> Result<()> {
        let Outgoing { remote, command, done } = outgoing;
        self.context.set_remote_address(remote);
        match self.encode(command) {
            Ok(bytes) => {
                let sent = match bytes {
                    Some(bytes) => self.send(&bytes, remote, output).await,
                    None => Ok(()),
                };
                let _ = done.send(sent.as_ref().map(|_| ()).map_err(|error| error.to_string()));
                sent
            }
            Err(error) => {
                let _ = done.send(Err(error.to_string()));
                Ok(())
            }
        }
    }

    /// Seconds between requests of a protocol that asks for data.
    pub fn poll_interval(&self) -> Option<u64> {
        self.pipeline.poll_interval().and_then(|seconds| u64::try_from(seconds).ok())
    }

    pub async fn poll(&mut self, remote: SocketAddr, output: &mut impl Output) -> Result<()> {
        self.context.set_remote_address(Some(remote));
        let mut events = Vec::new();
        guard(|| self.pipeline.poll(&mut self.context, &mut events))?;
        self.handle(events, Some(remote), output).await
    }

    /// Ends a TCP connection: its devices are offline, unless they only send single requests.
    pub async fn close(mut self, remote: SocketAddr, stopping: bool) {
        self.context.set_remote_address(Some(remote));
        if let Err(error) = guard(|| {
            self.pipeline.closed(&mut self.context);
            Ok(())
        }) {
            tracing::warn!(protocol = self.protocol.name, "closing failed: {error:#}");
        }
        if let Some(forwarder) = &self.core.forwarders.network {
            forwarder.disconnect(remote);
        }
        let key = self.key(Some(remote));
        let devices = self.core.sessions.close(self.channel.id, &key);
        let ignored = self.core.connectionless.contains(self.protocol.name);
        // A restart of the server says nothing about the devices.
        if !self.pipeline.is_http() && !ignored && !stopping {
            for device_id in devices {
                self.core.update_status(device_id, Device::STATUS_OFFLINE, None).await;
            }
        }
    }

    fn log(&mut self, outgoing: bool, bytes: &[u8], remote: Option<SocketAddr>) {
        if !tracing::enabled!(target: "fleet::traffic", tracing::Level::DEBUG) {
            return;
        }
        if self.protocol.name == VIDEO_PROTOCOL {
            self.logged += 1;
            if self.logged > VIDEO_LOG_LIMIT {
                return;
            }
        }
        tracing::debug!(
            target: "fleet::traffic",
            "[{}{:08x}: {} {} {}] {}",
            if self.channel.datagram { 'U' } else { 'T' },
            self.channel.id,
            self.protocol.name,
            if outgoing { '>' } else { '<' },
            remote.map(|remote| remote.ip().to_string()).unwrap_or_default(),
            self.readable(bytes),
        );
    }

    fn readable(&self, bytes: &[u8]) -> String {
        let printable = |byte: &u8| (32..127).contains(byte) || matches!(byte, b'\r' | b'\n');
        if self.core.config.get_bool(&keys::LOGGER_TEXT_PROTOCOL) && bytes.iter().all(printable) {
            String::from_utf8_lossy(bytes).replace('\r', "\\r").replace('\n', "\\n")
        } else {
            hex::encode(bytes)
        }
    }

    /// Shows received data in browsers that have logs open.
    fn show_log(&self, bytes: &[u8], remote: SocketAddr) {
        if !self.core.hub.wants_logs() {
            return;
        }
        let Some(owner) = self.core.sessions.log_owner(&self.key(Some(remote))) else { return };
        let (device_id, unique_id) = match owner {
            LogOwner::Device { id, unique_id } => (id, unique_id),
            LogOwner::Unknown { unique_id } => (0, unique_id),
        };
        self.core.hub.send_log(&LogRecord {
            host: remote.ip().to_string(),
            protocol: self.protocol.name.to_owned(),
            unique_id: Some(unique_id),
            device_id,
            data: self.readable(bytes),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_only_an_error() {
        let error = guard(|| -> Result<()> { panic!("bad {}", "input") }).unwrap_err();
        assert_eq!(error.to_string(), "the protocol handler panicked: bad input");
        assert_eq!(guard(|| Ok(1)).unwrap(), 1);
    }
}
