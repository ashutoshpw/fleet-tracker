// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("uux").tcp(|pipeline, _config| {
        pipeline.frame(LengthFieldBasedFrameDecoder::new(MAX_FRAME_LENGTH, 3, 1)).decoder(UuxDecoder);
    })
}

const MSG_GENERAL: i32 = 0x90;
const MSG_IMMOBILIZER: i32 = 0x9E;
const MSG_ACK: i32 = 0xD0;
const MSG_NACK: i32 = 0xF0;
const MSG_KEEPALIVE: i32 = 0xFF;

struct UuxDecoder;

fn send_response(ctx: &mut Context, product_code: i32, protocol_version: i32, kind: i32) {
    if bits::check(protocol_version, 7) {
        let mut response = ByteBuf::new();
        response
            .write_short(product_code)
            .write_byte(bits::to(protocol_version, 7))
            .write_byte(1) // length
            .write_byte(kind);
        ctx.write(response);
    }
}

fn read_int(buf: &mut ByteBuf, length: i32) -> Result<i32> {
    java::parse_int(&buf.read_string(length)?)
}

fn read_double(buf: &mut ByteBuf, length: i32) -> Result<f64> {
    java::parse_double(&buf.read_string(length)?)
}

impl ProtocolDecoder for UuxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let product_code = buf.read_unsigned_short()?;
        let protocol_version = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // length
        let kind = buf.read_unsigned_byte()?;

        if kind == MSG_KEEPALIVE {
            return Ok(None);
        }

        let vehicle_id = buf.read_string(10)?;
        let Some(session) = ctx.device_session(&[&vehicle_id])? else {
            send_response(ctx, product_code, protocol_version, MSG_NACK);
            return Ok(None);
        };

        // The message has no year, so the current one is used.
        let time = DateBuilder::new()
            .set_current_date()
            .set_month(buf.read_unsigned_byte()?)
            .set_day(buf.read_unsigned_byte()?)
            .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
            .get_date();

        if kind == MSG_GENERAL {
            let mut position = ctx.new_position(&session);

            position.set_time(time);

            buf.skip_bytes(10)?; // reason
            buf.read_unsigned_short()?; // flags

            buf.read_unsigned_byte()?; // position status
            position.set_valid(true);

            position.set(Position::KEY_SATELLITES, read_int(&mut buf, 2)?);

            let mut latitude = read_int(&mut buf, 2)? as f64;
            latitude += read_double(&mut buf, 7)? / 60.0;
            let south = buf.read_unsigned_byte()? == b'S' as i32;
            position.set_latitude(if south { -latitude } else { latitude })?;

            let mut longitude = read_int(&mut buf, 3)? as f64;
            longitude += read_double(&mut buf, 7)? / 60.0;
            let west = buf.read_unsigned_byte()? == b'W' as i32;
            position.set_longitude(if west { -longitude } else { longitude })?;

            position.set_speed(read_int(&mut buf, 3)? as f64);
            position.set_course(read_int(&mut buf, 3)? as f64);
            read_int(&mut buf, 3)?; // alternative speed

            // Traccar multiplies the first byte by 10000, not 65536.
            let odometer =
                buf.read_unsigned_byte()? * 10000 + buf.read_unsigned_byte()? * 256 + buf.read_unsigned_byte()?;
            position.set(Position::KEY_ODOMETER, odometer as f64 + buf.read_unsigned_byte()? as f64 / 10.0);
            position.set(Position::KEY_HOURS, buf.read_unsigned_int()?);
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

            position.set("companyId", buf.read_string(6)?);

            buf.skip_bytes(10)?; // reason data

            position.set("tripId", buf.read_unsigned_short()?);

            return Ok(Some(vec![position]));
        }

        if kind == MSG_IMMOBILIZER {
            let mut position = ctx.new_position(&session);

            ctx.last_location(&mut position, time);

            position.set("companyId", buf.read_string(6)?);
            position.set("tripId", buf.read_unsigned_short()?);

            return Ok(Some(vec![position]));
        }

        send_response(ctx, product_code, protocol_version, MSG_ACK);

        Ok(None)
    }
}

fleet_core::protocol_test!("uux", |pipeline, class, _args| match class {
    "UuxProtocolDecoder" => {
        pipeline.decoder(UuxDecoder);
    }
    other => panic!("{other}"),
});
