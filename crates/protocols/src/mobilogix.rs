// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2021 Anton Tananaev (anton@traccar.org),
// 2025 Joaquim Cardeira (joaquim@cardeira.org), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("mobilogix")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["]"]))
                .string_encoder()
                .string_decoder()
                .encoder(MobilogixEncoder { time: None })
                .decoder(MobilogixDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("[")
        .number("(dddd)-(dd)-(dd) ") // date (yyyymmdd)
        .number("(dd):(dd):(dd),") // time (hhmmss)
        .number("Td+,") // type
        .number("(d),") // archive
        .expression("[^,]+,") // protocol version
        .expression("([^,]+),") // serial number
        .number("(xx),") // status
        .number("(d+.d+)") // battery
        .group_begin()
        .text(",")
        .number("(d)") // satellites
        .number("(d)") // rssi
        .number("(d),") // valid
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+.?d*),") // speed
        .number("(d+.?d*)") // course
        .group_end_with("?")
        .any()
        .compile()
});

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct MobilogixDecoder;

fn decode_alarm(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "T8" => Position::ALARM_LOW_BATTERY,
        "T9" => Position::ALARM_VIBRATION,
        "T10" => Position::ALARM_POWER_CUT,
        "T11" => Position::ALARM_LOW_POWER,
        "T12" => Position::ALARM_GEOFENCE_EXIT,
        "T13" => Position::ALARM_OVERSPEED,
        "T15" => Position::ALARM_TOW,
        _ => return None,
    })
}

impl ProtocolDecoder for MobilogixDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let sentence = text.trim_matches(|c: char| c <= ' ');
        let (kind, _) = java::substring_from(sentence, 21)?.split_once(',').context("message has no type")?;

        if ctx.has_channel() && kind != "T6" {
            let time = java::substring(sentence, 1, 20)?;
            let response = if kind == "T1" {
                format!("[{time},S1,1]")
            } else {
                format!("[{time},S{}]", java::substring_from(kind, 1)?)
            };
            ctx.write(response);
        }

        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());

        position.set_device_time(parser.next_date_time()?);
        if parser.next_int()? == Some(0) {
            position.set(Position::KEY_ARCHIVE, true);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        position.set_device_id(session.device_id);

        position.set(Position::KEY_TYPE, kind);
        position.add_alarm(decode_alarm(kind));

        let status = parser.next_hex_int_or(0)?;
        position.set(Position::KEY_BLOCKED, !bits::check(status, 0));
        if bits::check(status, 1) {
            position.set(Position::KEY_CHARGE, true);
        }
        position.set(Position::KEY_IGNITION, bits::check(status, 2));
        position.set(Position::KEY_MOTION, bits::check(status, 3));
        position.set(Position::KEY_STATUS, status);

        position.set(Position::KEY_BATTERY, parser.next_double()?);

        let time = position.device_time;
        if parser.has_next_n(7) {
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
            position.set(Position::KEY_RSSI, 6 * parser.next_int_or(0)? - 111);

            position.set_valid(parser.next_int_or(0)? > 0);
            position.set_fix_time(time);

            position.set_latitude(parser.next_double_or(0.0)?)?;
            position.set_longitude(parser.next_double_or(0.0)?)?;
            position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
            position.set_course(parser.next_double_or(0.0)?);
        } else {
            ctx.last_location(&mut position, time);
        }

        Ok(Some(vec![position]))
    }
}

struct MobilogixEncoder {
    /// Fixed time for tests.
    time: Option<Date>,
}

impl ProtocolEncoder for MobilogixEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let param = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).unwrap_or_else(|| "null".to_owned()),
            Command::TYPE_ENGINE_RESUME => "S6,RELAY=0".to_owned(),
            Command::TYPE_ENGINE_STOP => "S6,RELAY=1".to_owned(),
            Command::TYPE_POSITION_SINGLE => "S4,1,1".to_owned(),
            Command::TYPE_REBOOT_DEVICE => "S7".to_owned(),
            _ => return Ok(None),
        };
        let time = DATE_FORMAT.format(self.time.unwrap_or_else(Date::now));
        Ok(Some(format!("[{time},{param}]").into()))
    }
}

fleet_core::protocol_test!("mobilogix", |pipeline, class, _args| match class {
    "MobilogixProtocolDecoder" => {
        pipeline.decoder(MobilogixDecoder);
    }
    // Traccar's test passes this time to the constructor.
    "MobilogixProtocolEncoder" => {
        pipeline.encoder(MobilogixEncoder { time: Date::parse_iso("2025-02-22T01:02:03Z").ok() });
    }
    other => panic!("{other}"),
});
