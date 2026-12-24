// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("techtocruz").tcp(|pipeline, _config| {
        pipeline.frame(TechtoCruzFrameDecoder).string_encoder().string_decoder().decoder(TechtoCruzDecoder);
    })
}

struct TechtoCruzFrameDecoder;

impl FrameDecoder for TechtoCruzFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let length_start = buf.reader_index() + 3;
        let length_end = buf.index_of(length_start, buf.writer_index(), b',');
        if length_end > 0 {
            let text = buf.get_string(length_start, length_end - length_start)?;
            // Java adds the reader index to this length, so there a second message in the same packet gets stuck.
            let length = 3i32.wrapping_add(java::parse_int(&text)?);
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        }

        Ok(None)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$A")
        .number("d+,") // length
        .number("(d+),") // imei
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // valid
        .expression("[^,]+,") // manufacturer
        .expression("([^,]+),") // license plate
        .number("(d+.d+),") // speed
        .number("(d+),") // odometer
        .number("(-?d+.d+),[NS],") // latitude
        .number("(-?d+.d+),[WE],") // longitude
        .number("(-?d+.d+),") // altitude
        .number("(d+.d+),") // course
        .number("(d+),") // satellites
        .number("(d+),") // rssi
        .number("(d+.d+),") // power
        .number("(d+.d+),") // battery
        .number("([01]),") // charge
        .number("[01],") // speed sensor
        .number("[01],") // gps status
        .number("([01]),") // ignition
        .number("([01]),") // overspeed
        .any()
        .compile()
});

struct TechtoCruzDecoder;

impl ProtocolDecoder for TechtoCruzDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);
        position.set_valid(parser.next() == Some("A"));

        position.set("registration", parser.next());

        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

        position.set(Position::KEY_ODOMETER, parser.next_int()?);

        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_altitude(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set(Position::KEY_POWER, parser.next_double()?);
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);
        position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);

        if parser.next_int_or(0)? > 0 {
            position.add_alarm(Position::ALARM_OVERSPEED);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("techtocruz", |pipeline, class, _args| match class {
    "TechtoCruzFrameDecoder" => {
        pipeline.frame(TechtoCruzFrameDecoder);
    }
    "TechtoCruzProtocolDecoder" => {
        pipeline.decoder(TechtoCruzDecoder);
    }
    other => panic!("{other}"),
});
