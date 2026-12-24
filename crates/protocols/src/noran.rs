// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("noran")
        .data_commands(&[
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POSITION_STOP,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
        ])
        .udp(|pipeline, _config| {
            pipeline.encoder(NoranEncoder).decoder(NoranDecoder);
        })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

const MSG_UPLOAD_POSITION: i32 = 0x0008;
const MSG_UPLOAD_POSITION_NEW: i32 = 0x0032;
const MSG_CONTROL: i32 = 0x0002;
const MSG_CONTROL_RESPONSE: i32 = 0x8009;
const MSG_ALARM: i32 = 0x0003;
const MSG_SHAKE_HAND: i32 = 0x0000;
const MSG_SHAKE_HAND_RESPONSE: i32 = 0x8000;

struct NoranDecoder;

impl ProtocolDecoder for NoranDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_short_le()?; // length
        let kind = buf.read_unsigned_short_le()?;

        if kind == MSG_SHAKE_HAND && ctx.has_channel() {
            let mut response = ByteBuf::new();
            response
                .write_string("\r\n*KW")
                .write_byte(0)
                .write_short_le(13)
                .write_short_le(MSG_SHAKE_HAND_RESPONSE)
                .write_byte(1) // status
                .write_string("\r\n");
            ctx.write(response);
            return Ok(None);
        }

        if !matches!(kind, MSG_UPLOAD_POSITION | MSG_UPLOAD_POSITION_NEW | MSG_CONTROL_RESPONSE | MSG_ALARM) {
            return Ok(None);
        }

        let new_format = matches!(
            (kind, buf.readable_bytes()),
            (MSG_UPLOAD_POSITION, 48) | (MSG_ALARM, 48) | (MSG_CONTROL_RESPONSE, 57)
        );

        let mut position = Position::new(ctx.protocol());

        if kind == MSG_CONTROL_RESPONSE {
            buf.read_unsigned_int_le()?; // GIS ip
            buf.read_unsigned_int_le()?; // GIS port
        }

        position.set_valid(bits::check(buf.read_unsigned_byte()?, 0));

        match buf.read_unsigned_byte()? {
            1 => position.add_alarm(Position::ALARM_SOS),
            2 => position.add_alarm(Position::ALARM_OVERSPEED),
            3 => position.add_alarm(Position::ALARM_GEOFENCE_EXIT),
            9 => position.add_alarm(Position::ALARM_POWER_OFF),
            _ => {}
        }

        if new_format {
            position.set_speed(units::knots_from_kph(buf.read_unsigned_int_le()? as f64));
            position.set_course(buf.read_float_le()? as f64);
        } else {
            position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
            position.set_course(buf.read_unsigned_short_le()? as f64);
        }
        position.set_longitude(buf.read_float_le()? as f64)?;
        position.set_latitude(buf.read_float_le()? as f64)?;

        if !new_format {
            let time = buf.read_unsigned_int_le()?;
            let builder = DateBuilder::new()
                .set_year(bits::from_long(time, 26) as i32)
                .set_month(bits::between_long(time, 22, 26) as i32)
                .set_day(bits::between_long(time, 17, 22) as i32)
                .set_hour(bits::between_long(time, 12, 17) as i32)
                .set_minute(bits::between_long(time, 6, 12) as i32)
                .set_second(bits::to_long(time, 6) as i32);
            position.set_time(builder.get_date());
        }

        let raw_id = buf.read_string(if new_format { 12 } else { 11 })?;
        let id: String = raw_id.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').collect();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        if new_format {
            position.set_time(DATE_FORMAT.parse(&buf.read_string(17)?)?);
            buf.read_byte()?;
        }

        if !new_format {
            position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_byte()?);
            position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?);
        } else if kind == MSG_UPLOAD_POSITION_NEW {
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_short_le()?);
            position.set(Position::KEY_ODOMETER, buf.read_float_le()?);
        }

        Ok(Some(vec![position]))
    }
}

struct NoranEncoder;

fn encode_content(content: &str) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_string("\r\n*KW")
        .write_byte(0)
        .write_short_le(12 + 56)
        .write_short_le(MSG_CONTROL)
        .write_int(0) // gis ip
        .write_short_le(0) // gis port
        .write_string(content)
        .write_zero(50 - java::len(content))
        .write_string("\r\n");
    buf
}

impl ProtocolEncoder for NoranEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_POSITION_SINGLE => "*KW,000,000,000000#".to_owned(),
            Command::TYPE_POSITION_PERIODIC => {
                format!("*KW,000,002,000000,{}#", command.get_i32(Command::KEY_FREQUENCY)?)
            }
            Command::TYPE_POSITION_STOP => "*KW,000,002,000000,0#".to_owned(),
            Command::TYPE_ENGINE_STOP => "*KW,000,007,000000,0#".to_owned(),
            Command::TYPE_ENGINE_RESUME => "*KW,000,007,000000,1#".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(encode_content(&content).into()))
    }
}

fleet_core::protocol_test!("noran", |pipeline, class, _args| match class {
    "NoranProtocolDecoder" => {
        pipeline.decoder(NoranDecoder);
    }
    "NoranProtocolEncoder" => {
        pipeline.encoder(NoranEncoder);
    }
    other => panic!("{other}"),
});
