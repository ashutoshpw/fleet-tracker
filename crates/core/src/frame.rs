//! Splits a byte stream into messages. These follow Netty's decoders of the same name.

use anyhow::{Result, bail};

use crate::buf::ByteBuf;
use crate::context::Context;

/// Java `BaseProtocol.MAX_FRAME_LENGTH`.
pub const MAX_FRAME_LENGTH: i32 = 1024;
pub const MAX_FRAME_LENGTH_LARGE: i32 = 32 * 1024;
pub const MAX_HTTP_LENGTH: usize = 64 * 1024;
pub const MAX_HTTP_LENGTH_LARGE: usize = 1024 * 1024;

pub trait FrameDecoder: Send {
    /// Takes one message from the buffer, or returns `None` to wait for more bytes.
    /// Bytes skipped before returning `None` stay skipped.
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>>;

    /// Unread bytes allowed while no message is complete. Java `BaseFrameDecoder(maxFrameLength)`.
    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH
    }

    /// Applies a setter from Traccar's tests.
    #[doc(hidden)]
    fn configure(&mut self, setting: &str, _value: &crate::model::Value) -> Result<()> {
        bail!("no setting {setting}")
    }
}

/// Splits at any of several delimiters, preferring the shortest frame. Drops the delimiter by default.
pub struct CharacterDelimiterFrameDecoder {
    max_length: i32,
    strip: bool,
    delimiters: Vec<Vec<u8>>,
}

impl CharacterDelimiterFrameDecoder {
    pub fn new(max_length: i32, delimiters: &[&str]) -> Self {
        let delimiters = delimiters.iter().map(|d| d.chars().map(|c| c as u8).collect()).collect();
        Self { max_length, strip: true, delimiters }
    }

    pub fn keep_delimiter(mut self) -> Self {
        self.strip = false;
        self
    }
}

impl FrameDecoder for CharacterDelimiterFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let (start, end) = (buf.reader_index(), buf.writer_index());
        let found = self
            .delimiters
            .iter()
            .map(|delimiter| (buf.index_of_bytes(delimiter, start, end), delimiter.len() as i32))
            .filter(|(index, _)| *index >= 0)
            .min_by_key(|(index, _)| *index);
        let Some((index, delimiter_length)) = found else { return Ok(None) };
        let length = index - start;
        if length > self.max_length {
            bail!("frame of {length} bytes exceeds {}", self.max_length);
        }
        if self.strip {
            let frame = buf.read_slice(length)?;
            buf.skip_bytes(delimiter_length)?;
            Ok(Some(frame))
        } else {
            Ok(Some(buf.read_slice(length + delimiter_length)?))
        }
    }

    fn max_frame_length(&self) -> i32 {
        self.max_length
    }
}

/// Splits at `\n` or `\r\n` and drops the line ending.
pub struct LineBasedFrameDecoder {
    max_length: i32,
}

impl LineBasedFrameDecoder {
    pub fn new(max_length: i32) -> Self {
        Self { max_length }
    }
}

impl FrameDecoder for LineBasedFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let end = buf.bytes_before(b'\n');
        if end < 0 {
            return Ok(None);
        }
        let start = buf.reader_index();
        let carriage_return = end > 0 && buf.get_unsigned_byte(start + end - 1)? == b'\r' as i32;
        let length = if carriage_return { end - 1 } else { end };
        if length > self.max_length {
            bail!("line of {length} bytes exceeds {}", self.max_length);
        }
        let frame = buf.read_slice(length)?;
        buf.skip_bytes(end + 1 - length)?;
        Ok(Some(frame))
    }

    fn max_frame_length(&self) -> i32 {
        self.max_length
    }
}

pub struct FixedLengthFrameDecoder {
    length: i32,
}

impl FixedLengthFrameDecoder {
    pub fn new(length: i32) -> Self {
        Self { length }
    }
}

impl FrameDecoder for FixedLengthFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < self.length { Ok(None) } else { buf.read_slice(self.length).map(Some) }
    }

    fn max_frame_length(&self) -> i32 {
        self.length
    }
}

/// Reads the frame length from a field in the header.
pub struct LengthFieldBasedFrameDecoder {
    max_length: i32,
    offset: i32,
    length: i32,
    adjustment: i32,
    strip: i32,
    little_endian: bool,
}

impl LengthFieldBasedFrameDecoder {
    /// Java `(maxFrameLength, lengthFieldOffset, lengthFieldLength)`.
    pub fn new(max_length: i32, offset: i32, length: i32) -> Self {
        Self::with_adjustment(max_length, offset, length, 0, 0)
    }

    /// Java `(maxFrameLength, lengthFieldOffset, lengthFieldLength, lengthAdjustment, initialBytesToStrip)`.
    pub fn with_adjustment(max_length: i32, offset: i32, length: i32, adjustment: i32, strip: i32) -> Self {
        Self { max_length, offset, length, adjustment, strip, little_endian: false }
    }

    pub fn little_endian(mut self) -> Self {
        self.little_endian = true;
        self
    }
}

impl FrameDecoder for LengthFieldBasedFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let header = self.offset + self.length;
        if buf.readable_bytes() < header {
            return Ok(None);
        }
        let field = buf.bytes(buf.reader_index() + self.offset, self.length)?;
        let fold = |sum: i64, &b: &u8| sum << 8 | b as i64;
        let value = if self.little_endian { field.iter().rev().fold(0, fold) } else { field.iter().fold(0, fold) };
        let length = value + self.adjustment as i64 + header as i64;
        if value < 0 || length < header as i64 || length < self.strip as i64 {
            bail!("invalid frame length {length}");
        }
        if length > self.max_length as i64 {
            bail!("frame of {length} bytes exceeds {}", self.max_length);
        }
        if (buf.readable_bytes() as i64) < length {
            return Ok(None);
        }
        buf.skip_bytes(self.strip)?;
        buf.read_slice(length as i32 - self.strip).map(Some)
    }

    fn max_frame_length(&self) -> i32 {
        self.max_length
    }
}

/// Takes one JSON object at a time. Traccar's `JsonFrameDecoder`.
#[derive(Default)]
pub struct JsonFrameDecoder;

impl FrameDecoder for JsonFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let start = buf.index_of(buf.reader_index(), buf.writer_index(), b'{');
        if start < 0 {
            return Ok(None);
        }
        buf.set_reader_index(start)?;
        let mut nesting = 0;
        for index in start..buf.writer_index() {
            match buf.get_unsigned_byte(index)? as u8 {
                b'{' => nesting += 1,
                b'}' => nesting -= 1,
                _ => {}
            }
            if nesting == 0 {
                return buf.read_slice(index + 1 - start).map(Some);
            }
        }
        Ok(None)
    }
}
