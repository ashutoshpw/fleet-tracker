// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("telic").tcp(|pipeline, _config| {
        pipeline.frame(TelicFrameDecoder).string_decoder().string_encoder().decoder(TelicDecoder);
    })
}

/// Messages have either a length in front or a zero byte at the end.
struct TelicFrameDecoder;

impl FrameDecoder for TelicFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 4 {
            return Ok(None);
        }

        let length = buf.get_unsigned_int_le(buf.reader_index())?;

        if length < 1024 {
            let length = length as i32;
            if buf.readable_bytes() >= length + 4 {
                buf.read_unsigned_int_le()?;
                return buf.read_slice(length).map(Some);
            }
        } else {
            let length = buf.bytes_before(0);
            if length >= 0 {
                let frame = buf.read_slice(length)?;
                buf.read_byte()?;
                if frame.is_readable() {
                    return Ok(Some(frame));
                }
            }
        }

        Ok(None)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("dddd")
        .number("(d{6}|d{15})") // device id
        .number("(d{1,2}),") // type
        .number("d{12},") // event time
        .number("d+,")
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .group_begin()
        .number("(-?d{8,}),") // longitude
        .number("(-?d{7,}),") // latitude
        .or()
        .number("(-?d+),") // longitude
        .number("(-?d+),") // latitude
        .group_end()
        .number("(d),") // validity
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+)?,") // satellites
        .expression("(?:[^,]*,){7}")
        .number("(d+),") // battery
        .any()
        .compile()
});

fn decode_alarm(event_id: i32) -> Option<&'static str> {
    Some(match event_id {
        1 => Position::ALARM_POWER_ON,
        2 => Position::ALARM_SOS,
        5 => Position::ALARM_POWER_OFF,
        7 => Position::ALARM_GEOFENCE_ENTER,
        8 => Position::ALARM_GEOFENCE_EXIT,
        22 => Position::ALARM_LOW_BATTERY,
        25 => Position::ALARM_MOVEMENT,
        _ => return None,
    })
}

struct TelicDecoder;

impl ProtocolDecoder for TelicDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let event = parser.next_int_or(0)?;
        position.set(Position::KEY_EVENT, event);
        position.add_alarm(decode_alarm(event));
        match event {
            11 => position.set(Position::KEY_IGNITION, true),
            12 => position.set(Position::KEY_IGNITION, false),
            _ => {}
        }

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        for divisor in [1000000.0, 10000.0] {
            if parser.has_next_n(2) {
                position.set_longitude(parser.next_double_or(0.0)? / divisor)?;
                position.set_latitude(parser.next_double_or(0.0)? / divisor)?;
            }
        }

        position.set_valid(parser.next_int_or(0)? != 1);
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_BATTERY, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("telic", |pipeline, class, _args| match class {
    "TelicFrameDecoder" => {
        pipeline.frame(TelicFrameDecoder);
    }
    "TelicProtocolDecoder" => {
        pipeline.decoder(TelicDecoder);
    }
    other => panic!("{other}"),
});
