// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("watch")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_SINGLE,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_SOS_NUMBER,
            Command::TYPE_ALARM_SOS,
            Command::TYPE_ALARM_BATTERY,
            Command::TYPE_REBOOT_DEVICE,
            Command::TYPE_POWER_OFF,
            Command::TYPE_ALARM_REMOVE,
            Command::TYPE_SILENCE_TIME,
            Command::TYPE_ALARM_CLOCK,
            Command::TYPE_SET_PHONEBOOK,
            Command::TYPE_MESSAGE,
            Command::TYPE_VOICE_MESSAGE,
            Command::TYPE_SET_TIMEZONE,
            Command::TYPE_SET_INDICATOR,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(WatchFrameDecoder).encoder(WatchEncoder).decoder(WatchDecoder);
        })
}

struct WatchFrameDecoder;

impl FrameDecoder for WatchFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let mut brackets = 0;
        let mut end = None;
        for (i, b) in buf.as_slice().iter().enumerate() {
            match b {
                b'[' => brackets += 1,
                b']' => brackets -= 1,
                _ => {}
            }
            if brackets == 0 && i > 0 {
                end = Some(buf.reader_index() + i as i32 + 1);
                break;
            }
        }
        let Some(end) = end else { return Ok(None) };

        let mut frame = ByteBuf::new();
        while buf.reader_index() < end {
            let mut b = buf.read_unsigned_byte()?;
            if b == b'}' as i32 {
                b = match buf.read_unsigned_byte()? {
                    0x01 => b'}',
                    0x02 => b'[',
                    0x03 => b']',
                    0x04 => b',',
                    0x05 => b'*',
                    other => bail!("unexpected byte at {}: 0x{other:02x}", buf.reader_index() - 1),
                } as i32;
            }
            frame.write_byte(b);
        }
        Ok(Some(frame))
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

static PATTERN_POSITION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number(" *(-?d+.?d*),") // latitude
        .expression("([NS])?,")
        .number(" *(-?d+.?d*),") // longitude
        .expression("([EW])?,")
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(-?d+.?d*),") // altitude
        .number("(d+),") // satellites
        .number("(d+),") // rssi
        .number("(d+),") // battery
        .number("(d+),") // steps
        .number("d+,") // tumbles
        .number("(x+),") // status
        .expression("(.*)") // cell and wifi
        .compile()
});

/// What the encoder needs to know from the device's messages.
#[derive(Default)]
struct WatchState {
    has_index: bool,
    manufacturer: Option<String>,
}

/// The parts of a message's header that replies repeat.
struct Header {
    manufacturer: String,
    id: String,
    index: Option<String>,
}

impl Header {
    fn send_response(&self, ctx: &mut Context, content: &str) {
        let Self { manufacturer, id, index } = self;
        let length = java::len(content);
        let response = match index {
            Some(index) => format!("[{manufacturer}*{id}*{index}*{length:04x}*{content}]"),
            None => format!("[{manufacturer}*{id}*{length:04x}*{content}]"),
        };
        ctx.write(ByteBuf::from(response.as_str()));
    }
}

fn decode_alarm(status: i32) -> Option<&'static str> {
    const ALARMS: [(i32, &str); 11] = [
        (0, Position::ALARM_LOW_BATTERY),
        (1, Position::ALARM_GEOFENCE_EXIT),
        (2, Position::ALARM_GEOFENCE_ENTER),
        (14, Position::ALARM_POWER_CUT),
        (16, Position::ALARM_SOS),
        (17, Position::ALARM_LOW_BATTERY),
        (18, Position::ALARM_GEOFENCE_EXIT),
        (19, Position::ALARM_GEOFENCE_ENTER),
        (20, Position::ALARM_REMOVING),
        (21, Position::ALARM_FALL_DOWN),
        (22, Position::ALARM_FALL_DOWN),
    ];
    ALARMS.iter().find(|(bit, _)| bits::check(status, *bit)).map(|(_, alarm)| *alarm)
}

