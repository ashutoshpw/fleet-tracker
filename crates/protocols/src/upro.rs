// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2025 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("upro").tcp(|pipeline, _config| {
        pipeline
            .frame(CharacterDelimiterFrameDecoder::new(MAX_FRAME_LENGTH, &["#"]))
            .string_encoder()
            .decoder(UproDecoder);
    })
}

static PATTERN_HEADER: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("*")
        .expression("(..20)") // head
        .expression("([01])") // ack
        .number("(d+),") // device id
        .expression("(.)") // type
        .expression("(.)") // subtype
        .any()
        .compile()
});

static PATTERN_LOCATION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)(dd)(dd)") // time (hhmmss)
        .number("(dd)(dd)(dddd)") // latitude
        .number("(ddd)(dd)(dddd)") // longitude
        .number("(d)") // flags
        .number("(dd)") // speed
        .number("(dd)") // course
        .number("(dd)(dd)(dd)") // date (ddmmyy)
        .compile()
});

/// Java `text.charAt(index) - '0'`.
fn digit(text: &str, index: i32) -> Result<i32> {
    Ok(java::char_at(text, index)? as i32 - '0' as i32)
}

fn read_int(buf: &mut ByteBuf, length: i32) -> Result<i32> {
    java::parse_int(&buf.read_string(length)?)
}

fn read_hex_int(buf: &mut ByteBuf, length: i32) -> Result<i32> {
    java::parse_int_radix(&buf.read_string(length)?, 16)
}

fn int_at(text: &str, from: i32, to: i32) -> Result<i32> {
    java::parse_int(java::substring(text, from, to)?)
}

fn hex_int_at(text: &str, from: i32, to: i32) -> Result<i32> {
    java::parse_int_radix(java::substring(text, from, to)?, 16)
}

fn decode_location(position: &mut Position, data: &str) -> Result<()> {
    let mut parser = Parser::new(&PATTERN_LOCATION, data);
    if !parser.matches() {
        return Ok(());
    }

    let date_builder =
        DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

    position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegMinMin)?)?;
    position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegMinMin)?)?;

    let flags = parser.next_int_or(0)?;
    position.set_valid(!bits::check(flags, 0));
    if !bits::check(flags, 1) {
        position.set_latitude(-position.latitude)?;
    }
    if !bits::check(flags, 2) {
        position.set_longitude(-position.longitude)?;
    }

    position.set_speed((parser.next_int_or(0)? * 2) as f64);
    position.set_course((parser.next_int_or(0)? * 10) as f64);

    let date_builder =
        date_builder.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date_builder.get_date());
    Ok(())
}

fn decode_transparent(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let data_type = buf.read_unsigned_short()?;
    let data_length = buf.read_unsigned_short()?;

    if data_type == 0x4009 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_string(data_length)?);
    } else {
        position.set("data", buf.read_hex(data_length)?);
    }
    Ok(())
}

fn decode_status(position: &mut Position, status: &str) -> Result<()> {
    let mut s = [0; 5];
    for (i, value) in (0..).zip(&mut s) {
        *value = digit(status, i)?;
    }
    position.set(Position::KEY_IGNITION, bits::check(s[1], 0));

    let mut a = [0; 5];
    for (i, value) in (5..).zip(&mut a) {
        *value = digit(status, i)?;
    }
    position.add_alarm(bits::check(a[0], 0).then_some(Position::ALARM_SOS));
    position.add_alarm(bits::check(a[0], 2).then_some(Position::ALARM_VIBRATION));
    position.add_alarm(bits::check(a[0], 3).then_some(Position::ALARM_MOVEMENT));
    position.add_alarm(bits::check(a[1], 2).then_some(Position::ALARM_OVERSPEED));
    position.add_alarm(bits::check(a[3], 1).then_some(Position::ALARM_TAMPERING));
    position.add_alarm(bits::check(a[3], 2).then_some(Position::ALARM_LOW_POWER));

    position.set(Position::KEY_STATUS, status);
    Ok(())
}

