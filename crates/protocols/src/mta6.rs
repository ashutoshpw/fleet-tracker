// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::f64::consts::PI;

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("mta6").tcp(|pipeline, config| {
        let simple = !config.get_bool(&keys::PROTOCOL_CAN.with_prefix("mta6"));
        pipeline.http(MAX_HTTP_LENGTH).decoder(Mta6Decoder { simple });
    })
}

struct Mta6Decoder {
    simple: bool,
}

impl ProtocolDecoder for Mta6Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_request()?.body;

        buf.skip_bytes(java::len("id="))?;
        let index = buf.index_of(buf.reader_index(), buf.writer_index(), b'&');
        let unique_id = buf.read_string(index - buf.reader_index())?;
        let Some(session) = ctx.device_session(&[&unique_id])? else { return Ok(None) };
        buf.skip_bytes(java::len("&bin="))?;

        let packet_id = buf.read_unsigned_byte()?;
        let offset = buf.read_unsigned_byte()?; // dataOffset
        let packet_count = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // reserved
        buf.read_unsigned_byte()?; // timezone
        buf.skip_bytes(offset - 5)?;

        send_responses(ctx, packet_id, packet_count);

        match packet_id {
            0x31 | 0x32 | 0x36 if self.simple => parse_format_a1(ctx, &session, &mut buf).map(|p| Some(vec![p])),
            0x31 | 0x32 | 0x36 => parse_format_a(ctx, &session, &mut buf).map(Some),
            _ => Ok(None), // 0x34 0x38 0x4F 0x59
        }
    }
}

fn send_responses(ctx: &mut Context, packet_id: i32, packet_count: i32) {
    // Traccar sends neither of these with a content length.
    ctx.write(HttpResponse { status: 100, headers: Vec::new(), body: ByteBuf::new() });

    let mut body = ByteBuf::from("#ACK#");
    body.write_byte(packet_id).write_byte(packet_count).write_byte(0);
    ctx.write(HttpResponse { status: 200, headers: Vec::new(), body });
}

/// Reads floats that are sent as the part that changed since the previous one.
#[derive(Default)]
struct FloatReader {
    previous: i32,
}

impl FloatReader {
    fn read_float(&mut self, buf: &mut ByteBuf) -> Result<f32> {
        let (kept, changed) = match buf.get_unsigned_byte(buf.reader_index())? >> 6 {
            0 => (0, buf.read_int()?),
            1 => (0xffffff00u32, buf.read_unsigned_byte()? & 0x3f),
            2 => (0xffff0000, buf.read_unsigned_short()? & 0x3fff),
            _ => (0xff000000, buf.read_unsigned_medium()? & 0x3fffff),
        };
        self.previous = (self.previous & kept as i32).wrapping_add(changed << 2);
        Ok(f32::from_bits(self.previous as u32))
    }

    /// Radians in the message, degrees in the result.
    fn read_angle(&mut self, buf: &mut ByteBuf) -> Result<f64> {
        Ok(self.read_float(buf)? as f64 / PI * 180.0)
    }
}

fn read_float(buf: &mut ByteBuf) -> Result<f32> {
    FloatReader::default().read_float(buf)
}

#[derive(Default)]
struct TimeReader {
    reader: FloatReader,
    week_number: i64,
}

impl TimeReader {
    fn read_time(&mut self, buf: &mut ByteBuf) -> Result<Date> {
        let week_time = (self.reader.read_float(buf)? * 1000.0) as i64;
        if self.week_number == 0 {
            self.week_number = buf.read_unsigned_short()? as i64;
        }
        let millis = self.week_number * 7 * 24 * 60 * 60 * 1000 + week_time;
        Ok(DateBuilder::new().set_date(1980, 1, 6).add_millis(millis).get_date())
    }
}

