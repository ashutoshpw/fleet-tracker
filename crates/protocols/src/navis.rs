// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("navis").data_commands(&[Command::TYPE_CUSTOM]).tcp(|pipeline, _config| {
        pipeline.frame(NavisFrameDecoder::default()).encoder(NavisEncoder).decoder(NavisDecoder::default());
    })
}

/// Size of one FLEX record as negotiated by the decoder. The frame decoder needs it to split FLEX messages.
#[derive(Default)]
struct FlexDataSize(i32);

const NTCB_HEADER_LENGTH: i32 = 16;
const NTCB_LENGTH_OFFSET: i32 = 12;
const FLEX_HEADER_LENGTH: i32 = 2;
const KEEP_ALIVE: i32 = 0x7F;

#[derive(Default)]
struct NavisFrameDecoder {
    flex_data_size: i32,
}

impl NavisFrameDecoder {
    /// Bytes after the two-character FLEX header, or `None` if that isn't known yet.
    fn flex_length(&self, buf: &ByteBuf) -> Result<Option<i32>> {
        let start = buf.reader_index();
        let size = self.flex_data_size;
        Ok(Some(match buf.get_string(start, 2)?.as_str() {
            // FLEX 1.0
            "~A" => size.wrapping_mul(buf.get_byte(start + FLEX_HEADER_LENGTH)?) + 1 + 1,
            "~T" => size + 4 + 1,
            "~C" => size + 1,
            // FLEX 2.0 (extra packages)
            "~E" => {
                let mut length = 1;
                for _ in 0..buf.get_byte(start + FLEX_HEADER_LENGTH)? {
                    if buf.readable_bytes() <= FLEX_HEADER_LENGTH + length + 1 {
                        return Ok(None);
                    }
                    // Traccar uses an absolute index here.
                    length += buf.get_unsigned_short(length + FLEX_HEADER_LENGTH)? + 2;
                }
                length + 1
            }
            "~X" => buf.get_unsigned_short_le(start + FLEX_HEADER_LENGTH)? + 4 + 1,
            _ => return Ok(None),
        }))
    }
}

impl FrameDecoder for NavisFrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.get_byte(buf.reader_index())? == KEEP_ALIVE {
            return buf.read_slice(1).map(Some);
        }

        if self.flex_data_size == 0 {
            self.flex_data_size = ctx.state::<FlexDataSize>().0;
        }

        if self.flex_data_size > 0 {
            if buf.readable_bytes() > FLEX_HEADER_LENGTH {
                let Some(length) = self.flex_length(buf)? else { return Ok(None) };
                if buf.readable_bytes() >= FLEX_HEADER_LENGTH + length {
                    return buf.read_slice(buf.readable_bytes()).map(Some);
                }
            }
        } else {
            if buf.readable_bytes() < NTCB_HEADER_LENGTH {
                return Ok(None);
            }
            let length = NTCB_HEADER_LENGTH + buf.get_unsigned_short_le(buf.reader_index() + NTCB_LENGTH_OFFSET)?;
            if buf.readable_bytes() >= length {
                return buf.read_slice(length).map(Some);
            }
        }

        Ok(None)
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setFlexDataSize" => self.flex_data_size = value.as_i32().unwrap_or_default(),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

#[rustfmt::skip]
const FLEX_FIELDS_SIZES: [i32; 255] = [
    4, 2, 4, 1, 1, 1, 1, 1, 4, 4, 4, 4, 4, 2, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 4, 4, 2, 2,
    4, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 2, 1, 4, 2, 2, 2, 2, 2, 1, 1, 1, 2, 4, 2, 1,
    // FLEX 2.0
    8, 2, 1, 16, 4, 2, 4, 37, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 6, 12, 24, 48, 1, 1, 1, 1, 4, 4,
    1, 4, 2, 6, 2, 6, 2, 2, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 1,
    // FLEX 3.0
    1, 1, 1, 1, 4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 2, 2, 1, 1, 2, 3, 2, 1, 1, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 2, 4, 4, 4, 2, 4, 2, 2, 4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 4, 4,
    4, 4, 6, 3, 1, 2, 2, 1, 4, 5, 4, 4, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 8, 8, 8,
];

