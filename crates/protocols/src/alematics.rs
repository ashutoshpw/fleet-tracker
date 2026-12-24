// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("alematics").tcp(|pipeline, _config| {
        pipeline
            .frame(AlematicsFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(AlematicsDecoder);
    })
}

const MESSAGE_MINIMUM_LENGTH: i32 = 2;

/// Splits lines, and answers heartbeats such as `FA F8 00 07 00 03 15 AD 4E 78 3A D2` with the same bytes.
struct AlematicsFrameDecoder {
    lines: LineBasedFrameDecoder,
}

impl AlematicsFrameDecoder {
    fn new(max_length: i32) -> Self {
        Self { lines: LineBasedFrameDecoder::new(max_length) }
    }
}

impl FrameDecoder for AlematicsFrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MESSAGE_MINIMUM_LENGTH {
            return Ok(None);
        }

        if buf.get_unsigned_short(buf.reader_index())? == 0xFAF8 {
            let heartbeat = buf.read_slice(12)?;
            ctx.write(heartbeat);
            return Ok(None);
        }

        self.lines.decode(ctx, buf)
    }

    fn max_frame_length(&self) -> i32 {
        self.lines.max_frame_length()
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$T,")
        .number("(d+),") // type
        .number("(d+),") // index
        .number("(d+),") // id
        .number("(dddd)(dd)(dd)") // gps date
        .number("(dd)(dd)(dd),") // gps time
        .number("(dddd)(dd)(dd)") // device date
        .number("(dd)(dd)(dd),") // device time
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+.d),") // hdop
        .number("(d+),") // satellites
        .number("(d+),") // input
        .number("(d+),") // output
        .number("(d+.d+),") // adc
        .number("(d+.d+),") // power
        .number("(d+),") // odometer
        .group_begin()
        .text("0,$S,")
        .expression("(.*)") // text message
        .or()
        .number("(d+),") // extra mask
        .expression("(.*)") // extra data
        .or()
        .any()
        .group_end()
        .compile()
});

struct AlematicsDecoder;

fn decode_extras(position: &mut Position, parser: &mut Parser) -> Result<()> {
    let mask = parser.next_int()?.context("missing mask")?;
    let values = java::split(parser.next_str()?, ",");

    // One value for each bit that is set. Without a key, the value is skipped.
    let keys = [
        None, // pulse counter 3
        Some(Position::KEY_POWER),
        Some(Position::KEY_BATTERY),
        Some(Position::KEY_OBD_SPEED),
        Some(Position::KEY_RPM),
        Some(Position::KEY_RSSI),
    ];
    let present = keys.iter().zip(0..).filter(|&(_, bit)| bits::check(mask, bit));
    for (index, (key, _)) in (0..).zip(present) {
        if let Some(key) = *key {
            position.set(key, java::parse_int(java::at(&values, index)?)?);
        }
    }
    Ok(())
}

impl ProtocolDecoder for AlematicsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        position.set(Position::KEY_TYPE, parser.next_int()?);
        position.set(Position::KEY_INDEX, parser.next_int()?);

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        position.set_fix_time(parser.next_date_time()?);
        position.set_device_time(parser.next_date_time()?);

        position.set_valid(true);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_altitude(parser.next_int_or(0)? as f64);

        position.set(Position::KEY_HDOP, parser.next_double()?);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set(Position::KEY_INPUT, parser.next_int()?);
        position.set(Position::KEY_OUTPUT, parser.next_int()?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
        position.set(Position::KEY_POWER, parser.next_double()?);
        position.set(Position::KEY_ODOMETER, parser.next_int()?);

        if parser.has_next() {
            position.set("text", parser.next());
        } else if parser.has_next() {
            decode_extras(&mut position, &mut parser)?;
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("alematics", |pipeline, class, _args| match class {
    "AlematicsProtocolDecoder" => {
        pipeline.decoder(AlematicsDecoder);
    }
    other => panic!("{other}"),
});
