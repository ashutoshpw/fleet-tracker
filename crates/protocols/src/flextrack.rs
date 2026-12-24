// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("flextrack").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\r"]))
            .string_encoder()
            .string_decoder()
            .decoder(FlextrackDecoder);
    })
}

static PATTERN_LOGON: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(-?d+),") // index
        .text("LOGON,")
        .number("(d+),") // node id
        .number("(d+)") // iccid
        .compile()
});

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(-?d+),") // index
        .text("UNITSTAT,")
        .number("(dddd)(dd)(dd),") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("d+,") // node id
        .number("([NS])(d+).(d+.d+),") // latitude
        .number("([EW])(d+).(d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(d+),") // satellites
        .number("(d+),") // battery
        .number("(-?d+),") // gsm
        .number("(x+),") // state
        .number("(ddd)") // mcc
        .number("(dd),") // mnc
        .number("(-?d+),") // altitude
        .number("(d+),") // hdop
        .number("(x+),") // cell
        .number("d+,") // gps fix time
        .number("(x+),") // lac
        .number("(d+)") // odometer
        .compile()
});

fn send_acknowledgement(ctx: &mut Context, index: &str) {
    ctx.write(format!("{index},ACK\r"));
}

struct FlextrackDecoder;

impl ProtocolDecoder for FlextrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.contains("LOGON") {
            let mut parser = Parser::new(&PATTERN_LOGON, &sentence);
            if !parser.matches() {
                return Ok(None);
            }

            send_acknowledgement(ctx, parser.next_str()?);

            let id = parser.next_str()?;
            let iccid = parser.next_str()?;

            ctx.device_session(&[iccid, id])?;

            return Ok(None);
        }

        if !sentence.contains("UNITSTAT") {
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        send_acknowledgement(ctx, parser.next_str()?);

        position.set_time(parser.next_date_time()?);

        position.set_valid(true);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDegMin)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
        position.set(Position::KEY_BATTERY, parser.next_int_or(0)?);
        let rssi = parser.next_int_or(0)?;
        position.set(Position::KEY_STATUS, parser.next_hex_int_or(0)?);

        let mcc = parser.next_int_or(0)?;
        let mnc = parser.next_int_or(0)?;

        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_HDOP, parser.next_int_or(0)? as f64 / 10.0);

        // Traccar passes the cell as the area code and the area code as the cell.
        let lac = parser.next_hex_int_or(0)?;
        let cid = parser.next_hex_int_or(0)?;
        position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));

        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("flextrack", |pipeline, class, _args| match class {
    "FlextrackProtocolDecoder" => {
        pipeline.decoder(FlextrackDecoder);
    }
    other => panic!("{other}"),
});
