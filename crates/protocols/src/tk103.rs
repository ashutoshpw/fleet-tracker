// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2023 Anton Tananaev (anton@traccar.org),
// 2017 Christoph Krey (c@ckrey.de), 2017 Valerii Vyshniak (val@val.one), Apache License 2.0.
// Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("tk103")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_GET_DEVICE_STATUS,
            Command::TYPE_IDENTIFICATION,
            Command::TYPE_MODE_DEEP_SLEEP,
            Command::TYPE_MODE_POWER_SAVING,
            Command::TYPE_ALARM_SOS,
            Command::TYPE_SET_CONNECTION,
            Command::TYPE_SOS_NUMBER,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POSITION_STOP,
            Command::TYPE_GET_VERSION,
            Command::TYPE_POWER_OFF,
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_SET_ODOMETER,
            Command::TYPE_ENGINE_STOP,
            Command::TYPE_ENGINE_RESUME,
            Command::TYPE_OUTPUT_CONTROL,
        ])
        .tcp(|pipeline, config| {
            pipeline
                .frame(Tk103FrameDecoder)
                .string_decoder()
                .string_encoder()
                .encoder(Tk103Encoder { force_alternative: false })
                .decoder(Tk103Decoder::new(config));
        })
        .udp(|pipeline, config| {
            pipeline
                .string_decoder()
                .string_encoder()
                .encoder(Tk103Encoder { force_alternative: false })
                .decoder(Tk103Decoder::new(config));
        })
}

struct Tk103FrameDecoder;

/// Index of the `)` that ends a message. A `)` between two `$` belongs to free text.
fn find_frame_end(buf: &ByteBuf, start: i32) -> i32 {
    let mut end = start;
    let mut free_text_symbols = 0;
    loop {
        let mut free_text_index = end;
        end = buf.index_of(end, buf.writer_index(), b')');
        if end == -1 {
            return -1;
        }
        loop {
            free_text_index = buf.index_of(free_text_index, end, b'$');
            if free_text_index == -1 {
                break;
            }
            free_text_index += 1;
            free_text_symbols += 1;
        }
        if free_text_symbols % 2 == 0 {
            return end;
        }
        end += 1;
    }
}

impl FrameDecoder for Tk103FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let start = buf.index_of(buf.reader_index(), buf.writer_index(), b'(');
        if start == -1 {
            buf.clear();
            return Ok(None);
        }

        let end = find_frame_end(buf, start);
        if end == -1 {
            while buf.readable_bytes() > MAX_FRAME_LENGTH {
                match buf.index_of(buf.reader_index() + 1, buf.writer_index(), b'(') {
                    -1 => buf.clear(),
                    index => buf.set_reader_index(index)?,
                }
            }
            return Ok(None);
        }

        buf.set_reader_index(start)?;
        buf.read_slice(end + 1 - start).map(Some)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .optional()
        .group_begin()
        .expression("(.{12})") // device id
        .or()
        .expression("([^,]+),") // device id
        .group_end()
        .expression("(.{4}),?") // command
        .group_begin()
        .number("(d*)")
        .or()
        .text(",ALARM,")
        .number("(d),") // alarm type
        .number("d+,")
        .group_end()
        .number("(dd)(dd)(dd),?") // date (mmddyy if comma-delimited, otherwise yyddmm)
        .expression("([AV]),?") // validity
        .number(" *(d*)(dd.d+)") // latitude
        .expression("([NS]),?")
        .number(" *(d*)(dd.d+)") // longitude
        .expression("([EW]),?")
        .number("([ d.]{1,5})(?:d*,)?") // speed
        .number("(dd)(dd)(dd),?") // time (hhmmss)
        .group_begin()
        .number("(?:([ d.]{6})|(dd)),?") // course
        .number("([01])") // charge
        .number("([01])") // ignition
        .number("(x)") // io
        .number("(x)") // io
        .number("(x)") // io
        .number("(xxx)") // fuel
        .number("L(x+)") // odometer
        .or()
        .number("(d+.d+)") // course
        .group_end()
        .any()
        .number("([+-]ddd.d)?") // temperature
        .text(")")
        .optional()
        .compile()
});