/// Lac and cell codes are hexadecimal only when they contain a letter.
fn parse_cell_code(value: &str) -> Result<i32> {
    java::parse_int_radix(value, if text::contains_hex(value) { 16 } else { 10 })
}

fn decode_network(values: &[&str]) -> Result<Network> {
    let mut network = Network::new();
    let mut index = 0;
    let mut next = || {
        index += 1;
        java::at(values, index - 1)
    };

    let cell_count = java::parse_int(next()?)?;
    if cell_count > 0 {
        next()?; // timing advance
        // Traccar doesn't move past an empty country or network code.
        let mut code = next()?;
        let mut mcc = 0;
        if !code.is_empty() {
            mcc = java::parse_int(code)?;
            code = next()?;
        }
        let mut mnc = 0;
        if !code.is_empty() {
            mnc = java::parse_int(code)?;
            code = next()?;
        }

        for i in 0..cell_count {
            let lac = parse_cell_code(if i == 0 { code } else { next()? })?;
            let cid = parse_cell_code(next()?)?;
            let rssi = next()?;
            network.add_cell_tower(if rssi.is_empty() {
                CellTower::new(mcc, mnc, lac, cid as i64)
            } else {
                CellTower::with_signal(mcc, mnc, lac, cid as i64, java::parse_int(rssi)?)
            });
        }
    }

    if let Some(wifi_count) = next().ok().filter(|count| !count.is_empty()) {
        for _ in 0..java::parse_int(wifi_count)? {
            next().ok(); // wifi name
            let mac_address = next()?;
            let rssi = next()?;
            if !mac_address.is_empty() && mac_address != "0" && !rssi.is_empty() {
                network.add_wifi_access_point(WifiAccessPoint::new(mac_address, java::parse_int(rssi)?));
            }
        }
    }

    Ok(network)
}

fn decode_position(ctx: &Context, session: &DeviceSession, data: &str) -> Result<Option<Position>> {
    let mut parser = Parser::new(&PATTERN_POSITION, data);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);
    position.set_altitude(parser.next_double_or(0.0)?);

    position.set(Position::KEY_SATELLITES, parser.next_int_or(0)?);
    position.set(Position::KEY_RSSI, parser.next_int_or(0)?);
    position.set(Position::KEY_BATTERY_LEVEL, parser.next_int_or(0)?);

    position.set(Position::KEY_STEPS, parser.next_int_or(0)?);

    let status = parser.next_hex_int_or(0)?;
    position.add_alarm(decode_alarm(status));
    if bits::check(status, 4) {
        position.set(Position::KEY_MOTION, true);
    }

    let values = java::split(parser.next_str()?, ",");
    if values.len() < 4 || !text::contains_hex(java::at(&values, 3)?) {
        let network = decode_network(&values)?;
        if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
            position.set_network(network);
        }
    }

    Ok(Some(position))
}

fn is_health(kind: &str) -> bool {
    ["PULSE", "HEART", "BLOOD", "BPHRT", "TEMP", "btemp2", "oxygen"].iter().any(|name| kind.eq_ignore_ascii_case(name))
}

fn decode_health(position: &mut Position, kind: &str, data: &str) -> Result<()> {
    let values = java::split(data, ",");
    match kind.to_ascii_lowercase().as_str() {
        "temp" => {
            position.set(format!("{}1", Position::PREFIX_TEMP), java::parse_double(java::at(&values, 0)?)?);
        }
        "btemp2" => {
            if java::parse_int(java::at(&values, 0)?)? > 0 {
                position.set(format!("{}1", Position::PREFIX_TEMP), java::parse_double(java::at(&values, 1)?)?);
            }
        }
        "oxygen" => position.set("bloodOxygen", java::parse_int(java::at(&values, 1)?)?),
        name => {
            let mut index = 0;
            if name == "bphrt" || name == "blood" {
                position.set("pressureHigh", java::at(&values, 0)?);
                position.set("pressureLow", java::at(&values, 1)?);
                index = 2;
            }
            if let Some(rate) = values.get(index) {
                position.set(Position::KEY_HEART_RATE, java::parse_int(rate)?);
            }
        }
    }
    Ok(())
}

