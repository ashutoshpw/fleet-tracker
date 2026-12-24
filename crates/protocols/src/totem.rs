// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2023 Anton Tananaev (anton@traccar.org),
// Copyright 2015 Irving Gonzalez, Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

const COMMANDS: &[&str] = &[
    Command::TYPE_CUSTOM,
    Command::TYPE_REBOOT_DEVICE,
    Command::TYPE_FACTORY_RESET,
    Command::TYPE_GET_VERSION,
    Command::TYPE_POSITION_SINGLE,
    Command::TYPE_ENGINE_RESUME,
    Command::TYPE_ENGINE_STOP,
];

pub fn protocol() -> Protocol {
    Protocol::new("totem").data_commands(COMMANDS).text_encoder(|| TotemSmsEncoder).text_commands(COMMANDS).tcp(
        |pipeline, _config| {
            pipeline
                .frame(TotemFrameDecoder)
                .string_encoder()
                .string_decoder()
                .encoder(TotemEncoder)
                .decoder(TotemDecoder);
        },
    )
}

struct TotemFrameDecoder;

impl FrameDecoder for TotemFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let begin = buf.index_of_bytes(b"$$", buf.reader_index(), buf.writer_index());
        if begin == -1 {
            return Ok(None);
        }
        buf.set_reader_index(begin)?;

        let length_index = begin + 2;
        let length = if buf.get_byte(length_index)? == b'0' as i32 {
            java::parse_int(&buf.get_string(length_index, 4)?)?
        } else {
            java::parse_int_radix(&buf.get_string(length_index, 2)?, 16)?
        };

        if length <= buf.readable_bytes() { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

static PATTERN1: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("xx") // length
        .number("(d+)|") // imei
        .expression("(..)") // alarm
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).d+,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.d+),([NS]),") // latitude
        .number("(d+)(dd.d+),([EW]),") // longitude
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .expression("[^*]*")
        .text("*")
        .number("xx|") // checksum
        .number("(d+.d+)|") // pdop
        .number("(d+.d+)|") // hdop
        .number("(d+.d+)|") // vdop
        .number("(d+)|") // io status
        .number("d+|") // battery time
        .number("d") // charged
        .number("(ddd)") // battery
        .number("(dddd)|") // power
        .number("(d+)|")
        .optional() // adc
        .number("x*(xxxx)") // lac
        .number("(xxxx)|") // cid
        .number("(d+)|") // temperature
        .number("(d+.d+)|") // odometer
        .number("d+|") // serial number
        .any()
        .number("xxxx") // checksum
        .any()
        .compile()
});

static PATTERN2: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("xx") // length
        .number("(d+)|") // imei
        .expression("(..)") // alarm type
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)|") // time (hhmmss)
        .expression("([AV])|") // validity
        .number("(d+)(dd.d+)|") // latitude
        .expression("([NS])|")
        .number("(d+)(dd.d+)|") // longitude
        .expression("([EW])|")
        .number("(d+.d+)?|") // speed
        .number("(d+)?|") // course
        .number("(d+.d+)|") // hdop
        .number("(d+)|") // io status
        .number("d") // charged
        .number("(dd)") // battery
        .number("(dd)|") // external power
        .number("(d+)|") // adc
        .number("(xxxx)") // lac
        .number("(xxxx)|") // cid
        .number("(d+)|") // temperature
        .number("(d+.d+)|") // odometer
        .number("d+|") // serial number
        .number("xxxx") // checksum
        .any()
        .compile()
});

static PATTERN3: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("xx") // length
        .number("(d+)|") // imei
        .expression("(..)") // alarm type
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(xxxx)") // io status
        .expression("[01]") // charging
        .number("(dd)") // battery
        .number("(dd)") // external power
        .number("(dddd)") // adc 1
        .number("(dddd)") // adc 2
        .number("(ddd)") // temperature 1
        .number("(ddd)") // temperature 2
        .number("(xxxx)") // lac
        .number("(xxxx)") // cid
        .expression("([AV])") // validity
        .number("(dd)") // satellites
        .number("(ddd)") // course
        .number("(ddd)") // speed
        .number("(dd.d)") // pdop
        .number("(d{7})") // odometer
        .number("(dd)(dd.dddd)([NS])") // latitude
        .number("(ddd)(dd.dddd)([EW])") // longitude
        .number("dddd") // serial number
        .number("xxxx") // checksum
        .any()
        .compile()
});