static PATTERN_BATTERY: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .optional()
        .number("(d+),") // device id
        .text("ZC20,")
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(d+),") // battery level
        .number("(d+),") // battery voltage
        .number("(d+),") // power voltage
        .number("d+") // installed
        .any()
        .compile()
});

static PATTERN_CELL: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d{12})") // device id
        .expression(".{4}") // type
        .number("(?:d{15})?,") // imei
        .expression("(.+),") // cell
        .number("(d{8})") // odometer
        .text(")")
        .compile()
});

static PATTERN_NETWORK: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .optional()
        .number("(d{12})") // device id
        .text("BZ00,")
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(x+),") // lac
        .number("(x+),") // cid
        .any()
        .compile()
});

static PATTERN_LBSWIFI: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .optional()
        .number("(d+),") // device id
        .expression("(.{4}),") // command
        .number("(d+),") // mcc
        .number("(d+),") // mnc
        .number("(d+),") // lac
        .number("(d+),") // cid
        .number("(d+),") // number of wifi macs
        .number(r"((?:(?:xx:){5}(?:xx)\*[-+]?d+\*d+,)*)")
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .any()
        .compile()
});

static PATTERN_COMMAND_RESULT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .optional()
        .number("(d+),") // device id
        .expression(".{4},") // command
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression(r"\$(.*?)(?:\$|$)") // message
        .any()
        .compile()
});

static PATTERN_VIN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d+)") // device id
        .expression("BV00") // command
        .expression("(.{17})") // vin
        .text(")")
        .compile()
});

static PATTERN_HANDSHAKE: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .expression("(.{12})") // device id
        .text("BP00")
        .number("(?:d{15})?") // imei
        .text("HSOP")
        .number("(xx)") // battery level
        .text(")")
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    match value {
        1 => Some(Position::ALARM_ACCIDENT),
        2 => Some(Position::ALARM_SOS),
        3 => Some(Position::ALARM_VIBRATION),
        4 => Some(Position::ALARM_LOW_SPEED),
        5 => Some(Position::ALARM_OVERSPEED),
        6 => Some(Position::ALARM_GEOFENCE_EXIT),
        _ => None,
    }
}

fn decode_type(position: &mut Position, kind: &str, data: Option<&str>) -> Result<()> {
    match kind {
        "BQ81" => match java::parse_int(data.context("missing alarm type")?)? {
            0 => position.add_alarm(Position::ALARM_LOW_BATTERY),
            1 => position.add_alarm(Position::ALARM_OVERSPEED),
            2 => position.add_alarm(Position::ALARM_IDLE),
            3 => position.add_alarm(Position::ALARM_ACCELERATION),
            4 => position.add_alarm(Position::ALARM_BRAKING),
            5 => position.add_alarm(Position::ALARM_TEMPERATURE),
            _ => {}
        },
        "BO01" => {
            let value = java::char_at(data.context("missing alarm type")?, 0)?;
            position.add_alarm(decode_alarm(value as i32 - '0' as i32));
        }
        "ZC11" | "DW31" | "DW51" => position.add_alarm(Position::ALARM_MOVEMENT),
        "ZC12" | "DW32" | "DW52" => position.add_alarm(Position::ALARM_LOW_BATTERY),
        "ZC13" | "DW33" | "DW53" => position.add_alarm(Position::ALARM_POWER_CUT),
        "ZC15" | "DW35" | "DW55" => position.set(Position::KEY_IGNITION, true),
        "ZC16" | "DW36" | "DW56" => position.set(Position::KEY_IGNITION, false),
        "ZC29" | "DW42" | "DW62" => position.set(Position::KEY_IGNITION, true),
        "ZC17" | "DW37" | "DW57" => position.add_alarm(Position::ALARM_REMOVING),
        "ZC25" | "DW3E" | "DW5E" => position.add_alarm(Position::ALARM_SOS),
        "ZC26" | "DW3F" | "DW5F" => position.add_alarm(Position::ALARM_TAMPERING),
        "ZC27" | "DW40" | "DW60" => position.add_alarm(Position::ALARM_LOW_POWER),
        _ => {}
    }
    Ok(())
}

