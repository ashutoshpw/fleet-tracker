// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("cityeasy")
        .data_commands(&[
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POSITION_STOP,
            Command::TYPE_SET_TIMEZONE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, -4, 0))
                .encoder(CityeasyEncoder)
                .decoder(CityeasyDecoder);
        })
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .group_begin()
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("([AV]),") // validity
        .number("(d+),") // satellites
        .number("([NS]),(d+.d+),") // latitude
        .number("([EW]),(d+.d+),") // longitude
        .number("(d+.d),") // speed
        .number("(d+.d),") // hdop
        .number("(d+.d)") // altitude
        .group_end_with("?")
        .text(";")
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // lac
        .number("(d+)") // cell
        .any()
        .compile()
});

const MSG_LOCATION_REPORT: i32 = 0x0003;
const MSG_LOCATION_REQUEST: i32 = 0x0004;
const MSG_LOCATION_INTERVAL: i32 = 0x0005;
const MSG_TIMEZONE: i32 = 0x0008;

struct CityeasyDecoder;

impl ProtocolDecoder for CityeasyDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_short()?; // length

        let imei = buf.read_hex(7)?;
        let full_imei = format!("{imei}{}", checksum::luhn(java::parse_long(&imei)?));
        let Some(session) = ctx.device_session(&[&imei, &full_imei])? else { return Ok(None) };

        let kind = buf.read_unsigned_short()?;
        if !matches!(kind, MSG_LOCATION_REPORT | MSG_LOCATION_REQUEST) {
            return Ok(None);
        }

        let sentence = buf.get_string(buf.reader_index(), buf.readable_bytes() - 8)?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        if parser.has_next_n(15) {
            position.set_time(parser.next_date_time()?);

            position.set_valid(parser.next_str()? == "A");
            position.set(Position::KEY_SATELLITES, parser.next_int()?);

            position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
            position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;

            position.set_speed(parser.next_double_or(0.0)?);
            position.set(Position::KEY_HDOP, parser.next_double_or(0.0)?);
            position.set_altitude(parser.next_double_or(0.0)?);
        } else {
            ctx.last_location(&mut position, None);
        }

        position.set_network(Network::from(CellTower::new(
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)?,
            parser.next_int_or(0)? as i64,
        )));

        Ok(Some(vec![position]))
    }
}

struct CityeasyEncoder;

fn encode_content(kind: i32, content: &ByteBuf) -> ByteBuf {
    let mut buf = ByteBuf::new();
    buf.write_string("SS")
        .write_short(2 + 2 + 2 + content.readable_bytes() + 4 + 2 + 2)
        .write_short(kind)
        .write_buf(content)
        .write_int(0x0B);
    let checksum = checksum::crc16(checksum::CRC16_KERMIT, buf.as_slice());
    buf.write_short(checksum).write_string("\r\n");
    buf
}

impl ProtocolEncoder for CityeasyEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let mut content = ByteBuf::new();
        let kind = match command.kind.as_str() {
            Command::TYPE_POSITION_SINGLE => MSG_LOCATION_REQUEST,
            Command::TYPE_POSITION_PERIODIC => {
                content.write_short(command.get_i32(Command::KEY_FREQUENCY)?);
                MSG_LOCATION_INTERVAL
            }
            Command::TYPE_POSITION_STOP => {
                content.write_short(0);
                MSG_LOCATION_INTERVAL
            }
            Command::TYPE_SET_TIMEZONE => {
                let zone = command.get_string(Command::KEY_TIMEZONE).context("command has no time zone")?;
                let minutes = TimeZone::get(&zone).raw_offset() / 60000;
                content.write_byte(if minutes < 0 { 1 } else { 0 }).write_short(minutes.abs());
                MSG_TIMEZONE
            }
            _ => return Ok(None),
        };
        Ok(Some(encode_content(kind, &content).into()))
    }
}

fleet_core::protocol_test!("cityeasy", |pipeline, class, _args| match class {
    "CityeasyProtocolDecoder" => {
        pipeline.decoder(CityeasyDecoder);
    }
    "CityeasyProtocolEncoder" => {
        pipeline.encoder(CityeasyEncoder);
    }
    other => panic!("{other}"),
});
