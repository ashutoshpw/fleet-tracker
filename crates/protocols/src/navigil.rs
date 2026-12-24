// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("navigil").tcp(|pipeline, _config| {
        pipeline.frame(NavigilFrameDecoder).decoder(NavigilDecoder::new());
    })
}

const MESSAGE_HEADER: i32 = 20;
const PREAMBLE: i64 = 0x2477F5F6;

struct NavigilFrameDecoder;

impl FrameDecoder for NavigilFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        // Check minimum length
        if buf.readable_bytes() < MESSAGE_HEADER {
            return Ok(None);
        }

        // Check for preamble
        let has_preamble = buf.get_unsigned_int_le(buf.reader_index())? == PREAMBLE;

        // Check length and return buffer
        let mut length = buf.get_unsigned_short_le(buf.reader_index() + 6)?;
        if buf.readable_bytes() >= length {
            if has_preamble {
                buf.read_unsigned_int_le()?;
                length -= 4;
            }
            return buf.read_slice(length).map(Some);
        }

        Ok(None)
    }
}

const LEAP_SECONDS_DELTA: i64 = 25;

const MSG_UNIT_REPORT: i32 = 8;
const MSG_TG2_REPORT: i32 = 12;
const MSG_POSITION_REPORT: i32 = 13;
const MSG_POSITION_REPORT_2: i32 = 15;
const MSG_SNAPSHOT4: i32 = 17;
const MSG_TRACKING_DATA: i32 = 18;
const MSG_ACKNOWLEDGEMENT: i32 = 255;

struct NavigilDecoder {
    sender_sequence_number: i32,
}

fn convert_timestamp(timestamp: i64) -> Date {
    Date::from_seconds(timestamp - LEAP_SECONDS_DELTA)
}

fn read_coordinates(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;
    position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)
}

fn parse_unit_report(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_valid(true);

    buf.read_unsigned_short_le()?; // report trigger
    position.set(Position::KEY_FLAGS, buf.read_unsigned_short_le()?);

    read_coordinates(position, buf)?;
    position.set_altitude(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_short_le()?);
    position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_short_le()?);
    position.set("gpsAntennaState", buf.read_unsigned_short_le()?);

    position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.194384);
    position.set_course(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    position.set(Position::KEY_DISTANCE, buf.read_unsigned_int_le()?);

    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);

    position.set(Position::KEY_CHARGE, buf.read_unsigned_short_le()?);

    position.set_time(convert_timestamp(buf.read_unsigned_int_le()?));
    Ok(())
}

fn parse_tg2_report(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_valid(true);

    buf.read_unsigned_short_le()?; // report trigger
    buf.read_unsigned_byte()?; // reserved
    buf.read_unsigned_byte()?; // assisted GPS age

    position.set_time(convert_timestamp(buf.read_unsigned_int_le()?));

    read_coordinates(position, buf)?;
    position.set_altitude(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_byte()?);

    position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.194384);
    position.set_course(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    position.set("maximumSpeed", buf.read_unsigned_short_le()?);
    position.set("minimumSpeed", buf.read_unsigned_short_le()?);

    position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_short_le()?); // VSAUT1 voltage
    position.set(format!("{}2", Position::PREFIX_IO), buf.read_unsigned_short_le()?); // VSAUT2 voltage
    position.set(format!("{}3", Position::PREFIX_IO), buf.read_unsigned_short_le()?); // solar voltage

    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);
    Ok(())
}

fn parse_position_report(position: &mut Position, buf: &mut ByteBuf, timestamp: i64) -> Result<()> {
    position.set_time(convert_timestamp(timestamp));

    position.set_latitude(buf.read_medium_le()? as f64 / 50000.0)?;
    position.set_longitude(buf.read_medium_le()? as f64 / 50000.0)?;

    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set_course((buf.read_unsigned_byte()? * 2) as f64);

    position.set_valid(buf.read_unsigned_byte()? & 0xc0 == 0xc0);

    buf.read_unsigned_byte()?; // reserved
    Ok(())
}

fn parse_position_report_2(position: &mut Position, buf: &mut ByteBuf, timestamp: i64) -> Result<()> {
    position.set_time(convert_timestamp(timestamp));

    read_coordinates(position, buf)?;

    buf.read_unsigned_byte()?; // report trigger

    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

    position.set_valid(buf.read_unsigned_byte()? & 0xc0 == 0xc0);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    Ok(())
}

