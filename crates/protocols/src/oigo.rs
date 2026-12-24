// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("oigo").udp(|pipeline, _config| {
        pipeline.decoder(OigoDecoder);
    })
}

const MSG_AR_LOCATION: i32 = 0x00;
const MSG_ACKNOWLEDGEMENT: i32 = 0xE0;

struct OigoDecoder;

impl ProtocolDecoder for OigoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let position = if buf.get_unsigned_byte(buf.reader_index())? == 0x7e {
            decode_ar_message(ctx, &mut buf)?
        } else {
            decode_mg_message(ctx, &mut buf)?
        };
        Ok(position.map(|position| vec![position]))
    }
}

fn read_imei(buf: &mut ByteBuf) -> Result<String> {
    Ok(buf.read_hex(8)?.split_off(1))
}

fn decode_ar_message(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.skip_bytes(1)?; // header
    buf.read_unsigned_short()?; // length

    let kind = buf.read_unsigned_byte()?;

    let tag = buf.read_unsigned_byte()?;

    let session = match bits::to(tag, 3) {
        0 => ctx.device_session(&[&read_imei(buf)?])?,
        1 => {
            buf.skip_bytes(1)?;
            ctx.device_session(&[&buf.read_string(14)?])?
        }
        _ => ctx.existing_session()?,
    };
    let Some(session) = session.filter(|_| kind == MSG_AR_LOCATION) else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

    let mask = buf.read_int()?;

    if bits::check(mask, 0) {
        position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);
    }

    if bits::check(mask, 1) {
        let date = buf.read_unsigned_byte()?;
        let builder = DateBuilder::new()
            .set_date(bits::between(date, 4, 8) + 2010, bits::to(date, 4), buf.read_unsigned_byte()?)
            .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
        position.set_time(builder.get_date());
    }

    if bits::check(mask, 2) {
        buf.skip_bytes(5)?; // device time
    }

    if bits::check(mask, 3) {
        position.set_latitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 90.0)?;
        position.set_longitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 180.0)?;
    }

    if bits::check(mask, 4) {
        let status = buf.read_unsigned_byte()?;
        position.set_valid(bits::between(status, 4, 8) != 0);
        position.set(Position::KEY_SATELLITES, bits::to(status, 4));
        position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
    }

    if bits::check(mask, 5) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    }

    if bits::check(mask, 6) {
        position.set_course(buf.read_unsigned_short()? as f64);
    }

    if bits::check(mask, 7) {
        position.set_altitude(buf.read_short()? as f64);
    }

    if bits::check(mask, 8) {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    }

    if bits::check(mask, 9) {
        position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
    }

    if bits::check(mask, 10) {
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    }

    if bits::check(mask, 11) {
        buf.skip_bytes(2)?; // gpio
    }

    if bits::check(mask, 12) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);
    }

    if bits::check(mask, 13) {
        buf.skip_bytes(6)?; // software version
    }

    if bits::check(mask, 14) {
        buf.skip_bytes(5)?; // hardware version
    }

    if bits::check(mask, 15) {
        buf.read_unsigned_short()?; // device config
    }

    Ok(Some(position))
}

fn convert_coordinate(value: i32) -> f64 {
    let magnitude = (value as i64).abs();
    let minutes = (magnitude % 100000) as f64 / 1000.0;
    let degrees = (magnitude / 100000) as f64 + minutes / 60.0;
    if value < 0 { -degrees } else { degrees }
}

fn decode_mg_message(ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<Position>> {
    buf.read_unsigned_byte()?; // tag
    let flags = buf.get_unsigned_byte(buf.reader_index())?;

    let session = if bits::check(flags, 6) {
        buf.read_unsigned_byte()?; // flags
        ctx.existing_session()?
    } else {
        ctx.device_session(&[&read_imei(buf)?])?
    };
    let Some(session) = session else { return Ok(None) };

    let mut position = ctx.new_position(&session);

    buf.skip_bytes(8)?; // imsi

    let date = buf.read_unsigned_short()?;

    let builder = DateBuilder::new()
        .set_date(2010 + bits::from(date, 12), bits::between(date, 8, 12), bits::to(date, 8))
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, 0);

    position.set_valid(true);
    position.set_latitude(convert_coordinate(buf.read_int()?))?;
    position.set_longitude(convert_coordinate(buf.read_int()?))?;

    position.set_altitude(units::meters_from_feet(buf.read_short()? as f64));
    position.set_course(buf.read_unsigned_short()? as f64);
    position.set_speed(units::knots_from_mph(buf.read_unsigned_byte()? as f64));

    position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 / 10.0);
    position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_byte()?);

    position.set_time(builder.set_second(buf.read_unsigned_byte()?).get_date());

    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

    let index = buf.read_unsigned_byte()?;

    position.set(Position::KEY_VERSION_FW, buf.read_unsigned_byte()?);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, (buf.read_unsigned_int()? as f64 * 1609.34) as i64);

    if bits::check(flags, 7) {
        let mut response = ByteBuf::new();
        response.write_byte(MSG_ACKNOWLEDGEMENT).write_byte(index).write_byte(0x00);
        ctx.write(response);
    }

    Ok(Some(position))
}

fleet_core::protocol_test!("oigo", |pipeline, class, _args| match class {
    "OigoProtocolDecoder" => {
        pipeline.decoder(OigoDecoder);
    }
    other => panic!("{other}"),
});
