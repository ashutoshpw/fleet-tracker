//! Everything a decoder or encoder can reach outside its own message.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Result, bail};

use crate::buf::ByteBuf;
use crate::config::{Config, Key, scope};
use crate::date::{Date, TimeZone};
use crate::http::HttpResponse;
use crate::keys;
use crate::model::{Command, Position, Value};
use crate::pipeline::Message;
use crate::session::{DeviceSession, SessionRef};
use crate::util::units;

/// A network connection, or a listening UDP socket.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Channel {
    pub id: u64,
    pub local: SocketAddr,
    pub datagram: bool,
}

/// A device as decoders see it.
#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub id: i64,
    pub unique_id: String,
    pub model: Option<String>,
}

/// What the server offers to protocols. Calls may wait for the database.
pub trait Services: Send + Sync {
    fn config(&self) -> &Config;

    /// Finds the device of a connection. With no IDs, returns the one already known for it.
    fn device_session(
        &self,
        protocol: &str,
        channel: Option<&Channel>,
        remote: Option<SocketAddr>,
        unique_ids: &[&str],
    ) -> Result<Option<SessionRef>>;

    /// Finds a device without starting a session.
    fn lookup_device(&self, unique_ids: &[&str]) -> Result<Option<DeviceInfo>>;

    fn device(&self, device_id: i64) -> Option<DeviceInfo>;

    /// An attribute from the device, its groups or, if `server` is set, the server.
    fn attribute(&self, device_id: i64, name: &str, server: bool) -> Option<Value>;

    /// Stores a photo, video or sound and returns its file name.
    fn write_media(&self, unique_id: &str, data: &[u8], extension: &str) -> Result<Option<String>>;

    /// Takes waiting commands for a device out of the queue.
    fn read_queued_commands(&self, device_id: i64, count: usize) -> Result<Vec<Command>>;

    fn update_notification_token(&self, device_id: i64, token: &str) -> Result<()>;

    /// Passes on one complete frame of live video.
    fn video_frame(&self, frame: VideoFrame<'_>) -> Result<()>;

    /// Ends a live video stream.
    fn video_end(&self, device_id: i64, channel: i32);
}

/// One frame of a device's live video.
#[derive(Clone, Copy, Debug)]
pub struct VideoFrame<'a> {
    pub device_id: i64,
    pub channel: i32,
    /// Payload type of JT/T 1078, such as 98 for H.264.
    pub payload_type: i32,
    pub timestamp: i64,
    pub key_frame: bool,
    pub data: &'a [u8],
}

pub struct Context {
    protocol: String,
    services: Arc<dyn Services>,
    channel: Option<Channel>,
    remote: Option<SocketAddr>,
    outgoing: Vec<Message>,
    close: bool,
    model_override: Option<String>,
    media: Option<ByteBuf>,
    media_capacity: i32,
    media_session: Option<SessionRef>,
    state: HashMap<TypeId, Box<dyn Any + Send>>,
}

impl Context {
    pub fn new(protocol: &str, services: Arc<dyn Services>, channel: Option<Channel>) -> Self {
        Self {
            protocol: protocol.to_owned(),
            services,
            channel,
            remote: None,
            outgoing: Vec::new(),
            close: false,
            model_override: None,
            media: None,
            media_capacity: 0,
            media_session: None,
            state: HashMap::new(),
        }
    }

    /// Protocol name. Java `getProtocolName()`.
    pub fn protocol(&self) -> &str {
        &self.protocol
    }

    /// A position of this protocol for a device. Java `new Position(getProtocolName())`.
    pub fn new_position(&self, session: &DeviceSession) -> Position {
        let mut position = Position::new(&self.protocol);
        position.device_id = session.device_id;
        position
    }

    // ---- connection ----

    /// Whether replies can be sent. Java `channel != null`.
    pub fn has_channel(&self) -> bool {
        self.channel.is_some()
    }

    pub fn channel(&self) -> Option<&Channel> {
        self.channel.as_ref()
    }

    pub fn remote_address(&self) -> Option<SocketAddr> {
        self.remote
    }

    pub fn set_remote_address(&mut self, remote: Option<SocketAddr>) {
        self.remote = remote;
    }

    /// Sends a reply to the device: a `String`, `&str`, `ByteBuf`, HTTP response or MQTT message.
    /// Does nothing without a channel. Java `channel.writeAndFlush(new NetworkMessage(...))`.
    pub fn write(&mut self, message: impl Into<Message>) {
        if self.channel.is_some() {
            self.outgoing.push(message.into());
        }
    }

    /// Java `BaseHttpProtocolDecoder.sendResponse(channel, status)`.
    pub fn send_response(&mut self, status: u16) {
        self.send_response_body(status, ByteBuf::new());
    }

    pub fn send_response_body(&mut self, status: u16, body: impl Into<ByteBuf>) {
        self.write(HttpResponse::new(status, body.into()));
    }