fn parse_snapshot4(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    buf.read_unsigned_byte()?; // report trigger
    buf.read_unsigned_byte()?; // position fix source
    buf.read_unsigned_byte()?; // GNSS fix quality
    buf.read_unsigned_byte()?; // GNSS assistance age

    position.set_valid(bits::check(buf.read_unsigned_int_le()?, 10));

    position.set_time(convert_timestamp(buf.read_unsigned_int_le()?));

    read_coordinates(position, buf)?;
    position.set_altitude(buf.read_unsigned_short_le()? as f64);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_byte()?);

    position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.194384);
    position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);

    position.set("maximumSpeed", buf.read_unsigned_byte()?);
    position.set("minimumSpeed", buf.read_unsigned_byte()?);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);

    position.set(format!("{}1", Position::PREFIX_IO), buf.read_unsigned_byte()?); // supply voltage 1
    position.set(format!("{}2", Position::PREFIX_IO), buf.read_unsigned_byte()?); // supply voltage 2
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);
    Ok(())
}

fn parse_tracking_data(position: &mut Position, buf: &mut ByteBuf, timestamp: i64) -> Result<()> {
    position.set_time(convert_timestamp(timestamp));

    buf.read_unsigned_byte()?; // tracking mode

    position.set_valid(bits::check(buf.read_unsigned_byte()?, 0));

    buf.read_unsigned_short_le()?; // duration

    read_coordinates(position, buf)?;

    position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
    position.set_course(buf.read_unsigned_byte()? as f64 * 2.0);

    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);
    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    Ok(())
}

impl NavigilDecoder {
    fn new() -> Self {
        Self { sender_sequence_number: 1 }
    }

    fn send_acknowledgment(&mut self, ctx: &mut Context, sequence_number: i32) {
        let mut data = ByteBuf::new();
        data.write_short_le(sequence_number).write_short_le(0); // OK

        let mut message = ByteBuf::new();
        message
            .write_byte(1)
            .write_byte(0)
            .write_short_le(self.sender_sequence_number)
            .write_short_le(MSG_ACKNOWLEDGEMENT)
            .write_short_le(MESSAGE_HEADER + data.readable_bytes())
            .write_short_le(0)
            .write_short_le(checksum::crc16(checksum::CRC16_CCITT_FALSE, data.as_slice()))
            .write_int_le(0)
            .write_int_le((Date::now().millis() / 1000 + LEAP_SECONDS_DELTA) as i32)
            .write_buf(&data);
        self.sender_sequence_number = self.sender_sequence_number.wrapping_add(1);

        ctx.write(message);
    }
}

impl ProtocolDecoder for NavigilDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // protocol version
        buf.read_unsigned_byte()?; // version id
        let sequence_number = buf.read_unsigned_short_le()?;
        let message_id = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // length
        let flags = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // checksum

        let id = buf.read_unsigned_int_le()?.to_string();
        let Some(session) = ctx.device_session(&[&id])? else { return Ok(None) };

        let timestamp = buf.read_unsigned_int_le()?;

        if !bits::check(flags, 0) {
            self.send_acknowledgment(ctx, sequence_number);
        }

        let mut position = ctx.new_position(&session);
        position.set(Position::KEY_INDEX, sequence_number);
        match message_id {
            MSG_UNIT_REPORT => parse_unit_report(&mut position, &mut buf)?,
            MSG_TG2_REPORT => parse_tg2_report(&mut position, &mut buf)?,
            MSG_POSITION_REPORT => parse_position_report(&mut position, &mut buf, timestamp)?,
            MSG_POSITION_REPORT_2 => parse_position_report_2(&mut position, &mut buf, timestamp)?,
            MSG_SNAPSHOT4 => parse_snapshot4(&mut position, &mut buf)?,
            MSG_TRACKING_DATA => parse_tracking_data(&mut position, &mut buf, timestamp)?,
            _ => return Ok(None),
        }
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("navigil", |pipeline, class, _args| match class {
    "NavigilProtocolDecoder" => {
        pipeline.decoder(NavigilDecoder::new());
    }
    other => panic!("{other}"),
});