struct WatchDecoder;

impl ProtocolDecoder for WatchDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(1)?; // '[' header
        let manufacturer = buf.read_string(2)?;
        ctx.state::<WatchState>().manufacturer = Some(manufacturer.clone());
        buf.skip_bytes(1)?; // '*' delimiter

        let id_index = buf.index_of(buf.reader_index(), buf.writer_index(), b'*');
        let id = buf.read_string(id_index - buf.reader_index())?;
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        buf.skip_bytes(1)?; // '*' delimiter

        let mut header = Header { manufacturer, id, index: None };
        let content_index = buf.index_of(buf.reader_index(), buf.writer_index(), b'*');
        if content_index + 5 < buf.writer_index()
            && buf.get_byte(content_index + 5)? == b'*' as i32
            && buf.bytes(content_index + 1, 4)?.iter().all(u8::is_ascii_hexdigit)
        {
            ctx.state::<WatchState>().has_index = true;
            header.index = Some(buf.read_string(content_index - buf.reader_index())?);
            buf.skip_bytes(1)?; // '*' delimiter
        }

        buf.skip_bytes(4)?; // length
        buf.skip_bytes(1)?; // '*' delimiter

        buf.set_writer_index(buf.writer_index() - 1)?; // ']' ignore ending

        let kind = match buf.bytes_before(b',') {
            -1 => buf.read_string(buf.readable_bytes())?,
            length => {
                let kind = buf.read_string(length)?;
                buf.skip_bytes(1)?;
                kind
            }
        };

        let position = match kind.as_str() {
            "INIT" => {
                header.send_response(ctx, "INIT,1");
                None
            }
            "LK" => {
                header.send_response(ctx, "LK");
                decode_link(ctx, &session, &header, &buf)?
            }
            _ if kind.starts_with("UD") || kind.starts_with("AL") || kind.starts_with("WT") => {
                let mut position = decode_position(ctx, &session, &buf.to_ascii())?;
                if kind.starts_with("AL") {
                    if let Some(position) = &mut position
                        && !position.has_attribute(Position::KEY_ALARM)
                    {
                        position.add_alarm(Position::ALARM_GENERAL);
                    }
                    header.send_response(ctx, "AL");
                }
                position
            }
            "TKQ" | "TKQ2" => {
                header.send_response(ctx, &kind);
                None
            }
            _ if is_health(&kind) => {
                if !buf.is_readable() {
                    return Ok(None);
                }
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, Date::now());
                decode_health(&mut position, &kind, &buf.to_ascii())?;
                Some(position)
            }
            "img" => {
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                let time_index = buf.index_of(buf.reader_index(), buf.writer_index(), b',');
                buf.set_reader_index(time_index + 12 + 2)?;
                position.set(Position::KEY_IMAGE, ctx.write_media(&header.id, buf.as_slice(), "jpg")?);
                Some(position)
            }
            "JXTK" => decode_audio_part(ctx, &session, &header, &mut buf)?,
            "TK" | "TK2" => {
                if buf.readable_bytes() == 1 {
                    return Ok(None);
                }
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                position.set(Position::KEY_AUDIO, ctx.write_media(&header.id, buf.as_slice(), "amr")?);
                Some(position)
            }
            _ => None,
        };
        Ok(position.map(|position| vec![position]))
    }

    fn configure(&mut self, setting: &str, _value: &Value) -> Result<()> {
        // The test replaces Traccar's media storage. Here the storage belongs to the context.
        if setting == "setMediaManager" { Ok(()) } else { bail!("no setting {setting}") }
    }
}

