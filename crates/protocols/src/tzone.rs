// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::h02::tower_from_lac_cid;

pub fn protocol() -> Protocol {
    Protocol::new("tzone").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2, 2, 2, 0))
            .decoder(TzoneDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

struct TzoneDecoder;

fn send_response(ctx: &mut Context, index: i32) {
    let ack = format!("@ACK,{index}#");
    let time = format!("@UTC time:{}", DATE_FORMAT.format(Date::now()));
    ctx.write(ByteBuf::from(format!("{ack}{time}").as_str()));
}

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        0x01 => Position::ALARM_SOS,
        0x10 => Position::ALARM_LOW_BATTERY,
        0x11 => Position::ALARM_OVERSPEED,
        0x14 => Position::ALARM_BRAKING,
        0x15 => Position::ALARM_ACCELERATION,
        0x30 => Position::ALARM_PARKING,
        0x42 => Position::ALARM_GEOFENCE_EXIT,
        0x43 => Position::ALARM_GEOFENCE_ENTER,
        0xA0 => Position::ALARM_TEMPERATURE,
        0xA3 => Position::ALARM_VIBRATION,
        0xB0 => Position::ALARM_POWER_ON,
        0xB1 => Position::ALARM_POWER_OFF,
        _ => return None,
    })
}

/// Reads a block length. Returns it with the index where the block ends.
fn read_block(buf: &mut ByteBuf) -> Result<(i32, i32)> {
    let length = buf.read_unsigned_short()?;
    Ok((length, buf.reader_index() + length))
}

fn read_date_time(buf: &mut ByteBuf) -> Result<Date> {
    let builder = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    Ok(builder.get_date())
}

/// Returns false when the block holds no location. The block is not skipped then.
fn decode_gps(position: &mut Position, buf: &mut ByteBuf, hardware: i32) -> Result<bool> {
    let (block_length, block_end) = read_block(buf)?;

    if hardware == 0x40A {
        if block_length < 19 {
            return Ok(false);
        }

        let status = buf.read_unsigned_byte()?;
        position.set_valid(true);
        position.set_fix_time(read_date_time(buf)?);

        let latitude = buf.read_unsigned_int()? as f64 / 1000000.0;
        let longitude = buf.read_unsigned_int()? as f64 / 1000000.0;
        position.set_latitude(if bits::check(status, 0) { latitude } else { -latitude })?;
        position.set_longitude(if bits::check(status, 1) { -longitude } else { longitude })?;

        position.set_course(buf.read_unsigned_short()? as f64);
        position.set_speed(buf.read_unsigned_short()? as f64 / 10.0);

        buf.set_reader_index(block_end)?;

        return Ok(true);
    }

    if block_length < 22 {
        return Ok(false);
    }

    if hardware == 0x413 {
        buf.read_unsigned_byte()?; // status
    } else {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    }

    if hardware == 0x413 {
        position.set_fix_time(read_date_time(buf)?);
    }

    let (mut lat, mut lon) = if hardware == 0x10A || hardware == 0x10B {
        (buf.read_unsigned_int()? as f64 / 600000.0, buf.read_unsigned_int()? as f64 / 600000.0)
    } else {
        (buf.read_unsigned_int()? as f64 / 100000.0 / 60.0, buf.read_unsigned_int()? as f64 / 100000.0 / 60.0)
    };

    if hardware == 0x413 {
        // Traccar doesn't store the coordinates of this hardware.
        position.set(Position::KEY_HDOP, buf.read_unsigned_short()? as f64 / 10.0);

        position.set_altitude(buf.read_unsigned_short()? as f64);
        position.set_course(buf.read_unsigned_short()? as f64);
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));

        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    } else {
        position.set_fix_time(read_date_time(buf)?);

        position.set_speed(buf.read_unsigned_short()? as f64 / 100.0);

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()?);

        let flags = buf.read_unsigned_short()?;
        position.set_course(bits::to(flags, 9) as f64);
        if !bits::check(flags, 10) {
            lat = -lat;
        }
        position.set_latitude(lat)?;
        if bits::check(flags, 9) {
            lon = -lon;
        }
        position.set_longitude(lon)?;
        position.set_valid(bits::check(flags, 11));
    }

    buf.set_reader_index(block_end)?;

    Ok(true)
}

