// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2023 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("vlt").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(VltDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)") // alert id
        .expression("([HL])") // history
        .number("([01])") // validity
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(d{3}.d{6})([NS])") // latitude
        .number("(d{3}.d{6})([EW])") // longitude
        .number("(d{3})") // mcc
        .expression("(x*[0-9]+)") // mnc
        .number("(x{4})") // lac
        .number("(d{9})") // cid
        .number("(d{3}.d{2})") // speed
        .number("(d{3}.d{2})") // course
        .number("(d{2})") // satellites
        .number("(d{2})") // hdop
        .number("(d{2})") // rssi
        .number("([01])") // ignition
        .number("([01])") // charging
        .expression("([HMS])") // vehicle mode
        .compile()
});

const TYPE_LENGTH: i32 = 3;
const IMEI_LENGTH: i32 = 15;
const COUNT_LENGTH: i32 = 3;
const POSITION_LENGTH: i32 = 78;

struct VltDecoder;

impl ProtocolDecoder for VltDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let params = http::parse_query(&request.body.to_ascii());
        let sentence = http::first(&params, "vltdata").context("missing vltdata")?;

        let kind = java::substring(sentence, 0, TYPE_LENGTH)?;
        let mut index = TYPE_LENGTH + IMEI_LENGTH;
        let imei = java::substring(sentence, TYPE_LENGTH, index)?;

        let Some(session) = ctx.device_session(&[imei])? else {
            ctx.send_response(400);
            return Ok(None);
        };

        ctx.send_response(200);

        match kind {
            "NRM" => {
                let position = decode_position(ctx, &session, java::substring_from(sentence, index)?)?;
                Ok(position.map(|position| vec![position]))
            }
            "BTH" => {
                let count = java::parse_int(java::substring(sentence, index, index + COUNT_LENGTH)?)?;
                index += COUNT_LENGTH;
                let mut positions = Vec::new();
                for _ in 0..count {
                    let part = java::substring(sentence, index, index + POSITION_LENGTH)?;
                    positions.push(decode_position(ctx, &session, part)?);
                    index += POSITION_LENGTH;
                }
                // Traccar fails at the first unreadable report, after it has passed on the ones before.
                Ok(Some(positions.into_iter().map_while(|position| position).collect()))
            }
            _ => Ok(None),
        }
    }
}

fn decode_position(ctx: &Context, session: &DeviceSession, sentence: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set(Position::KEY_EVENT, parser.next_int()?);
    if parser.next() == Some("H") {
        position.set(Position::KEY_ARCHIVE, true);
    }

    position.set_valid(parser.next_int_or(0)? > 0);
    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;

    let mcc = parser.next_int_or(0)?;
    let mnc = java::parse_int(parser.next_str()?.trim_start_matches('x'))?;
    let lac = parser.next_hex_int_or(0)?;
    let cid = parser.next_int_or(0)?;

    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_HDOP, parser.next_int()?);

    position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, parser.next_int_or(0)?)));

    position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);
    position.set(Position::KEY_CHARGE, parser.next_int_or(0)? > 0);
    position.set(Position::KEY_MOTION, parser.next() == Some("M"));

    Ok(Some(position))
}

fleet_core::protocol_test!("vlt", |pipeline, class, _args| match class {
    "VltProtocolDecoder" => {
        pipeline.decoder(VltDecoder);
    }
    other => panic!("{other}"),
});