static PATTERN4: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("dddd") // length
        .number("xx") // type
        .number("(d+)|") // imei
        .number("(x{8})") // status
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .group_begin()
        .number("(dd)") // battery
        .number("(dd)") // external power
        .or()
        .number("(ddd)") // battery
        .group_end()
        .number("(dddd)") // adc 1
        .group_begin()
        .group_begin()
        .number("(dddd)") // adc 2
        .number("(dddd)") // adc 3
        .number("(dddd)") // adc 4
        .group_end_with("?")
        .number("(dddd)") // temperature 1
        .number("(dddd)?") // temperature 2
        .group_end_with("?")
        .number("(xxxx)") // lac
        .number("(xxxx)") // cid
        .group_begin()
        .number("(dd)") // mcc
        .number("(ddd)") // mnc
        .group_end_with("?")
        .number("(dd)") // satellites
        .number("(dd)") // gsm (rssi)
        .number("(ddd)") // course
        .number("(ddd)") // speed
        .number("(dd.d)") // hdop
        .number("(d{7})") // odometer
        .number("(dd)(dd.dddd)([NS])") // latitude
        .number("(ddd)(dd.dddd)([EW])") // longitude
        .number("dddd")
        .optional() // temperature
        .number("dddd") // serial number
        .number("xx") // checksum
        .any()
        .compile()
});

static PATTERN_E2: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("dddd") // length
        .number("xx") // type
        .number("(d+)|") // imei
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .expression("(.+)") // rfid
        .number("|xx") // checksum
        .any()
        .compile()
});

static PATTERN_E5: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$$") // header
        .number("dddd") // length
        .number("xx") // type
        .number("(d+)|") // imei
        .number("(dd)(dd)(dd)") // date (yymmdd)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // longitude
        .number("(-?d+.d+),") // latitude
        .expression("[^,]*,") // obd version
        .number("(d+),") // odometer
        .number("(d+),") // fuel used
        .number("(d+),") // fuel consumption
        .number("(d+),") // power
        .number("(d+),") // rpm
        .number("(d+),") // speed
        .number("(d+),") // intake flow
        .number("(d+),") // intake pressure
        .number("(d+),") // coolant temperature
        .number("(d+),") // intake temperature
        .number("(d+),") // engine load
        .number("(d+),") // throttle
        .number("(d+),") // fuel
        .number("|xx") // checksum
        .any()
        .compile()
});

fn decode_alarm123(value: i32) -> Option<&'static str> {
    match value {
        0x01 => Some(Position::ALARM_SOS),
        0x10 => Some(Position::ALARM_LOW_BATTERY),
        0x11 => Some(Position::ALARM_OVERSPEED),
        0x30 => Some(Position::ALARM_PARKING),
        0x42 => Some(Position::ALARM_GEOFENCE_EXIT),
        0x43 => Some(Position::ALARM_GEOFENCE_ENTER),
        _ => None,
    }
}

fn decode_alarm4(value: i32) -> Option<&'static str> {
    match value {
        0x01 => Some(Position::ALARM_SOS),
        0x02 => Some(Position::ALARM_OVERSPEED),
        0x04 => Some(Position::ALARM_GEOFENCE_EXIT),
        0x05 => Some(Position::ALARM_GEOFENCE_ENTER),
        0x06 => Some(Position::ALARM_TOW),
        0x07 => Some(Position::ALARM_GPS_ANTENNA_CUT),
        0x10 => Some(Position::ALARM_POWER_CUT),
        0x11 => Some(Position::ALARM_POWER_RESTORED),
        0x12 => Some(Position::ALARM_LOW_POWER),
        0x13 => Some(Position::ALARM_LOW_BATTERY),
        0x40 => Some(Position::ALARM_VIBRATION),
        0x41 => Some(Position::ALARM_IDLE),
        0x42 => Some(Position::ALARM_ACCELERATION),
        0x43 => Some(Position::ALARM_BRAKING),
        _ => None,
    }
}