fn decode_battery_level(value: i32) -> Option<i32> {
    match value {
        6 => Some(100),
        5 => Some(80),
        4 => Some(50),
        3 => Some(20),
        2 => Some(10),
        _ => None,
    }
}

type DecodedPosition = Result<Option<Position>>;

/// A position for the device with an ID, or `None` if it's unknown.
fn position_for(ctx: &mut Context, id: &str) -> DecodedPosition {
    Ok(ctx.device_session(&[id])?.map(|session| ctx.new_position(&session)))
}

fn decode_battery(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_BATTERY, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    let battery_level = parser.next_int_or(0)?;
    if battery_level != 255 {
        position.set(Position::KEY_BATTERY_LEVEL, decode_battery_level(battery_level));
    }

    let battery = parser.next_int_or(0)?;
    if battery != 65535 {
        position.set(Position::KEY_BATTERY, battery as f64 / 100.0);
    }

    let power = parser.next_int_or(0)?;
    if power != 65535 {
        position.set(Position::KEY_POWER, power as f64 / 10.0);
    }

    Ok(Some(position))
}

fn decode_cell(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_CELL, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    let mut network = Network::new();
    for cell in java::split(parser.next_str()?, "\n") {
        let values = java::split(java::substring(cell, 1, java::len(cell) - 1)?, ",");
        let number = |index| java::parse_int(java::at(&values, index)?);
        network.add_cell_tower(CellTower::new(number(0)?, number(1)?, number(2)?, number(3)? as i64));
    }
    position.set_network(network);

    position.set(Position::KEY_ODOMETER, parser.next_long_radix_or(16, 0)?);

    Ok(Some(position))
}

fn decode_network(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_NETWORK, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    position.set_network(Network::from(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_hex_int_or(0)?,
        parser.next_hex_int_or(0)? as i64,
    )));

    Ok(Some(position))
}

fn decode_lbs_wifi(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_LBSWIFI, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    decode_type(&mut position, parser.next_str()?, Some("0"))?;

    ctx.last_location(&mut position, None);

    let mut network = Network::new();
    network.add_cell_tower(CellTower::new(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)? as i64,
    ));

    let wifi_count = parser.next_int_or(0)?;
    if parser.has_next() {
        let points = java::split(parser.next_str()?, ",");
        if points.len() as i64 == wifi_count as i64 {
            for point in points {
                let values = java::split(point, "*");
                network.add_wifi_access_point(WifiAccessPoint::with_channel(
                    java::at(&values, 0)?,
                    java::parse_int(java::at(&values, 1)?)?,
                    java::parse_int(java::at(&values, 2)?)?,
                ));
            }
        }
    }
    position.set_network(network);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    Ok(Some(position))
}

fn decode_command_result(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_COMMAND_RESULT, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set(Position::KEY_RESULT, parser.next());

    Ok(Some(position))
}

fn decode_vin(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_VIN, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_VIN, parser.next());

    Ok(Some(position))
}

fn decode_handshake(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_HANDSHAKE, sentence);
    if !parser.matches() {
        return Ok(None);
    }
    let Some(mut position) = position_for(ctx, parser.next_str()?)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_BATTERY_LEVEL, parser.next_hex_int()?);

    Ok(Some(position))
}

fn decode_bms(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let Some(mut position) = position_for(ctx, java::substring(sentence, 1, 13)?)? else { return Ok(None) };

    ctx.last_location(&mut position, None);

    let payload = java::substring(sentence, 1 + 12 + 4, java::len(sentence) - 1)?;
    if java::substring_from(sentence, 1 + 12)?.starts_with("BS50") {
        decode_bms_status(&mut position, payload)?;
    } else {
        decode_bms_values(&mut position, payload)?;
    }

    Ok(Some(position))
}

