// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Checksums, bit fields, units and OBD codes from Traccar's helper package.

use anyhow::{Context as _, Result};

use crate::buf::ByteBuf;
use crate::java;
use crate::model::{Position, Value};

/// Bit fields. `check(value, 3)` tests bit 3.
pub mod bits {
    pub fn check(number: impl Into<i64>, index: i32) -> bool {
        number.into() & 1i64.wrapping_shl(index as u32) != 0
    }

    /// Bits `from` to `to - 1` of an `int`.
    pub fn between(number: i32, from: i32, to: i32) -> i32 {
        number.wrapping_shr(from as u32) & 1i32.wrapping_shl((to - from) as u32).wrapping_sub(1)
    }

    pub fn from(number: i32, from: i32) -> i32 {
        number.wrapping_shr(from as u32)
    }

    pub fn to(number: i32, to: i32) -> i32 {
        between(number, 0, to)
    }

    /// Bits `from` to `to - 1` of a `long`.
    pub fn between_long(number: i64, from: i32, to: i32) -> i64 {
        number.wrapping_shr(from as u32) & 1i64.wrapping_shl((to - from) as u32).wrapping_sub(1)
    }

    pub fn from_long(number: i64, from: i32) -> i64 {
        number.wrapping_shr(from as u32)
    }

    pub fn to_long(number: i64, to: i32) -> i64 {
        between_long(number, 0, to)
    }
}

/// Binary-coded decimals.
pub mod bcd {
    use super::*;

    pub fn read_integer(buf: &mut ByteBuf, digits: i32) -> Result<i32> {
        let mut result = 0i32;
        for _ in 0..digits / 2 {
            let b = buf.read_unsigned_byte()?;
            result = result.wrapping_mul(10).wrapping_add(b >> 4);
            result = result.wrapping_mul(10).wrapping_add(b & 0x0f);
        }
        if digits % 2 != 0 {
            let b = buf.get_unsigned_byte(buf.reader_index())?;
            result = result.wrapping_mul(10).wrapping_add(b >> 4);
        }
        Ok(result)
    }

    pub fn read_coordinate(buf: &mut ByteBuf) -> Result<f64> {
        let b1 = buf.read_unsigned_byte()?;
        let b2 = buf.read_unsigned_byte()?;
        let b3 = buf.read_unsigned_byte()?;
        let b4 = buf.read_unsigned_byte()?;
        let mut value = ((b2 & 0xf) * 10 + (b3 >> 4)) as f64;
        value += (((b3 & 0xf) * 10 + (b4 >> 4)) * 10 + (b4 & 0xf)) as f64 / 1000.0;
        value /= 60.0;
        value += (((b1 >> 4 & 0x7) * 10 + (b1 & 0xf)) * 10 + (b2 >> 4)) as f64;
        Ok(if b1 & 0x80 != 0 { -value } else { value })
    }
}

pub mod units {
    const KNOTS_PER_KPH: f64 = 0.539957;
    const KNOTS_PER_MPH: f64 = 0.868976;
    const KNOTS_PER_MPS: f64 = 1.94384;
    const KNOTS_PER_CPS: f64 = 0.0194384449;
    const METERS_PER_FOOT: f64 = 0.3048;
    const METERS_PER_MILE: f64 = 1609.34;

    pub fn knots_from_kph(value: f64) -> f64 {
        value * KNOTS_PER_KPH
    }

    pub fn kph_from_knots(value: f64) -> f64 {
        value / KNOTS_PER_KPH
    }

    pub fn knots_from_mph(value: f64) -> f64 {
        value * KNOTS_PER_MPH
    }

    pub fn mph_from_knots(value: f64) -> f64 {
        value / KNOTS_PER_MPH
    }

    pub fn knots_from_mps(value: f64) -> f64 {
        value * KNOTS_PER_MPS
    }

    pub fn mps_from_knots(value: f64) -> f64 {
        value / KNOTS_PER_MPS
    }

    /// Centimetres per second.
    pub fn knots_from_cps(value: f64) -> f64 {
        value * KNOTS_PER_CPS
    }

    pub fn feet_from_meters(value: f64) -> f64 {
        value / METERS_PER_FOOT
    }

    pub fn meters_from_feet(value: f64) -> f64 {
        value * METERS_PER_FOOT
    }

    pub fn miles_from_meters(value: f64) -> f64 {
        value / METERS_PER_MILE
    }