fn decode_cards(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    for _ in 0..4 {
        let (block_length, block_end) = read_block(buf)?;

        if block_length > 0 {
            let count = buf.read_unsigned_byte()?;
            for _ in 0..count {
                let length = buf.read_unsigned_byte()?;
                let odd = length % 2;
                let number = buf.read_hex((length + odd) / 2)?;
                // Traccar never increases the index, so the last card wins.
                position.set("card1", java::substring_from(&number, odd)?);
            }
        }

        buf.set_reader_index(block_end)?;
    }
    Ok(())
}

fn decode_passengers(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let (block_length, block_end) = read_block(buf)?;

    if block_length > 0 {
        position.set("passengersOn", buf.read_unsigned_medium()?);
        position.set("passengersOff", buf.read_unsigned_medium()?);
    }

    buf.set_reader_index(block_end)
}

fn decode_tags(position: &mut Position, buf: &mut ByteBuf, hardware: i32) -> Result<()> {
    let (block_length, block_end) = read_block(buf)?;

    if block_length > 0 {
        let kind = buf.read_unsigned_byte()?;

        if hardware != 0x153 || kind >= 2 {
            let count = buf.read_unsigned_byte()?;
            let tag_length = buf.read_unsigned_byte()?;

            for i in 1..=count {
                let tag_end = buf.reader_index() + tag_length;

                buf.read_unsigned_byte()?; // status
                buf.read_unsigned_short_le()?; // battery voltage

                let temperature = (buf.read_short_le()? & 0x3fff) as f64 / 10.0;
                position.set(format!("{}{i}", Position::PREFIX_TEMP), temperature);

                buf.read_unsigned_byte()?; // humidity
                buf.read_unsigned_byte()?; // rssi

                buf.set_reader_index(tag_end)?;
            }
        } else if kind == 1 {
            position.set(Position::KEY_CARD, buf.read_utf8(block_end - buf.reader_index())?);
        }
    }

    buf.set_reader_index(block_end)
}

fn decode_network(ctx: &Context, position: &mut Position, buf: &mut ByteBuf, hardware: i32) -> Result<()> {
    match hardware {
        0x10A | 0x10B | 0x406 => {
            let (lac, cid) = (buf.read_unsigned_short()?, buf.read_unsigned_short()?);
            position.set_network(Network::from(tower_from_lac_cid(ctx, lac, cid as i64)));
        }
        0x407 => {
            let mut network = Network::new();
            let count = buf.read_unsigned_byte()?;
            for _ in 0..count {
                buf.read_unsigned_byte()?; // signal information
                network.add_cell_tower(read_cell_tower(buf)?);
            }
            position.set_network(network);
        }
        0x40A => {
            let mut network = Network::new();
            let count = buf.read_unsigned_byte()?;
            for _ in 0..count {
                let signal_info = buf.read_unsigned_byte()?;
                let kind = signal_info >> 5;
                let cell_end = buf.reader_index() + (signal_info & 0x1F);

                let mut tower = read_cell_tower(buf)?;

                if kind == 0b000 {
                    tower.set_signal_strength(-buf.read_unsigned_byte()?);
                } else if kind == 0b110 {
                    buf.read_unsigned_short()?; // pci
                    buf.skip_bytes(3)?; // earfcn
                    buf.read_unsigned_byte()?; // rsrp
                    buf.read_unsigned_byte()?; // rsrq
                    tower.set_signal_strength(-buf.read_unsigned_byte()?);
                }

                buf.set_reader_index(cell_end)?;
                network.add_cell_tower(tower);
            }
            position.set_network(network);
        }
        _ => {}
    }
    Ok(())
}

fn read_cell_tower(buf: &mut ByteBuf) -> Result<CellTower> {
    let mcc = bcd::read_integer(buf, 4)?;
    let mnc = bcd::read_integer(buf, 4)? % 1000;
    Ok(CellTower::new(mcc, mnc, buf.read_unsigned_short()?, buf.read_unsigned_int()?))
}

