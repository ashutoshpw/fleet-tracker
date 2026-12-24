// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pt60").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["@R#@", "@E#@"]))
            .string_encoder()
            .string_decoder()
            .decoder(Pt60Decoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC));

const MSG_G_TRACK: i32 = 6;
const MSG_G_STEP_COUNT: i32 = 13;
const MSG_G_HEART_RATE: i32 = 14;

const MSG_B_POSITION: i32 = 1;

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("@(.)#@[,|]") // header
        .number("V?dd[,|]") // protocol version
        .number("(d+)[,|]") // type
        .number("(d+)[,|]") // imei
        .number("d+[,|]") // imsi
        .group_begin()
        .expression("[^,|]+[,|]")
        .optional() // firmware version
        .number("[01][,|]") // state
        .number("d+[,|]") // battery
        .group_end_with("?")
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd)[,|]") // time (hhmmss)
        .expression("(.*)") // data
        .expression("[,|]")
        .compile()
});

struct Pt60Decoder;

fn send_response(ctx: &mut Context, format: &str, kind: i32, imei: &str) {
    if ctx.has_channel() {
        let time = DATE_FORMAT.format(Date::now());
        ctx.write(if format == "G" {
            format!("@G#@,V01,38,{time},@R#@")
        } else {
            format!("@B#@|01|{:03}|{imei}|0|{time}|@E#@", kind.wrapping_add(1))
        });
    }
}

fn decode_g(ctx: &mut Context, position: &mut Position, kind: i32, data: &str) -> Result<()> {
    let values = java::split(data, ",");

    if kind == MSG_G_TRACK {
        position.set_valid(true);
        position.set_fix_time(position.device_time);

        let coordinates = java::split(java::at(&values, 0)?, ";");
        position.set_latitude(java::parse_double(java::at(&coordinates, 0)?)?)?;
        position.set_longitude(java::parse_double(java::at(&coordinates, 1)?)?)?;
    } else {
        ctx.last_location(position, position.device_time);

        if kind == MSG_G_STEP_COUNT {
            position.set(Position::KEY_STEPS, java::parse_int(java::at(&values, 0)?)?);
        } else {
            position.set(Position::KEY_HEART_RATE, java::parse_int(java::at(&values, 0)?)?);
            position.set(Position::KEY_BATTERY, java::parse_int(java::at(&values, 1)?)?);
        }
    }
    Ok(())
}

fn decode_b(ctx: &mut Context, position: &mut Position, data: &str) -> Result<()> {
    let values = java::split(data, "|");
    let (last, cells) = values.split_last().context("no values")?;

    if java::parse_int(last)? == 2 {
        ctx.last_location(position, position.device_time);

        let mut network = Network::new();
        for cell in cells {
            let cell_values = java::split(cell, ",");
            let mut tower = CellTower {
                cell_id: Some(java::parse_long(java::at(&cell_values, 0)?)?),
                location_area_code: Some(java::parse_int(java::at(&cell_values, 1)?)?),
                mobile_network_code: Some(java::parse_int(java::at(&cell_values, 2)?)?),
                mobile_country_code: Some(java::parse_int(java::at(&cell_values, 3)?)?),
                ..CellTower::default()
            };
            tower.set_signal_strength(java::parse_int(java::at(&cell_values, 4)?)?);
            network.add_cell_tower(tower);
        }
        position.set_network(network);
    } else {
        position.set_valid(true);
        position.set_fix_time(position.device_time);

        position.set_latitude(java::parse_double(java::at(&values, 0)?)?)?;
        position.set_longitude(java::parse_double(java::at(&values, 1)?)?)?;
    }
    Ok(())
}

impl ProtocolDecoder for Pt60Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let format = parser.next_str()?;
        let kind = parser.next_int_or(0)?;
        let imei = parser.next_str()?;

        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

        send_response(ctx, format, kind, imei);

        let supported = if format == "G" {
            matches!(kind, MSG_G_TRACK | MSG_G_STEP_COUNT | MSG_G_HEART_RATE)
        } else {
            kind == MSG_B_POSITION
        };
        if !supported {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);
        position.set_device_time(parser.next_date_time()?);
        let data = parser.next_str()?;
        if format == "G" {
            decode_g(ctx, &mut position, kind, data)?;
        } else {
            decode_b(ctx, &mut position, data)?;
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("pt60", |pipeline, class, _args| match class {
    "Pt60ProtocolDecoder" => {
        pipeline.decoder(Pt60Decoder);
    }
    other => panic!("{other}"),
});
