// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("eseal")
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_ALARM_ARM, Command::TYPE_ALARM_DISARM])
        .tcp(|pipeline, config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_encoder()
                .string_decoder()
                .encoder(EsealEncoder)
                .decoder(EsealDecoder { config: config.get_string(&keys::PROTOCOL_CONFIG.with_prefix("eseal")) });
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("##S,")
        .expression("[^,]+,") // device type
        .number("(d+),") // device id
        .number("d+,") // customer id
        .expression("[^,]+,") // firmware version
        .expression("([^,]+),") // type
        .number("(d+),") // index
        .number("(dddd)-(dd)-(dd),") // date
        .number("(dd):(dd):(dd),") // time
        .number("d+,") // interval
        .expression("([AV]),") // validity
        .number("(d+.d+)([NS]) ") // latitude
        .number("(d+.d+)([EW]),") // longitude
        .number("(d+),") // course
        .number("(d+),") // speed
        .expression("([^,]+),") // door
        .number("(d+.d+),") // acceleration
        .expression("([^,]+),") // nfc
        .number("(d+.d+),") // battery
        .number("(-?d+),") // rssi
        .text("E##")
        .compile()
});

#[derive(Default)]
struct EsealDecoder {
    config: Option<String>,
}

fn send_response(ctx: &mut Context, prefix: &str, kind: &str, payload: &str) {
    ctx.write(format!("{prefix}{kind} ACK,{payload},E##\r\n"));
}

fn decode_alarm(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Event-Door" => Position::ALARM_DOOR,
        "Event-Shock" => Position::ALARM_VIBRATION,
        "Event-Drop" => Position::ALARM_FALL_DOWN,
        "Event-Lock" => Position::ALARM_LOCK,
        "Event-RC-Unlock" => Position::ALARM_UNLOCK,
        _ => return None,
    })
}

impl ProtocolDecoder for EsealDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let kind = parser.next_str()?;
        let prefix = sentence.split(kind).next().unwrap_or_default();
        let index = parser.next_int_or(0)?;

        position.set(Position::KEY_INDEX, index);
        position.add_alarm(decode_alarm(kind));

        match kind {
            "Startup" => {
                // Java prints a missing setting as "null".
                let config = self.config.as_deref().unwrap_or("null");
                send_response(ctx, prefix, kind, &format!("{index},{config}"));
            }
            "Normal" | "Button-Normal" | "Termination" | "Event-Door" | "Event-Shock" | "Event-Drop" | "Event-Lock"
            | "Event-RC-Unlock" => send_response(ctx, prefix, kind, &index.to_string()),
            _ => {}
        }

        position.set_time(parser.next_date_time()?);
        position.set_valid(parser.next() == Some("A"));
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_course(parser.next_int_or(0)? as f64);
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));

        match parser.next() {
            Some("Open") => position.set(Position::KEY_DOOR, true),
            Some("Close") => position.set(Position::KEY_DOOR, false),
            _ => {}
        }

        position.set(Position::KEY_ACCELERATION, parser.next_double()?);
        position.set("nfc", parser.next());
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_RSSI, parser.next_int()?);

        Ok(Some(vec![position]))
    }
}

struct EsealEncoder;

impl ProtocolEncoder for EsealEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
            Command::TYPE_ALARM_ARM => "RC-Power Control,Power OFF".to_owned(),
            Command::TYPE_ALARM_DISARM => "RC-Unlock".to_owned(),
            _ => return Ok(None),
        };
        let unique_id = ctx.unique_id(command.device_id)?;
        Ok(Some(format!("##S,eSeal,{unique_id},256,3.0.8,{content},E##").into()))
    }
}

fleet_core::protocol_test!("eseal", |pipeline, class, _args| match class {
    "EsealProtocolDecoder" => {
        pipeline.decoder(EsealDecoder::default());
    }
    "EsealProtocolEncoder" => {
        pipeline.encoder(EsealEncoder);
    }
    other => panic!("{other}"),
});
