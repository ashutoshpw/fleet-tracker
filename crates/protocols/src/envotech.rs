// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("envotech").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .string_decoder()
            .decoder(EnvotechDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .number("dd") // mode
        .expression("...,") // hardware
        .number("(x+),") // event
        .number("x+,") // group
        .number("(x+),") // device id
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("xx") // connection status
        .number("(dd)") // rssi
        .number("d{5},") // mcc
        .number("(ddd)") // power
        .number("(ddd),") // battery
        .number("(xx)") // inputs
        .number("(xx),") // outputs
        .number("(xxx)?") // fuel
        .number("(xxx)?,") // weight
        .number("(x{8}),") // status
        .expression("[^']*'")
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(d)") // fix
        .number("(d+)(d{5})([NS])") // latitude
        .number("(d+)(d{5})([EW])") // longitude
        .number("(ddd)") // speed
        .number("(ddd)") // course
        .any()
        .compile()
});

struct EnvotechDecoder;

impl ProtocolDecoder for EnvotechDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        let event = parser.next_hex_int()?.context("missing event")?;
        match event {
            0x60 => position.add_alarm(Position::ALARM_LOCK),
            0x61 => position.add_alarm(Position::ALARM_UNLOCK),
            _ => {}
        }
        position.set(Position::KEY_EVENT, event);

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        position.set_device_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set(Position::KEY_POWER, parser.next_int()?.context("missing power")? as f64 / 100.0);
        position.set(Position::KEY_BATTERY, parser.next_int()?.context("missing battery")? as f64 / 100.0);
        position.set(Position::KEY_INPUT, parser.next_hex_int()?);
        position.set(Position::PREFIX_OUT, parser.next_hex_int()?);
        position.set(Position::KEY_FUEL, parser.next_hex_int()?);
        position.set("weight", parser.next_hex_int()?);
        position.set(Position::KEY_STATUS, parser.next_hex_long()?);

        position.set_fix_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
        position.set_valid(parser.next_int()?.context("missing fix")? > 0);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegDegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegDegHem)?)?;
        position.set_speed(parser.next_int()?.context("missing speed")? as f64);
        position.set_course(parser.next_int()?.context("missing course")? as f64);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("envotech", |pipeline, class, _args| match class {
    "EnvotechProtocolDecoder" => {
        pipeline.decoder(EnvotechDecoder);
    }
    other => panic!("{other}"),
});