/// A cell of the network set in the server's configuration. Java `CellTower.fromLacCid`.
fn configured_cell(ctx: &Context, lac: i32, cid: i32) -> CellTower {
    let config = ctx.config();
    CellTower::new(config.get_i32(&keys::GEOLOCATION_MCC), config.get_i32(&keys::GEOLOCATION_MNC), lac, cid as i64)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Rmc,
    Plain,
}

struct TotemDecoder;

type DecodedPosition = Result<Option<Position>>;

fn start_position(ctx: &mut Context, parser: &mut Parser<'_>) -> DecodedPosition {
    let session = ctx.device_session(&[parser.next_str()?])?;
    Ok(session.map(|session| ctx.new_position(&session)))
}

fn decode12(ctx: &mut Context, sentence: &str, format: Format) -> DecodedPosition {
    let pattern = if format == Format::Rmc { &PATTERN1 } else { &PATTERN2 };
    let mut parser = Parser::new(pattern, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = start_position(ctx, &mut parser)? else { return Ok(None) };

    if parser.has_next() {
        position.add_alarm(decode_alarm123(java::parse_int_radix(parser.next_str()?, 16)?));
    }

    let mut date = [0; 3];
    if format == Format::Plain {
        date = [parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?];
    }
    let builder = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    if format == Format::Rmc {
        date = [parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?];
    }
    let [day, month, year] = date;
    if year == 0 {
        return Ok(None); // ignore invalid data
    }
    position.set_time(builder.set_date(year, month, day).get_date());

    if format == Format::Rmc {
        position.set(Position::KEY_PDOP, parser.next_double()?);
        position.set(Position::KEY_HDOP, parser.next_double()?);
        position.set(Position::KEY_VDOP, parser.next_double()?);
    } else {
        position.set(Position::KEY_HDOP, parser.next_double()?);
    }

    let io = parser.next_bin_int_or(0)?;
    position.set(Position::KEY_STATUS, io);
    if format == Format::Rmc {
        position.add_alarm(bits::check(io, 0).then_some(Position::ALARM_SOS));
        position.set(format!("{}3", Position::PREFIX_IN), bits::check(io, 4));
        position.set(format!("{}4", Position::PREFIX_IN), bits::check(io, 5));
        position.set(format!("{}1", Position::PREFIX_IN), bits::check(io, 6));
        position.set(format!("{}2", Position::PREFIX_IN), bits::check(io, 7));
        position.set(format!("{}1", Position::PREFIX_OUT), bits::check(io, 8));
        position.set(format!("{}2", Position::PREFIX_OUT), bits::check(io, 9));
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 100.0);
    } else {
        position.set(Position::KEY_ANTENNA, bits::check(io, 0));
        position.set(Position::KEY_CHARGE, bits::check(io, 1));
        for i in 1..=6 {
            position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(io, 1 + i));
        }
        for i in 1..=4 {
            position.set(format!("{}{i}", Position::PREFIX_OUT), bits::check(io, 7 + i));
        }
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 10.0);
    }

    position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next());

    let lac = parser.next_hex_int_or(0)?;
    let cid = parser.next_hex_int_or(0)?;
    if lac != 0 && cid != 0 {
        position.set_network(Network::from(configured_cell(ctx, lac, cid)));
    }

    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());
    position.set(Position::KEY_ODOMETER, parser.next_double_or(0.0)? * 1000.0);

    Ok(Some(position))
}

fn decode3(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN3, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = start_position(ctx, &mut parser)? else { return Ok(None) };

    if parser.has_next() {
        position.add_alarm(decode_alarm123(java::parse_int_radix(parser.next_str()?, 16)?));
    }

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set(format!("{}1", Position::PREFIX_IO), parser.next());
    position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 10.0);
    position.set(Position::KEY_POWER, parser.next_double_or(0.0)?);
    position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}2", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());
    position.set(format!("{}2", Position::PREFIX_TEMP), parser.next());

    let lac = parser.next_hex_int_or(0)?;
    let cid = parser.next_hex_int_or(0)?;
    position.set_network(Network::from(configured_cell(ctx, lac, cid)));

    position.set_valid(parser.next_str()? == "A");
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set_course(parser.next_double_or(0.0)?);
    position.set_speed(parser.next_double_or(0.0)?);
    position.set(Position::KEY_PDOP, parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_int_or(0)? * 1000);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    Ok(Some(position))
}

