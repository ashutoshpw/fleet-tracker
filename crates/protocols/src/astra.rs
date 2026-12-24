// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("astra")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 1, 2, -3, 0))
                .decoder(AstraDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.decoder(AstraDecoder);
        })
}

struct AstraDecoder;

impl ProtocolDecoder for AstraDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let protocol = buf.read_unsigned_byte()? as u8;
        buf.read_unsigned_short()?; // length

        ctx.write(ByteBuf::from([0x06]));

        match protocol {
            b'K' => decode_k(ctx, &mut buf),
            b'X' => decode_x(ctx, &mut buf),
            _ => Ok(None),
        }
    }
}

fn read_imei(buf: &mut ByteBuf) -> Result<String> {
    Ok(format!("{:08}{:07}", buf.read_unsigned_int()?, buf.read_unsigned_medium()?))
}

/// Seconds since the start of GPS time, without leap seconds.
fn read_time(buf: &mut ByteBuf) -> Result<Date> {
    Ok(DateBuilder::new().set_date(1980, 1, 6).add_millis(buf.read_unsigned_int()? * 1000).get_date())
}

fn decode_k(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.device_session(&[&read_imei(buf)?])? else { return Ok(None) };

    let mut positions = Vec::new();

    while buf.readable_bytes() > 2 {
        let mut position = ctx.new_position(&session);

        buf.read_unsigned_byte()?; // index

        position.set_valid(true);
        position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
        position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
        position.set_time(read_time(buf)?);
        position.set_speed(units::knots_from_kph((buf.read_unsigned_byte()? * 2) as f64));
        position.set_course((buf.read_unsigned_byte()? * 2) as f64);

        let reason = buf.read_unsigned_medium()?;
        position.set(Position::KEY_EVENT, reason);

        let status = buf.read_unsigned_short()?;
        position.set(Position::KEY_STATUS, status);

        position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_byte()?);
        position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_byte()?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
        position.set(Position::KEY_POWER, buf.read_unsigned_byte()?);

        buf.read_unsigned_byte()?; // max journey speed
        buf.skip_bytes(6)?; // accelerometer
        position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()?);
        buf.read_unsigned_short()?; // journey idle time

        position.set_altitude((buf.read_unsigned_byte()? * 20) as f64);

        let quality = buf.read_unsigned_byte()?;
        position.set(Position::KEY_SATELLITES, quality & 0xf);
        position.set(Position::KEY_RSSI, quality >> 4);

        buf.read_unsigned_byte()?; // geofence events

        if bits::check(status, 8) {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, text::decode_latin1(&buf.read_bytes(7)?));
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()?.wrapping_mul(1000));
            position.set(Position::KEY_HOURS, units::ms_from_hours(buf.read_unsigned_short()? as i64));
        }

        if bits::check(status, 6) {
            // Traccar gives up here and drops the positions before this one.
            tracing::warn!("Extension data is not supported");
            return Ok(Some(vec![position]));
        }

        positions.push(position);
    }

    Ok(Some(positions))
}

fn decode_x(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let count = buf.read_unsigned_byte()?;

    let Some(session) = ctx.device_session(&[&read_imei(buf)?])? else { return Ok(None) };

    let mut positions = Vec::new();
    for _ in 0..count {
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_INDEX, buf.read_unsigned_byte()?);
        let mask = ((buf.read_unsigned_short()? as i64) << 32) + buf.read_unsigned_int()?;
        position.set_device_time(read_time(buf)?);
        position.set(Position::KEY_EVENT, buf.read_unsigned_int()?);
        position.set(Position::KEY_STATUS, buf.read_unsigned_short()?);

        if bits::check(mask, 0) {
            position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64 / 5.0);
            position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
        }

        if bits::check(mask, 1) {
            position.set_valid(true);
            position.set_fix_time(read_time(buf)?);
            position.set_latitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_longitude(buf.read_int()? as f64 / 1000000.0)?;
            position.set_speed(units::knots_from_kph((buf.read_unsigned_byte()? * 2) as f64));
            buf.read_unsigned_byte()?; // max speed since last report
            position.set_course((buf.read_unsigned_byte()? * 2) as f64);
            position.set_altitude((buf.read_unsigned_byte()? * 20) as f64);
            position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()? * 100);
        } else {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        decode_extended(&mut position, buf, mask)?;

        positions.push(position);
    }

    Ok(Some(positions))
}

