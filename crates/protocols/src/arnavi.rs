// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// 2017 Ivan Muratov (binakot@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("arnavi").tcp(|pipeline, _config| {
        pipeline.frame(ArnaviFrameDecoder::default()).decoder(ArnaviDecoder);
    })
}

const HEADER_LENGTH: i32 = 10;
const PACKET_WRAPPER_LENGTH: i32 = 8;
const RESULT_TYPE: i32 = 0xfd;
const PACKAGE_END_SIGN: i32 = 0x5d;

#[derive(Default)]
struct ArnaviFrameDecoder {
    header_read: bool,
}

impl FrameDecoder for ArnaviFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 4 {
            return Ok(None);
        }

        let start = buf.reader_index();
        if buf.get_byte(start)? == b'$' as i32 {
            let index = buf.index_of_bytes(b"\r\n", start, buf.writer_index());
            if index > 0 {
                let frame = buf.read_slice(index - start)?;
                buf.skip_bytes(2)?;
                return Ok(Some(frame));
            }
            return Ok(None);
        }

        // Traccar reads packages from the start of the buffer, not from the reader index. When one read brings
        // several packages, the lengths of all but the first are therefore wrong.
        let length = if !self.header_read {
            self.header_read = true;
            HEADER_LENGTH
        } else if buf.get_unsigned_byte(1)? == RESULT_TYPE {
            4
        } else {
            let mut index = 2;
            while index + PACKET_WRAPPER_LENGTH < buf.readable_bytes() && buf.get_byte(index)? != PACKAGE_END_SIGN {
                index += PACKET_WRAPPER_LENGTH + buf.get_unsigned_short_le(index + 1)?;
            }
            if index >= buf.readable_bytes() || buf.get_byte(index)? != PACKAGE_END_SIGN {
                return Ok(None);
            }
            index + 1
        };

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct ArnaviDecoder;

impl ProtocolDecoder for ArnaviDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;
        if buf.get_byte(buf.reader_index())? == b'$' as i32 { decode_text(ctx, &buf) } else { decode_binary(ctx, buf) }
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$AV,")
        .number("Vd,") // type
        .number("(d+),") // device id
        .number("(d+),") // index
        .number("(d+),") // power
        .number("(d+),") // battery
        .number("-?d+,")
        .expression("[01],") // movement
        .expression("([01]),") // ignition
        .number("(d+),") // input
        .number("d+,d+,") // input 1
        .number("d+,d+,")
        .optional() // input 2
        .expression("[01],") // fix type
        .number("(d+),") // satellites
        .group_begin()
        .number("(d+.d+)?,") // altitude
        .number("(?:d+.d+)?,") // geoid height
        .group_end_with("?")
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd.d+)([NS]),") // latitude
        .number("(ddd)(dd.d+)([EW]),") // longitude
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .any()
        .compile()
});

fn decode_text(ctx: &mut Context, buf: &ByteBuf) -> Decoded {
    let sentence = buf.to_ascii();
    let mut parser = Parser::new(&PATTERN, &sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_INDEX, parser.next_int()?);
    position.set(Position::KEY_POWER, next_int(&mut parser)? as f64 / 100.0);
    position.set(Position::KEY_BATTERY, next_int(&mut parser)? as f64 / 100.0);
    position.set(Position::KEY_IGNITION, next_int(&mut parser)? == 1);
    position.set(Position::KEY_INPUT, parser.next_int()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);

    position.set_altitude(parser.next_double_or(0.0)?);

    let time = DateBuilder::new().set_time(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);

    position.set_valid(true);
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double()?.context("missing speed")?);
    position.set_course(parser.next_double()?.context("missing course")?);

    let date = time.set_date_reverse(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);
    position.set_time(date.get_date());

    Ok(Some(vec![position]))
}

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing number")
}

const HEADER_START_SIGN: i32 = 0xff;

const HEADER_VERSION_1: i32 = 0x22;
const HEADER_VERSION_2: i32 = 0x23;
const HEADER_VERSION_2_WIFI: i32 = 0x25;