fn skip_events(buf: &mut ByteBuf) -> Result<()> {
    let mut event = buf.read_unsigned_byte()?;
    if bits::check(event, 7) {
        if bits::check(event, 6) {
            buf.skip_bytes(8)?;
        } else {
            while bits::check(event, 7) {
                event = buf.read_unsigned_byte()?;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct FormatAReader {
    latitude: FloatReader,
    longitude: FloatReader,
    time: TimeReader,
}

impl FormatAReader {
    /// The outer error means that the data ended. Java catches this `IndexOutOfBoundsException` and keeps the
    /// records before it. The inner error means wrong coordinates, which drop the whole message.
    fn read_record(&mut self, position: &mut Position, buf: &mut ByteBuf) -> Result<Result<()>> {
        let flags = buf.read_unsigned_byte()?;
        skip_events(buf)?;

        if let Err(error) = position.set_latitude(self.latitude.read_angle(buf)?) {
            return Ok(Err(error));
        }
        if let Err(error) = position.set_longitude(self.longitude.read_angle(buf)?) {
            return Ok(Err(error));
        }
        position.set_time(self.time.read_time(buf)?);

        if bits::check(flags, 0) {
            buf.read_unsigned_byte()?; // status
        }

        if bits::check(flags, 1) {
            position.set_altitude(buf.read_unsigned_short()? as f64);
        }

        if bits::check(flags, 2) {
            position.set_speed((buf.read_unsigned_short()? & 0x03ff) as f64);
            position.set_course(buf.read_unsigned_byte()? as f64);
        }

        if bits::check(flags, 3) {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_short()? * 1000);
        }

        if bits::check(flags, 4) {
            position.set(format!("{}Accumulator1", Position::KEY_FUEL_CONSUMPTION), buf.read_unsigned_int()?);
            position.set(format!("{}Accumulator2", Position::KEY_FUEL_CONSUMPTION), buf.read_unsigned_int()?);
            position.set("hours1", buf.read_unsigned_short()?);
            position.set("hours2", buf.read_unsigned_short()?);
        }

        if bits::check(flags, 5) {
            for i in 1..=4 {
                position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short()? & 0x03ff);
            }
        }

        if bits::check(flags, 6) {
            read_temperature_and_input(position, buf)?;
        }

        if bits::check(flags, 7) {
            read_power(position, buf)?;

            let value = buf.read_unsigned_byte()?;
            position.set(Position::KEY_RSSI, (value >> 4) & 0x07);

            let satellites = value & 0x0f;
            position.set_valid(satellites >= 3);
            position.set(Position::KEY_SATELLITES, satellites);
        }

        Ok(Ok(()))
    }
}

fn read_temperature_and_input(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_byte()?);
    // the upper 4 bits are control
    position.set(Position::KEY_INPUT, buf.read_unsigned_short()? & 0x0fff);
    buf.read_unsigned_short()?; // old sensor state (& 0x0fff)
    Ok(())
}

fn read_power(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_BATTERY, buf.get_unsigned_byte(buf.reader_index())? >> 2);
    position.set(Position::KEY_POWER, buf.read_unsigned_short()? & 0x03ff);
    position.set(Position::KEY_DEVICE_TEMP, buf.read_byte()?);
    Ok(())
}

