// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("s168").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["$"]))
            .string_encoder()
            .string_decoder()
            .decoder(S168Decoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

struct S168Decoder;

impl ProtocolDecoder for S168Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let values = java::split(&sentence, "#");

        let Some(session) = ctx.device_session(&[java::at(&values, 1)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let mut network = Network::new();

        for fragment in java::split(java::at(&values, 4)?, ";") {
            if fragment.is_empty() {
                continue;
            }

            let (kind, content) = fragment.split_once(':').context("fragment without a type")?;
            let mut values = java::split(content, ",").into_iter();
            let mut next = || values.next().context("missing value");

            match kind {
                "GDATA" => {
                    position.set_valid(next()? == "A");
                    position.set(Position::KEY_SATELLITES, java::parse_int(next()?)?);
                    position.set_time(DATE_FORMAT.parse(next()?)?);
                    position.set_latitude(java::parse_double(next()?)?)?;
                    position.set_longitude(java::parse_double(next()?)?)?;
                    position.set_speed(units::knots_from_kph(java::parse_double(next()?)?));
                    position.set_course(java::parse_int(next()?)? as f64);
                    position.set_altitude(java::parse_int(next()?)? as f64);
                }
                "CELL" => {
                    let count = java::parse_int(next()?)?;
                    let mcc = java::parse_int_radix(next()?, 16)?;
                    let mnc = java::parse_int_radix(next()?, 16)?;
                    for _ in 0..count {
                        let lac = java::parse_int_radix(next()?, 16)?;
                        let cid = java::parse_int_radix(next()?, 16)? as i64;
                        let rssi = java::parse_int_radix(next()?, 16)?;
                        network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid, rssi));
                    }
                }
                "WIFI" => {
                    for _ in 0..java::parse_int(next()?)? {
                        let mac = next()?.replace('-', ":");
                        network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(next()?)?));
                    }
                }
                "STATUS" => {
                    position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(next()?)?);
                    position.set(Position::KEY_RSSI, java::parse_int(next()?)?);
                }
                _ => {}
            }
        }

        if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
            position.set_network(network);
        }
        if !position.has_attribute(Position::KEY_SATELLITES) {
            ctx.last_location(&mut position, None);
        }

        let filled = position.network.is_some() || !position.attributes.is_empty();
        Ok(filled.then(|| vec![position]))
    }
}

fleet_core::protocol_test!("s168", |pipeline, class, _args| match class {
    "S168ProtocolDecoder" => {
        pipeline.decoder(S168Decoder);
    }
    other => panic!("{other}"),
});
