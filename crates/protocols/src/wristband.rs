// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("wristband").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 3, 2, 3, 0))
            .decoder(WristbandDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyyyMMddHHmm").with_zone(TimeZone::UTC));
static RESPONSE_DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd-HH-mm-ss").with_zone(TimeZone::UTC));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("..") // header
        .number("(d+)|") // imei
        .number("([vV]d+.d+)|") // version
        .number("d+|") // model
        .text("{")
        .number("F(d+)") // function
        .group_begin()
        .text("#")
        .expression("(.*)") // data
        .group_end_with("?")
        .text("}")
        .text("\r\n")
        .compile()
});

struct WristbandDecoder;

impl ProtocolDecoder for WristbandDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        buf.skip_bytes(3)?; // header
        buf.read_unsigned_short()?; // length

        let sentence = buf.read_string(buf.readable_bytes() - 3)?;

        decode_message(ctx, &sentence)
    }
}

fn encode_response(imei: &str, version: &str, kind: i32, data: &str) -> ByteBuf {
    let sentence = format!("YX{imei}|{version}|0|{{F{kind:02}#{data}}}\r\n");
    let mut response = ByteBuf::new();
    response
        .write_bytes(&[0x00, 0x01, 0x02])
        .write_short(java::len(&sentence))
        .write_string(&sentence)
        .write_bytes(&[0xFF, 0xFE, 0xFC]);
    response
}

fn decode_position(position: &mut Position, sentence: &str) -> Result<()> {
    let values = java::split(sentence, ",");
    position.set_valid(true);
    position.set_longitude(java::parse_double(java::at(&values, 0)?)?)?;
    position.set_latitude(java::parse_double(java::at(&values, 1)?)?)?;
    position.set_time(DATE_FORMAT.parse(java::at(&values, 2)?)?);
    position.set_speed(units::knots_from_kph(java::parse_double(java::at(&values, 3)?)?));
    Ok(())
}

fn decode_network(sentence: &str, wifi: bool) -> Result<Network> {
    let mut network = Network::new();
    let fragments = java::split(sentence, "|");

    if wifi {
        for item in java::split(java::at(&fragments, 0)?, "_") {
            let values = java::split(item, ",");
            let signal = java::parse_int(java::at(&values, 1)?)?;
            network.add_wifi_access_point(WifiAccessPoint::new(java::at(&values, 0)?, signal));
        }
    }

    for item in java::split(java::at(&fragments, if wifi { 1 } else { 0 })?, ":") {
        let values = java::split(item, ",");
        let number = |index| java::parse_int(java::at(&values, index)?);
        let (lac, mnc, mcc) = (number(0)?, number(1)?, number(2)?);
        network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, number(3)? as i64, number(4)?));
    }
    Ok(network)
}

fn decode_message(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let imei = parser.next_str()?;
    let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

    let version = parser.next_str()?;
    let kind = parser.next_int_or(0)?;

    let mut positions = Vec::new();
    let data = parser.next();
    // Java prints an absent server or absent data as "null".
    let server = |ctx: &Context| ctx.server(',').unwrap_or_else(|| "null".to_owned());

    match kind {
        90 => {
            let server = server(ctx);
            ctx.write(encode_response(imei, version, kind, &server));
        }
        91 => {
            let time = RESPONSE_DATE_FORMAT.format(Date::now());
            let server = server(ctx);
            ctx.write(encode_response(imei, version, kind, &format!("{time}|{server}")));
        }
        1 => {
            let values = java::split(data.context("missing data")?, ",");
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, None);
            position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(java::at(&values, 0)?)?);
            positions.push(position);
            ctx.write(encode_response(imei, version, kind, java::at(&values, 1)?));
        }
        2 => {
            for fragment in java::split(data.context("missing data")?, "|") {
                let mut position = ctx.new_position(&session);
                decode_position(&mut position, fragment)?;
                positions.push(position);
            }
        }
        3 | 4 => {
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, None);
            position.set_network(decode_network(data.context("missing data")?, kind == 3)?);
            positions.push(position);
        }
        64 => ctx.write(encode_response(imei, version, kind, data.unwrap_or("null"))),
        _ => {}
    }

    Ok((!positions.is_empty()).then_some(positions))
}

fleet_core::protocol_test!("wristband", |pipeline, class, _args| match class {
    "WristbandProtocolDecoder" => {
        pipeline.decoder(WristbandDecoder);
    }
    other => panic!("{other}"),
});
