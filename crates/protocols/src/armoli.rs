// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("armoli").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &[";;", ";\r", ";"]))
            .string_encoder()
            .string_decoder()
            .decoder(ArmoliDecoder)
            .poller(ArmoliPoller);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("[M") // start
        .number("(d{15})") // imei
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("([NS])(dd.d{6})") // latitude
        .number("([EW])(ddd.d{6})") // longitude
        .number("(d)") // valid
        .number("(x)") // satellites
        .number("(xx)") // speed
        .number("(ddd)") // course
        .number("(xxx)") // adc 1
        .number("(xxx)") // adc 2
        .number("(xx)") // status
        .number("(xx)") // max speed
        .number("(x{6})") // distance
        .number("(dd)?") // hdop
        .number("x{4}") // idle
        .number(":(x+)")
        .optional() // alarms
        .number("G(x{6})")
        .optional() // g-sensor
        .number("H(x{3})")
        .optional() // power
        .number("E(x{3})")
        .optional() // battery
        .number("!(x+)")
        .optional() // driver
        .expression("@A([>0-9A-F]+)")
        .optional() // obd
        .any()
        .compile()
});

const HEARTBEAT: &str = "[TX,];;";

struct ArmoliDecoder;

impl ProtocolDecoder for ArmoliDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        match java::char_at(&sentence, 1)? {
            'M' => decode_location(ctx, &sentence),
            'W' => decode_result(ctx, &sentence),
            'Q' | 'L' => {
                ctx.write(HEARTBEAT);
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

fn decode_result(ctx: &mut Context, sentence: &str) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    ctx.last_location(&mut position, None);
    let start = sentence.find(',').map_or(0, |index| index + 1);
    let end = sentence.char_indices().next_back().map_or(0, |(index, _)| index);
    position.set(Position::KEY_RESULT, sentence.get(start..end).context("result out of bounds")?);
    Ok(Some(vec![position]))
}

fn decode_location(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
    position.set_valid(parser.next_int_or(0)? > 0);

    position.set(Position::KEY_SATELLITES, parser.next_hex_int()?);

    position.set_speed(units::knots_from_kph(parser.next_hex_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);

    // Traccar stores both inputs under the same name, so the second one wins.
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next_hex_int_or(0)? as f64 / 27.0 * 1000.0);
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next_hex_int_or(0)? as f64 / 27.0 * 1000.0);
    position.set(Position::KEY_STATUS, parser.next_hex_int()?);
    position.set("maxSpeed", parser.next_hex_int()?);
    position.set(Position::KEY_ODOMETER, parser.next_hex_int()?);

    if parser.has_next() {
        position.set(Position::KEY_HDOP, parser.next_int_or(0)? as f64 / 10.0);
    }
    if parser.has_next() {
        position.set("alarms", parser.next());
    }
    if parser.has_next() {
        position.set(Position::KEY_G_SENSOR, parser.next());
    }
    if parser.has_next() {
        position.set(Position::KEY_POWER, parser.next_hex_int_or(0)? as f64 / 100.0);
    }
    if parser.has_next() {
        position.set(Position::KEY_BATTERY, parser.next_hex_int_or(0)? as f64 / 100.0);
    }
    if parser.has_next() {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
    }
    if parser.has_next() {
        for value in java::split(parser.next_str()?, ">").into_iter().skip(1) {
            position.add(obd::decode_data(
                java::parse_int_radix(java::substring(value, 4, 6)?, 16)?,
                java::parse_long_radix(java::substring_from(value, 6)?, 16)?,
                true,
            ));
        }
    }

    Ok(Some(vec![position]))
}

struct ArmoliPoller;

impl Poller for ArmoliPoller {
    /// Traccar passes milliseconds where seconds are expected, so in practice it polls once, on connection.
    fn interval(&self) -> i64 {
        180000
    }

    fn send_request(&mut self, ctx: &mut Context) -> Result<()> {
        ctx.write(HEARTBEAT);
        Ok(())
    }
}

fleet_core::protocol_test!("armoli", |pipeline, class, _args| match class {
    "ArmoliProtocolDecoder" => {
        pipeline.decoder(ArmoliDecoder);
    }
    other => panic!("{other}"),
});
