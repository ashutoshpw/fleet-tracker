// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("progress").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, 4, 0).little_endian())
            .decoder(ProgressDecoder::default());
    })
}

const MSG_IDENT: i32 = 1;
const MSG_IDENT_FULL: i32 = 2;
const MSG_POINT: i32 = 10;
const MSG_LOG_SYNC: i32 = 100;
const MSG_LOGMSG: i32 = 101;
const MSG_ALARM: i32 = 200;

#[derive(Default)]
struct ProgressDecoder {
    last_index: i64,
    new_index: i64,
}

impl ProtocolDecoder for ProgressDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let kind = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // length

        match kind {
            MSG_IDENT | MSG_IDENT_FULL => {
                buf.read_unsigned_int_le()?; // id
                for _ in 0..2 {
                    let length = buf.read_unsigned_short_le()?;
                    buf.skip_bytes(length)?;
                }
                let length = buf.read_unsigned_short_le()?;
                let imei = buf.read_string(length)?;
                ctx.device_session(&[&imei])?;
                Ok(None)
            }
            MSG_POINT | MSG_ALARM | MSG_LOGMSG => self.decode_records(ctx, &mut buf, kind),
            _ => Ok(None),
        }
    }
}

impl ProgressDecoder {
    fn request_archive(&mut self, ctx: &mut Context) {
        if self.last_index == 0 {
            self.last_index = self.new_index;
        } else if self.new_index > self.last_index {
            let mut request = ByteBuf::new();
            request.write_short_le(MSG_LOG_SYNC).write_short_le(4).write_int_le(self.last_index as i32).write_int_le(0);
            ctx.write(request);
        }
    }

    fn decode_records(&mut self, ctx: &mut Context, buf: &mut ByteBuf, kind: i32) -> Decoded {
        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut positions = Vec::new();
        let record_count = if kind == MSG_LOGMSG { buf.read_unsigned_short_le()? } else { 1 };

        for _ in 0..record_count {
            let mut position = ctx.new_position(&session);

            if kind == MSG_LOGMSG {
                position.set(Position::KEY_ARCHIVE, true);
                if buf.read_unsigned_short_le()? == MSG_ALARM {
                    position.add_alarm(Position::ALARM_GENERAL);
                }
                if buf.read_unsigned_short_le()? > buf.readable_bytes() {
                    self.last_index += 1;
                    break; // workaround for device bug
                }
                self.last_index = buf.read_unsigned_int_le()?;
                position.set(Position::KEY_INDEX, self.last_index);
            } else {
                self.new_index = buf.read_unsigned_int_le()?;
            }

            decode_point(&mut position, buf)?;

            if kind == MSG_ALARM {
                position.add_alarm(Position::ALARM_GENERAL);
                ctx.write(vec![0xC9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
            }

            buf.read_unsigned_int_le()?; // crc

            positions.push(position);
        }

        self.request_archive(ctx);

        Ok(Some(positions))
    }
}

fn decode_point(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
    position.set_latitude(buf.read_int_le()? as f64 * 180.0 / 0x7FFFFFFF as f64)?;
    position.set_longitude(buf.read_int_le()? as f64 * 180.0 / 0x7FFFFFFF as f64)?;
    position.set_speed(buf.read_unsigned_int_le()? as f64 / 100.0);
    position.set_course(buf.read_unsigned_short_le()? as f64 / 100.0);
    position.set_altitude(buf.read_unsigned_short_le()? as f64 / 100.0);

    let satellites = buf.read_unsigned_byte()?;
    position.set_valid(satellites >= 3);
    position.set(Position::KEY_SATELLITES, satellites);

    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);

    let extra_flags = buf.read_long_le()?;

    if bits::check(extra_flags, 0) {
        let count = buf.read_unsigned_short_le()?;
        for i in 1..=count {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }
    }

    if bits::check(extra_flags, 1) {
        let size = buf.read_unsigned_short_le()?;
        position.set("can", buf.read_string(size)?);
    }

    if bits::check(extra_flags, 2) {
        let size = buf.read_unsigned_short_le()?;
        position.set("passenger", data::print_hex(&buf.read_bytes(size)?));
    }
    Ok(())
}

fleet_core::protocol_test!("progress", |pipeline, class, _args| match class {
    "ProgressProtocolDecoder" => {
        pipeline.decoder(ProgressDecoder::default());
    }
    other => panic!("{other}"),
});
