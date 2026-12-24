// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::context::Channel;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gpsgate").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["\0", "\n", "\r\n"]))
            .string_encoder()
            .string_decoder()
            .decoder(GpsGateDecoder { session_name: |channel| format!("{:08x}", channel.id as u32) });
    })
}

static PATTERN_GPRMC: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .compile()
});

static PATTERN_FRCMD: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$FRCMD,")
        .number("(d+),") // imei
        .expression("[^,]*,") // command
        .expression("[^,]*,")
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*),") // altitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([01])") // validity
        .any()
        .compile()
});

/// Sends a sentence with its checksum. `content` is the part after `$`.
fn send(ctx: &mut Context, content: &str) {
    ctx.write(format!("${content}{}\r\n", checksum::nmea(content)));
}

struct GpsGateDecoder {
    /// Names a connection in the reply to a login. Any short unique text will do.
    session_name: fn(&Channel) -> String,
}

impl GpsGateDecoder {
    fn login(&self, ctx: &mut Context, parameters: &str) -> Result<()> {
        let imei = parameters.split_once(',').and_then(|(_, rest)| rest.split_once(',')).map(|(imei, _)| imei);
        let Some(imei) = imei else {
            send(ctx, "FRERR,AuthError,Parse error");
            return Ok(());
        };
        if ctx.device_session(&[imei])?.is_none() {
            send(ctx, "FRERR,AuthError,Unknown device");
        } else if let Some(name) = ctx.channel().map(self.session_name) {
            send(ctx, &format!("FRSES,{name}"));
        }
        Ok(())
    }
}

impl ProtocolDecoder for GpsGateDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if let Some(parameters) = sentence.strip_prefix("$FRLIN,") {
            self.login(ctx, parameters)?;
            Ok(None)
        } else if sentence.starts_with("$FRVER,") {
            send(ctx, "FRVER,1,0,GpsGate Server 1.0");
            Ok(None)
        } else if sentence.starts_with("$GPRMC,") {
            decode_gprmc(ctx, &sentence)
        } else if sentence.starts_with("$FRCMD,") {
            decode_frcmd(ctx, &sentence)
        } else {
            Ok(None)
        }
    }
}

fn decode_gprmc(ctx: &mut Context, sentence: &str) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut parser = Parser::new(&PATTERN_GPRMC, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    let time = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    let date = time.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date.get_date());

    Ok(Some(vec![position]))
}

fn decode_frcmd(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_FRCMD, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_altitude(parser.next_double_or(0.0)?);
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_valid(parser.next_str()? == "1");

    Ok(Some(vec![position]))
}

fleet_core::protocol_test!("gpsgate", |pipeline, class, _args| match class {
    "GpsGateProtocolDecoder" => {
        // The recording ran on Netty's test channel, which has this name.
        pipeline.decoder(GpsGateDecoder { session_name: |_| "embedded".to_owned() });
    }
    other => panic!("{other}"),
});
