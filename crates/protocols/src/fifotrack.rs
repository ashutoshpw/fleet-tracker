// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("fifotrack").data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_REQUEST_PHOTO]).tcp(
        |pipeline, _config| {
            pipeline
                .frame(FifotrackFrameDecoder)
                .string_encoder()
                .encoder(FifotrackEncoder)
                .decoder(FifotrackDecoder::default());
        },
    )
}

const MAX_PHOTO_PART: i32 = 1024;

struct FifotrackFrameDecoder;

impl FrameDecoder for FifotrackFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let index = buf.index_of(start, buf.writer_index(), b',');
        if index != -1 {
            let declared = java::parse_int(&buf.get_string(start + 2, index - start - 2)?)?;
            let length = declared.wrapping_add(index - start + 3);
            if buf.readable_bytes() >= length.wrapping_add(2) {
                let frame = buf.read_slice(length)?;
                buf.skip_bytes(2)?; // delimiter
                return Ok(Some(frame));
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("d+,") // length
        .number("(d+),") // imei
        .number("x+,") // index
        .expression("[^,]+,") // type
        .number("(d+)?,") // alarm
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("([AV]),") // validity
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .number("(-?d+),") // altitude
        .number("(d+),") // odometer
        .number("(d+),") // engine hours
        .number("(x+),") // status
        .number("(x+)?,") // input
        .number("(x+)?,") // output
        .number("(d+)|") // mcc
        .number("(d+)|") // mnc
        .number("(x+)|") // lac
        .number("(x+),") // cid
        .expression("([0-9a-fA-F|]+)") // adc
        .expression(",([^,]+)") // rfid
        .expression(",([^*]*)")
        .optional_n(2) // sensors
        .any()
        .compile()
});

static PATTERN_NEW: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("d+,") // length
        .number("(d+),") // imei
        .number("(x+),") // index
        .text("A03,") // type
        .number("(d+)?,") // alarm
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+)|") // mcc
        .number("(d+)|") // mnc
        .number("(x+)|") // lac
        .number("(x+),") // cid
        .number("(d+.d+),") // battery
        .number("(d+),") // battery level
        .number("(x+),") // status
        .group_begin()
        .text("0,") // gps location
        .number("([AV]),") // validity
        .number("(d+),") // speed
        .number("(d+),") // satellites
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+)") // longitude
        .or()
        .text("1,") // wifi location
        .expression("([^*]+)") // wifi
        .group_end()
        .text("*")
        .number("xx") // checksum
        .compile()
});

static PATTERN_PHOTO: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("d+,") // length
        .number("(d+),") // imei
        .any()
        .number(",(d+),") // length
        .expression("([^*]+)") // photo id
        .text("*")
        .number("xx")
        .compile()
});

static PATTERN_PHOTO_DATA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("d+,") // length
        .number("(d+),") // imei
        .number("x+,") // index
        .expression("[^,]+,") // type
        .expression("([^,]+),") // photo id
        .number("(d+),") // offset
        .number("(d+),") // size
        .compile()
});

static PATTERN_RESULT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$")
        .number("d+,") // length
        .number("(d+),") // imei
        .any()
        .expression(",([A-Z]+)") // result
        .text("*")
        .number("xx")
        .compile()
});

/// Java `mac.replaceAll("(..)", "$1:")` without the last character: `A0B1C2` becomes `A0:B1:C2`.
pub(crate) fn format_mac_address(digits: &str) -> Result<String> {
    let mut mac = String::new();
    for (i, c) in digits.chars().enumerate() {
        mac.push(c);
        if i % 2 == 1 {
            mac.push(':');
        }
    }
    mac.pop().context("empty address")?;
    Ok(mac)
}

