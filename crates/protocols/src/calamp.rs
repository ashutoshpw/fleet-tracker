// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("calamp").udp(|pipeline, _config| {
        pipeline.decoder(CalAmpDecoder);
    })
}

const MSG_ACK: i32 = 1;
const MSG_EVENT_REPORT: i32 = 2;
const MSG_USER_DATA: i32 = 4;
const MSG_LOCATE_REPORT: i32 = 8;
const MSG_MINI_EVENT_REPORT: i32 = 10;

const SERVICE_ACKNOWLEDGED: i32 = 1;
const SERVICE_RESPONSE: i32 = 2;

fn send_response(ctx: &mut Context, kind: i32, index: i32, result: i32) {
    let mut response = ByteBuf::new();
    response
        .write_byte(SERVICE_RESPONSE)
        .write_byte(MSG_ACK)
        .write_short(index)
        .write_byte(kind)
        .write_byte(result)
        .write_byte(0)
        .write_medium(0);
    ctx.write(response);
}

struct CalAmpDecoder;

impl ProtocolDecoder for CalAmpDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if bits::check(buf.get_byte(buf.reader_index())?, 7) {
            let content = buf.read_unsigned_byte()?;

            if bits::check(content, 0) {
                let length = buf.read_unsigned_byte()?;
                let id = buf.read_hex(length)?;
                ctx.device_session(&[text::strip_trailing('f', &id)])?;
            }

            // identifier type, authentication, routing, forwarding, response redirection
            for bit in 1..=5 {
                if bits::check(content, bit) {
                    let length = buf.read_unsigned_byte()?;
                    buf.skip_bytes(length)?;
                }
            }
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let service = buf.read_unsigned_byte()?;
        let kind = buf.read_unsigned_byte()?;
        let index = buf.read_unsigned_short()?;

        if service == SERVICE_ACKNOWLEDGED {
            send_response(ctx, kind, index, 0);
        }

        if matches!(kind, MSG_EVENT_REPORT | MSG_LOCATE_REPORT | MSG_MINI_EVENT_REPORT | MSG_USER_DATA) {
            let mut position = ctx.new_position(&session);
            decode_position(&mut position, kind, &mut buf)?;
            return Ok(Some(vec![position]));
        }

        Ok(None)
    }
}

fn decode_position(position: &mut Position, kind: i32, buf: &mut ByteBuf) -> Result<()> {
    let mini = kind == MSG_MINI_EVENT_REPORT;

    position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
    if !mini {
        buf.read_unsigned_int()?; // fix time
    }
    position.set_latitude(buf.read_int()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_int()? as f64 / 10000000.0)?;
    if !mini {
        position.set_altitude(buf.read_int()? as f64 / 100.0);
        position.set_speed(units::knots_from_cps(buf.read_unsigned_int()? as f64));
    }
    position.set_course(buf.read_short()? as f64);
    if mini {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    }

    if mini {
        let status = buf.read_unsigned_byte()?;
        position.set(Position::KEY_SATELLITES, status & 0xf);
        position.set_valid(status & 0x20 == 0);
    } else {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set_valid(buf.read_unsigned_byte()? & 0x08 == 0);
    }

    if !mini {
        position.set("carrier", buf.read_unsigned_short()?);
        position.set(Position::KEY_RSSI, buf.read_short()?);
    }

    position.set("modem", buf.read_unsigned_byte()?);

    if !mini {
        position.set(Position::KEY_HDOP, buf.read_unsigned_byte()?);
    }

    let input = buf.read_unsigned_byte()?;
    position.set(Position::KEY_INPUT, input);
    position.set(Position::KEY_IGNITION, bits::check(input, 0));

    if !mini {
        position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
    }

    if kind == MSG_EVENT_REPORT || mini {
        if !mini {
            buf.read_unsigned_byte()?; // event index
        }
        position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);
    }

    if kind == MSG_USER_DATA {
        buf.read_unsigned_byte()?; // message route
        buf.read_unsigned_byte()?; // message id
        let length = buf.read_unsigned_short()?;
        let result = buf.read_string(length)?;
        position.set(Position::KEY_RESULT, result.trim_matches(|c: char| c <= ' '));
    } else {
        let accumulators = buf.read_unsigned_byte()?;
        let acc_type = bits::from(accumulators, 6);
        let acc_count = bits::to(accumulators, 6);

        if !mini {
            position.set("append", buf.read_unsigned_byte()?);
        }

        if acc_type == 1 {
            buf.read_unsigned_int()?; // threshold
            buf.read_unsigned_int()?; // mask
        }

        for i in 0..acc_count {
            if buf.readable_bytes() >= 4 {
                position.set(format!("acc{i}"), buf.read_unsigned_int()?);
            }
        }
    }

    Ok(())
}

fleet_core::protocol_test!("calamp", |pipeline, class, _args| match class {
    "CalAmpProtocolDecoder" => {
        pipeline.decoder(CalAmpDecoder);
    }
    other => panic!("{other}"),
});
