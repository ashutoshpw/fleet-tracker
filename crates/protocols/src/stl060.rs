// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("stl060").tcp(|pipeline, _config| {
        pipeline
            .frame(Stl060FrameDecoder::new(MAX_FRAME_LENGTH))
            .string_decoder()
            .string_encoder()
            .decoder(Stl060Decoder);
    })
}

struct Stl060FrameDecoder(CharacterDelimiterFrameDecoder);

impl Stl060FrameDecoder {
    fn new(max_length: i32) -> Self {
        Self(CharacterDelimiterFrameDecoder::new(max_length, &["#"]))
    }
}

impl FrameDecoder for Stl060FrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let Some(mut frame) = self.0.decode(ctx, buf)? else { return Ok(None) };
        let index = frame.index_of(frame.reader_index(), frame.writer_index(), b'$');
        if index != -1 {
            frame.skip_bytes(index)?;
        }
        frame.read_slice(frame.readable_bytes()).map(Some)
    }

    fn max_frame_length(&self) -> i32 {
        self.0.max_frame_length()
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .any()
        .text("$1,")
        .number("(d+),") // imei
        .text("D001,") // type
        .expression("[^,]*,") // vehicle
        .number("(dd)/(dd)/(dd),") // date (dd/mm/yy)
        .number("(dd):(dd):(dd),") // time (hh:mm:ss)
        .number("(dd)(dd).?(d+)([NS]),") // latitude
        .number("(ddd)(dd).?(d+)([EW]),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .group_begin()
        .number("(d+),") // odometer
        .number("(d+),") // Ignition
        .number("(d+),") // di1
        .number("(d+),") // di2
        .number("(d+),") // fuel
        .or()
        .expression("([01]),") // charging
        .expression("([01]),") // ignition
        .expression("0,0,") // reserved
        .number("(d+),") // di
        .expression("([^,]+),") // rfid
        .number("(d+),") // odometer
        .number("(d+),") // temperature
        .number("(d+),") // fuel
        .expression("([01]),") // accelerometer
        .expression("([01]),") // do1
        .expression("([01]),") // do2
        .group_end()
        .expression("([AV])") // validity
        .any()
        .compile()
});

struct Stl060Decoder;

impl ProtocolDecoder for Stl060Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        // Java adds the two inputs (and outputs) and then shifts the sum.

        // Old format
        if parser.has_next_n(5) {
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_INPUT, parser.next_int_or(0)?.wrapping_add(parser.next_int_or(0)?) << 1);
            position.set(Position::KEY_FUEL, parser.next_int_or(0)?);
        }

        // New format
        if parser.has_next_n(10) {
            position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_INPUT, parser.next_int_or(0)?);
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
            position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
            position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_int_or(0)?);
            position.set(Position::KEY_FUEL, parser.next_int_or(0)?);
            position.set(Position::KEY_ACCELERATION, parser.next_int_or(0)? == 1);
            position.set(Position::KEY_OUTPUT, (parser.next_int_or(0)? + parser.next_int_or(0)?) << 1);
        }

        position.set_valid(parser.next_str()? == "A");

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("stl060", |pipeline, class, _args| match class {
    "Stl060ProtocolDecoder" => {
        pipeline.decoder(Stl060Decoder);
    }
    other => panic!("{other}"),
});
