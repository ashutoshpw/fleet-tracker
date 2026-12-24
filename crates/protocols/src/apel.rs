// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Traccar has no tests for this protocol. The vectors were recorded from Traccar with made-up input.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("apel").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, 4, 0).little_endian())
            .decoder(ApelDecoder::default());
    })
}

const MSG_TRACKER_ID: i32 = 11;
const MSG_TRACKER_ID_EXT: i32 = 12;
const MSG_STATE_FULL_INFO_T104: i32 = 92;
const MSG_CURRENT_GPS_DATA: i32 = 101;
const MSG_REQUEST_LAST_LOG_INDEX: i32 = 120;
const MSG_LAST_LOG_INDEX: i32 = 121;
const MSG_REQUEST_LOG_RECORDS: i32 = 130;
const MSG_LOG_RECORDS: i32 = 131;
const MSG_ACK_ALARM: i32 = 160;

#[derive(Default)]
struct ApelDecoder {
    last_index: i64,
    new_index: i64,
}

fn send_with_checksum(ctx: &mut Context, mut request: ByteBuf) {
    let checksum = checksum::crc32(checksum::CRC32_STANDARD, request.as_slice());
    request.write_int_le(checksum);
    ctx.write(request);
}

fn send_simple_message(ctx: &mut Context, kind: i32) {
    let mut request = ByteBuf::new();
    request.write_short_le(kind).write_short_le(0);
    send_with_checksum(ctx, request);
}

impl ApelDecoder {
    fn request_archive(&mut self, ctx: &mut Context) {
        if self.last_index == 0 {
            self.last_index = self.new_index;
        } else if self.new_index > self.last_index {
            let mut request = ByteBuf::new();
            request
                .write_short_le(MSG_REQUEST_LOG_RECORDS)
                .write_short_le(6)
                .write_int_le(self.last_index as i32)
                .write_short_le(512);
            send_with_checksum(ctx, request);
        }
    }

    fn decode_positions(&mut self, ctx: &mut Context, kind: i32, buf: &mut ByteBuf) -> Decoded {
        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut positions = Vec::new();

        let record_count = if kind == MSG_LOG_RECORDS { buf.read_unsigned_short_le()? } else { 1 };
        for _ in 0..record_count {
            let mut position = ctx.new_position(&session);

            let mut subtype = kind;
            if kind == MSG_LOG_RECORDS {
                position.set(Position::KEY_ARCHIVE, true);
                self.last_index = buf.read_unsigned_int_le()? + 1;
                position.set(Position::KEY_INDEX, self.last_index);

                subtype = buf.read_unsigned_short_le()?;
                let length = buf.read_unsigned_short_le()?;
                if subtype != MSG_CURRENT_GPS_DATA && subtype != MSG_STATE_FULL_INFO_T104 {
                    buf.skip_bytes(length)?;
                    continue;
                }
            }

            decode_position(buf, subtype, &mut position)?;
            positions.push(position);
        }

        buf.read_unsigned_int_le()?; // crc

        if kind == MSG_LOG_RECORDS {
            self.request_archive(ctx);
        } else {
            send_simple_message(ctx, MSG_REQUEST_LAST_LOG_INDEX);
        }

        Ok(Some(positions))
    }
}

fn decode_position(buf: &mut ByteBuf, subtype: i32, position: &mut Position) -> Result<()> {
    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
    position.set_latitude(buf.read_int_le()? as f64 * 180.0 / 0x7FFFFFFF as f64)?;
    position.set_longitude(buf.read_int_le()? as f64 * 180.0 / 0x7FFFFFFF as f64)?;

    if subtype == MSG_STATE_FULL_INFO_T104 {
        let speed = buf.read_unsigned_byte()?;
        position.set_valid(speed != 255);
        position.set_speed(units::knots_from_kph(speed as f64));
        position.set(Position::KEY_HDOP, buf.read_byte()?);
    } else {
        let speed = buf.read_short_le()?;
        position.set_valid(speed != -1);
        position.set_speed(units::knots_from_kph(speed as f64 / 100.0));
    }

    position.set_course(buf.read_short_le()? as f64 / 100.0);
    position.set_altitude(buf.read_short_le()? as f64);

    if subtype == MSG_STATE_FULL_INFO_T104 {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?);
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
        position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
        for i in 1..=8 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_COUNT), buf.read_unsigned_int_le()?);
        }
    }
    Ok(())
}

impl ProtocolDecoder for ApelDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let header = buf.read_unsigned_short_le()?;
        let alarm = header & 0x8000 != 0;
        let kind = header & 0x7FFF;
        buf.read_unsigned_short_le()?; // length

        if alarm {
            send_simple_message(ctx, MSG_ACK_ALARM);
        }

        match kind {
            MSG_TRACKER_ID => Ok(None), // unsupported authentication type
            MSG_TRACKER_ID_EXT => {
                buf.read_unsigned_int_le()?; // id
                let length = buf.read_unsigned_short_le()?;
                buf.skip_bytes(length)?;
                let length = buf.read_unsigned_short_le()?;
                // Netty decodes ASCII one byte per character, so bytes above 127 stay as they are.
                ctx.device_session(&[&text::decode_latin1(&buf.read_bytes(length)?)])?;
                Ok(None)
            }
            MSG_LAST_LOG_INDEX => {
                let index = buf.read_unsigned_int_le()?;
                if index > 0 {
                    self.new_index = index;
                    self.request_archive(ctx);
                }
                Ok(None)
            }
            MSG_CURRENT_GPS_DATA | MSG_STATE_FULL_INFO_T104 | MSG_LOG_RECORDS => {
                self.decode_positions(ctx, kind, &mut buf)
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("apel", |pipeline, class, _args| match class {
    "ApelProtocolDecoder" => {
        pipeline.decoder(ApelDecoder::default());
    }
    other => panic!("{other}"),
});
