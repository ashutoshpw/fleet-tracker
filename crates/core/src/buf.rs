//! A byte buffer with the reader and writer index behaviour of Netty's `ByteBuf`.
//!
//! Indexes, lengths and small reads are `i32`, as in Java, so ported arithmetic keeps its meaning.
//! Every access outside the buffer is an error instead of a panic.

use anyhow::{Result, bail};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByteBuf {
    data: Vec<u8>,
    reader: usize,
    marked: usize,
}

macro_rules! accessors {
    ($($read:ident $read_le:ident $get:ident $get_le:ident: $size:literal => $ty:ty as $out:ty;)*) => {
        $(
            pub fn $get(&self, index: i32) -> Result<$out> {
                Ok(<$ty>::from_be_bytes(self.array::<$size>(index)?) as $out)
            }
            pub fn $get_le(&self, index: i32) -> Result<$out> {
                Ok(<$ty>::from_le_bytes(self.array::<$size>(index)?) as $out)
            }
            pub fn $read(&mut self) -> Result<$out> {
                let value = self.$get(self.reader as i32)?;
                self.reader += $size;
                Ok(value)
            }
            pub fn $read_le(&mut self) -> Result<$out> {
                let value = self.$get_le(self.reader as i32)?;
                self.reader += $size;
                Ok(value)
            }
        )*
    };
}

