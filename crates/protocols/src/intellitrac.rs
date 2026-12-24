// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("intellitrac").tcp(|pipeline, _config| {
        pipeline
            .frame(IntellitracFrameDecoder { lines: LineBasedFrameDecoder::new(MAX_FRAME_LENGTH) })
            .string_encoder()
            .string_decoder()
            .decoder(IntellitracDecoder);
    })
}

struct IntellitracFrameDecoder {
    lines: LineBasedFrameDecoder,
}

impl FrameDecoder for IntellitracFrameDecoder {
    // example of sync header: 0xFA 0xF8 0x1B 0x01 0x81 0x60 0x33 0x3C
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.get_unsigned_short(buf.reader_index())? == 0xFAF8 {
            let sync = buf.read_slice(8)?;
            ctx.write(sync);
            if !buf.is_readable() {
                return Ok(None);
            }
        }
        self.lines.decode(ctx, buf)
    }

    fn max_frame_length(&self) -> i32 {
        self.lines.max_frame_length()
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression(".+,")
        .optional()
        .number("(d+),") // identifier
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(-?d+.?d*),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // event
        .number("(d+),") // input
        .number("(d+),?") // output
        .number("(d+.d+)?,?") // adc1
        .number("(d+.d+)?,?") // adc2
        .group_begin()
        .number("d{14},d+,")
        .number("(d+),") // vss
        .number("(d+),") // rpm
        .number("(-?d+),") // coolant
        .number("(d+),") // fuel
        .number("(d+),") // fuel consumption
        .number("(-?d+),") // fuel temperature
        .number("(d+),") // charger pressure
        .number("(d+),") // tpl
        .number("(d+),") // axle weight
        .number("(d+)") // odometer
        .group_end_with("?")
        .any()
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        164 => Some(Position::ALARM_GEOFENCE_ENTER),
        165 => Some(Position::ALARM_GEOFENCE_EXIT),
        168 | 169 => Some(Position::ALARM_LOW_POWER),
        170 => Some(Position::ALARM_POWER_OFF),
        176 => Some(Position::ALARM_POWER_RESTORED),
        180 => Some(Position::ALARM_FALL_DOWN),
        225 => Some(Position::ALARM_JAMMING),
        995 => Some(Position::ALARM_SOS),
        _ => None,
    }
}

struct IntellitracDecoder;

impl ProtocolDecoder for IntellitracDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_valid(true);
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);

        let event = parser.next_int_or(0)?;
        position.add_alarm(decode_alarm(event));
        position.set(Position::KEY_EVENT, event);

        position.set(Position::KEY_INPUT, parser.next_int()?);
        position.set(Position::KEY_OUTPUT, parser.next_int()?);

        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double()?);

        // J1939 data
        if parser.has_next_n(10) {
            position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
            position.set(Position::KEY_RPM, parser.next_int()?);
            position.set("coolant", parser.next_int()?);
            position.set(Position::KEY_FUEL, parser.next_int()?);
            position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_int()?);
            position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int()?);
            position.set("chargerPressure", parser.next_int()?);
            position.set("tpl", parser.next_int()?);
            position.set(Position::KEY_AXLE_WEIGHT, parser.next_int()?);
            position.set(Position::KEY_OBD_ODOMETER, parser.next_int()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("intellitrac", |pipeline, class, _args| match class {
    "IntellitracProtocolDecoder" => {
        pipeline.decoder(IntellitracDecoder);
    }
    other => panic!("{other}"),
});
