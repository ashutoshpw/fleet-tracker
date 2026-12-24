// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("naviset").tcp(|pipeline, _config| {
        pipeline.frame(NavisetFrameDecoder).decoder(NavisetDecoder);
    })
}

struct NavisetFrameDecoder;

impl FrameDecoder for NavisetFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        // Java reads the length even when only one byte has arrived, which works by luck of the buffer's capacity.
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }
        let length = 2 + bits::to(buf.get_unsigned_short_le(buf.reader_index())?, 12) + 2;
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

const MSG_HEADER: i32 = 0b00;
const MSG_DATA: i32 = 0b01;

struct NavisetDecoder;

impl ProtocolDecoder for NavisetDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if ctx.has_channel() {
            let mut response = ByteBuf::new();
            response.write_byte(0x01).write_short_le(buf.get_unsigned_short_le(buf.writer_index() - 2)?);
            ctx.write(response);
        }

        let length = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // device number

        match bits::between(length, 14, 16) {
            MSG_HEADER => {
                ctx.device_session(&[&buf.read_string(15)?])?;
                Ok(None)
            }
            MSG_DATA => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                let block_mask = buf.read_unsigned_byte()?;
                let mut positions = Vec::new();
                while buf.readable_bytes() > 2 {
                    let mut position = ctx.new_position(&session);
                    decode_record(&mut position, &mut buf, block_mask)?;
                    positions.push(position);
                }
                Ok(Some(positions))
            }
            _ => Ok(None),
        }
    }
}

fn decode_record(position: &mut Position, buf: &mut ByteBuf, block_mask: i32) -> Result<()> {
    position.set(Position::KEY_INDEX, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
    position.set_valid(true);
    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
    position.set_latitude(buf.read_unsigned_int_le()? as f64 / 1000000.0)?;
    position.set_longitude(buf.read_unsigned_int_le()? as f64 / 1000000.0)?;
    position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64 / 10.0));

    if bits::check(block_mask, 0) {
        decode_navigation(position, buf)?;
    }
    if bits::check(block_mask, 1) {
        let data_mask = buf.read_unsigned_byte()?;
        for i in 0..8 {
            if bits::check(data_mask, i) {
                position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), buf.read_unsigned_short_le()?);
            }
        }
    }
    if bits::check(block_mask, 2) {
        decode_temperatures(position, buf)?;
    }
    if bits::check(block_mask, 3) {
        decode_fuel(position, buf)?;
    }
    // Java checks bit 4 for both blocks.
    if bits::check(block_mask, 4) {
        decode_can(position, buf)?;
        skip_can_prefixes(buf)?;
    }
    Ok(())
}

fn decode_navigation(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let data_mask = buf.read_unsigned_byte()?;
    if bits::check(data_mask, 0) {
        let satellites = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(satellites, 7));
        position.set(Position::KEY_SATELLITES, bits::to(satellites, 7));
    }
    if bits::check(data_mask, 1) {
        position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);
    }
    if bits::check(data_mask, 2) {
        position.set_altitude(buf.read_short_le()? as f64);
    }
    if bits::check(data_mask, 3) {
        position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
    }
    if bits::check(data_mask, 4) {
        position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);
    }
    if bits::check(data_mask, 5) {
        position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
        position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
    }
    if bits::check(data_mask, 6) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }
    if bits::check(data_mask, 7) {
        buf.skip_bytes(6)?; // accelerometer
    }
    Ok(())
}

fn decode_temperatures(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let data_mask = buf.read_unsigned_byte()?;
    if bits::check(data_mask, 0) {
        position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);
    }
    if bits::check(data_mask, 1) {
        buf.skip_bytes(6)?; // key code
    }
    for (bit, sensors) in [(2, 1..=2), (3, 3..=4), (4, 5..=8)] {
        if bits::check(data_mask, bit) {
            for i in sensors {
                position.set(format!("{}{i}", Position::PREFIX_TEMP), buf.read_byte()?);
            }
        }
    }
    if bits::check(data_mask, 5) {
        position.set(Position::KEY_HOURS, buf.read_unsigned_short_le()? as f64 / 60.0);
    }
    if bits::check(data_mask, 6) {
        buf.read_unsigned_byte()?; // extra status
    }
    if bits::check(data_mask, 7) {
        buf.read_unsigned_byte()?; // geofence
    }
    Ok(())
}

fn decode_fuel(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let data_mask = buf.read_unsigned_byte()?;
    if bits::check(data_mask, 0) {
        position.set("fuel1", buf.read_unsigned_short_le()?);
    }
    if bits::check(data_mask, 1) {
        position.set("fuel2", buf.read_unsigned_short_le()?);
    }
    if bits::check(data_mask, 2) {
        position.set(Position::KEY_FUEL, buf.read_unsigned_short_le()?);
    }
    if bits::check(data_mask, 3) {
        buf.skip_bytes(18)?;
    }
    if bits::check(data_mask, 4) {
        buf.read_unsigned_byte()?; // fuel 1 temperature
    }
    if bits::check(data_mask, 5) {
        buf.read_unsigned_byte()?; // fuel 2 temperature
    }
    if bits::check(data_mask, 6) {
        buf.read_unsigned_short_le()?; // fuel 1 frequency
    }
    if bits::check(data_mask, 7) {
        buf.read_unsigned_short_le()?; // fuel 2 frequency
    }
    Ok(())
}

fn decode_can(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let data_mask = buf.read_unsigned_byte()?;
    if bits::check(data_mask, 0) {
        buf.read_unsigned_byte()?; // fuel level (percentage)
        position.set(Position::KEY_RPM, buf.read_unsigned_short_le()?);
        position.set(Position::KEY_COOLANT_TEMP, buf.read_byte()?);
    }
    if bits::check(data_mask, 1) {
        buf.read_unsigned_int_le()?; // fuel consumption
    }
    if bits::check(data_mask, 2) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }
    for i in 3..8 {
        if bits::check(data_mask, i) {
            buf.read_unsigned_short_le()?; // axle weight
        }
    }
    Ok(())
}

fn skip_can_prefixes(buf: &mut ByteBuf) -> Result<()> {
    let data_mask = buf.read_unsigned_byte()?;
    // speed, prefix S, prefix P, prefix A or B, prefix R, unnamed, reserved, reserved
    let lengths = [1, 3, 4, 4, 2, 26, 4, 4];
    for (i, length) in (0..).zip(lengths) {
        if bits::check(data_mask, i) {
            buf.skip_bytes(length)?;
        }
    }
    Ok(())
}

fleet_core::protocol_test!("naviset", |pipeline, class, _args| match class {
    "NavisetFrameDecoder" => {
        pipeline.frame(NavisetFrameDecoder);
    }
    "NavisetProtocolDecoder" => {
        pipeline.decoder(NavisetDecoder);
    }
    other => panic!("{other}"),
});
