//! Protocol definitions, and the engine that runs a connection's bytes through their handlers.
//!
//! The engine does no input or output. The server gives it received bytes and sends what it returns.

use std::net::SocketAddr;

use anyhow::{Context as _, Result, bail};

use crate::buf::ByteBuf;
use crate::config::Config;
use crate::context::Context;
use crate::frame::FrameDecoder;
use crate::http::{self, HttpDecoder, HttpMessage, HttpRequest, HttpResponse};
use crate::keys;
use crate::model::{Command, Position, Value};
use crate::mqtt::{self, MqttMessage};
use crate::util::data;

/// What travels between handlers.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Binary(ByteBuf),
    Text(String),
    HttpRequest(HttpRequest),
    HttpResponse(HttpResponse),
    Mqtt(MqttMessage),
}

impl Message {
    /// The message as bytes. Decoders after a frame decoder always get this kind.
    pub fn into_binary(self) -> Result<ByteBuf> {
        match self {
            Message::Binary(buf) => Ok(buf),
            other => bail!("expected binary data, got {other:?}"),
        }
    }

    /// The message as text. Decoders after a string decoder always get this kind.
    pub fn into_text(self) -> Result<String> {
        match self {
            Message::Text(text) => Ok(text),
            other => bail!("expected text, got {other:?}"),
        }
    }

    pub fn into_request(self) -> Result<HttpRequest> {
        match self {
            Message::HttpRequest(request) => Ok(request),
            other => bail!("expected an HTTP request, got {other:?}"),
        }
    }
}

macro_rules! message_from {
    ($($ty:ty => $variant:ident;)*) => {
        $(impl From<$ty> for Message {
            fn from(value: $ty) -> Self {
                Message::$variant(value.into())
            }
        })*
    };
}

message_from! {
    ByteBuf => Binary;
    Vec<u8> => Binary;
    String => Text;
    &str => Text;
    HttpRequest => HttpRequest;
    HttpResponse => HttpResponse;
    MqttMessage => Mqtt;
}

/// Decoded positions. `None` when the message holds none.
pub type Decoded = Result<Option<Vec<Position>>>;

pub trait ProtocolDecoder: Send {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded;

    /// Whether the decoder sends waiting commands itself, so the server shouldn't.
    /// True where Java overrides `sendQueuedCommands` with an empty method.
    fn sends_queued_commands(&self) -> bool {
        false
    }

    /// Called once when the connection ends. Java `channelInactive`.
    fn closed(&mut self, _ctx: &mut Context) {}

    /// Applies a setter from Traccar's tests.
    #[doc(hidden)]
    fn configure(&mut self, setting: &str, _value: &Value) -> Result<()> {
        bail!("no setting {setting}")
    }
}

pub trait ProtocolEncoder: Send {
    /// Turns a command into a message, or returns `None` if this command can't be sent.
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>>;

    #[doc(hidden)]
    fn configure(&mut self, setting: &str, _value: &Value) -> Result<()> {
        bail!("no setting {setting}")
    }
}

/// Changes outgoing bytes just before they are sent.
pub trait FrameEncoder: Send {
    fn encode(&mut self, ctx: &mut Context, message: ByteBuf) -> Result<ByteBuf>;
}

/// Sends a request at a fixed interval.
pub trait Poller: Send {
    /// Seconds.
    fn interval(&self) -> i64;

    fn send_request(&mut self, ctx: &mut Context) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Ascii,
    Latin1,
}

enum Stage {
    Frame { decoder: Box<dyn FrameDecoder>, buffer: ByteBuf },
    FrameEncoder(Box<dyn FrameEncoder>),
    StringDecoder(Charset),
    StringEncoder(Charset),
    Http(HttpDecoder),
    Mqtt(ByteBuf),
    Encoder(Box<dyn ProtocolEncoder>),
    Decoder(Box<dyn ProtocolDecoder>),
    Poller(Box<dyn Poller>),
}

/// Handlers of one connection, in the order bytes arrive.
#[derive(Default)]
pub struct Pipeline {
    stages: Vec<Stage>,
}

/// The result of one message from a device.
#[derive(Debug, Default)]
pub struct Received {
    pub positions: Option<Vec<Position>>,
}

