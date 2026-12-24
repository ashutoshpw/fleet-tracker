// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use prost::Message as _;

pub fn protocol() -> Protocol {
    Protocol::new("omnicomm").tcp(|pipeline, _config| {
        pipeline.frame(OmnicommFrameDecoder).decoder(OmnicommDecoder);
    })
}

struct OmnicommFrameDecoder;

impl FrameDecoder for OmnicommFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 6 {
            return Ok(None);
        }

        let mut end_index = buf.get_unsigned_short_le(buf.reader_index() + 2)? + buf.reader_index() + 6;
        if buf.writer_index() < end_index {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        result.write_byte(buf.read_unsigned_byte()?);
        while buf.reader_index() < end_index {
            let b = buf.read_unsigned_byte()?;
            if b == 0xDB {
                match buf.read_unsigned_byte()? {
                    0xDC => {
                        result.write_byte(0xC0);
                    }
                    0xDD => {
                        result.write_byte(0xDB);
                    }
                    _ => {}
                }
                end_index += 1;
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

/// The groups of `OmnicommMessage.proto` that Traccar reads. All others are skipped.
#[derive(Clone, PartialEq, prost::Message)]
struct Record {
    #[prost(group, optional, tag = "2")]
    general: Option<General>,
    #[prost(group, optional, tag = "5")]
    navigation: Option<Navigation>,
    #[prost(group, optional, tag = "8")]
    fuel: Option<Fuel>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct General {
    #[prost(uint32, optional, tag = "4")]
    flags: Option<u32>,
    #[prost(uint32, optional, tag = "7")]
    engine_speed: Option<u32>,
    #[prost(uint32, optional, tag = "8")]
    voltage: Option<u32>,
    #[prost(uint32, optional, tag = "9")]
    battery_level: Option<u32>,
}

/// Everything but the time is required. Optional fields here let the decoder see a missing one.
#[derive(Clone, PartialEq, prost::Message)]
struct Navigation {
    #[prost(sint32, optional, tag = "1")]
    latitude: Option<i32>,
    #[prost(sint32, optional, tag = "2")]
    longitude: Option<i32>,
    #[prost(uint32, optional, tag = "3")]
    speed: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    direction: Option<u32>,
    #[prost(uint32, optional, tag = "5")]
    satellites: Option<u32>,
    #[prost(sint32, optional, tag = "6")]
    altitude: Option<i32>,
    #[prost(uint32, optional, tag = "7")]
    time: Option<u32>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct Fuel {
    #[prost(sint32, optional, tag = "1")]
    temperature: Option<i32>,
    #[prost(uint32, optional, tag = "2")]
    level: Option<u32>,
    #[prost(sint32, optional, tag = "3")]
    state: Option<i32>,
}

const MSG_IDENTIFICATION: i32 = 0x80;
const MSG_ARCHIVE_INQUIRY: i32 = 0x85;
const MSG_ARCHIVE_DATA: i32 = 0x86;
const MSG_REMOVE_ARCHIVE_INQUIRY: i32 = 0x87;

/// Seconds from 1970 to 2009-01-01, where the device's clock starts.
const TIME_OFFSET: i32 = 1230768000;

fn send_response(ctx: &mut Context, kind: i32, index: i64) {
    let mut response = ByteBuf::new();
    response.write_byte(0xC0).write_byte(kind).write_short_le(4).write_int_le(index as i32);
    let crc = checksum::crc16(checksum::CRC16_CCITT_FALSE, &response.as_slice()[1..]);
    response.write_short_le(crc);
    ctx.write(response);
}

struct OmnicommDecoder;

impl ProtocolDecoder for OmnicommDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // prefix
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short_le()?; // length

        match kind {
            MSG_IDENTIFICATION => {
                ctx.device_session(&[&buf.read_unsigned_int_le()?.to_string()])?;
                send_response(ctx, MSG_ARCHIVE_INQUIRY, 0);
                Ok(None)
            }
            MSG_ARCHIVE_DATA => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };

                let index = buf.read_unsigned_int_le()?;
                buf.read_unsigned_int_le()?; // time
                buf.read_unsigned_byte()?; // priority

                let mut positions = Vec::new();
                while buf.readable_bytes() > 2 {
                    let length = buf.read_unsigned_short_le()?;
                    let record = Record::decode(buf.read_bytes(length)?.as_slice())?;
                    let mut position = ctx.new_position(&session);
                    decode_record(&mut position, record)?;
                    if position.fix_time.is_some() {
                        positions.push(position);
                    }
                }

                if positions.is_empty() {
                    send_response(ctx, MSG_REMOVE_ARCHIVE_INQUIRY, index + 1);
                    return Ok(None);
                }
                Ok(Some(positions))
            }
            _ => Ok(None),
        }
    }
}

/// Unsigned fields are read as Java does, into a signed `int`.
fn decode_record(position: &mut Position, record: Record) -> Result<()> {
    if let Some(data) = record.general {
        position.set(Position::KEY_POWER, data.voltage() as i32 as f64 / 10.0);
        position.set(Position::KEY_BATTERY_LEVEL, data.battery_level() as i32);
        position.set(Position::KEY_IGNITION, bits::check(data.flags() as i32, 0));
        position.set(Position::KEY_RPM, data.engine_speed() as i32);
    }

    if let Some(data) = record.navigation {
        const MISSING: &str = "missing required field";
        position.set_valid(true);
        position.set_time(Date::from_seconds((data.time() as i32).wrapping_add(TIME_OFFSET) as i64));
        position.set_latitude(data.latitude.context(MISSING)? as f64 / 10000000.0)?;
        position.set_longitude(data.longitude.context(MISSING)? as f64 / 10000000.0)?;
        position.set_speed(units::knots_from_kph(data.speed.context(MISSING)? as i32 as f64 / 10.0));
        position.set_course(data.direction.context(MISSING)? as i32 as f64);
        position.set_altitude(data.altitude.context(MISSING)? as f64 / 10.0);
        position.set(Position::KEY_SATELLITES, data.satellites.context(MISSING)? as i32);
    }

    if let Some(data) = record.fuel {
        position.set("fuel1Temp", data.temperature());
        position.set("fuel1", data.level() as i32);
        position.set("fuel1State", data.state());
    }

    Ok(())
}

fleet_core::protocol_test!("omnicomm", |pipeline, class, _args| match class {
    "OmnicommFrameDecoder" => {
        pipeline.frame(OmnicommFrameDecoder);
    }
    "OmnicommProtocolDecoder" => {
        pipeline.decoder(OmnicommDecoder);
    }
    other => panic!("{other}"),
});