const RECORD_PING: i32 = 0x00;
const RECORD_DATA: i32 = 0x01;
const RECORD_TEXT: i32 = 0x03;
const RECORD_FILE: i32 = 0x04;
const RECORD_BINARY: i32 = 0x06;

fn send_response(ctx: &mut Context, version: i32, index: i32) {
    let mut response = ByteBuf::new();
    response.write_byte(0x7b);
    match version {
        HEADER_VERSION_1 => {
            response.write_byte(0x00).write_byte(index);
        }
        HEADER_VERSION_2 | HEADER_VERSION_2_WIFI => {
            let time = ((Date::now().millis() / 1000) as i32).to_le_bytes();
            response.write_byte(0x04).write_byte(0x00).write_byte(checksum::modulo256(&time)).write_bytes(&time);
        }
        _ => {}
    }
    response.write_byte(0x7d);
    ctx.write(response);
}

fn decode_binary(ctx: &mut Context, mut buf: ByteBuf) -> Decoded {
    let header = buf.read_unsigned_byte()?;

    if header == HEADER_START_SIGN {
        let version = buf.read_unsigned_byte()?;
        let imei = buf.read_long_le()?.to_string();
        if ctx.device_session(&[&imei])?.is_some() {
            send_response(ctx, version, 0);
        }
        return Ok(None);
    }

    let Some(session) = ctx.existing_session()? else { return Ok(None) };

    let mut positions = Vec::new();
    let index = buf.read_unsigned_byte()?;

    while buf.readable_bytes() > 1 {
        let kind = buf.read_unsigned_byte()?;
        if !matches!(kind, RECORD_PING | RECORD_DATA | RECORD_TEXT | RECORD_FILE | RECORD_BINARY) {
            return Ok((!positions.is_empty()).then_some(positions));
        }
        let length = buf.read_unsigned_short_le()?;
        let time = Date::from_seconds(buf.read_unsigned_int_le()?);
        if kind == RECORD_DATA {
            let mut position = ctx.new_position(&session);
            position.set_time(time);
            decode_position(&mut position, &mut buf, length)?;
            positions.push(position);
        } else {
            buf.skip_bytes(length)?;
        }
        buf.read_unsigned_byte()?; // checksum
    }

    send_response(ctx, HEADER_VERSION_1, index);

    Ok((!positions.is_empty()).then_some(positions))
}

