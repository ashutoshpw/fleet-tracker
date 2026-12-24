// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("sabertek").tcp(|pipeline, _config| {
        pipeline.frame(SabertekFrameDecoder).string_decoder().decoder(SabertekDecoder);
    })
}

struct SabertekFrameDecoder;

impl FrameDecoder for SabertekFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let begin_index = buf.index_of(buf.reader_index(), buf.writer_index(), 0x02);
        if begin_index >= 0 {
            let end_index = buf.index_of(buf.reader_index(), buf.writer_index(), 0x03);
            if end_index >= 0 {
                buf.set_reader_index(begin_index + 1)?;
                let frame = buf.read_slice(end_index - begin_index - 1)?;
                buf.set_reader_index(end_index + 1)?;
                buf.skip_bytes(2)?; // end line
                return Ok(Some(frame));
            }
        }

        Ok(None)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text(",")
        .number("(d+),") // id
        .number("d,") // type
        .group_begin()
        .number("d+,") // imei
        .number("d+,") // scid
        .expression("[^,]*,") // phone
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .group_end_with("?")
        .number("(d+),") // battery
        .number("(d+),") // rssi
        .number("(d+),") // state
        .number("(d+),") // events
        .number("(d),") // valid
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // odometer
        .compile()
});

struct SabertekDecoder;

impl ProtocolDecoder for SabertekDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let session = ctx.device_session(&[parser.next_str()?])?;
        ctx.write(ByteBuf::from([if session.is_some() { 0x06 } else { 0x15 }]));
        let Some(session) = session else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if parser.has_next_n(6) {
            position.set_time(parser.next_date_time()?);
        } else {
            position.set_time(Date::now());
        }

        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);

        let state = parser.next_int_or(0)?;

        position.set(Position::KEY_IGNITION, bits::check(state, 0));
        position.set(Position::KEY_CHARGE, bits::check(state, 1));

        if bits::check(state, 2) {
            position.add_alarm(Position::ALARM_JAMMING);
        }
        if bits::check(state, 3) {
            position.add_alarm(Position::ALARM_TAMPERING);
        }

        let events = parser.next_int_or(0)?;

        if bits::check(events, 0) {
            position.add_alarm(Position::ALARM_BRAKING);
        }
        if bits::check(events, 1) {
            position.add_alarm(Position::ALARM_OVERSPEED);
        }
        if bits::check(events, 2) {
            position.add_alarm(Position::ALARM_ACCIDENT);
        }
        if bits::check(events, 3) {
            position.add_alarm(Position::ALARM_CORNERING);
        }

        position.set_valid(parser.next_int_or(0)? == 1);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)? as i64 * 1000);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("sabertek", |pipeline, class, _args| match class {
    "SabertekFrameDecoder" => {
        pipeline.frame(SabertekFrameDecoder);
    }
    "SabertekProtocolDecoder" => {
        pipeline.decoder(SabertekDecoder);
    }
    other => panic!("{other}"),
});