fn decode_link(ctx: &Context, session: &DeviceSession, header: &Header, buf: &ByteBuf) -> Result<Option<Position>> {
    if !buf.is_readable() {
        return Ok(None);
    }
    let data = buf.to_ascii();
    let values = java::split(&data, ",");
    let [steps, rolling, battery, ..] = values[..] else { return Ok(None) };

    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);

    let steps = java::parse_int(steps)?;
    let rolling = java::parse_int(rolling)?;
    let mut battery = java::parse_int(battery)?;
    if header.manufacturer == "SG" && steps == 0 && battery == 0 && rolling > 0 && rolling <= 100 {
        battery = rolling;
    }
    position.set(Position::KEY_BATTERY_LEVEL, battery);
    position.set(Position::KEY_STEPS, steps);

    Ok(Some(position))
}

/// A sound that arrives in several messages.
fn decode_audio_part(
    ctx: &mut Context,
    session: &DeviceSession,
    header: &Header,
    buf: &mut ByteBuf,
) -> Result<Option<Position>> {
    let data_index = buf.index_of_nth(buf.reader_index(), buf.writer_index(), b',', 4) + 1;
    let fields = buf.read_string(data_index - buf.reader_index())?;
    let values = java::split(&fields, ",");

    let current = java::parse_int(java::at(&values, 2)?)?;
    let total = java::parse_int(java::at(&values, 3)?)?;

    if ctx.media_buffer().is_none() {
        ctx.new_media_buffer();
    }
    ctx.append_media(buf.as_slice())?;

    header.send_response(ctx, "JXTKR,1");

    if current < total {
        return Ok(None);
    }
    let mut position = ctx.new_position(session);
    ctx.last_location(&mut position, None);
    position.set(Position::KEY_AUDIO, ctx.write_media_buffer(&header.id, "amr")?);
    Ok(Some(position))
}

struct WatchEncoder;

impl WatchEncoder {
    fn message(&self, ctx: &mut Context, command: &Command, data: &[u8]) -> Result<Message> {
        let mut has_index = false;
        let mut manufacturer = "CS".to_owned();
        if ctx.has_channel() {
            let state = ctx.state::<WatchState>();
            has_index = state.has_index;
            if let Some(name) = &state.manufacturer {
                manufacturer = if name == "3G" { "SG" } else { name }.to_owned();
            }
        }

        let mut buf = ByteBuf::new();
        buf.write_string(&format!("[{manufacturer}*{}*", ctx.unique_id(command.device_id)?));
        if has_index {
            buf.write_string("0001*");
        }
        buf.write_string(&format!("{:04x}*", data.len())).write_bytes(data).write_string("]");
        Ok(buf.into())
    }
}

/// Java `String.format(template)` with no values: `%%` and `%n` are replaced, other `%` are errors.
fn format_custom(template: &str) -> Result<String> {
    let mut parts = template.split('%');
    let mut out = parts.next().unwrap_or_default().to_owned();
    while let Some(part) = parts.next() {
        if let Some(rest) = part.strip_prefix('n') {
            out.push('\n');
            out.push_str(rest);
        } else if let ("", Some(rest)) = (part, parts.next()) {
            out.push('%');
            out.push_str(rest);
        } else {
            bail!("invalid format in command: {template}");
        }
    }
    Ok(out)
}

fn format_enable(command: &Command) -> Result<&'static str> {
    match command.attributes.get(Command::KEY_ENABLE) {
        Some(Value::Bool(enable)) => Ok(if *enable { "1" } else { "0" }),
        _ => bail!("command needs {} as true or false", Command::KEY_ENABLE),
    }
}

/// Offset from UTC in hours with a sign and up to two decimals. Java `DecimalFormat("+#.##;-#.##")`.
fn format_time_zone(command: &Command) -> Result<String> {
    let name = command.get_string(Command::KEY_TIMEZONE).context("command has no time zone")?;
    let offset = TimeZone::get(&name).raw_offset() as f64 / 3600000.0;
    let text = format!("{offset:+.2}");
    Ok(text.trim_end_matches('0').trim_end_matches('.').to_owned())
}