    /// Closes the connection after pending replies.
    pub fn close(&mut self) {
        self.close = true;
    }

    pub fn is_closed(&self) -> bool {
        self.close
    }

    pub(crate) fn take_outgoing(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.outgoing)
    }

    /// State shared by the handlers of one pipeline, for encoders that need what a decoder learned.
    pub fn state<T: Any + Send + Default>(&mut self) -> &mut T {
        let value = self.state.entry(TypeId::of::<T>()).or_insert_with(|| Box::new(T::default()));
        value.downcast_mut().expect("the key is the type")
    }

    // ---- devices ----

    /// Finds the device by any of its IDs. Java `getDeviceSession(channel, remoteAddress, ids...)`.
    pub fn device_session(&mut self, unique_ids: &[&str]) -> Result<Option<SessionRef>> {
        self.services.device_session(&self.protocol, self.channel.as_ref(), self.remote, unique_ids)
    }

    /// The device already known for this connection. Java `getDeviceSession(channel, remoteAddress)`.
    pub fn existing_session(&mut self) -> Result<Option<SessionRef>> {
        self.device_session(&[])
    }

    /// Java `BaseMediaProtocolDecoder.getDeviceSession`: remembers the device in this pipeline only,
    /// so a video connection doesn't replace the device's main one.
    pub fn media_device_session(&mut self, unique_ids: &[&str]) -> Result<Option<SessionRef>> {
        if !unique_ids.is_empty() {
            self.media_session = self
                .services
                .lookup_device(unique_ids)?
                .map(|device| Arc::new(DeviceSession::new(device.id, device.unique_id, device.model)));
        }
        Ok(self.media_session.clone())
    }

    /// Java `getUniqueId(deviceId)`.
    pub fn unique_id(&self, device_id: i64) -> Result<String> {
        match self.services.device(device_id) {
            Some(device) => Ok(device.unique_id),
            None => bail!("unknown device {device_id}"),
        }
    }

    /// Model for a decoder. Java `getDeviceModel(deviceSession)`.
    pub fn session_model(&self, session: &DeviceSession) -> Option<String> {
        self.model_override.clone().or_else(|| session.model.clone())
    }

    /// Model for an encoder. Java `getDeviceModel(deviceId)`.
    pub fn device_model(&self, device_id: i64) -> Option<String> {
        self.model_override.clone().or_else(|| self.services.device(device_id)?.model)
    }

    pub fn set_model_override(&mut self, model: Option<String>) {
        self.model_override = model;
    }

    // ---- settings ----

    pub fn config(&self) -> &Config {
        self.services.config()
    }

    /// This protocol's own setting. Java `getConfig().getBoolean(Keys.X.withPrefix(getProtocolName()))`.
    pub fn protocol_bool(&self, key: &Key) -> bool {
        self.config().get_bool(&key.with_prefix(&self.protocol))
    }

    pub fn protocol_i32(&self, key: &Key) -> i32 {
        self.config().get_i32(&key.with_prefix(&self.protocol))
    }

    pub fn protocol_string(&self, key: &Key) -> Option<String> {
        self.config().get_string(&key.with_prefix(&self.protocol))
    }

    /// A setting from the device, its groups, the server or the configuration, in that order.
    /// Java `AttributeUtil.lookup`.
    pub fn lookup(&self, key: &Key, device_id: i64) -> Option<Value> {
        self.services
            .attribute(device_id, &key.name, key.has_scope(scope::SERVER))
            .or_else(|| {
                let configured = key.has_scope(scope::CONFIG).then(|| self.config().raw(&key.name)).flatten();
                configured.map(|value| Value::String(value.to_owned()))
            })
            .or_else(|| key.default.map(|value| Value::String(value.to_owned())))
    }

    pub fn lookup_bool(&self, key: &Key, device_id: i64) -> bool {
        self.lookup(key, device_id).and_then(|value| value.as_bool()).unwrap_or(false)
    }

    pub fn lookup_string(&self, key: &Key, device_id: i64) -> Option<String> {
        self.lookup(key, device_id).map(|value| value.to_string())
    }

    pub fn lookup_i32(&self, key: &Key, device_id: i64) -> i32 {
        self.lookup(key, device_id).and_then(|value| value.as_i32()).unwrap_or(0)
    }

    /// Java `getTimeZone(deviceId)`.
    pub fn time_zone(&self, device_id: i64) -> TimeZone {
        self.time_zone_or(device_id, "UTC")
    }

    pub fn time_zone_or(&self, device_id: i64, default: &str) -> TimeZone {
        self.configured_time_zone(device_id).unwrap_or_else(|| TimeZone::get(default))
    }

    /// The device's configured zone, if any. Java `getTimeZone(deviceId, null)`.
    pub fn configured_time_zone(&self, device_id: i64) -> Option<TimeZone> {
        self.lookup_string(&keys::DECODER_TIMEZONE, device_id).map(|name| TimeZone::get(&name))
    }

    /// Java `convertSpeed(value, defaultUnits)`: units are `kmh`, `mps`, `mph` or `kn`.
    pub fn convert_speed(&self, value: f64, default_units: &str) -> f64 {
        let units = self.config().get_string_or(&keys::PROTOCOL_SPEED.with_prefix(&self.protocol), default_units);
        match units.as_str() {
            "kmh" => units::knots_from_kph(value),
            "mps" => units::knots_from_mps(value),
            "mph" => units::knots_from_mph(value),
            _ => value,
        }
    }

    /// Address for devices to connect to, such as `10.0.0.1:5023`. Java `getServer(channel, delimiter)`.
    pub fn server(&self, delimiter: char) -> Option<String> {
        self.protocol_string(&keys::PROTOCOL_SERVER)
            .or_else(|| self.channel.as_ref().map(|c| format!("{}:{}", c.local.ip(), c.local.port())))
            .map(|server| server.replace(':', &delimiter.to_string()))
    }

    /// Java `AttributeUtil.getDevicePassword`.
    pub fn device_password(&self, device_id: i64, default: Option<&str>) -> Option<String> {
        self.lookup_string(&keys::DEVICE_PASSWORD, device_id)
            .or_else(|| self.protocol_string(&keys::PROTOCOL_DEVICE_PASSWORD))
            .or_else(|| default.map(str::to_owned))
    }

    /// Fills in the command's password unless it has one. Java `initDevicePassword`.
    pub fn init_device_password(&self, command: &mut Command, default: &str) {
        if !command.has_attribute(Command::KEY_DEVICE_PASSWORD) {
            let password = self.device_password(command.device_id, Some(default));
            command.set(Command::KEY_DEVICE_PASSWORD, password);
        }
    }

    // ---- positions, media, commands ----

    /// Marks a position as one without a location of its own. Java `getLastLocation`.
    pub fn last_location(&self, position: &mut Position, device_time: impl Into<Option<Date>>) {
        if position.device_id != 0 {
            position.outdated = true;
            if let Some(time) = device_time.into() {
                position.device_time = Some(time);
            }
        }
    }

    /// Buffer for a photo that arrives in pieces. Java `newMediaBuffer()`.
    pub fn new_media_buffer(&mut self) -> &mut ByteBuf {
        self.media_capacity = self.config().get_i32(&keys::MEDIA_BUFFER_SIZE);
        self.media.insert(ByteBuf::new())
    }

    /// Java `newMediaBuffer(size)`: fails if a device announces more than the configured limit.
    pub fn new_media_buffer_sized(&mut self, size: i32) -> Result<&mut ByteBuf> {
        self.media = None;
        if size < 0 || size > self.config().get_i32(&keys::MEDIA_BUFFER_SIZE) {
            bail!("media size exceeds limit");
        }
        self.media_capacity = size;
        Ok(self.media.insert(ByteBuf::new()))
    }

    /// The buffer started by `new_media_buffer`.
    pub fn media_buffer(&mut self) -> Option<&mut ByteBuf> {
        self.media.as_mut()
    }

    /// Bytes still missing from the size the buffer was started with. Java `maxWritableBytes()`.
    pub fn media_remaining(&self) -> i32 {
        self.media.as_ref().map_or(0, |buffer| self.media_capacity - buffer.writer_index())
    }

    /// Adds to the media buffer, up to the size it was started with.
    pub fn append_media(&mut self, data: &[u8]) -> Result<()> {
        let limit = self.media_capacity;
        let Some(buffer) = self.media.as_mut() else { bail!("no media in progress") };
        if buffer.writer_index() as i64 + data.len() as i64 > limit as i64 {
            bail!("media size exceeds limit");
        }
        buffer.write_bytes(data);
        Ok(())
    }

    /// Stores the media buffer and drops it. Java `writeMediaFile(uniqueId, extension)`.
    pub fn write_media_buffer(&mut self, unique_id: &str, extension: &str) -> Result<Option<String>> {
        match self.media.take() {
            Some(buffer) => self.services.write_media(unique_id, buffer.as_slice(), extension),
            None => Ok(None),
        }
    }

    /// Java `writeMediaFile(uniqueId, buf, extension)`.
    pub fn write_media(&self, unique_id: &str, data: &[u8], extension: &str) -> Result<Option<String>> {
        self.services.write_media(unique_id, data, extension)
    }

    pub fn read_queued_commands(&self, device_id: i64, count: usize) -> Result<Vec<Command>> {
        self.services.read_queued_commands(device_id, count)
    }

    pub fn update_notification_token(&self, device_id: i64, token: &str) -> Result<()> {
        self.services.update_notification_token(device_id, token)
    }

    pub fn video_frame(&self, frame: VideoFrame<'_>) -> Result<()> {
        self.services.video_frame(frame)
    }

    pub fn video_end(&self, device_id: i64, channel: i32) {
        self.services.video_end(device_id, channel);
    }
}