fn decode_alarm(alarm: Option<i32>) -> Option<&'static str> {
    match alarm? {
        2 => Some(Position::ALARM_SOS),
        14 => Some(Position::ALARM_LOW_POWER),
        15 => Some(Position::ALARM_POWER_CUT),
        16 => Some(Position::ALARM_POWER_RESTORED),
        17 => Some(Position::ALARM_LOW_BATTERY),
        18 => Some(Position::ALARM_OVERSPEED),
        20 => Some(Position::ALARM_GPS_ANTENNA_CUT),
        21 => Some(Position::ALARM_VIBRATION),
        23 => Some(Position::ALARM_ACCELERATION),
        24 => Some(Position::ALARM_BRAKING),
        27 => Some(Position::ALARM_FATIGUE_DRIVING),
        30 | 32 => Some(Position::ALARM_JAMMING),
        31 => Some(Position::ALARM_FALL_DOWN),
        33 => Some(Position::ALARM_GEOFENCE_EXIT),
        34 => Some(Position::ALARM_GEOFENCE_ENTER),
        35 => Some(Position::ALARM_IDLE),
        40 | 41 => Some(Position::ALARM_TEMPERATURE),
        53 => Some(Position::ALARM_POWER_ON),
        54 => Some(Position::ALARM_POWER_OFF),
        _ => None,
    }
}

fn send_response(ctx: &mut Context, imei: &str, content: &str) {
    let length = 1 + java::len(imei) + 1 + java::len(content);
    let response = format!("##{length:02},{imei},{content}*");
    let checksum = checksum::sum_text(&response);
    ctx.write(format!("{response}{checksum}\r\n"));
}

fn decode_location_new(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_NEW, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let imei = parser.next_str()?;
    let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

    let index = parser.next_str()?;

    let mut position = ctx.new_position(&session);

    position.add_alarm(decode_alarm(parser.next_int()?));

    position.set_device_time(parser.next_date_time()?);

    let mut network = Network::from(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
    ));

    position.set(Position::KEY_BATTERY, parser.next_double()?);
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int()?);
    position.set(Position::KEY_STATUS, parser.next_hex_int()?);

    if parser.has_next_n(5) {
        position.set_valid(parser.next_str()? == "A");
        position.set_fix_time(position.device_time);
        position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
    } else {
        let time = position.device_time;
        ctx.last_location(&mut position, time);

        for point in java::split(parser.next_str()?, "|") {
            let wifi = java::split(point, ":");
            let mac = format_mac_address(java::at(&wifi, 0)?)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, java::parse_int(java::at(&wifi, 1)?)?));
        }
    }

    position.set_network(network);

    let response = format!("{index},A03,{}", DATE_FORMAT.format(Date::now()));
    send_response(ctx, imei, &response);

    Ok(Some(vec![position]))
}

fn decode_location(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.add_alarm(decode_alarm(parser.next_int()?));

    position.set_time(parser.next_date_time()?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_altitude(parser.next_int_or(0)? as f64);

    position.set(Position::KEY_ODOMETER, parser.next_long()?);
    position.set(Position::KEY_HOURS, parser.next_long_or(0)?.wrapping_mul(1000));

    let status = parser.next_long_radix_or(16, 0)?;
    position.set(Position::KEY_RSSI, bits::between_long(status, 3, 8));
    position.set(Position::KEY_SATELLITES, bits::from_long(status, 28));
    position.set(Position::KEY_STATUS, status);

    position.set(Position::KEY_INPUT, parser.next_hex_int()?);
    position.set(Position::KEY_OUTPUT, parser.next_hex_int()?);

    position.set_network(Network::from(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
    )));

    for (i, adc) in java::split(parser.next_str()?, "|").into_iter().enumerate() {
        position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), java::parse_int_radix(adc, 16)?);
    }

    if parser.has_next() {
        let value = parser.next_str()?;
        if value.bytes().all(|b| b.is_ascii_hexdigit()) {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, java::parse_int_radix(value, 16)?.to_string());
        } else {
            position.set(Position::KEY_CARD, value);
        }
    }

    if parser.has_next() {
        for (i, sensor) in java::split(parser.next_str()?, "|").into_iter().enumerate() {
            position.set(format!("{}{}", Position::PREFIX_IO, i + 1), sensor);
        }
    }

    Ok(Some(vec![position]))
}

fn decode_result(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN_RESULT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_RESULT, parser.next());

    Ok(Some(vec![position]))
}