const F10: i32 = 0x01;
const F20: i32 = 0x02;
const F30: i32 = 0x03;
const F40: i32 = 0x04;
const F50: i32 = 0x05;
const F51: i32 = 0x15;
const F52: i32 = 0x25;
const F60: i32 = 0x06;

/// Reads one record of an array or single message.
type PositionParser = fn(&NavisDecoder, Position, &mut ByteBuf) -> Result<Position>;

#[derive(Default)]
struct NavisDecoder {
    prefix: String,
    device_unique_id: i64,
    server_id: i64,
    flex_bit_field_size: i32,
    flex_bit_field: [u8; 32],
}

impl NavisDecoder {
    fn parse_ntcb_position(&self, mut position: Position, buf: &mut ByteBuf) -> Result<Position> {
        let format = if buf.get_unsigned_byte(buf.reader_index())? == 0 {
            buf.read_unsigned_short_le()?
        } else {
            buf.read_unsigned_byte()?
        };
        position.set("format", format);

        position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?);
        position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?);

        buf.skip_bytes(6)?; // event time

        let armed_status = buf.read_unsigned_byte()?;
        if matches!(format, F10 | F20 | F30 | F40 | F50 | F51 | F52) {
            position.set(Position::KEY_ARMED, bits::to(armed_status, 7));
            if bits::check(armed_status, 7) {
                position.add_alarm(Position::ALARM_GENERAL);
            }
        } else if format == F60 {
            position.set(Position::KEY_ARMED, bits::check(armed_status, 0));
            if bits::check(armed_status, 1) {
                position.add_alarm(Position::ALARM_GENERAL);
            }
        }

        position.set(Position::KEY_STATUS, buf.read_unsigned_byte()?);
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

        match format {
            F10 | F20 | F30 => {
                let output = buf.read_unsigned_short_le()?;
                position.set(Position::KEY_OUTPUT, output);
                set_flags(&mut position, Position::PREFIX_OUT, 1, output, 16);
            }
            F50 | F51 | F52 => {
                let ext_field = buf.read_unsigned_byte()?;
                position.set(Position::KEY_OUTPUT, bits::to(ext_field, 2));
                set_flags(&mut position, Position::PREFIX_OUT, 1, ext_field, 2);
                position.set(Position::KEY_SATELLITES, bits::from(ext_field, 2));
            }
            F40 | F60 => {
                let output = buf.read_unsigned_byte()?;
                position.set(Position::KEY_OUTPUT, bits::to(output, 4));
                set_flags(&mut position, Position::PREFIX_OUT, 1, output, 4);
            }
            _ => {}
        }

        match format {
            F10 | F20 | F30 => {
                let input = buf.read_unsigned_short_le()?;
                position.set(Position::KEY_INPUT, input);
                set_flags(&mut position, Position::PREFIX_IN, 1, input, 16);
            }
            F40 => {
                let input = buf.read_unsigned_short_le()?;
                position.set(Position::KEY_INPUT, input);
                set_flags(&mut position, Position::PREFIX_IN, 1, input, 4);
                position.set(format!("{}5", Position::PREFIX_IN), bits::between(input, 4, 7));
                position.set(format!("{}6", Position::PREFIX_IN), bits::between(input, 7, 10));
                position.set(format!("{}7", Position::PREFIX_IN), bits::between(input, 10, 12));
                position.set(format!("{}8", Position::PREFIX_IN), bits::between(input, 12, 14));
            }
            F50 | F51 | F52 | F60 => {
                let input = buf.read_unsigned_byte()?;
                position.set(Position::KEY_INPUT, input);
                set_flags(&mut position, Position::PREFIX_IN, 1, input, 8);
            }
            _ => {}
        }

        position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0);

        if matches!(format, F10 | F20 | F30) {
            position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_short_le()?);
        }

        if matches!(format, F10 | F20 | F50 | F51 | F52 | F60) {
            position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
            position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }
        if format == F60 {
            position.set(format!("{}3", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }

        if matches!(format, F20 | F50 | F51 | F52 | F60) {
            buf.skip_bytes(4 + 4)?; // impulse counters
        }

        if format == F60 {
            buf.skip_bytes(2 + 2 + 8 * (1 + 2))?; // fuel
            read_temperatures(&mut position, buf)?;
            position.set(Position::KEY_AXLE_WEIGHT, buf.read_int_le()?);
            position.set(Position::KEY_RPM, buf.read_unsigned_short_le()?);
        }

        if matches!(format, F20 | F50 | F51 | F52 | F60) {
            let nav_sensor_state = buf.read_unsigned_byte()?;
            position.set_valid(bits::check(nav_sensor_state, 1));
            if format == F60 {
                position.set(Position::KEY_SATELLITES, bits::from(nav_sensor_state, 2));
            }

            let date_builder = DateBuilder::new()
                .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
                .set_date_reverse(buf.read_unsigned_byte()?, buf.read_unsigned_byte()? + 1, buf.read_unsigned_byte()?);
            position.set_time(date_builder.get_date());

            if format == F60 {
                position.set_latitude(buf.read_int_le()? as f64 / 600000.0)?;
                position.set_longitude(buf.read_int_le()? as f64 / 600000.0)?;
                position.set_altitude(buf.read_int_le()? as f64 / 10.0);
            } else {
                position.set_latitude(buf.read_float_le()? as f64 / std::f64::consts::PI * 180.0)?;
                position.set_longitude(buf.read_float_le()? as f64 / std::f64::consts::PI * 180.0)?;
            }

            position.set_speed(units::knots_from_kph(buf.read_float_le()? as f64));
            position.set_course(buf.read_unsigned_short_le()? as f64);

            position.set(Position::KEY_ODOMETER, buf.read_float_le()? * 1000.0);
            position.set(Position::KEY_DISTANCE, buf.read_float_le()? * 1000.0);

            buf.skip_bytes(2 + 2)?; // segment times
        }

        if matches!(format, F51 | F52) {
            buf.skip_bytes(2 + 1 + 2 + 2 + 1 + 2 + 2 + 1 + 2)?; // other
        }

        if matches!(format, F40 | F52) {
            read_temperatures(&mut position, buf)?;
        }

        Ok(position)
    }

    fn process_ntcb_single(&self, ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
        let position = self.parse_ntcb_position(ctx.new_position(session), buf)?;

        let mut response = ByteBuf::from("*<T");
        response.write_int_le(position.get_i64(Position::KEY_INDEX) as i32);
        self.send_ntcb_reply(ctx, &response);

        Ok(position.fix_time.is_some().then(|| vec![position]))
    }

    fn process_ntcb_array(&self, ctx: &mut Context, session: &DeviceSession, buf: &mut ByteBuf) -> Decoded {
        let (count, positions) = self.parse_array(Self::parse_ntcb_position, ctx, session, buf)?;

        let mut response = ByteBuf::from("*<A");
        response.write_byte(count);
        self.send_ntcb_reply(ctx, &response);

        Ok(positions)
    }

    /// Reads a count and that many records. Records without a time are dropped.
    fn parse_array(
        &self,
        parser: PositionParser,
        ctx: &Context,
        session: &DeviceSession,
        buf: &mut ByteBuf,
    ) -> Result<(i32, Option<Vec<Position>>)> {
        let mut positions = Vec::new();
        let count = buf.read_unsigned_byte()?;
        for _ in 0..count {
            let position = parser(self, ctx.new_position(session), buf)?;
            if position.fix_time.is_some() {
                positions.push(position);
            }
        }
        Ok((count, (!positions.is_empty()).then_some(positions)))
    }

    fn check_flex_bitfield(&self, index: i32) -> bool {
        self.flex_bit_field.get((index / 8) as usize).is_some_and(|&byte| bits::check(byte, 7 - index % 8))
    }

    fn parse_flex_position(&self, mut position: Position, buf: &mut ByteBuf) -> Result<Position> {
        let mut status = 0;
        let mut input = 0;
        let mut output = 0;

        for i in 0..self.flex_bit_field_size {
            if !self.check_flex_bitfield(i) {
                continue;
            }
            match i {
                0 => position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?),
                1 => position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?),
                2 => position.set_device_time(Date::from_seconds(buf.read_unsigned_int_le()?)),
                3 => {
                    let armed_status = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_ARMED, bits::check(armed_status, 0));
                    if bits::check(armed_status, 1) {
                        position.add_alarm(Position::ALARM_GENERAL);
                    }
                }
                4 => {
                    status = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_STATUS, status);
                }
                5 => position.set(Position::KEY_STATUS, join_bytes(status, buf.read_unsigned_byte()?)),
                6 => position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?),
                7 => {
                    let nav_sensor_state = buf.read_unsigned_byte()?;
                    position.set_valid(bits::check(nav_sensor_state, 1));
                    position.set(Position::KEY_SATELLITES, bits::from(nav_sensor_state, 2));
                }
                8 => position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?)),
                9 => position.set_latitude(buf.read_int_le()? as f64 / 600000.0)?,
                10 => position.set_longitude(buf.read_int_le()? as f64 / 600000.0)?,
                11 => position.set_altitude(buf.read_int_le()? as f64 / 10.0),
                12 => position.set_speed(units::knots_from_kph(buf.read_float_le()? as f64)),
                13 => position.set_course(buf.read_unsigned_short_le()? as f64),
                14 => position.set(Position::KEY_ODOMETER, buf.read_float_le()? * 1000.0),
                15 => position.set(Position::KEY_DISTANCE, buf.read_float_le()? * 1000.0),
                18 => position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0),
                19 => position.set(Position::KEY_BATTERY, buf.read_unsigned_short_le()? as f64 / 1000.0),
                20..=27 => position.set(format!("{}{}", Position::PREFIX_ADC, i - 19), buf.read_unsigned_short_le()?),
                28 => {
                    input = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_INPUT, input);
                    set_flags(&mut position, Position::PREFIX_IN, 1, input, 8);
                }
                29 => {
                    let input2 = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_INPUT, join_bytes(input, input2));
                    set_flags(&mut position, Position::PREFIX_IN, 9, input2, 8);
                }
                30 => {
                    output = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_OUTPUT, output);
                    set_flags(&mut position, Position::PREFIX_OUT, 1, output, 8);
                }
                31 => {
                    let output2 = buf.read_unsigned_byte()?;
                    position.set(Position::KEY_OUTPUT, join_bytes(output, output2));
                    set_flags(&mut position, Position::PREFIX_OUT, 9, output2, 8);
                }
                32 | 33 => position.set(format!("{}{}", Position::PREFIX_COUNT, i - 31), buf.read_unsigned_int_le()?),
                34 | 35 => position.set(format!("freq{}", i - 33), buf.read_unsigned_short_le()?),
                36 => position.set(Position::KEY_HOURS, buf.read_unsigned_int_le()? * 1000),
                37..=42 => {
                    let value = buf.read_unsigned_short_le()?;
                    position.set(format!("{}{}", Position::KEY_FUEL, i - 36), (value < 65500).then_some(value));
                }
                43 => {
                    let value = buf.read_unsigned_short_le()?;
                    position.set(Position::KEY_FUEL, (value < 65500).then_some(value));
                }
                44..=51 => position.set(format!("{}{}", Position::PREFIX_TEMP, i - 43), buf.read_byte()?),
                52 => read_level_or_volume(&mut position, buf, "obdFuelLevel", "obdFuel")?,
                53 => {
                    let fuel_used = buf.read_float_le()? as f64 * 0.5;
                    position.set(Position::KEY_FUEL_USED, (fuel_used >= 0.0).then_some(fuel_used));
                }
                54 => {
                    let value = buf.read_unsigned_short_le()?;
                    position.set(Position::KEY_RPM, (value != 0xFFFF).then_some(value));
                }
                55 => {
                    let value = buf.read_byte()?;
                    position.set(Position::KEY_COOLANT_TEMP, (value != -0x80).then_some(value));
                }
                56 => position.set(Position::KEY_OBD_ODOMETER, buf.read_float_le()? * 1000.0),
                57..=61 => {
                    let value = buf.read_unsigned_short_le()?;
                    position.set(format!("axleWeight{}", i - 56), (value != 0xFFFF).then_some(value));
                }
                62..=64 => {
                    let key = match i {
                        62 => "acceleratorPosition",
                        63 => "brakePosition",
                        _ => Position::KEY_ENGINE_LOAD,
                    };
                    let value = buf.read_unsigned_byte()?;
                    position.set(key, (value != 0xFF).then_some(value));
                }
                65 => read_level_or_volume(&mut position, buf, "obdAdBlueLevel", "obdAdBlue")?,
                66 => position.set("obdHours", buf.read_unsigned_int_le()? * 1000),
                67 => {
                    let value = buf.read_unsigned_short_le()?;
                    position.set(Position::KEY_ODOMETER_SERVICE, (value != 0xFFFF).then_some(value * 5000));
                }
                68 => position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_byte()?),
                // FLEX 2.0
                69 => {
                    let mut sat_visible = 0;
                    for _ in 0..8 {
                        sat_visible += buf.read_unsigned_byte()?;
                    }
                    position.set(Position::KEY_SATELLITES_VISIBLE, sat_visible);
                }
                70 => {
                    position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0);
                    position.set(Position::KEY_PDOP, buf.read_unsigned_byte()? as f64 / 10.0);
                }
                77..=82 => position.set(format!("fuelTemp{}", i - 76), buf.read_byte()?),
                162..=165 => {
                    let value = buf.read_short_le()?;
                    let temperature = (value != -0x8000).then_some(value as f64 / 20.0);
                    position.set(format!("{}{}", Position::PREFIX_TEMP, i + 9 - 162), temperature);
                }
                166..=169 => {
                    let value = buf.read_unsigned_byte()?;
                    position.set(format!("humidity{}", i - 165), (value != 0xFF).then_some(value as f64 * 0.5));
                }
                206..=221 => position.set(format!("user1Byte{}", i - 205), buf.read_unsigned_byte()?),
                222..=236 => position.set(format!("user2Byte{}", i - 221), buf.read_unsigned_short_le()?),
                237..=251 => position.set(format!("user4Byte{}", i - 236), buf.read_unsigned_int_le()?),
                252..=254 => position.set(format!("user8Byte{}", i - 251), buf.read_long_le()?),
                _ => {
                    if let Some(&size) = FLEX_FIELDS_SIZES.get(i as usize) {
                        buf.skip_bytes(size)?;
                    }
                }
            }
        }

        Ok(position)
    }

    fn parse_flex20_position(&self, mut position: Position, buf: &mut ByteBuf) -> Result<Position> {
        let length = buf.read_unsigned_short()?;
        if length <= buf.readable_bytes() && buf.read_unsigned_byte()? == 0x0A {
            buf.read_unsigned_byte()?; // length of static part

            position.set(Position::KEY_INDEX, buf.read_unsigned_int_le()?);

            position.set(Position::KEY_EVENT, buf.read_unsigned_short_le()?);
            buf.read_unsigned_int()?; // event time

            let nav_sensor_state = buf.read_unsigned_byte()?;
            position.set_valid(bits::check(nav_sensor_state, 1));
            position.set(Position::KEY_SATELLITES, bits::from(nav_sensor_state, 2));

            position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
            position.set_latitude(buf.read_int_le()? as f64 / 600000.0)?;
            position.set_longitude(buf.read_int_le()? as f64 / 600000.0)?;
            position.set_altitude(buf.read_int_le()? as f64 / 10.0);
            position.set_speed(units::knots_from_kph(buf.read_float_le()? as f64));
            position.set_course(buf.read_unsigned_short_le()? as f64);
            position.set(Position::KEY_ODOMETER, buf.read_float_le()? * 1000.0);

            // Skips the unused part. Traccar counts from the start of the message, so later records of an array
            // are misread or fail.
            buf.skip_bytes(length - buf.reader_index() - 1)?;
        }
        Ok(position)
    }

    fn process_flex_single(
        &self,
        parser: PositionParser,
        flex_header: &str,
        ctx: &mut Context,
        session: &DeviceSession,
        buf: &mut ByteBuf,
    ) -> Decoded {
        if flex_header != "~C" {
            buf.read_unsigned_int()?; // event index
        }

        let position = parser(self, ctx.new_position(session), buf)?;

        let mut response = ByteBuf::from(flex_header);
        response.write_int_le(position.get_i64(Position::KEY_INDEX) as i32);
        send_flex_reply(ctx, response);

        Ok(position.fix_time.is_some().then(|| vec![position]))
    }

    fn process_flex_array(
        &self,
        parser: PositionParser,
        flex_header: &str,
        ctx: &mut Context,
        session: &DeviceSession,
        buf: &mut ByteBuf,
    ) -> Decoded {
        let (count, positions) = self.parse_array(parser, ctx, session, buf)?;

        let mut response = ByteBuf::from(flex_header);
        response.write_byte(count);
        send_flex_reply(ctx, response);

        Ok(positions)
    }

    fn process_flex_negotiation(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        if buf.read_unsigned_byte()? != 0xB0 {
            return Ok(None);
        }

        let flex_protocol_version = buf.read_unsigned_byte()?;
        let flex_struct_version = buf.read_unsigned_byte()?;

        // At most 255, the number of known fields.
        self.flex_bit_field_size = buf.read_unsigned_byte()?;

        let bit_field = buf.read_bytes((self.flex_bit_field_size + 7) / 8)?;
        for (target, byte) in self.flex_bit_field.iter_mut().zip(bit_field) {
            *target = byte;
        }

        let fields = FLEX_FIELDS_SIZES.iter().zip(0..self.flex_bit_field_size);
        let flex_data_size = fields.filter(|&(_, i)| self.check_flex_bitfield(i)).map(|(size, _)| size).sum();
        ctx.state::<FlexDataSize>().0 = flex_data_size;

        let mut response = ByteBuf::from("*<FLEX");
        response.write_byte(0xB0).write_byte(flex_protocol_version).write_byte(flex_struct_version);
        self.send_ntcb_reply(ctx, &response);

        Ok(None)
    }

    fn process_handshake(&self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        buf.read_byte()?; // colon
        if ctx.device_session(&[&buf.to_ascii()])?.is_some() {
            self.send_ntcb_reply(ctx, &ByteBuf::from("*<S"));
        }
        Ok(None)
    }

    fn send_ntcb_reply(&self, ctx: &mut Context, data: &ByteBuf) {
        ctx.write(encode_message(&self.prefix, self.device_unique_id as i32, self.server_id as i32, data));
    }

    fn decode_ntcb(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        self.prefix = buf.read_string(4)?; // @NTC by default
        self.server_id = buf.read_unsigned_int_le()?;
        self.device_unique_id = buf.read_unsigned_int_le()?;
        let length = buf.read_unsigned_short_le()?;
        buf.skip_bytes(2)?; // header and data XOR checksum

        if length == 0 {
            return Ok(None); // keep alive message
        }

        let kind = buf.read_string(3)?;
        if kind == "*>S" {
            return self.process_handshake(ctx, buf);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        match kind.as_str() {
            "*>A" => self.process_ntcb_array(ctx, &session, buf),
            "*>T" => self.process_ntcb_single(ctx, &session, buf),
            "*>F" => {
                buf.skip_bytes(3)?;
                self.process_flex_negotiation(ctx, buf)
            }
            "*@C" => {
                let mut position = ctx.new_position(&session);
                ctx.last_location(&mut position, None);
                position.set(Position::KEY_RESULT, format!("*@C{}", buf.read_string(length - 3)?));
                Ok(Some(vec![position]))
            }
            _ => Ok(None),
        }
    }

    fn decode_flex(&self, ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
        if buf.get_byte(buf.reader_index())? == KEEP_ALIVE {
            return Ok(None);
        }

        let kind = buf.read_string(2)?;

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        match kind.as_str() {
            // FLEX 1.0
            "~A" => self.process_flex_array(Self::parse_flex_position, &kind, ctx, &session, buf),
            "~T" | "~C" => self.process_flex_single(Self::parse_flex_position, &kind, ctx, &session, buf),
            // FLEX 2.0 (extra packages)
            "~E" => self.process_flex_array(Self::parse_flex20_position, &kind, ctx, &session, buf),
            "~X" => self.process_flex_single(Self::parse_flex20_position, &kind, ctx, &session, buf),
            _ => Ok(None),
        }
    }
}

