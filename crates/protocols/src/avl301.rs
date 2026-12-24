// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("avl301").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 1, -3, 0))
            .decoder(Avl301Decoder);
    })
}

const MSG_LOGIN: i32 = b'L' as i32;
const MSG_STATUS: i32 = b'H' as i32;
const MSG_GPS_LBS_STATUS: i32 = b'$' as i32;

/// 15 digits in 8 bytes. The first half byte is unused.
fn read_imei(buf: &mut ByteBuf) -> Result<String> {
    let mut imei = (buf.read_unsigned_byte()? & 0x0F).to_string();
    for _ in 0..7 {
        let b = buf.read_unsigned_byte()?;
        imei.push_str(&format!("{}{}", b >> 4, b & 0x0F));
    }
    Ok(imei)
}

fn send_response(ctx: &mut Context, kind: i32) {
    let mut response = ByteBuf::new();
    response.write_string("$").write_byte(kind).write_string("#\r\n");
    ctx.write(response);
}

struct Avl301Decoder;

impl ProtocolDecoder for Avl301Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(1)?; // header
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // length

        match kind {
            MSG_LOGIN => {
                // Traccar answers only when it doesn't know the device.
                if ctx.device_session(&[&read_imei(&mut buf)?])?.is_none() {
                    send_response(ctx, kind);
                }
                Ok(None)
            }
            MSG_STATUS => {
                send_response(ctx, kind);
                Ok(None)
            }
            MSG_GPS_LBS_STATUS => decode_position(ctx, &mut buf),
            _ => Ok(None),
        }
    }
}

fn decode_position(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let date_builder = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date_builder.get_date());

    let gps_length = buf.read_unsigned_byte()?; // gps len and sat
    position.set(Position::KEY_SATELLITES, gps_length & 0xf);

    position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_byte()?);

    let mut latitude = buf.read_unsigned_int()? as f64 / 600000.0;
    let mut longitude = buf.read_unsigned_int()? as f64 / 600000.0;
    position.set_speed(buf.read_unsigned_byte()? as f64);

    let union = buf.read_unsigned_short()?; // course and flags
    position.set_course((union & 0x03FF) as f64);
    position.set_valid(union & 0x1000 != 0);
    if union & 0x0400 != 0 {
        latitude = -latitude;
    }
    if union & 0x0800 != 0 {
        longitude = -longitude;
    }

    position.set_latitude(latitude)?;
    position.set_longitude(longitude)?;

    if union & 0x4000 != 0 {
        position.set("acc", union & 0x8000 != 0);
    }

    position.set_network(Network::from(CellTower::new(
        ctx.config().get_i32(&keys::GEOLOCATION_MCC),
        ctx.config().get_i32(&keys::GEOLOCATION_MNC),
        buf.read_unsigned_short()?,
        buf.read_unsigned_medium()? as i64,
    )));
    position.add_alarm(Position::ALARM_GENERAL);
    let flags = buf.read_unsigned_byte()?;
    position.set("acc", flags & 0x2 != 0);

    // The other flags aren't used.

    position.set(Position::KEY_POWER, buf.read_unsigned_byte()?);
    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("avl301", |pipeline, class, _args| match class {
    "Avl301ProtocolDecoder" => {
        pipeline.decoder(Avl301Decoder);
    }
    other => panic!("{other}"),
});
