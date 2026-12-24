// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("idpl").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(IdplDecoder);
    })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*ID") // start of frame
        .number("(d+),") // command code
        .number("(d+),") // imei
        .number("(dd)(dd)(dd),") // current date (ddmmyy)
        .number("(dd)(dd)(dd),") // current time (hhmmss)
        .expression("([A|V]),") // gps fix
        .number("(dd)(dd).?(d+),([NS]),") // latitude
        .number("(ddd)(dd).?(d+),([EW]),") // longitude
        .number("(d{1,3}.dd),") // speed
        .number("(d{1,3}.dd),") // course
        .number("(d{1,2}),") // sats
        .number("(d{1,3}),") // gsm signal strength
        .expression("([A|N|S]),") // vehicle status
        .expression("([0|1]),") // main power status
        .number("(d.dd),") // internal battery voltage
        .expression("([0|1]),") // sos alert
        .expression("([0|1]),") // body tamper
        .expression("([0|1])([0|1]),") // ac status + ign status
        .expression("([0|1|2]),") // output1 status
        .number("(d{1,3}),") // adc1
        .number("(d{1,3}),") // adc2
        .expression("([0-9A-Z]{3}),") // software version
        .expression("([L|R]),") // message type
        .number("(x{4})#") // crc
        .compile()
});

struct IdplDecoder;

impl ProtocolDecoder for IdplDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let kind = parser.next_int_or(0)?;

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set(Position::KEY_TYPE, kind);

        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMinHem)?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
        position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
        position.set("vehicleStatus", parser.next());
        position.set(Position::KEY_POWER, parser.next_int_or(0)?);
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)?);
        if parser.next_int_or(0)? == 1 {
            position.add_alarm(Position::ALARM_SOS);
        }
        parser.next_int_or(0)?; // body tamper
        position.set("acStatus", parser.next_int_or(0)?);
        position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);
        position.set(Position::KEY_OUTPUT, parser.next_int_or(0)?);
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next_int_or(0)?);
        position.set(Position::KEY_VERSION_FW, parser.next());
        position.set(Position::KEY_ARCHIVE, parser.next_str()? == "R");

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("idpl", |pipeline, class, _args| match class {
    "IdplProtocolDecoder" => {
        pipeline.decoder(IdplDecoder);
    }
    other => panic!("{other}"),
});