/// Stores the lowest `count` bits of a value as `<prefix><first>`, `<prefix><first + 1>` and so on.
fn set_flags(position: &mut Position, prefix: &str, first: i32, value: i32, count: i32) {
    for i in 0..count {
        position.set(format!("{prefix}{}", first + i), bits::check(value, i));
    }
}

/// Java `(short) (BitUtil.to(low, 8) | (high << 8))`.
fn join_bytes(low: i32, high: i32) -> i32 {
    (bits::to(low, 8) | (high << 8)) as i16 as i32
}

fn read_temperatures(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    for i in 1..=4 {
        position.set(format!("{}{i}", Position::PREFIX_TEMP), buf.read_byte()?);
    }
    Ok(())
}

/// The highest bit tells whether the value is a percentage or tenths of a litre.
fn read_level_or_volume(position: &mut Position, buf: &mut ByteBuf, level: &str, volume: &str) -> Result<()> {
    let value = buf.read_unsigned_short_le()?;
    if value != 0x7FFF {
        if bits::check(value, 15) {
            position.set(level, bits::to(value, 14));
        } else {
            position.set(volume, bits::to(value, 14) as f64 / 10.0);
        }
    }
    Ok(())
}

fn encode_message(prefix: &str, receiver: i32, sender: i32, content: &ByteBuf) -> ByteBuf {
    let mut buf = ByteBuf::from(prefix);
    buf.write_int_le(receiver)
        .write_int_le(sender)
        .write_short_le(content.readable_bytes())
        .write_byte(checksum::xor(content.as_slice()));
    buf.write_byte(checksum::xor(buf.as_slice()));
    buf.write_buf(content);
    buf
}

fn send_flex_reply(ctx: &mut Context, mut data: ByteBuf) {
    data.write_byte(checksum::crc8(checksum::CRC8_EGTS, data.as_slice()));
    ctx.write(data);
}

impl ProtocolDecoder for NavisDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        if buf.get_byte(buf.reader_index())? == b'@' as i32 {
            self.decode_ntcb(ctx, &mut buf)
        } else {
            self.decode_flex(ctx, &mut buf)
        }
    }
}

struct NavisEncoder;

impl ProtocolEncoder for NavisEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        match command.kind.as_str() {
            Command::TYPE_CUSTOM => {
                let data = command.get_string(Command::KEY_DATA).context("command has no data")?;
                Ok(Some(encode_message("@NTC", 0, 1, &ByteBuf::from(data.as_str())).into()))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("navis", |pipeline, class, _args| match class {
    "NavisFrameDecoder" => {
        pipeline.frame(NavisFrameDecoder::default());
    }
    "NavisProtocolDecoder" => {
        pipeline.decoder(NavisDecoder::default());
    }
    "NavisProtocolEncoder" => {
        pipeline.encoder(NavisEncoder);
    }
    other => panic!("{other}"),
});
