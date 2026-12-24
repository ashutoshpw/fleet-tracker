// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("supermate").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_decoder()
            .string_encoder()
            .decoder(SupermateDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("d+:") // header
        .number("(d+):") // imei
        .number("d+:")
        .text("*,")
        .number("(d+),") // command id
        .expression("([^,]{2}),") // command
        .expression("([AV]),") // validity
        .number("(xx)(xx)(xx),") // date (yymmdd)
        .number("(xx)(xx)(xx),") // time (hhmmss)
        .number("(x)(x{7}),") // latitude
        .number("(x)(x{7}),") // longitude
        .number("(x{4}),") // speed
        .number("(x{4}),") // course
        .number("(x{12}),") // status
        .number("(x+),") // signal
        .number("(d+),") // power
        .number("(x{4}),") // oil
        .number("(x+)?") // odometer
        .any()
        .compile()
});

static CLOCK_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy,MM,dd,HH,mm,ss").with_zone(TimeZone::UTC));

struct SupermateDecoder;

/// The server's time with each field in hex. The year has all its digits, as in Traccar.
fn encode_time(date: Date) -> Result<String> {
    let text = CLOCK_FORMAT.format(date);
    let fields = text.split(',').map(java::parse_int).collect::<Result<Vec<_>>>()?;
    let mut out = String::new();
    for (index, field) in fields.iter().enumerate() {
        if index == 3 {
            out.push(',');
        }
        out.push_str(&format!("{field:02x}"));
    }
    Ok(out)
}

fn read_coordinate(parser: &mut Parser) -> Result<f64> {
    let negative = parser.next_hex_int_or(0)? == 8;
    let value = parser.next_hex_int_or(0)? as f64 / 600000.0;
    Ok(if negative { -value } else { value })
}

impl ProtocolDecoder for SupermateDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let imei = parser.next_str()?;
        let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set("commandId", parser.next());
        position.set(Position::KEY_COMMAND, parser.next());

        position.set_valid(parser.next_str()? == "A");

        let date_builder = DateBuilder::new()
            .set_date(parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?)
            .set_time(parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?, parser.next_hex_int_or(0)?);
        position.set_time(date_builder.get_date());

        position.set_latitude(read_coordinate(&mut parser)?)?;
        position.set_longitude(read_coordinate(&mut parser)?)?;

        position.set_speed(parser.next_hex_int_or(0)? as f64 / 100.0);
        position.set_course(parser.next_hex_int_or(0)? as f64 / 100.0);

        position.set(Position::KEY_STATUS, parser.next());
        position.set("signal", parser.next());
        position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
        position.set("oil", parser.next_hex_int_or(0)?);
        position.set(Position::KEY_ODOMETER, parser.next_hex_int_or(0)?);

        let time = encode_time(Date::now())?;
        ctx.write(ByteBuf::from(format!("#1:{imei}:1:*,00000000,UP,{time}#").as_str()));

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("supermate", |pipeline, class, _args| match class {
    "SupermateProtocolDecoder" => {
        pipeline.decoder(SupermateDecoder);
    }
    other => panic!("{other}"),
});
