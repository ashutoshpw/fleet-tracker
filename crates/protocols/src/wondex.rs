// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

const COMMANDS: &[&str] = &[
    Command::TYPE_GET_DEVICE_STATUS,
    Command::TYPE_GET_MODEM_STATUS,
    Command::TYPE_REBOOT_DEVICE,
    Command::TYPE_POSITION_SINGLE,
    Command::TYPE_GET_VERSION,
    Command::TYPE_IDENTIFICATION,
];

pub fn protocol() -> Protocol {
    Protocol::new("wondex")
        .data_commands(COMMANDS)
        .text_encoder(|| WondexEncoder)
        .text_commands(COMMANDS)
        .tcp(|pipeline, _config| {
            pipeline.frame(WondexFrameDecoder).string_encoder().encoder(WondexEncoder).decoder(WondexDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().encoder(WondexEncoder).decoder(WondexDecoder);
        })
}

const KEEP_ALIVE_HEADER: i32 = 0xD0;
const KEEP_ALIVE_LENGTH: i32 = 8;

struct WondexFrameDecoder;

impl FrameDecoder for WondexFrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < KEEP_ALIVE_LENGTH {
            return Ok(None);
        }

        if buf.get_unsigned_byte(buf.reader_index())? == KEEP_ALIVE_HEADER {
            let frame = buf.read_slice(KEEP_ALIVE_LENGTH)?;
            ctx.write(frame.clone());
            return Ok(Some(frame));
        }

        let index = buf.index_of_bytes(b"\r\n", buf.reader_index(), buf.writer_index());
        if index == -1 {
            return Ok(None);
        }
        let frame = buf.read_slice(index - buf.reader_index())?;
        buf.skip_bytes(2)?;
        Ok(Some(frame))
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("[^d]*") // header
        .number("(d+),") // device identifier
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+.?d*),") // altitude
        .number("(d+),") // satellites
        .number("(d+),?") // event
        .number("(d+.d+)V,")
        .optional() // battery
        .number("(d+.d+)?,?") // odometer
        .number("(d+)?,?") // input
        .number("(d+.d+)?,?") // adc1
        .number("(d+.d+)?,?") // adc2
        .number("(d+)?") // output
        .any()
        .compile()
});

struct WondexDecoder;

impl ProtocolDecoder for WondexDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;

        if buf.get_unsigned_byte(0)? == KEEP_ALIVE_HEADER {
            let device_id = buf.get_long_le(0)? >> 32 & 0xFFFFFFFF;
            ctx.device_session(&[&device_id.to_string()])?;
            return Ok(None);
        }

        let sentence = buf.to_ascii();
        if ["$OK:", "$ERR:", "$MSG:"].iter().any(|prefix| sentence.starts_with(prefix)) {
            let Some(session) = ctx.existing_session()? else { return Ok(None) };
            let mut position = ctx.new_position(&session);
            ctx.last_location(&mut position, Date::now());
            position.set(Position::KEY_RESULT, sentence);
            return Ok(Some(vec![position]));
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set_time(parser.next_date_time()?);

        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);
        position.set_altitude(parser.next_double_or(0.0)?);

        let satellites = parser.next_int_or(0)?;
        position.set_valid(satellites != 0);
        position.set(Position::KEY_SATELLITES, satellites);

        position.set(Position::KEY_EVENT, parser.next());
        position.set(Position::KEY_BATTERY, parser.next_double()?);
        position.set(Position::KEY_ODOMETER, parser.next_double()?.map(|value| value * 1000.0));
        position.set(Position::KEY_INPUT, parser.next());
        position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
        position.set(format!("{}2", Position::PREFIX_ADC), parser.next());
        position.set(Position::KEY_OUTPUT, parser.next());

        Ok(Some(vec![position]))
    }
}

struct WondexEncoder;

impl ProtocolEncoder for WondexEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "0000");

        let name = match command.kind.as_str() {
            Command::TYPE_REBOOT_DEVICE => "REBOOT",
            Command::TYPE_GET_DEVICE_STATUS => "TEST",
            Command::TYPE_GET_MODEM_STATUS => "GSMINFO",
            Command::TYPE_IDENTIFICATION => "IMEI",
            Command::TYPE_POSITION_SINGLE => "GETLOCATION",
            Command::TYPE_GET_VERSION => "VER",
            _ => return Ok(None),
        };
        Ok(Some(format!("$WP+{name}={}", command.text(Command::KEY_DEVICE_PASSWORD)).into()))
    }
}

fleet_core::protocol_test!("wondex", |pipeline, class, _args| match class {
    "WondexFrameDecoder" => {
        pipeline.frame(WondexFrameDecoder);
    }
    "WondexProtocolDecoder" => {
        pipeline.decoder(WondexDecoder);
    }
    "WondexProtocolEncoder" => {
        pipeline.encoder(WondexEncoder);
    }
    other => panic!("{other}"),
});