/// Everything after the location in a report of protocol X.
fn decode_extended(position: &mut Position, buf: &mut ByteBuf, mask: i64) -> Result<()> {
    if bits::check(mask, 2) {
        buf.read_unsigned_short()?; // states
        buf.read_unsigned_short()?; // changes mask
    }

    if bits::check(mask, 3) {
        buf.read_unsigned_short()?; // adc1
        buf.read_unsigned_short()?; // adc2
    }

    if bits::check(mask, 4) {
        for key in ["xMax", "xMin", "yMax", "yMin", "zMax", "zMin"] {
            position.set(key, buf.read_byte()?);
        }
        position.set("idleHours", buf.read_unsigned_short()?);
    }

    if bits::check(mask, 5) {
        let value = buf.read_unsigned_byte()?;
        position.set(Position::KEY_SATELLITES, bits::to(value, 4));
        position.set(Position::KEY_RSSI, bits::from(value, 4));
    }

    if bits::check(mask, 6) {
        buf.read_unsigned_short()?; // mcc
        buf.read_unsigned_short()?; // mnc
    }

    if bits::check(mask, 7) {
        buf.read_unsigned_byte()?; // geofences
    }

    if bits::check(mask, 8) {
        buf.read_unsigned_byte()?; // source
        buf.read_long()?; // driver id
    }

    if bits::check(mask, 9) {
        buf.read_unsigned_byte()?; // source
        buf.skip_bytes(10)?; // trailer id
        buf.read_unsigned_byte()?; // status
    }

    if bits::check(mask, 10) {
        position.set("axleWeight", buf.read_unsigned_short()?);
    }

    if bits::check(mask, 11) {
        decode_totals(position, buf)?;
    }

    if bits::check(mask, 12) {
        decode_engine(position, buf, "fmsStatus", "fmsEvents")?;
        position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int()? as f64 * 0.5);
    }

    if bits::check(mask, 13) {
        decode_engine(position, buf, "obdStatus", "obdEvents")?;
        position.set(Position::KEY_FUEL_USED, buf.read_unsigned_short()? as f64 / 10.0);
    }

    if bits::check(mask, 14) {
        for i in 1..=5 {
            position.set(format!("dtc{i}"), text::decode_latin1(&buf.read_bytes(5)?));
        }
    }

    if bits::check(mask, 15) {
        decode_totals(position, buf)?;
        position.set("axleWeight", buf.read_unsigned_short()?);
        position.set("tripFuelUsed", buf.read_unsigned_short()? as f64 / 10.0);
        position.set("tripCruise", buf.read_unsigned_short()?);
        position.set(Position::KEY_ODOMETER_SERVICE, buf.read_unsigned_short()? * 5);
    }

    if bits::check(mask, 16) {
        decode_totals(position, buf)?;
        buf.read_unsigned_short()?; // time with mil on
        buf.read_unsigned_short()?; // distance with mil on
    }

    if bits::check(mask, 17) {
        for i in 1..=6 {
            position.set(format!("{}{i}", Position::PREFIX_TEMP), buf.read_short()? as f64 / 10.0);
        }
        for i in 1..=3 {
            position.set(format!("setpoint{i}"), buf.read_byte()? as f64 * 0.5);
        }
        buf.read_unsigned_byte()?; // refrigerator fuel level
        buf.read_unsigned_short()?; // refrigerator total engine hours
        buf.read_unsigned_short()?; // refrigerator total standby hours
        buf.read_unsigned_short()?; // refrigerator status
        buf.read_unsigned_medium()?; // alarm flags
    }

    if bits::check(mask, 18) {
        for i in 1..=4 {
            let temperature = (buf.read_unsigned_short()? - 550) as f64 / 10.0;
            position.set(format!("{}{i}", Position::PREFIX_TEMP), temperature);
        }
    }

    if bits::check(mask, 19) {
        position.set("alarmCount", buf.read_unsigned_byte()?);
        position.set("alarmQueue", buf.read_hex(16)?);
    }

    if bits::check(mask, 32) {
        for i in 1..=6 {
            position.set(format!("sensor{i}"), buf.read_unsigned_medium()?);
        }
    }

    Ok(())
}

/// Odometer and engine hours. Both wrap around like Java's `int`.
fn decode_totals(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()?.wrapping_mul(1000));
    position.set(Position::KEY_HOURS, buf.read_unsigned_short()?.wrapping_mul(3_600_000));
    Ok(())
}

/// The part that FMS and OBD reports have in common.
fn decode_engine(position: &mut Position, buf: &mut ByteBuf, status: &str, events: &str) -> Result<()> {
    position.set("wheelSpeedMax", buf.read_unsigned_byte()?);
    position.set("wheelSpeedAvg", buf.read_unsigned_byte()?);
    position.set("rpmMax", buf.read_unsigned_byte()? * 32);
    position.set("rpmAvg", buf.read_unsigned_byte()? * 32);
    position.set("acceleratorMax", buf.read_unsigned_byte()?);
    position.set("acceleratorAvg", buf.read_unsigned_byte()?);
    position.set("engineLoadMax", buf.read_unsigned_byte()?);
    position.set("engineLoadAvg", buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER_TRIP, buf.read_unsigned_short()? * 100);
    position.set(Position::KEY_COOLANT_TEMP, buf.read_byte()? + 40);
    position.set(status, buf.read_unsigned_short()?);
    position.set(events, buf.read_unsigned_short()?);
    position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?);
    Ok(())
}

fleet_core::protocol_test!("astra", |pipeline, class, _args| match class {
    "AstraProtocolDecoder" => {
        pipeline.decoder(AstraDecoder);
    }
    other => panic!("{other}"),
});