/// Reads cells of 4 hex digits for the area, `cell_length` for the cell, and 2 digits for the signal.
/// Returns `false` if the length doesn't match their number.
fn decode_cells(network: &mut Network, data: &str, cell_length: i32, signal_radix: u32) -> Result<bool> {
    let count = int_at(data, 0, 1)?;
    let size = 4 + cell_length + 2;
    if java::len(data) != 6 + count * size {
        return Ok(false);
    }
    let mcc = int_at(data, 1, 4)?;
    let mnc = int_at(data, 4, 6)?;
    for i in 0..count {
        let offset = 6 + i * size;
        let signal = offset + 4 + cell_length;
        network.add_cell_tower(CellTower::with_signal(
            mcc,
            mnc,
            hex_int_at(data, offset, offset + 4)?,
            java::parse_long_radix(java::substring(data, offset + 4, signal)?, 16)?,
            java::parse_int_radix(java::substring(data, signal, signal + 2)?, signal_radix)?,
        ));
    }
    Ok(true)
}

fn decode_extended(position: &mut Position, network: &mut Network, data: &str) -> Result<()> {
    if data.starts_with('(') {
        for parameter in java::split(java::substring(data, 1, java::len(data) - 1)?, ")(") {
            let value = java::substring_from(parameter, 1)?;
            match java::char_at(parameter, 0)? {
                'J' => position.set("timezone", value),
                'k' => position.set(Position::KEY_ICCID, value),
                _ => {}
            }
        }
        return Ok(());
    }

    let (mut mcc, mut mnc) = (0, 0);
    for (i, cell) in java::split(data, ";").into_iter().enumerate() {
        let values = java::split(cell, ",");
        let number = |index| java::parse_int(java::at(&values, index)?);
        let mut index = 0;
        if i == 0 {
            mcc = number(0)?;
            mnc = number(1)?;
            index = 2;
        }
        let (lac, cid, rssi) = (number(index)?, number(index + 1)?, number(index + 2)?);
        network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi));
    }
    position.set_network(network.clone());
    Ok(())
}