fn decode_temperature(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let temperature = buf.read_unsigned_short()?;
    if !bits::check(temperature, 15) {
        let value = bits::to(temperature, 14) as f64 / 10.0;
        let value = if bits::check(temperature, 14) { -value } else { value };
        position.set(format!("{}1", Position::PREFIX_TEMP), value);
    }
    let humidity = buf.read_unsigned_short()?;
    if !bits::check(humidity, 15) {
        position.set(Position::KEY_HUMIDITY, bits::to(humidity, 15) as f64 / 10.0);
    }
    Ok(())
}

fn decode_status(position: &mut Position, buf: &mut ByteBuf, hardware: i32) -> Result<()> {
    let (block_length, block_end) = read_block(buf)?;

    if hardware == 0x40A {
        if block_length >= 14 {
            position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
            position.set("terminalInfo", buf.read_unsigned_byte()?);
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            position.set("gsmStatus", buf.read_unsigned_byte()?);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 100.0);
            decode_temperature(position, buf)?;
        }
    } else {
        if hardware == 0x407 || block_length >= 13 {
            position.add_alarm(decode_alarm(buf.read_unsigned_byte()?));
            position.set("terminalInfo", buf.read_unsigned_byte()?);

            if hardware != 0x407 {
                let status = buf.read_unsigned_byte()?;
                position.set(format!("{}1", Position::PREFIX_OUT), bits::check(status, 0));
                position.set(format!("{}2", Position::PREFIX_OUT), bits::check(status, 1));
                let status = buf.read_unsigned_byte()?;
                position.set(format!("{}1", Position::PREFIX_IN), bits::check(status, 4));
                if bits::check(status, 0) {
                    position.add_alarm(Position::ALARM_SOS);
                }
            }

            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            position.set("gsmStatus", buf.read_unsigned_byte()?);
            position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 100.0);

            if hardware != 0x407 {
                position.set(Position::KEY_POWER, buf.read_unsigned_short()?);
                position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short()?);
                position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short()?);
            } else {
                decode_temperature(position, buf)?;
                position.set("lightSensor", buf.read_unsigned_byte()? == 0);
            }
        }

        if block_length >= 15 {
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_short()?);
        }
    }

    buf.set_reader_index(block_end)
}

fn decode_wifi(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let (block_length, block_end) = read_block(buf)?;

    if block_length > 0 {
        let mut network = position.network.take().unwrap_or_default();
        while buf.reader_index() < block_end {
            let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|b| format!("{b:02x}")).collect();
            network.add_wifi_access_point(WifiAccessPoint::new(mac.join(":"), -buf.read_unsigned_byte()?));
        }
        position.set_network(network);
    }

    buf.set_reader_index(block_end)
}

impl ProtocolDecoder for TzoneDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_short()?; // length
        if buf.read_unsigned_short()? != 0x2424 {
            return Ok(None);
        }
        let hardware = buf.read_unsigned_short()?;
        let firmware = buf.read_unsigned_int()?;

        let imei = buf.read_hex(8)?;
        let Some(session) = ctx.device_session(&[java::substring_from(&imei, 1)?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_VERSION_HW, hardware);
        position.set(Position::KEY_VERSION_FW, firmware);

        position.set_device_time(read_date_time(&mut buf)?);

        if hardware == 0x406 || !decode_gps(&mut position, &mut buf, hardware)? {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        let (block_length, block_end) = read_block(&mut buf)?;
        if block_length > 0 {
            decode_network(ctx, &mut position, &mut buf, hardware)?;
        }
        buf.set_reader_index(block_end)?;

        decode_status(&mut position, &mut buf, hardware)?;

        if hardware == 0x10B {
            decode_cards(&mut position, &mut buf)?;

            let length = buf.read_unsigned_short()?;
            buf.skip_bytes(length)?; // temperature
            let length = buf.read_unsigned_short()?;
            buf.skip_bytes(length)?; // lock

            decode_passengers(&mut position, &mut buf)?;
        }

        if hardware == 0x153 || hardware == 0x406 {
            decode_tags(&mut position, &mut buf, hardware)?;
        }

        if hardware == 0x40A {
            decode_wifi(&mut position, &mut buf)?;
        }

        if ctx.protocol_bool(&keys::PROTOCOL_ACK) {
            send_response(ctx, buf.get_unsigned_short(buf.writer_index() - 6)?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("tzone", |pipeline, class, _args| match class {
    "TzoneProtocolDecoder" => {
        pipeline.decoder(TzoneDecoder);
    }
    other => panic!("{other}"),
});