    pub fn meters_from_miles(value: f64) -> f64 {
        value * METERS_PER_MILE
    }

    /// Java `msFromHours(long)`.
    pub fn ms_from_hours(value: i64) -> i64 {
        value.wrapping_mul(3_600_000)
    }

    /// Java `msFromHours(double)`.
    pub fn ms_from_hours_f64(value: f64) -> i64 {
        (value * 3_600_000.0) as i64
    }

    pub fn ms_from_minutes(value: i64) -> i64 {
        value.wrapping_mul(60_000)
    }
}

pub mod checksum {
    #[derive(Clone, Copy, Debug)]
    pub struct Algorithm {
        bits: u32,
        poly: u32,
        init: u32,
        reflected: bool,
        xor_out: u32,
    }

    const fn algorithm(bits: u32, poly: u32, init: u32, reflected: bool, xor_out: u32) -> Algorithm {
        Algorithm { bits, poly, init, reflected, xor_out }
    }

    pub const CRC8_EGTS: Algorithm = algorithm(8, 0x31, 0xFF, false, 0x00);
    pub const CRC8_ROHC: Algorithm = algorithm(8, 0x07, 0xFF, true, 0x00);
    pub const CRC8_DALLAS: Algorithm = algorithm(8, 0x31, 0x00, true, 0x00);
    pub const CRC16_IBM: Algorithm = algorithm(16, 0x8005, 0x0000, true, 0x0000);
    pub const CRC16_X25: Algorithm = algorithm(16, 0x1021, 0xFFFF, true, 0xFFFF);
    pub const CRC16_MODBUS: Algorithm = algorithm(16, 0x8005, 0xFFFF, true, 0x0000);
    pub const CRC16_CCITT_FALSE: Algorithm = algorithm(16, 0x1021, 0xFFFF, false, 0x0000);
    pub const CRC16_KERMIT: Algorithm = algorithm(16, 0x1021, 0x0000, true, 0x0000);
    pub const CRC16_XMODEM: Algorithm = algorithm(16, 0x1021, 0x0000, false, 0x0000);
    pub const CRC32_STANDARD: Algorithm = algorithm(32, 0x04C11DB7, 0xFFFFFFFF, true, 0xFFFFFFFF);
    pub const CRC32_MPEG2: Algorithm = algorithm(32, 0x04C11DB7, 0xFFFFFFFF, false, 0x00000000);