fn decode_bms_status(position: &mut Position, payload: &str) -> Result<()> {
    let mut buf = ByteBuf::from(data::parse_hex(payload)?);

    buf.read_unsigned_byte()?;
    buf.read_unsigned_byte()?;
    buf.read_unsigned_byte()?; // header

    let battery_count = buf.read_unsigned_byte()?;
    for i in 1..=24 {
        let voltage = buf.read_unsigned_short_le()?;
        if i <= battery_count {
            position.set(format!("battery{i}"), voltage as f64 / 1000.0);
        }
    }

    position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? == 0);
    position.set("current", buf.read_unsigned_short_le()? as f64 / 10.0);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 100.0);
    position.set(Position::KEY_ENERGY_LEVEL, buf.read_unsigned_byte()?);
    position.set("batteryOverheat", buf.read_unsigned_byte()? > 0);
    position.set("chargeProtection", buf.read_unsigned_byte()? > 0);
    position.set("dischargeProtection", buf.read_unsigned_byte()? > 0);
    buf.read_unsigned_byte()?; // drop line
    buf.read_unsigned_byte()?; // balanced
    position.set("cycles", buf.read_unsigned_short_le()?);
    position.set("faultAlarm", buf.read_unsigned_byte()?);

    buf.skip_bytes(6)?;

    let temperature_count = buf.read_unsigned_byte()?;
    position.set("powerTemp", buf.read_unsigned_byte()? - 40);
    position.set("equilibriumTemp", buf.read_unsigned_byte()? - 40);
    for i in 1..=7 {
        let temperature = buf.read_unsigned_byte()? - 40;
        if i <= temperature_count {
            position.set(format!("batteryTemp{i}"), temperature);
        }
    }

    position.set("calibrationCapacity", buf.read_unsigned_short_le()? as f64 / 100.0);
    position.set("dischargeCapacity", buf.read_unsigned_int_le()?);

    Ok(())
}

