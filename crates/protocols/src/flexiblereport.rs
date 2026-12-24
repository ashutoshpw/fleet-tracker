// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("flexiblereport").udp(|pipeline, _config| {
        pipeline.decoder(FlexibleReportDecoder);
    })
}

const MSG_GENERAL: i32 = 0x00;

struct FlexibleReportDecoder;

fn send_response(ctx: &mut Context, index: i32) {
    let mut response = ByteBuf::new();
    response
        .write_byte(0x7E) // header
        .write_short(2) // length
        .write_byte(0xE0)
        .write_byte(if bits::check(index, 0) { 0x4F } else { 0x0F });
    ctx.write(response);
}

/// Seconds since 2000 in a calendar where every month has 31 days.
fn decode_time(buf: &mut ByteBuf) -> Result<Date> {
    let timestamp = buf.read_int()?;
    Ok(DateBuilder::new()
        .set_second(timestamp % 60)
        .set_minute((timestamp / 60) % 60)
        .set_hour((timestamp / (60 * 60)) % 24)
        .set_day(1 + timestamp / (60 * 60 * 24) % 31)
        .set_month(1 + timestamp / (60 * 60 * 24 * 31) % 12)
        .set_year(2000 + timestamp / (60 * 60 * 24 * 31 * 12))
        .get_date())
}

impl ProtocolDecoder for FlexibleReportDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        let flags = buf.read_unsigned_byte()?;

        let id = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&id, 1)?])? else { return Ok(None) };

        let index = buf.read_unsigned_short()?;

        if bits::to(flags, 2) > 0 {
            send_response(ctx, index);
        }

        let time = decode_time(&mut buf)?;
        let event = buf.read_unsigned_byte()?;

        buf.read_unsigned_byte()?; // length

        if buf.read_unsigned_byte()? != MSG_GENERAL {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set_device_time(time);

        position.set(Position::KEY_EVENT, event);

        buf.read_unsigned_byte()?; // length
        let mask = buf.read_unsigned_int()?;

        if bits::check(mask, 0) {
            buf.read_unsigned_byte()?; // product id
        }
        if bits::check(mask, 1) {
            position.set_fix_time(decode_time(&mut buf)?);
        }
        if bits::check(mask, 2) {
            position.set_valid(true);
            position.set_latitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 90.0)?;
            position.set_longitude(buf.read_unsigned_int()? as f64 / 1000000.0 - 180.0)?;
        }
        if bits::check(mask, 3) {
            position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
            position.set_course(buf.read_unsigned_short()? as f64);
        }
        if bits::check(mask, 4) {
            position.set_altitude(buf.read_short()? as f64);
        }
        if bits::check(mask, 5) {
            buf.read_unsigned_short()?; // gps accuracy
        }
        if bits::check(mask, 6) {
            position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 1000.0);
        }
        if bits::check(mask, 7) {
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
        }
        if bits::check(mask, 8) {
            position.set("auxPower", buf.read_unsigned_short()? as f64 / 1000.0);
        }
        if bits::check(mask, 9) {
            position.set("solarPower", buf.read_unsigned_short()? as f64 / 1000.0);
        }
        if bits::check(mask, 10) {
            let cell_service = buf.read_unsigned_byte()?;
            position.set(Position::KEY_ROAMING, bits::check(cell_service, 7));
            position.set("service", bits::to(cell_service, 7));
            buf.skip_bytes(4)?; // cell info
        }
        if bits::check(mask, 11) {
            buf.read_unsigned_byte()?; // rssi
        }
        if bits::check(mask, 12) {
            let inputs = buf.read_unsigned_byte()?;
            position.set(Position::KEY_IGNITION, bits::check(inputs, 0));
            position.set(format!("{}1", Position::PREFIX_IO), inputs);
        }
        if bits::check(mask, 13) {
            position.set(format!("{}2", Position::PREFIX_IO), buf.read_unsigned_byte()?);
        }
        if bits::check(mask, 14) {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 1000);
        }
        if bits::check(mask, 15) {
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_short()? as f64 / 100.0);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("flexiblereport", |pipeline, class, _args| match class {
    "FlexibleReportProtocolDecoder" => {
        pipeline.decoder(FlexibleReportDecoder);
    }
    other => panic!("{other}"),
});
