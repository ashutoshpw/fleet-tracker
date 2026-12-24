// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tmg").tcp(|pipeline, _config| {
        pipeline.frame(TmgFrameDecoder).string_encoder().string_decoder().decoder(TmgDecoder);
    })
}

/// A message starts with `$`, three small letters and a comma, and ends with a line feed.
struct TmgFrameDecoder;

fn find_header(buf: &ByteBuf) -> Option<i32> {
    let is_header = |bytes: &[u8]| matches!(bytes, [b'$', name @ .., b','] if name.iter().all(u8::is_ascii_lowercase));
    buf.as_slice().windows(5).position(is_header).map(|index| buf.reader_index() + index as i32)
}

impl FrameDecoder for TmgFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let Some(begin_index) = find_header(buf) else { return Ok(None) };
        buf.set_reader_index(begin_index)?;

        let length = buf.bytes_before(b'\n');
        if length < 0 {
            return Ok(None);
        }
        let frame = buf.read_slice(length)?;
        buf.read_byte()?; // delimiter
        Ok(Some(frame))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .expression("(...),") // type
        .expression("[LH],")
        .optional() // history
        .number("(d+),") // imei
        .number("(dd)(dd)(dddd),") // date (ddmmyyyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d),") // status
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .group_begin()
        .number("(-?d+.?d*),") // altitude
        .number("(d+.d+),") // hdop
        .number("(d+),") // satellites
        .number("(d+),") // visible satellites
        .number("([^,]*),") // operator
        .number("(d+),") // rssi
        .number("[^,]*,") // cid
        .expression("([01]),") // ignition
        .number("(d+.?d*),") // battery
        .number("(d+.?d*),") // power
        .expression("([01]+),") // input
        .expression("([01]+),") // output
        .expression("[01]+,") // temper status
        .number("(d+.?d*)[^,]*,") // adc1
        .number("(d+.?d*)[^,]*,") // adc2
        .number("d+.?d*,") // trip meter
        .expression("([^,]*),") // software version
        .expression("([^,]*),")
        .optional() // rfid
        .or()
        .number("[^,]*,") // cid
        .number("(d+),") // rssi
        .number("(d+),") // satellites
        .number("[^,]*,") // battery level
        .expression("([01]),") // ignition
        .expression("([LH]{4}),") // input
        .expression("[NT]{4},") // tamper status
        .expression("([LH]{2}),") // output
        .number("(d+.d+),") // adc1
        .number("(d+.d+),") // adc1
        .number("[^,]*,") // device id
        .number("(d+),") // odometer
        .group_end()
        .any()
        .compile()
});

struct TmgDecoder;

impl ProtocolDecoder for TmgDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let kind = parser.next_str()?;
        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        match kind {
            "rmv" => position.add_alarm(Position::ALARM_POWER_CUT),
            "ebl" => position.add_alarm(Position::ALARM_LOW_POWER),
            "ibl" => position.add_alarm(Position::ALARM_LOW_BATTERY),
            "tmp" | "smt" | "btt" => position.add_alarm(Position::ALARM_TAMPERING),
            "ion" => position.set(Position::KEY_IGNITION, true),
            "iof" => position.set(Position::KEY_IGNITION, false),
            _ => {}
        }

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_valid(parser.next_int_or(0)? > 0);
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        if parser.has_next_n(15) {
            position.set_altitude(parser.next_double_or(0.0)?);

            position.set(Position::KEY_HDOP, parser.next_double()?);
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
            position.set(Position::KEY_SATELLITES_VISIBLE, parser.next_int()?);
            position.set(Position::KEY_OPERATOR, parser.next());
            position.set(Position::KEY_RSSI, parser.next_int()?);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_BATTERY, parser.next_double()?);
            position.set(Position::KEY_POWER, parser.next_double()?);

            let input = parser.next_bin_int_or(0)?;
            let output = parser.next_bin_int_or(0)?;

            if !bits::check(input, 0) {
                position.add_alarm(Position::ALARM_SOS);
            }

            position.set(Position::KEY_INPUT, input);
            position.set(Position::KEY_OUTPUT, output);

            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double()?);
            position.set(Position::KEY_VERSION_FW, parser.next());
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
        }

        if parser.has_next_n(6) {
            position.set(Position::KEY_RSSI, parser.next_int()?);
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);

            for (i, level) in parser.next_str()?.chars().enumerate() {
                position.set(format!("{}{}", Position::PREFIX_IN, i + 1), level == 'H');
            }
            for (i, level) in parser.next_str()?.chars().enumerate() {
                position.set(format!("{}{}", Position::PREFIX_OUT, i + 1), level == 'H');
            }

            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double()?);
            position.set(Position::KEY_ODOMETER, parser.next_int()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tmg", |pipeline, class, _args| match class {
    "TmgFrameDecoder" => {
        pipeline.frame(TmgFrameDecoder);
    }
    "TmgProtocolDecoder" => {
        pipeline.decoder(TmgDecoder);
    }
    other => panic!("{other}"),
});
