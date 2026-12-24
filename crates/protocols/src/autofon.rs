// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Copyright 2015 Vitaly Litvak (vitavaque@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("autofon").tcp(|pipeline, _config| {
        pipeline.frame(AutoFonFrameDecoder).decoder(AutoFonDecoder);
    })
}

const MSG_LOGIN: i32 = 0x10;
const MSG_LOCATION: i32 = 0x11;
const MSG_HISTORY: i32 = 0x12;

const MSG_45_LOGIN: i32 = 0x41;
const MSG_45_LOCATION: i32 = 0x02;

struct AutoFonFrameDecoder;

impl FrameDecoder for AutoFonFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 12 {
            return Ok(None);
        }

        let length = match buf.get_unsigned_byte(buf.reader_index())? {
            MSG_LOGIN => 12,
            MSG_LOCATION => 78,
            MSG_HISTORY => 257,
            MSG_45_LOGIN => 19,
            MSG_45_LOCATION => 34,
            _ => return Ok(None),
        };

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

fn convert_coordinate(raw: i32) -> f64 {
    let degrees = raw / 1000000;
    let minutes = (raw % 1000000) as f64 / 10000.0;
    degrees as f64 + minutes / 60.0
}

/// Coordinate of the 4.5 protocol. The lowest bit of the minutes is the hemisphere.
fn read_coordinate_45(buf: &mut ByteBuf) -> Result<f64> {
    let degrees = buf.read_unsigned_byte()?;
    let minutes = buf.read_unsigned_medium()?;
    let value = degrees as f64 + bits::from(minutes, 4) as f64 / 600000.0;
    Ok(if bits::check(minutes, 0) { value } else { -value })
}

fn decode_position(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf, history: bool) -> Result<Position> {
    let mut position = ctx.new_position(session);

    if !history {
        buf.read_unsigned_byte()?; // interval
        buf.skip_bytes(8)?; // settings
    }
    position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
    if !history {
        buf.read_unsigned_short()?;
    }
    position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
    buf.skip_bytes(6)?; // time

    if !history {
        for _ in 0..2 {
            buf.skip_bytes(5)?; // time
            buf.read_unsigned_short()?; // interval
            buf.skip_bytes(5)?; // mode
        }
    }

    position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()?);

    let rssi = buf.read_unsigned_byte()?;
    position.set_network(Network::from(CellTower::with_signal(
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_short()? as i64,
        rssi,
    )));

    let valid = buf.read_unsigned_byte()?;
    position.set_valid(valid & 0xc0 != 0);
    position.set(Position::KEY_SATELLITES, valid & 0x3f);

    let builder = DateBuilder::new()
        .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(builder.get_date());

    position.set_latitude(convert_coordinate(buf.read_int()?))?;
    position.set_longitude(convert_coordinate(buf.read_int()?))?;
    position.set_altitude(buf.read_short()? as f64);
    position.set_speed(buf.read_unsigned_byte()? as f64);
    position.set_course(buf.read_unsigned_byte()? as f64 * 2.0);

    position.set(Position::KEY_HDOP, buf.read_unsigned_short()?);

    buf.read_unsigned_short()?; // reserved
    buf.read_unsigned_byte()?; // checksum
    Ok(position)
}

fn decode_position_45(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let status = buf.read_unsigned_byte()?;
    if bits::check(status, 7) {
        position.add_alarm(Position::ALARM_GENERAL);
    }
    position.set(Position::KEY_BATTERY, bits::to(status, 7));

    buf.skip_bytes(2)?; // remaining time

    position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()?);

    buf.skip_bytes(2)?; // timer (interval and units)
    buf.read_byte()?; // mode
    buf.read_byte()?; // gprs sending interval

    buf.skip_bytes(6)?; // mcc, mnc, lac, cid

    let valid = buf.read_unsigned_byte()?;
    position.set_valid(bits::from(valid, 6) != 0);
    position.set(Position::KEY_SATELLITES, bits::from(valid, 6));

    let time = buf.read_unsigned_medium()?;
    let date = buf.read_unsigned_medium()?;

    let builder = DateBuilder::new().set_time(time / 10000, time / 100 % 100, time % 100).set_date_reverse(
        date / 10000,
        date / 100 % 100,
        date % 100,
    );
    position.set_time(builder.get_date());

    position.set_latitude(read_coordinate_45(buf)?)?;
    position.set_longitude(read_coordinate_45(buf)?)?;
    position.set_speed(buf.read_unsigned_byte()? as f64);
    position.set_course(buf.read_unsigned_short()? as f64);

    Ok(position)
}

struct AutoFonDecoder;

impl ProtocolDecoder for AutoFonDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_unsigned_byte()?;

        if kind == MSG_LOGIN || kind == MSG_45_LOGIN {
            if kind == MSG_LOGIN {
                buf.read_unsigned_byte()?; // hardware version
                buf.read_unsigned_byte()?; // software version
            }

            let id = buf.read_hex(8)?;
            if ctx.device_session(&[java::substring_from(&id, 1)?])?.is_some() {
                let mut response = ByteBuf::from("resp_crc=");
                response.write_byte(buf.get_byte(buf.writer_index() - 1)?);
                ctx.write(response);
            }

            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        match kind {
            MSG_LOCATION => Ok(Some(vec![decode_position(ctx, &session, &mut buf, false)?])),
            MSG_HISTORY => {
                let count = buf.read_unsigned_byte()? & 0x0f;
                buf.read_unsigned_short()?; // total count
                let positions = (0..count).map(|_| decode_position(ctx, &session, &mut buf, true));
                positions.collect::<Result<_>>().map(Some)
            }
            MSG_45_LOCATION => Ok(Some(vec![decode_position_45(ctx, &session, &mut buf)?])),
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("autofon", |pipeline, class, _args| match class {
    "AutoFonFrameDecoder" => {
        pipeline.frame(AutoFonFrameDecoder);
    }
    "AutoFonProtocolDecoder" => {
        pipeline.decoder(AutoFonDecoder);
    }
    other => panic!("{other}"),
});
