// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("futureway").tcp(|pipeline, _config| {
        pipeline.frame(FutureWayFrameDecoder).string_encoder().string_decoder().decoder(FutureWayDecoder);
    })
}

struct FutureWayFrameDecoder;

impl FrameDecoder for FutureWayFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }
        let length = data::parse_hex(&buf.get_string(buf.reader_index() + 2, 8)?)?;
        let length = ByteBuf::from(length).read_int()?.wrapping_add(17);
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

static PATTERN_GPS: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("GPS:")
        .expression("([AV]),") // validity
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .group_begin()
        .number("(dd)(dd.d+)([NS]),") // latitude
        .number("(ddd)(dd.d+)([EW]),") // longitude
        .or()
        .number("(d+.d+)([NS]),") // latitude
        .number("(d+.d+)([EW]),") // longitude
        .group_end()
        .number("(d+.d+),") // speed
        .number("(d+.d+)") // course
        .compile()
});

struct FutureWayDecoder;

impl ProtocolDecoder for FutureWayDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;

        let mut header = ByteBuf::from(data::parse_hex(java::substring(&message, 0, 16)?)?);
        let sentence = java::substring(&message, 16, java::len(&message) - 4)?;

        header.read_unsigned_byte()?; // header
        header.read_unsigned_int()?; // length
        let kind = header.read_unsigned_byte()?;
        header.read_unsigned_short()?; // index

        match kind {
            0x20 => {
                let imei = java::at(&java::split(sentence, ","), 1)?;
                ctx.device_session(&[java::substring_from(imei, 5)?])?;
                Ok(None)
            }
            0xA0 => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                let mut position = ctx.new_position(&session);
                if decode_report(ctx, &mut position, sentence)? { Ok(Some(vec![position])) } else { Ok(None) }
            }
            _ => Ok(None),
        }
    }
}

/// Returns `false` if the location line has an unknown form.
fn decode_report(ctx: &Context, position: &mut Position, sentence: &str) -> Result<bool> {
    let mut network = Network::new();

    for line in java::split(sentence, "\r\n") {
        if line.starts_with("GPS") {
            let mut parser = Parser::new(&PATTERN_GPS, line);
            if !parser.matches() {
                return Ok(false);
            }

            position.set_valid(parser.next_str()? == "A");
            position.set_time(parser.next_date_time()?);

            if parser.has_next_n(6) {
                position.set_latitude(parser.next_coordinate()?)?;
                position.set_longitude(parser.next_coordinate()?)?;
            }

            if parser.has_next_n(4) {
                position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
                position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
            }

            position.set_speed(parser.next_double_or(0.0)?);
            position.set_course(parser.next_double_or(0.0)?);
        } else if line.starts_with("WIFI") {
            if let Some((_, items)) = line.split_once(',') {
                for item in java::split(items, "&") {
                    let values = java::split(item, "|");
                    let mac = java::at(&values, 1)?.replace('-', ":");
                    network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(&values, 2)?)?));
                }
            }
        } else if line.starts_with("LBS") {
            let values = java::split(java::substring_from(line, 4)?, ",");
            let number = |index| java::parse_int(java::at(&values, index)?);
            let (first, second) = (number(2)?, number(3)?);
            let (lac, cid) = if first > 65535 { (second, first) } else { (first, second) };
            network.add_cell_tower(CellTower::new(number(0)?, number(1)?, lac, cid as i64));
        }
    }

    // Java calls isEmpty() on the towers before anything else, so a report without them fails.
    if network.cell_towers.is_none() {
        bail!("no cell towers");
    }
    position.set_network(network);

    if position.fix_time.is_none() {
        ctx.last_location(position, None);
    }

    Ok(true)
}

fleet_core::protocol_test!("futureway", |pipeline, class, _args| match class {
    "FutureWayFrameDecoder" => {
        pipeline.frame(FutureWayFrameDecoder);
    }
    "FutureWayProtocolDecoder" => {
        pipeline.decoder(FutureWayDecoder);
    }
    other => panic!("{other}"),
});
