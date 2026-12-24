// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("nyitech").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0).little_endian())
            .decoder(NyitechDecoder);
    })
}

const MSG_LOGIN: i32 = 0x1001;
const MSG_COMPREHENSIVE_LIVE: i32 = 0x2001;
const MSG_COMPREHENSIVE_HISTORY: i32 = 0x2002;
const MSG_ALARM: i32 = 0x2003;
const MSG_FIXED: i32 = 0x2004;

struct NyitechDecoder;

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let date_builder = DateBuilder::new()
        .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date_builder.get_date());

    let flags = buf.read_unsigned_byte()?;
    position.set_valid(bits::to(flags, 2) > 0);

    let latitude = buf.read_unsigned_int_le()? as f64 / 3600000.0;
    let longitude = buf.read_unsigned_int_le()? as f64 / 3600000.0;

    position.set_latitude(if bits::check(flags, 2) { latitude } else { -latitude })?;
    position.set_longitude(if bits::check(flags, 3) { longitude } else { -longitude })?;

    position.set_speed(units::knots_from_cps(buf.read_unsigned_short_le()? as f64));
    position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);
    position.set_altitude(buf.read_short_le()? as f64 / 10.0);
    Ok(())
}

fn decode_alarm(kind: i32) -> Option<&'static str> {
    Some(match kind {
        0x09 => Position::ALARM_ACCELERATION,
        0x0a => Position::ALARM_BRAKING,
        0x0b => Position::ALARM_CORNERING,
        0x0e => Position::ALARM_SOS,
        _ => return None,
    })
}

fn decode_comprehensive(ctx: &Context, position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.skip_bytes(6)?; // time
    let include_location = buf.read_unsigned_byte()? > 0;
    let include_obd = buf.read_unsigned_byte()? > 0;
    buf.read_unsigned_byte()?; // include sensor

    if include_location {
        decode_location(position, buf)?;
    } else {
        ctx.last_location(position, None);
    }

    if include_obd {
        for _ in 0..buf.read_unsigned_byte()? {
            let pid = buf.read_unsigned_short_le()?;
            let length = buf.read_unsigned_byte()?;
            let value = match length {
                1 => buf.read_byte()?,
                2 => buf.read_short_le()?,
                4 => buf.read_int_le()?,
                _ => {
                    buf.skip_bytes(length)?;
                    continue;
                }
            };
            position.add(obd::decode_data(pid, value as i64, true));
        }
    }

    position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 / 100.0);
    position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_int()?);
    Ok(())
}

impl ProtocolDecoder for NyitechDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_short_le()?; // length

        let id = buf.read_string(12)?;
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        match buf.read_unsigned_short_le()? {
            MSG_COMPREHENSIVE_LIVE | MSG_COMPREHENSIVE_HISTORY => decode_comprehensive(ctx, &mut position, &mut buf)?,
            MSG_ALARM => {
                buf.read_unsigned_short_le()?; // random number
                buf.read_unsigned_byte()?; // tag
                position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
                buf.read_unsigned_short_le()?; // threshold
                buf.read_unsigned_short_le()?; // value
                buf.skip_bytes(6)?; // time

                decode_location(&mut position, &mut buf)?;
            }
            MSG_FIXED => {
                buf.skip_bytes(6)?; // time

                decode_location(&mut position, &mut buf)?;
            }
            MSG_LOGIN => decode_location(&mut position, &mut buf)?,
            _ => return Ok(None),
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("nyitech", |pipeline, class, _args| match class {
    "NyitechProtocolDecoder" => {
        pipeline.decoder(NyitechDecoder);
    }
    other => panic!("{other}"),
});