impl ByteBuf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_hex(hex: &str) -> Result<Self> {
        Ok(Self::from(hex::decode(hex)?))
    }

    // ---- indexes ----

    pub fn reader_index(&self) -> i32 {
        self.reader as i32
    }

    pub fn set_reader_index(&mut self, index: i32) -> Result<()> {
        if index < 0 || index as usize > self.data.len() {
            bail!("reader index {index} out of bounds");
        }
        self.reader = index as usize;
        Ok(())
    }

    pub fn writer_index(&self) -> i32 {
        self.data.len() as i32
    }

    /// Truncates the written part, or extends it with zeros.
    pub fn set_writer_index(&mut self, index: i32) -> Result<()> {
        if index < self.reader as i32 {
            bail!("writer index {index} out of bounds");
        }
        self.data.resize(index as usize, 0);
        Ok(())
    }

    pub fn mark_reader_index(&mut self) {
        self.marked = self.reader;
    }

    pub fn reset_reader_index(&mut self) {
        self.reader = self.marked;
    }

    pub fn readable_bytes(&self) -> i32 {
        (self.data.len() - self.reader) as i32
    }

    pub fn is_readable(&self) -> bool {
        self.reader < self.data.len()
    }

    pub fn is_readable_n(&self, size: i32) -> bool {
        self.readable_bytes() >= size
    }

    pub fn skip_bytes(&mut self, length: i32) -> Result<()> {
        self.check(self.reader as i32, length)?;
        self.reader += length as usize;
        Ok(())
    }

    /// Drops bytes that were already read, so a long connection doesn't grow its buffer.
    pub fn discard_read_bytes(&mut self) {
        self.data.drain(..self.reader);
        self.marked = self.marked.saturating_sub(self.reader);
        self.reader = 0;
    }

    pub fn clear(&mut self) {
        self.data.clear();
        self.reader = 0;
        self.marked = 0;
    }

    // ---- views ----

    /// Unread bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.data[self.reader..]
    }

    /// Everything from index 0 to the writer index.
    pub fn as_full_slice(&self) -> &[u8] {
        &self.data
    }

    /// Java `nioBuffer(index, length)`.
    pub fn bytes(&self, index: i32, length: i32) -> Result<&[u8]> {
        self.check(index, length)?;
        Ok(&self.data[index as usize..(index + length) as usize])
    }

    /// Java `slice(index, length)`.
    pub fn slice(&self, index: i32, length: i32) -> Result<ByteBuf> {
        Ok(Self::from(self.bytes(index, length)?))
    }

    /// Unread bytes from `index` for `length` as text in ISO 8859-1, one character per byte.
    pub fn get_string(&self, index: i32, length: i32) -> Result<String> {
        Ok(ascii(self.bytes(index, length)?))
    }

    fn check(&self, index: i32, length: i32) -> Result<()> {
        if index < 0 || length < 0 || index as i64 + length as i64 > self.data.len() as i64 {
            bail!("index {index}, length {length} exceeds {} bytes", self.data.len());
        }
        Ok(())
    }

    fn array<const N: usize>(&self, index: i32) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(index, N as i32)?);
        Ok(out)
    }

    // ---- reads ----

    accessors! {
        read_short read_short_le get_short get_short_le: 2 => i16 as i32;
        read_unsigned_short read_unsigned_short_le get_unsigned_short get_unsigned_short_le: 2 => u16 as i32;
        read_int read_int_le get_int get_int_le: 4 => i32 as i32;
        read_unsigned_int read_unsigned_int_le get_unsigned_int get_unsigned_int_le: 4 => u32 as i64;
        read_long read_long_le get_long get_long_le: 8 => i64 as i64;
        read_float read_float_le get_float get_float_le: 4 => f32 as f32;
        read_double read_double_le get_double get_double_le: 8 => f64 as f64;
    }

    /// Signed byte, -128 to 127.
    pub fn get_byte(&self, index: i32) -> Result<i32> {
        Ok(self.array::<1>(index)?[0] as i8 as i32)
    }

    pub fn get_unsigned_byte(&self, index: i32) -> Result<i32> {
        Ok(self.array::<1>(index)?[0] as i32)
    }

    pub fn read_byte(&mut self) -> Result<i32> {
        Ok(self.read_unsigned_byte()? as i8 as i32)
    }

    pub fn read_unsigned_byte(&mut self) -> Result<i32> {
        let value = self.get_unsigned_byte(self.reader as i32)?;
        self.reader += 1;
        Ok(value)
    }

    pub fn read_boolean(&mut self) -> Result<bool> {
        Ok(self.read_unsigned_byte()? != 0)
    }

    pub fn get_unsigned_medium(&self, index: i32) -> Result<i32> {
        let [a, b, c] = self.array::<3>(index)?;
        Ok(i32::from_be_bytes([0, a, b, c]))
    }

    pub fn get_unsigned_medium_le(&self, index: i32) -> Result<i32> {
        let [a, b, c] = self.array::<3>(index)?;
        Ok(i32::from_be_bytes([0, c, b, a]))
    }

    pub fn read_unsigned_medium(&mut self) -> Result<i32> {
        let value = self.get_unsigned_medium(self.reader as i32)?;
        self.reader += 3;
        Ok(value)
    }

    pub fn read_unsigned_medium_le(&mut self) -> Result<i32> {
        let value = self.get_unsigned_medium_le(self.reader as i32)?;
        self.reader += 3;
        Ok(value)
    }

    pub fn read_medium(&mut self) -> Result<i32> {
        Ok((self.read_unsigned_medium()? << 8) >> 8)
    }

    pub fn read_medium_le(&mut self) -> Result<i32> {
        Ok((self.read_unsigned_medium_le()? << 8) >> 8)
    }

    /// Java `readSlice` and `readRetainedSlice`. The result starts at reader index 0.
    pub fn read_slice(&mut self, length: i32) -> Result<ByteBuf> {
        Ok(Self::from(self.read_bytes(length)?))
    }

    pub fn read_bytes(&mut self, length: i32) -> Result<Vec<u8>> {
        let bytes = self.bytes(self.reader as i32, length)?.to_vec();
        self.reader += length as usize;
        Ok(bytes)
    }

    /// Java `readCharSequence(length, US_ASCII)` and `BufferUtil.readString`.
    /// Bytes above 127 become Latin-1 characters, as Netty's ASCII decoder does.
    pub fn read_string(&mut self, length: i32) -> Result<String> {
        Ok(ascii(&self.read_bytes(length)?))
    }

    /// Java `readCharSequence(length, UTF_8)`.
    pub fn read_utf8(&mut self, length: i32) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.read_bytes(length)?).into_owned())
    }

    /// Java `toString(US_ASCII)`: unread bytes as text, without consuming them.
    pub fn to_ascii(&self) -> String {
        ascii(self.as_slice())
    }

    /// Java `toString(UTF_8)`.
    pub fn to_utf8(&self) -> String {
        String::from_utf8_lossy(self.as_slice()).into_owned()
    }

    // ---- searches ----

    /// First index of `value` in `[from, to)`, or -1. Searches backwards when `from > to`.
    pub fn index_of(&self, from: i32, to: i32, value: u8) -> i32 {
        let len = self.data.len() as i32;
        if from <= to {
            let from = from.max(0);
            (from..to.min(len)).find(|&i| self.data[i as usize] == value).unwrap_or(-1)
        } else {
            let to = to.max(0);
            (to..from.min(len)).rev().find(|&i| self.data[i as usize] == value).unwrap_or(-1)
        }
    }

    /// Distance from the reader index to the next `value`, or -1.
    pub fn bytes_before(&self, value: u8) -> i32 {
        self.as_slice().iter().position(|&b| b == value).map_or(-1, |i| i as i32)
    }

    /// First index in `[from, to)` where `needle` starts, or -1. Java `BufferUtil.indexOf`.
    pub fn index_of_bytes(&self, needle: &[u8], from: i32, to: i32) -> i32 {
        let from = from.max(0) as usize;
        let to = (to.max(0) as usize).min(self.data.len());
        if needle.is_empty() || from > to {
            return -1;
        }
        self.data[from..to].windows(needle.len()).position(|w| w == needle).map_or(-1, |i| (from + i) as i32)
    }

    // ---- writes ----

    pub fn write_byte(&mut self, value: i32) -> &mut Self {
        self.data.push(value as u8);
        self
    }

    pub fn write_short(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&(value as u16).to_be_bytes())
    }

    pub fn write_short_le(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&(value as u16).to_le_bytes())
    }

    pub fn write_medium(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&value.to_be_bytes()[1..])
    }

    pub fn write_medium_le(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&value.to_le_bytes()[..3])
    }

    pub fn write_int(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&value.to_be_bytes())
    }

    pub fn write_int_le(&mut self, value: i32) -> &mut Self {
        self.write_bytes(&value.to_le_bytes())
    }

    pub fn write_long(&mut self, value: i64) -> &mut Self {
        self.write_bytes(&value.to_be_bytes())
    }

    pub fn write_long_le(&mut self, value: i64) -> &mut Self {
        self.write_bytes(&value.to_le_bytes())
    }

    pub fn write_float(&mut self, value: f32) -> &mut Self {
        self.write_bytes(&value.to_be_bytes())
    }

    pub fn write_float_le(&mut self, value: f32) -> &mut Self {
        self.write_bytes(&value.to_le_bytes())
    }

    pub fn write_double(&mut self, value: f64) -> &mut Self {
        self.write_bytes(&value.to_be_bytes())
    }

    pub fn write_zero(&mut self, length: i32) -> &mut Self {
        self.data.resize(self.data.len() + length.max(0) as usize, 0);
        self
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.data.extend_from_slice(bytes);
        self
    }

    /// Appends the unread bytes of another buffer.
    pub fn write_buf(&mut self, other: &ByteBuf) -> &mut Self {
        self.write_bytes(other.as_slice())
    }

    /// Netty `writeCharSequence(value, US_ASCII)`.
    pub fn write_string(&mut self, value: &str) -> &mut Self {
        self.data.extend(ascii_bytes(value));
        self
    }

    pub fn set_byte(&mut self, index: i32, value: i32) -> Result<()> {
        self.set_bytes(index, &[value as u8])
    }

    pub fn set_short(&mut self, index: i32, value: i32) -> Result<()> {
        self.set_bytes(index, &(value as u16).to_be_bytes())
    }

    pub fn set_short_le(&mut self, index: i32, value: i32) -> Result<()> {
        self.set_bytes(index, &(value as u16).to_le_bytes())
    }

    pub fn set_int(&mut self, index: i32, value: i32) -> Result<()> {
        self.set_bytes(index, &value.to_be_bytes())
    }

    pub fn set_bytes(&mut self, index: i32, bytes: &[u8]) -> Result<()> {
        self.check(index, bytes.len() as i32)?;
        self.data[index as usize..index as usize + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    // ---- helpers from Traccar's BufferUtil ----

    /// Java `ByteBufUtil.hexDump(buf)`: unread bytes in lower-case hex.
    pub fn hex_dump(&self) -> String {
        hex::encode(self.as_slice())
    }

    /// Java `ByteBufUtil.hexDump(buf, index, length)`.
    pub fn hex_dump_range(&self, index: i32, length: i32) -> Result<String> {
        Ok(hex::encode(self.bytes(index, length)?))
    }

    /// Java `ByteBufUtil.hexDump(buf.readSlice(length))`.
    pub fn read_hex(&mut self, length: i32) -> Result<String> {
        Ok(hex::encode(self.read_bytes(length)?))
    }

    pub fn read_signed_magnitude_int(&mut self) -> Result<i32> {
        let value = self.read_unsigned_int()?;
        let result = (value & 0x7fff_ffff) as i32;
        Ok(if value & 0x8000_0000 != 0 { -result } else { result })
    }

    /// Index of the `count`-th `value` in `[from, to)`, or -1.
    pub fn index_of_nth(&self, from: i32, to: i32, value: u8, count: i32) -> i32 {
        let mut start = from;
        for i in 0..count {
            let result = self.index_of(start, to, value);
            if result < 0 || i == count - 1 {
                return result;
            }
            start = result + 1;
        }
        -1
    }

    pub fn is_printable(&self, length: i32) -> Result<bool> {
        for i in 0..length {
            let b = self.get_byte(self.reader as i32 + i)?;
            if b < 32 && b != b'\r' as i32 && b != b'\n' as i32 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Two decimal digits per byte, each byte holding a value from 0 to 99.
    pub fn read_decimal_digits(&mut self, count: i32) -> Result<String> {
        let mut out = String::new();
        for _ in 0..count {
            let b = self.read_unsigned_byte()?;
            out.push_str(&format!("{}{}", b / 10, b % 10));
        }
        Ok(out)
    }
}

impl From<Vec<u8>> for ByteBuf {
    fn from(data: Vec<u8>) -> Self {
        Self { data, reader: 0, marked: 0 }
    }
}

impl From<&[u8]> for ByteBuf {
    fn from(data: &[u8]) -> Self {
        Self::from(data.to_vec())
    }
}

impl<const N: usize> From<[u8; N]> for ByteBuf {
    fn from(data: [u8; N]) -> Self {
        Self::from(data.to_vec())
    }
}

/// Java `Unpooled.copiedBuffer(text, US_ASCII)`.
impl From<&str> for ByteBuf {
    fn from(value: &str) -> Self {
        let mut buf = Self::new();
        buf.write_string(value);
        buf
    }
}

/// Decodes ASCII the way Netty does: a byte above 127 becomes the Latin-1 character with the same number.
pub fn ascii(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// Encodes ASCII the way Netty does: characters up to U+00FF keep their number, others become `?`.
fn ascii_bytes(value: &str) -> impl Iterator<Item = u8> + '_ {
    value.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
}

/// Reads and writes values with a bit length that isn't a multiple of 8.
#[derive(Debug, Default)]
pub struct BitBuffer {
    buffer: ByteBuf,
    write_byte: i32,
    write_count: i32,
    read_byte: i32,
    read_count: i32,
}

impl BitBuffer {
    pub fn new(buffer: ByteBuf) -> Self {
        Self { buffer, ..Self::default() }
    }

    /// Appends six-bit AIS characters.
    pub fn write_encoded(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let mut b = (b as i8).wrapping_sub(48);
            if b > 40 {
                b -= 8;
            }
            self.write(b as i32);
        }
    }

    pub fn write(&mut self, b: i32) {
        if self.write_count == 0 {
            self.write_byte |= b;
            self.write_count = 6;
        } else {
            let remaining = 8 - self.write_count;
            self.write_byte <<= remaining;
            self.write_byte |= b >> (6 - remaining);
            self.buffer.write_byte(self.write_byte);
            self.write_byte = b & ((1 << (6 - remaining)) - 1);
            self.write_count = 6 - remaining;
        }
    }

    pub fn read_unsigned(&mut self, mut length: i32) -> Result<i32> {
        let mut result = 0i32;
        while length > 0 {
            if self.read_count == 0 {
                self.read_byte = self.buffer.read_unsigned_byte()?;
                self.read_count = 8;
            }
            if self.read_count >= length {
                result = result.wrapping_shl(length as u32);
                result |= self.read_byte >> (self.read_count - length);
                self.read_byte &= (1 << (self.read_count - length)) - 1;
                self.read_count -= length;
                length = 0;
            } else {
                result = result.wrapping_shl(self.read_count as u32);
                result |= self.read_byte;
                length -= self.read_count;
                self.read_byte = 0;
                self.read_count = 0;
            }
        }
        Ok(result)
    }

    pub fn read_signed(&mut self, length: i32) -> Result<i32> {
        let mut result = self.read_unsigned(length)?;
        let sign_bit = 1i32.wrapping_shl(length as u32 - 1);
        if result & sign_bit != 0 {
            result &= sign_bit.wrapping_sub(1);
            result = result.wrapping_add(sign_bit.wrapping_neg());
        }
        Ok(result)
    }
}
