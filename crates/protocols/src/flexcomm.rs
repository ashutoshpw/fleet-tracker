// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("flexcomm").tcp(|pipeline, _config| {
        pipeline
            .frame(FixedLengthFrameDecoder::new(2 + 2 + 101 + 5))
            .string_encoder()
            .string_decoder()
            .decoder(FlexCommDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("7E")
        .number("(dd)") // status
        .number("(d{15})") // imei
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .expression("([01])") // valid
        .number("(d{9})") // latitude
        .number("(d{10})") // longitude
        .number("(d{4})") // altitude
        .number("(ddd)") // speed
        .number("(ddd)") // course
        .number("(dd)") // satellites view
        .number("(dd)") // satellites used
        .number("(dd)") // rssi
        .number("(ddd)") // mcc
        .number("(ddd)") // mnc
        .number("(x{6})") // lac
        .number("(x{6})") // cid
        .expression("([01])([01])([01])") // input
        .expression("([01])([01])") // output
        .number("(ddd)") // fuel
        .number("(d{4})") // temperature
        .number("(ddd)") // battery
        .number("(ddd)") // power
        .any()
        .compile()
});

/// A number whose first digit is 1 when it's negative.
fn parse_signed_value(parser: &mut Parser<'_>, scale: f64) -> Result<f64> {
    let text = parser.next_str()?;
    let value = java::parse_int(java::substring_from(text, 1)?)? as f64 * scale;
    Ok(if text.starts_with('1') { -value } else { value })
}

struct FlexCommDecoder;

impl ProtocolDecoder for FlexCommDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        position.set(Position::KEY_STATUS, parser.next_int()?);

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        position.set_time(parser.next_date_time()?);
        position.set_valid(parser.next_str()? == "1");
        position.set_latitude(parse_signed_value(&mut parser, 1e-6)?)?;
        position.set_longitude(parse_signed_value(&mut parser, 1e-6)?)?;
        position.set_altitude(parse_signed_value(&mut parser, 1.0)?);
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES_VISIBLE, parser.next_int()?);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);

        position.set_network(Network::from(CellTower::new(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_hex_int_or(0)?,
            parser.next_hex_int_or(0)? as i64,
        )));

        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_IN), parser.next_int()?);
        }

        for i in 1..=2 {
            position.set(format!("{}{i}", Position::PREFIX_OUT), parser.next_int()?);
        }

        position.set(Position::KEY_FUEL, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_TEMP), parse_signed_value(&mut parser, 1.0)?);
        position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
        position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 10.0);

        ctx.write("{01}");

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("flexcomm", |pipeline, class, _args| match class {
    "FlexCommProtocolDecoder" => {
        pipeline.decoder(FlexCommDecoder);
    }
    other => panic!("{other}"),
});