/// Bytes to send, and what a device's data decoded to, in order.
#[derive(Debug)]
pub enum Event {
    Send(Vec<u8>),
    Received(Received),
}

impl Pipeline {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, stage: Stage) -> &mut Self {
        self.stages.push(stage);
        self
    }

    pub fn frame(&mut self, decoder: impl FrameDecoder + 'static) -> &mut Self {
        self.push(Stage::Frame { decoder: Box::new(decoder), buffer: ByteBuf::new() })
    }

    pub fn frame_encoder(&mut self, encoder: impl FrameEncoder + 'static) -> &mut Self {
        self.push(Stage::FrameEncoder(Box::new(encoder)))
    }

    /// Java `new StringDecoder()`, which reads UTF-8.
    pub fn string_decoder(&mut self) -> &mut Self {
        self.string_decoder_with(Charset::Utf8)
    }

    pub fn string_decoder_with(&mut self, charset: Charset) -> &mut Self {
        self.push(Stage::StringDecoder(charset))
    }

    /// Java `new StringEncoder()`. Custom commands are sent as text when this is present, and as hex otherwise.
    pub fn string_encoder(&mut self) -> &mut Self {
        self.string_encoder_with(Charset::Utf8)
    }

    pub fn string_encoder_with(&mut self, charset: Charset) -> &mut Self {
        self.push(Stage::StringEncoder(charset))
    }

    /// Java `HttpResponseEncoder`, `HttpRequestDecoder` and `HttpObjectAggregator` together.
    pub fn http(&mut self, max_length: usize) -> &mut Self {
        self.push(Stage::Http(HttpDecoder::requests(max_length)))
    }

    /// Java `HttpRequestEncoder`, `HttpResponseDecoder` and `HttpObjectAggregator` together.
    pub fn http_client(&mut self, max_length: usize) -> &mut Self {
        self.push(Stage::Http(HttpDecoder::responses(max_length)))
    }

    /// Java `MqttEncoder` and `MqttDecoder`.
    pub fn mqtt(&mut self) -> &mut Self {
        self.push(Stage::Mqtt(ByteBuf::new()))
    }

    pub fn encoder(&mut self, encoder: impl ProtocolEncoder + 'static) -> &mut Self {
        self.push(Stage::Encoder(Box::new(encoder)))
    }

    pub fn decoder(&mut self, decoder: impl ProtocolDecoder + 'static) -> &mut Self {
        self.push(Stage::Decoder(Box::new(decoder)))
    }

    pub fn poller(&mut self, poller: impl Poller + 'static) -> &mut Self {
        self.push(Stage::Poller(Box::new(poller)))
    }

    /// Whether replies can only follow a request, so a command can't be sent at any time.
    pub fn is_http(&self) -> bool {
        self.stages.iter().any(|stage| matches!(stage, Stage::Http(_)))
    }

    /// Runs received bytes through the handlers. After an error the connection should be closed,
    /// though events collected before it are still valid.
    pub fn receive(&mut self, ctx: &mut Context, bytes: &[u8], events: &mut Vec<Event>) -> Result<()> {
        self.inbound(0, ctx, Message::Binary(ByteBuf::from(bytes)), events)
    }

    fn inbound(&mut self, index: usize, ctx: &mut Context, message: Message, events: &mut Vec<Event>) -> Result<()> {
        let Some(stage) = self.stages.get_mut(index) else { return Ok(()) };
        match (stage, message) {
            (Stage::Frame { buffer, .. }, Message::Binary(bytes)) => {
                buffer.write_buf(&bytes);
                self.read_frames(index, ctx, events)
            }
            (Stage::StringDecoder(charset), Message::Binary(bytes)) => {
                let text = match charset {
                    Charset::Utf8 => bytes.to_utf8(),
                    Charset::Ascii => bytes.to_ascii(),
                    Charset::Latin1 => crate::util::text::decode_latin1(bytes.as_slice()),
                };
                self.inbound(index + 1, ctx, Message::Text(text), events)
            }
            (Stage::Http(decoder), Message::Binary(bytes)) => {
                decoder.push(bytes.as_slice());
                self.read_http(index, ctx, events)
            }
            (Stage::Mqtt(buffer), Message::Binary(bytes)) => {
                buffer.write_buf(&bytes);
                loop {
                    let Some(Stage::Mqtt(buffer)) = self.stages.get_mut(index) else { return Ok(()) };
                    let packet = mqtt::decode_packet(buffer)?;
                    buffer.discard_read_bytes();
                    let Some(packet) = packet else { return Ok(()) };
                    self.inbound(index + 1, ctx, Message::Mqtt(packet), events)?;
                }
            }
            (Stage::Decoder(decoder), message) => {
                let save_original = ctx.config().get_bool(&keys::DATABASE_SAVE_ORIGINAL);
                let original = save_original.then(|| match &message {
                    Message::Binary(buf) => Some(data::print_hex(buf.as_full_slice())),
                    Message::Text(text) => Some(data::print_hex(ByteBuf::from(text.as_str()).as_slice())),
                    _ => None,
                });
                let result = decoder.decode(ctx, message);
                self.flush(ctx, events)?;
                let mut positions = result?;
                if let (Some(positions), Some(Some(original))) = (&mut positions, original) {
                    positions.iter_mut().for_each(|p| p.set(Position::KEY_ORIGINAL, &original));
                }
                events.push(Event::Received(Received { positions }));
                Ok(())
            }
            (_, message) => self.inbound(index + 1, ctx, message, events),
        }
    }

    /// Keeps calling the frame decoder while it takes bytes, as Netty's `ByteToMessageDecoder` does.
    fn read_frames(&mut self, index: usize, ctx: &mut Context, events: &mut Vec<Event>) -> Result<()> {
        loop {
            let Some(Stage::Frame { decoder, buffer }) = self.stages.get_mut(index) else { return Ok(()) };
            if ctx.is_closed() {
                return Ok(());
            }
            if !buffer.is_readable() {
                buffer.clear();
                return self.flush(ctx, events);
            }
            let before = buffer.readable_bytes();
            let frame = decoder.decode(ctx, buffer)?;
            let consumed = buffer.readable_bytes() != before;
            match frame {
                Some(frame) => {
                    if !consumed {
                        bail!("frame decoder returned a message without reading");
                    }
                    self.flush(ctx, events)?;
                    self.inbound(index + 1, ctx, Message::Binary(frame), events)?;
                }
                None => {
                    if buffer.readable_bytes() > decoder.max_frame_length() {
                        bail!("frame exceeds {} bytes", decoder.max_frame_length());
                    }
                    if !consumed {
                        buffer.discard_read_bytes();
                        return self.flush(ctx, events);
                    }
                }
            }
        }
    }

    fn read_http(&mut self, index: usize, ctx: &mut Context, events: &mut Vec<Event>) -> Result<()> {
        loop {
            let Some(Stage::Http(decoder)) = self.stages.get_mut(index) else { return Ok(()) };
            if decoder.take_continue() {
                events.push(Event::Send(b"HTTP/1.1 100 Continue\r\n\r\n".to_vec()));
            }
            let message = match decoder.next()? {
                Some(HttpMessage::Request(request)) => Message::HttpRequest(request),
                Some(HttpMessage::Response(response)) => Message::HttpResponse(response),
                None => return Ok(()),
            };
            self.inbound(index + 1, ctx, message, events)?;
        }
    }

    /// Encodes replies that handlers wrote to the context.
    fn flush(&mut self, ctx: &mut Context, events: &mut Vec<Event>) -> Result<()> {
        for message in ctx.take_outgoing() {
            if let Some(bytes) = self.outbound(ctx, message)? {
                events.push(Event::Send(bytes));
            }
        }
        Ok(())
    }

    /// Runs a message through the encoders, from the last handler to the first.
    fn outbound(&mut self, ctx: &mut Context, mut message: Message) -> Result<Option<Vec<u8>>> {
        for stage in self.stages.iter_mut().rev() {
            message = match (stage, message) {
                (Stage::StringEncoder(charset), Message::Text(text)) => Message::from(match charset {
                    Charset::Utf8 => text.into_bytes(),
                    Charset::Ascii => crate::java::ascii_bytes(&text),
                    Charset::Latin1 => text.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect(),
                }),
                (Stage::Http(_), Message::HttpResponse(response)) => Message::Binary(http::encode_response(&response)),
                (Stage::Http(_), Message::HttpRequest(request)) => Message::Binary(http::encode_request(&request)),
                (Stage::Mqtt(_), Message::Mqtt(packet)) => Message::Binary(mqtt::encode_packet(&packet)?),
                (Stage::FrameEncoder(encoder), Message::Binary(buf)) => Message::Binary(encoder.encode(ctx, buf)?),
                (_, message) => message,
            };
        }
        match message {
            Message::Binary(buf) if buf.is_readable() => Ok(Some(buf.as_slice().to_vec())),
            Message::Binary(_) => Ok(None),
            other => bail!("no encoder for {other:?}"),
        }
    }

    /// Runs a command through the protocol's encoder only, before text and frame encoders.
    pub fn encode_command(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        for stage in self.stages.iter_mut().rev() {
            if let Stage::Encoder(encoder) = stage {
                return encoder.encode(ctx, command);
            }
        }
        Ok(None)
    }

    /// Bytes for a command. Java `BaseProtocol.sendDataCommand`.
    /// `None` when the encoder has nothing to send for it.
    pub fn send_command(
        &mut self,
        ctx: &mut Context,
        protocol: &Protocol,
        command: &mut Command,
    ) -> Result<Option<Vec<u8>>> {
        let message = if protocol.data_commands.contains(&command.kind.as_str()) {
            self.encode_command(ctx, command)?
        } else if command.kind == Command::TYPE_CUSTOM {
            let text = command.get_string(Command::KEY_DATA).context("command has no data")?;
            let as_text = self.stages.iter().any(|stage| matches!(stage, Stage::StringEncoder(_)));
            Some(if as_text {
                Message::Text(text.replace("\\r", "\r").replace("\\n", "\n"))
            } else {
                Message::from(data::parse_hex(&text)?)
            })
        } else {
            bail!("Command {} is not supported in protocol {}", command.kind, protocol.name);
        };
        match message {
            Some(message) => self.outbound(ctx, message),
            None => Ok(None),
        }
    }

    pub fn sends_queued_commands(&self) -> bool {
        self.stages.iter().any(|stage| matches!(stage, Stage::Decoder(decoder) if decoder.sends_queued_commands()))
    }

    /// Tells the decoder that the connection ended.
    pub fn closed(&mut self, ctx: &mut Context) {
        for stage in &mut self.stages {
            if let Stage::Decoder(decoder) = stage {
                decoder.closed(ctx);
            }
        }
    }

    /// Seconds between polls, if this pipeline polls.
    pub fn poll_interval(&self) -> Option<i64> {
        self.stages.iter().find_map(|stage| match stage {
            Stage::Poller(poller) => Some(poller.interval()).filter(|&interval| interval > 0),
            _ => None,
        })
    }

    pub fn poll(&mut self, ctx: &mut Context, events: &mut Vec<Event>) -> Result<()> {
        for stage in &mut self.stages {
            if let Stage::Poller(poller) = stage {
                poller.send_request(ctx)?;
            }
        }
        self.flush(ctx, events)
    }

    /// Applies a setter from Traccar's tests to the first handler that has it.
    #[doc(hidden)]
    pub fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        for stage in &mut self.stages {
            let applied = match stage {
                Stage::Frame { decoder, .. } => decoder.configure(setting, value),
                Stage::Encoder(encoder) => encoder.configure(setting, value),
                Stage::Decoder(decoder) => decoder.configure(setting, value),
                _ => continue,
            };
            if applied.is_ok() {
                return Ok(());
            }
        }
        bail!("no handler has the setting {setting}")
    }

    /// Raw messages written by the decoder, before text, HTTP and frame encoders.
    #[doc(hidden)]
    pub fn decode_once(&mut self, ctx: &mut Context, message: Message) -> (Decoded, Vec<Message>) {
        for stage in &mut self.stages {
            if let Stage::Decoder(decoder) = stage {
                let result = decoder.decode(ctx, message);
                return (result, ctx.take_outgoing());
            }
        }
        (Err(anyhow::anyhow!("no decoder")), Vec::new())
    }

    /// Frames that the first handler makes of some bytes.
    #[doc(hidden)]
    pub fn frames_once(&mut self, ctx: &mut Context, bytes: &ByteBuf) -> Result<Vec<ByteBuf>> {
        let Some(Stage::Frame { decoder, buffer }) = self.stages.first_mut() else { bail!("no frame decoder") };
        if !buffer.is_readable() {
            buffer.clear();
        }
        buffer.write_buf(bytes);
        let mut frames = Vec::new();
        while buffer.is_readable() {
            let before = buffer.readable_bytes();
            match decoder.decode(ctx, buffer)? {
                Some(frame) => frames.push(frame),
                None if buffer.readable_bytes() == before => break,
                None => {}
            }
        }
        Ok(frames)
    }

    #[doc(hidden)]
    pub fn encode_frame_once(&mut self, ctx: &mut Context, bytes: ByteBuf) -> Result<ByteBuf> {
        match self.stages.first_mut() {
            Some(Stage::FrameEncoder(encoder)) => encoder.encode(ctx, bytes),
            _ => bail!("no frame encoder"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    Tcp,
    Udp,
    /// Fleet connects to the provider's server.
    Client,
}

type Build = Box<dyn Fn(&mut Pipeline, &Config) + Send + Sync>;

pub struct Connector {
    pub transport: Transport,
    build: Build,
}

/// A device protocol: its name, its commands, and how to handle its connections.
pub struct Protocol {
    pub name: &'static str,
    pub data_commands: Vec<&'static str>,
    pub text_commands: Vec<&'static str>,
    pub connectors: Vec<Connector>,
    text_encoder: Option<Box<dyn Fn() -> Box<dyn ProtocolEncoder> + Send + Sync>>,
}

impl Protocol {
    /// The name is the Java class name without `Protocol`, in lower case.
    pub fn new(name: &'static str) -> Self {
        Self { name, data_commands: Vec::new(), text_commands: Vec::new(), connectors: Vec::new(), text_encoder: None }
    }

    /// Java `setSupportedDataCommands`.
    pub fn data_commands(mut self, commands: &[&'static str]) -> Self {
        self.data_commands.extend_from_slice(commands);
        self
    }

    /// Java `setSupportedTextCommands`: commands that can go by SMS.
    pub fn text_commands(mut self, commands: &[&'static str]) -> Self {
        self.text_commands.extend_from_slice(commands);
        self
    }

    /// Java `setTextCommandEncoder`.
    pub fn text_encoder<E: ProtocolEncoder + 'static>(
        mut self,
        encoder: impl Fn() -> E + Send + Sync + 'static,
    ) -> Self {
        self.text_encoder = Some(Box::new(move || Box::new(encoder())));
        self
    }

    /// Java `addServer(new TrackerServer(config, getName(), false))`.
    pub fn tcp(self, build: impl Fn(&mut Pipeline, &Config) + Send + Sync + 'static) -> Self {
        self.connector(Transport::Tcp, build)
    }

    /// Java `addServer(new TrackerServer(config, getName(), true))`.
    pub fn udp(self, build: impl Fn(&mut Pipeline, &Config) + Send + Sync + 'static) -> Self {
        self.connector(Transport::Udp, build)
    }

    /// Java `addClient(new TrackerClient(config, getName()))`.
    pub fn client(self, build: impl Fn(&mut Pipeline, &Config) + Send + Sync + 'static) -> Self {
        self.connector(Transport::Client, build)
    }

    fn connector(
        mut self,
        transport: Transport,
        build: impl Fn(&mut Pipeline, &Config) + Send + Sync + 'static,
    ) -> Self {
        self.connectors.push(Connector { transport, build: Box::new(build) });
        self
    }

    /// Text of a command for SMS. Java `sendTextCommand`.
    pub fn encode_text_command(&self, ctx: &mut Context, command: &mut Command) -> Result<String> {
        if command.kind == Command::TYPE_CUSTOM {
            return command.get_string(Command::KEY_DATA).context("command has no data");
        }
        match &self.text_encoder {
            Some(encoder) if self.text_commands.contains(&command.kind.as_str()) => {
                match encoder().encode(ctx, command)? {
                    Some(Message::Text(text)) => Ok(text),
                    _ => bail!("Failed to encode command"),
                }
            }
            _ => bail!("Command {} is not supported in protocol {}", command.kind, self.name),
        }
    }
}

impl Connector {
    pub fn pipeline(&self, config: &Config) -> Pipeline {
        let mut pipeline = Pipeline::new();
        (self.build)(&mut pipeline, config);
        pipeline
    }
}

/// Identifies a sender on a shared UDP socket.
pub type Remote = Option<SocketAddr>;