fn decode_regular(head: &str, buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let mut network = Network::new();

    while buf.readable_bytes() > 1 {
        buf.read_byte()?; // skip delimiter

        let data_type = buf.read_unsigned_byte()? as u8;

        let (start, end) = (buf.reader_index(), buf.writer_index());
        let mut delimiter_index = buf.index_of(start, end, b'&');
        if delimiter_index < 0 {
            delimiter_index = buf.index_of(start, end, b'#');
        }
        if delimiter_index < 0 {
            delimiter_index = end;
        }

        let mut data = buf.read_slice(delimiter_index - start)?;

        match data_type {
            b'A' => decode_location(position, &data.to_ascii())?,
            b'B' => decode_status(position, &data.to_ascii())?,
            b'C' => {
                let mut odometer = 0i64;
                while data.is_readable() {
                    odometer = (odometer << 4).wrapping_add((data.read_byte()? - '0' as i32) as i64);
                }
                position.set(Position::KEY_ODOMETER, odometer.wrapping_mul(2).wrapping_mul(1852) / 3600);
            }
            b'F' => position.set_speed(read_int(&mut data, 4)? as f64 / 10.0),
            b'G' => position.set_altitude(read_int(&mut data, 6)? as f64 / 10.0),
            b'I' => {
                decode_cells(&mut network, &data.to_ascii(), 4, 10)?;
            }
            b'J' => {
                if data.readable_bytes() == 6 {
                    let index = data.read_unsigned_byte()? as u8 as char;
                    let status = data.read_unsigned_byte()?;
                    let mut value = read_int(&mut data, 4)? as f64 / 10.0;
                    if bits::check(status, 0) {
                        value = -value;
                    }
                    position.set(format!("{}{index}", Position::PREFIX_TEMP), value);
                }
            }
            b'K' => position.set("statusExtended", data.to_ascii()),
            b'M' => {
                if data.readable_bytes() == 3 {
                    position.set(Position::KEY_BATTERY_LEVEL, read_int(&mut data, 3)? as f64 / 10.0);
                } else if data.readable_bytes() == 4 {
                    let index = data.read_unsigned_byte()? as u8 as char;
                    data.read_unsigned_byte()?; // status
                    position.set(format!("humidity{index}"), read_int(&mut data, 2)?);
                }
            }
            b'N' => position.set(Position::KEY_RSSI, read_int(&mut data, 2)?),
            b'O' => position.set(Position::KEY_SATELLITES, read_int(&mut data, 2)?),
            b'P' => {
                if data.readable_bytes() >= 16 {
                    position.set_network(Network::from(CellTower::new(
                        read_int(&mut data, 4)?,
                        read_int(&mut data, 4)?,
                        read_hex_int(&mut data, 4)?,
                        read_hex_int(&mut data, 4)? as i64,
                    )));
                }
            }
            b'Q' => {
                if !head.starts_with("HQ") {
                    position.set("obdPid", data.hex_dump());
                }
            }
            b'R' => {
                if head.starts_with("HQ") {
                    position.set(Position::KEY_RSSI, read_int(&mut data, 2)?);
                    position.set(Position::KEY_SATELLITES, read_int(&mut data, 2)?);
                } else {
                    position.set("odbTravel", data.hex_dump());
                }
            }
            b'S' => position.set("obdTraffic", data.hex_dump()),
            b'T' => {
                if data.readable_bytes() == 2 {
                    position.set(Position::KEY_BATTERY_LEVEL, read_int(&mut data, 2)?);
                }
            }
            b'V' => position.set(Position::KEY_POWER, read_int(&mut data, 4)? as f64 / 10.0),
            b'W' => {
                let alarms = read_int(&mut data, 2)?;
                position.add_alarm(bits::check(alarms, 2).then_some(Position::ALARM_TAMPERING));
            }
            b'X' => decode_extended(position, &mut network, &data.to_ascii())?,
            b'Y' => {
                if !decode_cells(&mut network, &data.to_ascii(), 8, 16)? {
                    position.set(Position::KEY_POWER, read_int(&mut data, 5)? as f64 / 1000.0);
                }
            }
            b'b' => {
                if data.readable_bytes() > 3 {
                    position.set("serial", java::substring_from(&data.to_ascii(), 3)?);
                }
            }
            b'd' => {
                let voltage = java::parse_int(&data.to_ascii())? as f64 / 100.0;
                position.set(format!("{}1", Position::PREFIX_ADC), voltage);
            }
            b'l' => {
                let status = data.to_ascii();
                java::char_at(&status, 3)?; // Java reads four characters, so shorter data is an error
                position.set("logisticsLock", bits::to(digit(&status, 0)?, 3));
            }
            _ => {}
        }
    }

    if network.cell_towers.is_some() || network.wifi_access_points.is_some() {
        position.set_network(network);
    }
    Ok(())
}

struct UproDecoder;

impl ProtocolDecoder for UproDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.get_byte(buf.reader_index())? != b'*' as i32 {
            return Ok(None);
        }

        let mut header_index = buf.index_of(buf.reader_index(), buf.writer_index(), b',') + 1;
        while header_index < buf.writer_index() && (buf.get_unsigned_byte(header_index)? as u8).is_ascii_alphanumeric()
        {
            header_index += 1;
        }
        let header = buf.read_string(header_index - buf.reader_index())?;

        let mut parser = Parser::new(&PATTERN_HEADER, &header);
        if !parser.matches() {
            return Ok(None);
        }

        let head = parser.next_str()?;
        let reply = parser.next_str()? == "1";

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        let kind = parser.next_str()?;
        let subtype = parser.next_str()?;

        if reply {
            ctx.write(format!("*{head}Y{kind}{subtype}#"));
        }

        if kind == "G" && subtype == "Y" {
            decode_transparent(&mut buf, &mut position)?;
        } else {
            decode_regular(head, &mut buf, &mut position)?;
        }

        if position.latitude == 0.0 || position.longitude == 0.0 {
            if position.attributes.is_empty() {
                return Ok(None);
            }
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("upro", |pipeline, class, _args| match class {
    "UproProtocolDecoder" => {
        pipeline.decoder(UproDecoder);
    }
    other => panic!("{other}"),
});