fn decode_position(position: &mut Position, buf: &mut ByteBuf, length: i32) -> Result<()> {
    let (mut cid, mut lac, mut mnc, mut mcc, mut rssi) = (0, 0, 0, 0, 0);

    let end_index = buf.reader_index() + length;
    while buf.reader_index() < end_index {
        let tag = buf.read_unsigned_byte()?;
        match tag {
            1 => {
                let battery = buf.read_unsigned_short_le()?;
                if battery != 0x0000 && battery != 0xffff {
                    position.set(Position::KEY_BATTERY, battery as f64 / 1000.0);
                }
                let power = buf.read_unsigned_short_le()?;
                if power != 0x0000 && power != 0xffff {
                    position.set(Position::KEY_POWER, power as f64 / 1000.0);
                }
            }
            2 => position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_unsigned_int_le()?.to_string()),
            3 => position.set_latitude(buf.read_float_le()? as f64)?,
            4 => position.set_longitude(buf.read_float_le()? as f64)?,
            5 => {
                position.set_course((buf.read_unsigned_byte()? * 2) as f64);
                position.set_altitude((buf.read_unsigned_byte()? * 10) as f64);
                let satellites = buf.read_unsigned_byte()?;
                position.set_valid(satellites != 0xfe && satellites != 0xff);
                position
                    .set(Position::KEY_SATELLITES, bits::between(satellites, 0, 4) + bits::between(satellites, 4, 8));
                position.set_speed(buf.read_unsigned_byte()? as f64);
            }
            6 => match buf.read_unsigned_byte()? {
                0x01 => {
                    let flags = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_IGNITION, bits::check(flags, 0));
                    position.set("callButton", bits::check(flags, 1));
                    position.set(Position::KEY_INPUT, buf.read_unsigned_short_le()?);
                }
                0x06 => position.set(format!("pulses{}", buf.read_unsigned_byte()?), buf.read_unsigned_short_le()?),
                0x07 => position.set(format!("freq{}", buf.read_unsigned_byte()?), buf.read_unsigned_short_le()?),
                0x08 => position.set(
                    format!("{}{}", Position::PREFIX_ADC, buf.read_unsigned_byte()?),
                    buf.read_unsigned_short_le()? as f64 / 1000.0,
                ),
                _ => buf.skip_bytes(3)?,
            },
            7 => {
                cid = buf.read_unsigned_short_le()?;
                lac = buf.read_unsigned_short_le()?;
            }
            8 => {
                rssi = buf.read_unsigned_byte()?;
                mcc = buf.read_unsigned_short_le()?;
                mnc = buf.read_unsigned_byte()?;
            }
            9 => position.set(Position::KEY_STATUS, buf.read_unsigned_int_le()?),
            30..=37 => {
                let value = buf.read_unsigned_short_le()? as f64 / 1000.0;
                position.set(format!("{}{}", Position::PREFIX_ADC, tag - 29), value);
                buf.skip_bytes(2)?;
            }
            40..=49 => {
                let value = buf.read_short_le()? as f64 / 100.0;
                position.set(format!("{}{}", Position::PREFIX_TEMP, tag - 39), value);
                buf.skip_bytes(2)?;
            }
            51 => position.set("canStatus", buf.read_unsigned_int_le()?),
            52 => position.set(Position::KEY_HOURS, buf.read_unsigned_int_le()? * 3_600_000 / 100),
            53 => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()? * 10),
            54 => position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int_le()? as f64 / 10.0),
            55 => {
                position.set(Position::KEY_FUEL_LEVEL, buf.read_unsigned_short_le()? as f64 / 10.0);
                buf.skip_bytes(2)?;
            }
            56 => position.set(Position::KEY_FUEL, buf.read_unsigned_int_le()?),
            57 => {
                position.set(Position::KEY_RPM, buf.read_unsigned_short_le()?);
                buf.skip_bytes(2)?;
            }
            58 => position.set(Position::KEY_ENGINE_TEMP, buf.read_unsigned_int_le()?),
            59 => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_int_le()?),
            60..=64 => position.set(format!("axleLoad{}", tag - 59), buf.read_unsigned_int_le()?),
            67 => {
                position.set("adBlueLevel", buf.read_unsigned_short_le()? as f64 / 10.0);
                buf.skip_bytes(2)?;
            }
            69 => {
                position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()?);
                position.set(Position::KEY_THROTTLE, buf.read_unsigned_byte()?);
                let motion_status = buf.read_unsigned_short_le()?;
                if motion_status != 0 {
                    position.set("motionStatus", motion_status);
                }
            }
            71..=79 => {
                // Traccar leaves the temperature unread when the level is absent.
                let level = buf.read_unsigned_short_le()?;
                if level != 0x0000 && level != 0xffff {
                    position.set(format!("llsLevel{}", tag - 70), level);
                    let temperature = (buf.read_unsigned_short_le()? as f64 - 100.0) / 10.0;
                    position.set(format!("llsTemp{}", tag - 70), temperature);
                }
            }
            100 => position.set("tachographOdometer", buf.read_unsigned_int_le()? * 10),
            102 => position.set("tachographPower", buf.read_unsigned_int_le()? as f64 / 1000.0),
            151 => {
                position.set(Position::KEY_HDOP, buf.read_unsigned_short_le()? as f64 / 100.0);
                buf.skip_bytes(2)?;
            }
            _ => buf.skip_bytes(4)?,
        }
    }

    if mcc != 0 || mnc != 0 || lac != 0 || cid != 0 || rssi != 0 {
        position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));
    }

    Ok(())
}

fleet_core::protocol_test!("arnavi", |pipeline, class, _args| match class {
    "ArnaviFrameDecoder" => {
        pipeline.frame(ArnaviFrameDecoder::default());
    }
    "ArnaviTextProtocolDecoder" | "ArnaviBinaryProtocolDecoder" | "ArnaviProtocolDecoder" => {
        pipeline.decoder(ArnaviDecoder);
    }
    other => panic!("{other}"),
});
