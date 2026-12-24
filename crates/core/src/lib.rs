//! Runtime for Fleet's device protocols, ported from Traccar's core and the parts of Netty it uses.
//! `docs-internal/guides/port-a-protocol.md` shows how a decoder is written with it.

pub mod buf;
pub mod config;
pub mod context;
pub mod date;
pub mod frame;
pub mod http;
pub mod java;
pub mod json;
pub mod keys;
pub mod model;
mod model_constants;
pub mod mqtt;
pub mod pattern;
pub mod pipeline;
pub mod session;
pub mod testing;
pub mod util;

/// What nearly every protocol file needs.
pub mod prelude {
    pub use std::sync::LazyLock;

    pub use anyhow::{Context as _, Result, anyhow, bail};

    pub use crate::buf::{BitBuffer, ByteBuf};
    pub use crate::config::Config;
    pub use crate::context::Context;
    pub use crate::date::{Date, DateBuilder, DateFormat, TimeZone};
    pub use crate::frame::*;
    pub use crate::http::{HttpRequest, HttpResponse};
    pub use crate::java;
    pub use crate::json::{self, Json, JsonExt};
    pub use crate::keys;
    pub use crate::model::{CellTower, Command, IntoValue, Network, Position, Value, WifiAccessPoint};
    pub use crate::pattern::{CoordinateFormat, DateTimeFormat, Parser, Pattern, PatternBuilder};
    pub use crate::pipeline::{
        Charset, Decoded, FrameEncoder, Message, Pipeline, Poller, Protocol, ProtocolDecoder, ProtocolEncoder,
    };
    pub use crate::session::{DeviceSession, SessionRef};
    pub use crate::util::{bcd, bits, checksum, data, geo, obd, text, units};
}