fn parse_format_a(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Vec<Position>> {
    let mut positions = Vec::new();
    let mut reader = FormatAReader::default();
    while buf.is_readable() {
        let mut position = ctx.new_position(session);
        match reader.read_record(&mut position, buf) {
            Ok(record) => {
                record?;
                positions.push(position);
            }
            Err(error) => {
                tracing::warn!("MTA6 parsing error: {error:#}");
                break;
            }
        }
    }
    Ok(positions)
}

fn parse_format_a1(ctx: &Context, session: &DeviceSession, buf: &mut ByteBuf) -> Result<Position> {
    let mut position = ctx.new_position(session);

    let flags = buf.read_unsigned_byte()?;
    skip_events(buf)?;

    position.set_latitude(FloatReader::default().read_angle(buf)?)?;
    position.set_longitude(FloatReader::default().read_angle(buf)?)?;
    position.set_time(TimeReader::default().read_time(buf)?);

    position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);

    if bits::check(flags, 0) {
        position.set_altitude(buf.read_unsigned_short()? as f64);
        position.set_speed(buf.read_unsigned_byte()? as f64);
        position.set_course(buf.read_byte()? as f64);
        position.set(Position::KEY_ODOMETER, read_float(buf)?);
    }

    if bits::check(flags, 1) {
        position.set(Position::KEY_FUEL_CONSUMPTION, read_float(buf)?);
        position.set(Position::KEY_HOURS, units::ms_from_hours_f64(read_float(buf)? as f64));
        position.set("tank", buf.read_unsigned_byte()? as f64 * 0.4);
    }

    if bits::check(flags, 2) {
        position.set("engine", buf.read_unsigned_short()? as f64 * 0.125);
        position.set("pedals", buf.read_unsigned_byte()?);
        position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_byte()? - 40);
        position.set(Position::KEY_ODOMETER_SERVICE, buf.read_unsigned_short()?);
    }

    if bits::check(flags, 3) {
        position.set(Position::KEY_FUEL, buf.read_unsigned_short()?);
        for i in 2..=4 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short()?);
        }
    }

    if bits::check(flags, 4) {
        read_temperature_and_input(&mut position, buf)?;
    }

    if bits::check(flags, 5) {
        read_power(&mut position, buf)?;

        let value = buf.read_unsigned_byte()?;
        position.set(Position::KEY_RSSI, value >> 5);

        let satellites = value & 0x1f;
        position.set_valid(satellites >= 3);
        position.set(Position::KEY_SATELLITES, satellites);
    }

    // other data

    Ok(position)
}

// Traccar has no tests for this protocol, so there are no recorded vectors. These cases are made by hand.
#[cfg(test)]
mod tests {
    use super::*;

    /// A full float as sent: the upper two bits are zero, because the value is shifted by two.
    fn write_float(buf: &mut ByteBuf, value: f32) {
        buf.write_int((value.to_bits() >> 2) as i32);
    }

    #[test]
    fn reads_shortened_floats() {
        let mut buf = ByteBuf::new();
        write_float(&mut buf, 0.5);
        buf.write_byte(0x40 | 0x05).write_short(0x8000 | 0x0123).write_medium(0xc00000 | 0x012345);
        let mut reader = FloatReader::default();
        let base = 0.5f32.to_bits();
        let read: Vec<u32> = (0..4).map(|_| reader.read_float(&mut buf).unwrap().to_bits()).collect();
        assert_eq!(read, [base, base | 0x05 << 2, base | 0x0123 << 2, base | 0x012345 << 2]);
        assert!(!buf.is_readable());
    }

    #[test]
    fn reads_week_number_once() {
        let mut buf = ByteBuf::new();
        write_float(&mut buf, 1.5);
        buf.write_short(1);
        write_float(&mut buf, 2.0);
        let mut reader = TimeReader::default();
        assert_eq!(reader.read_time(&mut buf).unwrap().to_iso(), "1980-01-13T00:00:01.500+00:00");
        assert_eq!(reader.read_time(&mut buf).unwrap().to_iso(), "1980-01-13T00:00:02.000+00:00");
    }

    #[test]
    fn keeps_records_before_the_data_ends() {
        let mut buf = ByteBuf::new();
        buf.write_byte(0x02).write_byte(0); // flags, event
        write_float(&mut buf, (PI / 4.0) as f32);
        write_float(&mut buf, (PI / 2.0) as f32);
        write_float(&mut buf, 0.0);
        buf.write_short(1000).write_short(120); // week, altitude
        buf.write_byte(0x02);

        let mut reader = FormatAReader::default();
        let mut position = Position::new("mta6");
        assert!(reader.read_record(&mut position, &mut buf).unwrap().is_ok());
        assert!((position.latitude - 45.0).abs() < 1e-4 && (position.longitude - 90.0).abs() < 1e-4);
        assert_eq!(position.altitude, 120.0);
        assert!(reader.read_record(&mut position, &mut buf).is_err());
    }

    #[test]
    fn rejects_wrong_coordinates() {
        let mut buf = ByteBuf::new();
        buf.write_byte(0).write_byte(0);
        write_float(&mut buf, 3.0);
        write_float(&mut buf, 0.0);
        let result = FormatAReader::default().read_record(&mut Position::new("mta6"), &mut buf);
        assert!(result.unwrap().is_err());
    }
}
