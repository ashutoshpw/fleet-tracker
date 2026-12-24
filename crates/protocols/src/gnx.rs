// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gnx").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\n\r"]))
            .string_decoder()
            .string_encoder()
            .decoder(GnxDecoder);
    })
}

/// Adds the fields that all messages have in common.
fn location(builder: PatternBuilder) -> PatternBuilder {
    builder
        .number("(d+),") // imei
        .number("d+,") // length
        .expression("([01]),") // history
        .number("(dd)(dd)(dd),") // device time (hhmmss)
        .number("(dd)(dd)(dd),") // device date (ddmmyy)
        .number("(dd)(dd)(dd),") // fix time (hhmmss)
        .number("(dd)(dd)(dd),") // fix date (ddmmyy)
        .number("(d),") // valid
        .number("(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd.d+),") // longitude
        .expression("([EW]),")
}

static PATTERN_MIF: LazyLock<Pattern> = LazyLock::new(|| {
    location(PatternBuilder::new().text("$GNX_MIF,"))
        .expression("[01],") // valid card
        .expression("([^,]+),") // rfid
        .any()
        .compile()
});

static PATTERN_OTHER: LazyLock<Pattern> =
    LazyLock::new(|| location(PatternBuilder::new().text("$GNX_").expression("...,")).any().compile());

struct GnxDecoder;

impl ProtocolDecoder for GnxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let is_mif = java::substring(&sentence, 5, 8)? == "MIF";

        let mut parser = Parser::new(if is_mif { &PATTERN_MIF } else { &PATTERN_OTHER }, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if parser.next_int_or(0)? == 1 {
            position.set(Position::KEY_ARCHIVE, true);
        }

        let zone = TimeZone::get("GMT+5:30");
        position.set_device_time(parser.next_date_time_in(DateTimeFormat::HmsDmy, zone)?);
        position.set_fix_time(parser.next_date_time_in(DateTimeFormat::HmsDmy, zone)?);

        position.set_valid(parser.next_int_or(0)? != 0);

        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;

        if is_mif {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("gnx", |pipeline, class, _args| match class {
    "GnxProtocolDecoder" => {
        pipeline.decoder(GnxDecoder);
    }
    other => panic!("{other}"),
});