fn decode4(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let kind = java::parse_int_radix(java::substring(sentence, 6, 8)?, 16)?;

    match kind {
        0xE2 => return decode_e2(ctx, sentence),
        0xE5 => return decode_e5(ctx, sentence),
        _ => {}
    }

    let mut parser = Parser::new(&PATTERN4, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = start_position(ctx, &mut parser)? else { return Ok(None) };

    position.add_alarm(decode_alarm4(kind));

    let status = parser.next_hex_long()?.context("missing status")?;

    position.add_alarm(bits::check(status, 32 - 1).then_some(Position::ALARM_SOS));
    position.set(Position::KEY_IGNITION, bits::check(status, 32 - 2));
    position.add_alarm(bits::check(status, 32 - 3).then_some(Position::ALARM_OVERSPEED));
    position.set(Position::KEY_CHARGE, bits::check(status, 32 - 4));
    position.add_alarm(bits::check(status, 32 - 5).then_some(Position::ALARM_GEOFENCE_EXIT));
    position.add_alarm(bits::check(status, 32 - 6).then_some(Position::ALARM_GEOFENCE_ENTER));
    position.add_alarm(bits::check(status, 32 - 7).then_some(Position::ALARM_GPS_ANTENNA_CUT));
    position.set(format!("{}1", Position::PREFIX_OUT), bits::check(status, 32 - 9));
    position.set(format!("{}2", Position::PREFIX_OUT), bits::check(status, 32 - 10));
    position.set(format!("{}3", Position::PREFIX_OUT), bits::check(status, 32 - 11));
    position.set(Position::KEY_STATUS, status); // see https://github.com/traccar/traccar/pull/4762

    position.set_time(parser.next_date_time()?);

    if parser.has_next_n(2) {
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 10.0);
        position.set(Position::KEY_POWER, parser.next_double()?);
    }
    if parser.has_next() {
        position.set(Position::KEY_BATTERY, parser.next_double_or(0.0)? / 100.0);
    }

    position.set(format!("{}1", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}2", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}3", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}4", Position::PREFIX_ADC), parser.next());
    position.set(format!("{}1", Position::PREFIX_TEMP), parser.next());

    if parser.has_next() {
        position.set(format!("{}2", Position::PREFIX_TEMP), parser.next());
        position.set_valid(bits::check(status, 32 - 20));
    } else {
        position.set_valid(bits::check(status, 32 - 18));
    }

    let lac = parser.next_hex_int_or(0)?;
    let cid = parser.next_hex_int_or(0)?;
    let mut tower = if parser.has_next_n(2) {
        let mnc = parser.next_int_or(0)?;
        let mcc = parser.next_int_or(0)?;
        CellTower::new(mcc, mnc, lac, cid as i64)
    } else {
        configured_cell(ctx, lac, cid)
    };
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    tower.set_signal_strength(parser.next_int()?);
    position.set_network(Network::from(tower));

    position.set_course(parser.next_double_or(0.0)?);
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set(Position::KEY_HDOP, parser.next_double()?);
    position.set(Position::KEY_ODOMETER, parser.next_int_or(0)? * 1000);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    Ok(Some(position))
}

fn decode_e2(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_E2, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = start_position(ctx, &mut parser)? else { return Ok(None) };

    position.set_valid(true);
    position.set_time(parser.next_date_time()?);
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_latitude(parser.next_double_or(0.0)?)?;

    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    Ok(Some(position))
}