/// Escapes the characters that the message format uses.
fn binary_data(command: &Command) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for b in data::parse_hex(&command.get_string(Command::KEY_DATA).context("command has no data")?)? {
        match b {
            b'}' => out.extend([b'}', 0x01]),
            b'[' => out.extend([b'}', 0x02]),
            b']' => out.extend([b'}', 0x03]),
            b',' => out.extend([b'}', 0x04]),
            b'*' => out.extend([b'}', 0x05]),
            b => out.push(b),
        }
    }
    Ok(out)
}

impl ProtocolEncoder for WatchEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                format_custom(&command.get_string(Command::KEY_DATA).context("command has no data")?)?
            }
            Command::TYPE_POSITION_SINGLE => "CR".to_owned(),
            Command::TYPE_SOS_NUMBER => {
                format!("SOS{},{}", command.text(Command::KEY_INDEX), command.text(Command::KEY_PHONE))
            }
            Command::TYPE_ALARM_SOS => format!("SOSSMS,{}", format_enable(command)?),
            Command::TYPE_ALARM_BATTERY => format!("LOWBAT,{}", format_enable(command)?),
            Command::TYPE_REBOOT_DEVICE => "RESET".to_owned(),
            Command::TYPE_POWER_OFF => "POWEROFF".to_owned(),
            Command::TYPE_ALARM_REMOVE => format!("REMOVE,{}", format_enable(command)?),
            Command::TYPE_SILENCE_TIME => format!("SILENCETIME,{}", command.text(Command::KEY_DATA)),
            Command::TYPE_ALARM_CLOCK => format!("REMIND,{}", command.text(Command::KEY_DATA)),
            Command::TYPE_SET_PHONEBOOK => format!("PHB,{}", command.text(Command::KEY_DATA)),
            Command::TYPE_MESSAGE => {
                let message = command.get_string(Command::KEY_MESSAGE).context("command has no message")?;
                format!("MESSAGE,{}", data::print_hex(&text::encode_utf16_be(&message)))
            }
            Command::TYPE_VOICE_MESSAGE => {
                let data = [b"TK,".to_vec(), binary_data(command)?].concat();
                return self.message(ctx, command, &data).map(Some);
            }
            Command::TYPE_POSITION_PERIODIC => format!("UPLOAD,{}", command.text(Command::KEY_FREQUENCY)),
            Command::TYPE_SET_TIMEZONE => {
                format!("LZ,{},{}", command.text(Command::KEY_LANGUAGE), format_time_zone(command)?)
            }
            Command::TYPE_SET_INDICATOR => format!("FLOWER,{}", command.text(Command::KEY_DATA)),
            _ => return Ok(None),
        };
        self.message(ctx, command, ByteBuf::from(content.as_str()).as_slice()).map(Some)
    }
}

fleet_core::protocol_test!("watch", |pipeline, class, _args| match class {
    "WatchFrameDecoder" => {
        pipeline.frame(WatchFrameDecoder);
    }
    "WatchProtocolDecoder" => {
        pipeline.decoder(WatchDecoder);
    }
    "WatchProtocolEncoder" => {
        pipeline.encoder(WatchEncoder);
    }
    other => panic!("{other}"),
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_commands_are_format_strings() {
        assert_eq!(format_custom("a%%b%nc").unwrap(), "a%b\nc");
        assert_eq!(format_custom("%%").unwrap(), "%");
        for template in ["5%", "100% ok", "%s", "%%%"] {
            assert!(format_custom(template).is_err(), "{template}");
        }
    }

    #[test]
    fn time_zones_have_a_sign_and_no_trailing_zeros() {
        for (name, text) in [("UTC", "+0"), ("GMT+10:00", "+10"), ("Asia/Kolkata", "+5.5"), ("GMT+05:20", "+5.33")] {
            let mut command = Command::new(1, Command::TYPE_SET_TIMEZONE);
            command.set(Command::KEY_TIMEZONE, name);
            assert_eq!(format_time_zone(&command).unwrap(), text);
        }
    }
}