fn decode_bms_values(position: &mut Position, payload: &str) -> Result<()> {
    for value in java::split(payload, ",") {
        let pair = java::split(value, ":");
        let key = java::parse_int_radix(java::at(&pair, 0)?, 16)?;
        let mut buf = ByteBuf::from(data::parse_hex(java::at(&pair, 1)?)?);
        match key {
            0x90 => {
                position.set("cumulativeVoltage", buf.read_unsigned_short_le()? as f64 / 10.0);
                position.set("gatherVoltage", buf.read_unsigned_short_le()? as f64 / 10.0);
                position.set("current", (buf.read_unsigned_short_le()? - 30000) as f64 / 10.0);
                position.set(Position::KEY_ENERGY_LEVEL, buf.read_unsigned_short_le()? as f64 / 10.0);
            }
            0x91 => {
                position.set("maxCellVoltage", buf.read_unsigned_short_le()? as f64 / 1000.0);
                position.set("maxCellVoltageCount", buf.read_unsigned_byte()?);
                position.set("minCellVoltage", buf.read_unsigned_short_le()? as f64 / 1000.0);
                position.set("minCellVoltageCount", buf.read_unsigned_byte()?);
            }
            0x92 => {
                position.set("maxTemp", buf.read_unsigned_byte()? - 40);
                position.set("maxTempCount", buf.read_unsigned_byte()?);
                position.set("minTemp", buf.read_unsigned_byte()? - 40);
                position.set("minTempCount", buf.read_unsigned_byte()?);
            }
            0x96 => {
                buf.read_unsigned_byte()?; // frame
                while buf.is_readable() {
                    position.set(format!("cellTemp{}", buf.reader_index()), buf.read_unsigned_byte()? - 40);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

struct Tk103Decoder {
    decode_low: bool,
}

impl Tk103Decoder {
    fn new(config: &Config) -> Self {
        Self { decode_low: config.get_bool(&keys::PROTOCOL_DECODE_LOW.with_prefix("tk103")) }
    }

    fn decode_location(&self, ctx: &mut Context, sentence: &str) -> DecodedPosition {
        let mut parser = Parser::new(&PATTERN, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut id = None;
        let mut alternative = false;
        if parser.has_next() {
            id = parser.next();
        }
        if parser.has_next() {
            id = parser.next();
            alternative = true;
        }
        let Some(mut position) = position_for(ctx, id.context("missing device id")?)? else { return Ok(None) };

        let kind = parser.next_str()?;
        let mut data = None;
        if parser.has_next() {
            data = parser.next();
        }
        if parser.has_next() {
            data = parser.next();
        }
        decode_type(&mut position, kind, data)?;

        let date = [parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?];
        let date_builder = if alternative {
            DateBuilder::new().set_date_reverse(date[0], date[1], date[2])
        } else {
            DateBuilder::new().set_date(date[0], date[1], date[2])
        };

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;

        position.set_speed(ctx.convert_speed(parser.next_double_or(0.0)?, "kmh"));

        let time = [parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?];
        position.set_time(date_builder.set_time(time[0], time[1], time[2]).get_date());

        for _ in 0..2 {
            if let Some(course) = parser.next_double()? {
                position.set_course(course);
            }
        }

        if parser.has_next_n(7) {
            position.set(Position::KEY_CHARGE, parser.next_int_or(0)? == 0);
            position.set(Position::KEY_IGNITION, parser.next_int_or(0)? == 1);

            let mut set_bit = |key: &str, mask: i32, index: i32, always: bool| {
                let value = bits::check(mask, index);
                if always || value {
                    position.set(key, i32::from(value));
                }
            };

            let mask1 = parser.next_hex_int_or(0)?;
            set_bit(&format!("{}2", Position::PREFIX_IN), mask1, 0, true);
            set_bit("panic", mask1, 1, true);
            set_bit(&format!("{}2", Position::PREFIX_OUT), mask1, 2, true);
            set_bit(Position::KEY_BLOCKED, mask1, 3, self.decode_low);

            let mask2 = parser.next_hex_int_or(0)?;
            for i in 0..3 {
                set_bit(&format!("hs{}", 3 - i), mask2, i, self.decode_low);
            }
            set_bit(Position::KEY_DOOR, mask2, 3, self.decode_low);

            let mask3 = parser.next_hex_int_or(0)?;
            for i in 1..=3 {
                set_bit(&format!("ls{}", 3 - i + 1), mask3, i, self.decode_low);
            }

            position.set(Position::KEY_FUEL, parser.next_hex_int()?);
            position.set(Position::KEY_ODOMETER, parser.next_long_radix_or(16, 0)?);
        }

        if let Some(course) = parser.next_double()? {
            position.set_course(course);
        }

        position.set(format!("{}1", Position::PREFIX_TEMP), parser.next_double()?);

        Ok(Some(position))
    }
}

impl ProtocolDecoder for Tk103Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if ctx.has_channel() {
            let id = java::substring(&sentence, 1, 13)?;
            match java::substring(&sentence, 13, 17)? {
                "BP00" => ctx.write(format!("({id}AP01HSO)")),
                "BP05" => ctx.write(format!("({id}AP05)")),
                _ => {}
            }
        }

        let follows = |c: char| sentence.find(c).is_some_and(|index| index > 0);
        let position = if follows('{') && follows('}') {
            decode_cell(ctx, &sentence)
        } else if sentence.contains("ZC20") {
            decode_battery(ctx, &sentence)
        } else if sentence.contains("BZ00") {
            decode_network(ctx, &sentence)
        } else if sentence.contains("ZC03") {
            decode_command_result(ctx, &sentence)
        } else if sentence.contains("DW5") {
            decode_lbs_wifi(ctx, &sentence)
        } else if sentence.contains("BV00") {
            decode_vin(ctx, &sentence)
        } else if sentence.contains("BS50") || sentence.contains("BS51") {
            decode_bms(ctx, &sentence)
        } else if sentence.contains("BP00") {
            decode_handshake(ctx, &sentence)
        } else {
            self.decode_location(ctx, &sentence)
        };
        Ok(position?.map(|position| vec![position]))
    }
}

/// Java `getInteger(key)`: text that isn't a number is an error, so no wrong command goes out.
/// `Command::get_i32` returns 0 for it.
pub(crate) fn integer(command: &Command, key: &str) -> Result<i32> {
    match command.attributes.get(key) {
        None => Ok(0),
        Some(value) if value.is_number() => Ok(value.as_i32().unwrap_or_default()),
        Some(value) => java::parse_int(&value.to_string()),
    }
}

struct Tk103Encoder {
    force_alternative: bool,
}

fn encode_alternative(command: &Command) -> Result<Option<String>> {
    let switch = |on: &str, off: &str| if command.get_bool(Command::KEY_ENABLE) { on } else { off }.to_owned();
    let content = match command.kind.as_str() {
        Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
        Command::TYPE_GET_VERSION => "*about*".to_owned(),
        Command::TYPE_POWER_OFF => "*turnoff*".to_owned(),
        Command::TYPE_REBOOT_DEVICE => "88888888".to_owned(),
        Command::TYPE_POSITION_SINGLE => "*getposl*".to_owned(),
        Command::TYPE_POSITION_PERIODIC => "*routetrack*99*".to_owned(),
        Command::TYPE_POSITION_STOP => "*routetrackoff*".to_owned(),
        Command::TYPE_GET_DEVICE_STATUS => "*status*".to_owned(),
        Command::TYPE_IDENTIFICATION => "999999".to_owned(),
        Command::TYPE_MODE_DEEP_SLEEP => switch("*sleep*2*", "*sleepoff*"),
        Command::TYPE_MODE_POWER_SAVING => switch("*sleepv*", "*sleepoff*"),
        Command::TYPE_ALARM_SOS => switch("*soson*", "*sosoff*"),
        Command::TYPE_SET_CONNECTION => {
            let server = command.get_string(Command::KEY_SERVER).context("missing server")?.replace('.', "*");
            format!("*setip*{server}*{}*", command.text(Command::KEY_PORT))
        }
        Command::TYPE_SOS_NUMBER => {
            format!("*master*{}*{}*", command.text(Command::KEY_DEVICE_PASSWORD), command.text(Command::KEY_PHONE))
        }
        _ => return Ok(None),
    };
    Ok(Some(format!("[begin]sms2,{content},[end]")))
}

fn encode_standard(id: &str, command: &Command) -> Result<Option<String>> {
    let content = match command.kind.as_str() {
        Command::TYPE_CUSTOM => command.text(Command::KEY_DATA),
        Command::TYPE_GET_VERSION => "AP07".to_owned(),
        Command::TYPE_REBOOT_DEVICE => "AT00".to_owned(),
        Command::TYPE_SET_ODOMETER => "AX01".to_owned(),
        Command::TYPE_POSITION_SINGLE => "AP00".to_owned(),
        Command::TYPE_POSITION_PERIODIC => format!("AR00{:04X}0000", integer(command, Command::KEY_FREQUENCY)?),
        Command::TYPE_POSITION_STOP => "AR0000000000".to_owned(),
        Command::TYPE_ENGINE_STOP => "AV010".to_owned(),
        Command::TYPE_ENGINE_RESUME => "AV011".to_owned(),
        Command::TYPE_OUTPUT_CONTROL => format!("AV00{}", command.text(Command::KEY_DATA)),
        _ => return Ok(None),
    };
    Ok(Some(format!("({id}{content})")))
}

impl ProtocolEncoder for Tk103Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let alternative = ctx.lookup_bool(&keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol()), command.device_id);

        ctx.init_device_password(command, "123456");

        let text = if alternative || self.force_alternative {
            encode_alternative(command)?
        } else {
            encode_standard(&ctx.unique_id(command.device_id)?, command)?
        };
        Ok(text.map(Message::from))
    }
}

fleet_core::protocol_test!("tk103", |pipeline, class, args| match class {
    "Tk103FrameDecoder" => {
        pipeline.frame(Tk103FrameDecoder);
    }
    "Tk103ProtocolDecoder" => {
        pipeline.decoder(Tk103Decoder::new(&Config::new()));
    }
    "Tk103ProtocolEncoder" => {
        pipeline.encoder(Tk103Encoder { force_alternative: args.bool(0) });
    }
    other => panic!("{other}"),
});