fn decode_e5(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_E5, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(mut position) = start_position(ctx, &mut parser)? else { return Ok(None) };

    position.set_valid(true);
    position.set_time(parser.next_date_time()?);
    // The order differs from the pattern's comments and from E2 in Traccar too.
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;

    position.set(Position::KEY_ODOMETER, parser.next_long()?);
    position.set(Position::KEY_FUEL_USED, parser.next_int()?);
    position.set(Position::KEY_FUEL_CONSUMPTION, parser.next_int()?);
    position.set(Position::KEY_POWER, parser.next_int_or(0)? as f64 / 1000.0);
    position.set(Position::KEY_RPM, parser.next_int()?);
    position.set(Position::KEY_OBD_SPEED, parser.next_int()?);
    parser.next_int()?; // intake flow
    parser.next_int()?; // intake pressure
    position.set(Position::KEY_COOLANT_TEMP, parser.next_int()?);
    position.set("intakeTemp", parser.next_int()?);
    position.set(Position::KEY_ENGINE_LOAD, parser.next_int()?);
    position.set(Position::KEY_THROTTLE, parser.next_int()?);
    position.set(Position::KEY_FUEL, parser.next_int()?);

    Ok(Some(position))
}

/// Two hex digits over the text as ASCII bytes.
fn xor_hex(text: &str) -> String {
    format!("{:02X}", checksum::xor(ByteBuf::from(text).as_slice()) as u8)
}

impl ProtocolDecoder for TotemDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let new_format = java::char_at(&sentence, 2)? == '0';

        let position = if new_format {
            decode4(ctx, &sentence)?
        } else if sentence.contains("$GPRMC") {
            decode12(ctx, &sentence, Format::Rmc)?
        } else if sentence.matches('|').count() > 1 {
            decode12(ctx, &sentence, Format::Plain)?
        } else {
            decode3(ctx, &sentence)?
        };

        if ctx.has_channel() {
            if new_format {
                let length = java::len(&sentence);
                let mut response = format!("$$0014AA{}", java::substring(&sentence, length - 6, length - 2)?);
                response.push_str(&xor_hex(&response));
                ctx.write(response);
            } else {
                ctx.write("ACK OK\r\n");
            }
        }

        Ok(position.map(|position| vec![position]))
    }
}

fn format_content(command: &Command) -> Option<String> {
    let password = command.get_string_or(Command::KEY_DEVICE_PASSWORD, "null");
    match command.kind.as_str() {
        Command::TYPE_CUSTOM => Some(format!("{password},{}", command.get_string_or(Command::KEY_DATA, "null"))),
        Command::TYPE_REBOOT_DEVICE => Some(format!("{password},006")),
        Command::TYPE_FACTORY_RESET => Some(format!("{password},007")),
        Command::TYPE_GET_VERSION => Some(format!("{password},056")),
        Command::TYPE_POSITION_SINGLE => Some(format!("{password},012")),
        // Assuming PIN 8 (Output C) is the power wire, like manual says, but it can be PIN 5,7,8
        Command::TYPE_ENGINE_STOP => Some(format!("{password},025,C,1")),
        Command::TYPE_ENGINE_RESUME => Some(format!("{password},025,C,0")),
        _ => None,
    }
}

struct TotemEncoder;

impl ProtocolEncoder for TotemEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "000000");

        let content = format_content(command).context("unsupported command")?;
        let mut message = format!("$${:04}CF{content}", 10 + ByteBuf::from(content.as_str()).readable_bytes());
        message.push_str(&xor_hex(&message));
        Ok(Some(message.into()))
    }
}

struct TotemSmsEncoder;

impl ProtocolEncoder for TotemSmsEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        ctx.init_device_password(command, "000000");

        Ok(format_content(command).map(|content| format!("*{content}#").into()))
    }
}

fleet_core::protocol_test!("totem", |pipeline, class, _args| match class {
    "TotemFrameDecoder" => {
        pipeline.frame(TotemFrameDecoder);
    }
    "TotemProtocolDecoder" => {
        pipeline.decoder(TotemDecoder);
    }
    "TotemProtocolEncoder" => {
        pipeline.encoder(TotemEncoder);
    }
    "TotemProtocolSmsEncoder" => {
        pipeline.encoder(TotemSmsEncoder);
    }
    other => panic!("{other}"),
});