    fn crc(algorithm: Algorithm, bytes: &[u8]) -> u32 {
        let Algorithm { bits, poly, init, reflected, xor_out } = algorithm;
        let (shift, mask) = (32 - bits, u32::MAX >> (32 - bits));
        let mut crc = init << shift;
        for &byte in bytes {
            let byte = if reflected { byte.reverse_bits() } else { byte };
            crc ^= (byte as u32) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ (poly << shift) } else { crc << 1 };
            }
        }
        crc = if reflected { crc.reverse_bits() } else { crc >> shift };
        (crc ^ xor_out) & mask
    }

    pub fn crc8(algorithm: Algorithm, bytes: &[u8]) -> i32 {
        crc(algorithm, bytes) as i32
    }

    pub fn crc16(algorithm: Algorithm, bytes: &[u8]) -> i32 {
        crc(algorithm, bytes) as i32
    }

    pub fn crc32(algorithm: Algorithm, bytes: &[u8]) -> i32 {
        crc(algorithm, bytes) as i32
    }

    /// Exclusive or of signed bytes, as Java computes it. Mask with `0xff` for the byte value.
    pub fn xor(bytes: &[u8]) -> i32 {
        bytes.iter().fold(0, |sum, &b| sum ^ b) as i8 as i32
    }

    /// `*5C`, the suffix of an NMEA sentence.
    pub fn nmea(text: &str) -> String {
        format!("*{:02X}", xor(&crate::java::ascii_bytes(text)) as u8)
    }

    /// Sum of bytes, truncated to a signed byte.
    pub fn sum(bytes: &[u8]) -> i32 {
        bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b)) as i8 as i32
    }

    pub fn modulo256(bytes: &[u8]) -> i32 {
        bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b)) as i32
    }

    /// Java `Checksum.sum(String)`: two upper-case hex digits.
    pub fn sum_text(text: &str) -> String {
        format!("{:02X}", modulo256(&crate::java::ascii_bytes(text)))
    }

    pub fn luhn(imei: i64) -> i64 {
        let mut checksum = 0;
        let mut remain = imei;
        let mut index = 0;
        while remain != 0 {
            let mut digit = remain % 10;
            if index % 2 == 0 {
                digit *= 2;
                if digit >= 10 {
                    digit = 1 + digit % 10;
                }
            }
            checksum += digit;
            remain /= 10;
            index += 1;
        }
        (10 - checksum % 10) % 10
    }

    /// Internet header checksum as Traccar computes it.
    pub fn ip(bytes: &[u8]) -> i32 {
        let mut sum = bytes.iter().fold(0i32, |sum, &b| sum.wrapping_add(b as i32));
        while sum >> 16 > 0 {
            sum = ((sum & 0xffff) + sum) >> 16;
        }
        if sum == 0xffff { sum } else { !sum & 0xffff }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn known_values() {
            let data = b"123456789";
            assert_eq!(crc8(CRC8_DALLAS, data), 0xA1);
            assert_eq!(crc8(CRC8_ROHC, data), 0xD0);
            assert_eq!(crc8(CRC8_EGTS, data), 0xF7);
            assert_eq!(crc16(CRC16_IBM, data), 0xBB3D);
            assert_eq!(crc16(CRC16_X25, data), 0x906E);
            assert_eq!(crc16(CRC16_MODBUS, data), 0x4B37);
            assert_eq!(crc16(CRC16_CCITT_FALSE, data), 0x29B1);
            assert_eq!(crc16(CRC16_KERMIT, data), 0x2189);
            assert_eq!(crc16(CRC16_XMODEM, data), 0x31C3);
            assert_eq!(crc32(CRC32_STANDARD, data) as u32, 0xCBF43926);
            assert_eq!(crc32(CRC32_MPEG2, data) as u32, 0x0376E6E7);
            assert_eq!(nmea("GPRMC,1"), format!("*{:02X}", b"GPRMC,1".iter().fold(0, |a, b| a ^ b)));
        }
    }
}

/// Vehicle diagnostics.
pub mod obd {
    use super::*;

    type Entry = Option<(String, Value)>;

    pub fn decode(mode: i32, value: &str) -> Result<Entry> {
        Ok(match mode {
            0x01 | 0x02 => decode_data(
                java::parse_int_radix(java::substring(value, 0, 2)?, 16)?,
                java::parse_long_radix(java::substring_from(value, 2)?, 16)?,
                true,
            ),
            0x03 => decode_codes(value)?,
            _ => None,
        })
    }

    pub fn decode_codes(value: &str) -> Result<Entry> {
        let mut codes = Vec::new();
        for i in 0..java::len(value) / 4 {
            codes.push(decode_code(java::parse_int_radix(java::substring(value, i * 4, (i + 1) * 4)?, 16)?));
        }
        Ok((!codes.is_empty()).then(|| (Position::KEY_DTCS.to_owned(), Value::String(codes.join(" ")))))
    }

    pub fn decode_code(value: i32) -> String {
        let prefix = match value >> 14 {
            1 => 'C',
            2 => 'B',
            3 => 'U',
            _ => 'P',
        };
        format!("{prefix}{:04X}", value & 0x3FFF)
    }

    pub fn decode_data(pid: i32, value: i64, convert: bool) -> Entry {
        let percent = if convert { value * 100 / 255 } else { value };
        let temperature = if convert { value - 40 } else { value };
        let (key, value) = match pid {
            0x04 => (Position::KEY_ENGINE_LOAD, percent),
            0x05 => (Position::KEY_COOLANT_TEMP, temperature),
            0x0B => ("mapIntake", value),
            0x0C => (Position::KEY_RPM, if convert { value / 4 } else { value }),
            0x0D => (Position::KEY_OBD_SPEED, value),
            0x0F => ("intakeTemp", temperature),
            0x11 => (Position::KEY_THROTTLE, percent),
            0x21 => ("milDistance", value),
            0x2F => (Position::KEY_FUEL, percent),
            0x31 => ("clearedDistance", value),
            _ => return None,
        };
        Some((key.to_owned(), Value::Long(value)))
    }
}

/// Hex and Base64.
pub mod data {
    use super::*;
    use base64::Engine as _;

    pub fn parse_hex(text: &str) -> Result<Vec<u8>> {
        hex::decode(text).with_context(|| "invalid hex")
    }

