// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("techtlt").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(TechTltDecoder);
    })
}

static PATTERN_STATUS: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+),") // id
        .text("INFOGPRS,")
        .number("V Bat=(d+.d),") // battery
        .number("TEMP=(d+),") // temperature
        .expression("[^,]*,")
        .number("(d+)") // rssi
        .compile()
});

static PATTERN_POSITION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(d+)") // id
        .text("*POS=Y,")
        .number("(dd):(dd):(dd),") // time
        .number("(dd)/(dd)/(dd),") // date
        .number("(dd)(dd.d+)") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+)") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(d+.d+),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // lac
        .number("(d+)") // cid
        .compile()
});

struct TechTltDecoder;

impl ProtocolDecoder for TechTltDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;
        let sentence = message.trim_matches(|c: char| c <= ' ');
        if sentence.contains("INFO") {
            decode_status(ctx, sentence)
        } else if sentence.contains("POS") {
            decode_location(ctx, sentence)
        } else {
            Ok(None)
        }
    }
}

fn decode_status(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_STATUS, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_DEVICE_TEMP, parser.next_int()?);
    position.set(Position::KEY_RSSI, parser.next_int()?);

    Ok(Some(vec![position]))
}

fn decode_location(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_POSITION, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let next_double = |parser: &mut Parser| parser.next_double()?.context("missing number");

    position.set_valid(true);
    position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(units::knots_from_kph(next_double(&mut parser)?));
    position.set_course(next_double(&mut parser)?);
    position.set_altitude(next_double(&mut parser)?);

    position.set(Position::KEY_SATELLITES, parser.next_int()?);

    let config = ctx.config();
    let (mcc, mnc) = (config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC));
    let lac = parser.next_int()?.context("missing area code")?;
    let cid = parser.next_int()?.context("missing cell")?;
    position.set_network(Network::from(CellTower::new(mcc, mnc, lac, cid as i64)));

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("techtlt", |pipeline, class, _args| match class {
    "TechTltProtocolDecoder" => {
        pipeline.decoder(TechTltDecoder);
    }
    other => panic!("{other}"),
});