#[derive(Default)]
struct FifotrackDecoder {
    /// Size that the device announced for the photo in the media buffer.
    photo_size: i32,
}

impl FifotrackDecoder {
    fn request_photo(&self, ctx: &mut Context, imei: &str, file: &str) -> Result<()> {
        let received = ctx.media_buffer().context("no photo in progress")?.writer_index();
        let part = MAX_PHOTO_PART.min(self.photo_size - received);
        send_response(ctx, imei, &format!("1,D06,{file},{received},{part}"));
        Ok(())
    }

    fn decode_photo_start(&mut self, ctx: &mut Context, sentence: &str) -> Decoded {
        let mut parser = Parser::new(&PATTERN_PHOTO, sentence);
        if parser.matches() {
            let imei = parser.next_str()?;
            let length = parser.next_int_or(0)?;
            let photo_id = parser.next_str()?;
            ctx.new_media_buffer_sized(length)?;
            self.photo_size = length;
            self.request_photo(ctx, imei, photo_id)?;
        }
        Ok(None)
    }

    fn decode_photo_data(&mut self, ctx: &mut Context, mut buf: ByteBuf, type_index: i32) -> Decoded {
        if ctx.media_buffer().is_none() {
            return Ok(None);
        }
        let mut data_index = type_index + 4;
        for _ in 0..3 {
            data_index = buf.index_of(data_index, buf.writer_index(), b',') + 1;
        }
        let sentence = text::decode_latin1(buf.bytes(buf.reader_index(), data_index)?);
        let mut parser = Parser::new(&PATTERN_PHOTO_DATA, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let imei = parser.next_str()?;
        let photo_id = parser.next_str()?;
        buf.set_reader_index(data_index)?;
        let data = buf.read_bytes(buf.readable_bytes() - 3)?; // ignore checksum

        let photo = ctx.media_buffer().context("no photo in progress")?;
        if data.len() as i32 > self.photo_size - photo.writer_index() {
            bail!("photo exceeds the announced {} bytes", self.photo_size);
        }
        photo.write_bytes(&data);

        if photo.writer_index() < self.photo_size {
            self.request_photo(ctx, imei, photo_id)?;
            return Ok(None);
        }

        let session = ctx.device_session(&[imei])?.context("unknown device")?;
        let mut position = ctx.new_position(&session);
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(imei, "jpg")?);
        Ok(Some(vec![position]))
    }
}

impl ProtocolDecoder for FifotrackDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let buf = message.into_binary()?;
        let mut type_index = buf.reader_index();
        for _ in 0..3 {
            type_index = buf.index_of(type_index, buf.writer_index(), b',') + 1;
        }

        // Netty decodes ASCII one byte per character, so bytes above 127 stay as they are.
        let sentence = text::decode_latin1(buf.as_slice());
        match buf.bytes(type_index, 3)? {
            [b'B', ..] => decode_result(ctx, &sentence),
            b"D05" => self.decode_photo_start(ctx, &sentence),
            b"D06" => self.decode_photo_data(ctx, buf, type_index),
            b"A03" => decode_location_new(ctx, &sentence),
            _ => decode_location(ctx, &sentence),
        }
    }
}

struct FifotrackEncoder;

fn format_command(unique_id: &str, content: &str) -> String {
    let length = 1 + java::len(unique_id) + 3 + java::len(content);
    let result = format!("##{length:02},{unique_id},1,{content}*");
    let checksum = checksum::sum_text(&result);
    format!("{result}{checksum}\r\n")
}

impl ProtocolEncoder for FifotrackEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_REQUEST_PHOTO => "D05,3".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(format_command(&ctx.unique_id(command.device_id)?, &content).into()))
    }
}

fleet_core::protocol_test!("fifotrack", |pipeline, class, _args| match class {
    "FifotrackFrameDecoder" => {
        pipeline.frame(FifotrackFrameDecoder);
    }
    "FifotrackProtocolDecoder" => {
        pipeline.decoder(FifotrackDecoder::default());
    }
    "FifotrackProtocolEncoder" => {
        pipeline.encoder(FifotrackEncoder);
    }
    other => panic!("{other}"),
});