    pub fn print_hex(bytes: &[u8]) -> String {
        hex::encode(bytes)
    }

    /// Accepts standard and URL-safe alphabets, with or without padding, and skips other characters.
    pub fn parse_base64(text: &str) -> Result<Vec<u8>> {
        let clean: String = text
            .chars()
            .take_while(|&c| c != '=')
            .filter_map(|c| match c {
                '-' => Some('+'),
                '_' => Some('/'),
                c if c.is_ascii_alphanumeric() || c == '+' || c == '/' => Some(c),
                _ => None,
            })
            .collect();
        let engine = base64::engine::GeneralPurpose::new(
            &base64::alphabet::STANDARD,
            base64::engine::GeneralPurposeConfig::new()
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
                .with_decode_allow_trailing_bits(true),
        );
        engine.decode(clean).context("invalid base64")
    }

    pub fn print_base64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }
}

/// Text helpers and character sets.
pub mod text {
    pub fn contains_hex(value: &str) -> bool {
        value.bytes().any(|b| matches!(b, b'a'..=b'f' | b'A'..=b'F'))
    }

    /// Removes leading `c`, but keeps the last character.
    pub fn strip_leading(c: char, value: &str) -> &str {
        let mut out = value;
        while out.chars().count() > 1 && out.starts_with(c) {
            out = &out[c.len_utf8()..];
        }
        out
    }

    pub fn strip_trailing(c: char, value: &str) -> &str {
        let mut out = value;
        while out.chars().count() > 1 && out.ends_with(c) {
            out = &out[..out.len() - c.len_utf8()];
        }
        out
    }

    pub fn decode_gbk(bytes: &[u8]) -> String {
        encoding_rs::GBK.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn decode_utf16_be(bytes: &[u8]) -> String {
        encoding_rs::UTF_16BE.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn decode_utf16_le(bytes: &[u8]) -> String {
        encoding_rs::UTF_16LE.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn decode_windows_1251(bytes: &[u8]) -> String {
        encoding_rs::WINDOWS_1251.decode_without_bom_handling(bytes).0.into_owned()
    }

    pub fn encode_gbk(text: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(text.len());
        for c in text.chars() {
            match encoding_rs::GBK.encode(c.encode_utf8(&mut [0; 4])) {
                (_, _, true) => bytes.push(b'?'),
                (encoded, _, false) => bytes.extend_from_slice(&encoded),
            }
        }
        bytes
    }

    pub fn encode_utf16_be(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    /// ISO 8859-1, one character per byte.
    pub fn decode_latin1(bytes: &[u8]) -> String {
        bytes.iter().map(|&b| b as char).collect()
    }
}

/// Distances on the earth's surface.
pub mod geo {
    const EQUATORIAL_EARTH_RADIUS: f64 = 6378137.0;
    const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;

    /// Metres between two points.
    pub fn distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
        let dlong = (lon2 - lon1) * DEG_TO_RAD;
        let dlat = (lat2 - lat1) * DEG_TO_RAD;
        let sin_dlat = (dlat / 2.0).sin();
        let sin_dlong = (dlong / 2.0).sin();
        let a = sin_dlat * sin_dlat + (lat1 * DEG_TO_RAD).cos() * (lat2 * DEG_TO_RAD).cos() * sin_dlong * sin_dlong;
        EQUATORIAL_EARTH_RADIUS * (2.0 * a.sqrt().atan2((1.0 - a).sqrt()))
    }

    /// Metres from a point to a line segment.
    pub fn distance_to_line(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
        let d0 = distance(point.0, point.1, start.0, start.1);
        let d1 = distance(start.0, start.1, end.0, end.1);
        let d2 = distance(end.0, end.1, point.0, point.1);
        let (sq0, sq1, sq2) = (d0 * d0, d1 * d1, d2 * d2);
        if sq0 > sq1 + sq2 {
            return d2;
        }
        if sq2 > sq1 + sq0 {
            return d0;
        }
        let half = (d0 + d1 + d2) * 0.5;
        2.0 * (half * (half - d0) * (half - d1) * (half - d2)).sqrt() / d1
    }

    pub fn latitude_delta(meters: f64) -> f64 {
        meters / 111320.0
    }

    pub fn longitude_delta(meters: f64, latitude: f64) -> f64 {
        meters / (111320.0 * latitude.to_radians().cos())
    }
}
