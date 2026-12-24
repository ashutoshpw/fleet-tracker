// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("egts").tcp(|pipeline, _config| {
        pipeline.frame(EgtsFrameDecoder).decoder(EgtsDecoder::default());
    })
}

const PT_RESPONSE: i32 = 0;
const PT_APPDATA: i32 = 1;

const SERVICE_TELEDATA: i32 = 2;

const MSG_RECORD_RESPONSE: i32 = 0;
const MSG_TERM_IDENTITY: i32 = 1;
const MSG_RESULT_CODE: i32 = 7;
const MSG_POS_DATA: i32 = 16;
const MSG_EXT_POS_DATA: i32 = 17;
const MSG_AD_SENSORS_DATA: i32 = 18;
const MSG_ABS_DIG_SENS_DATA: i32 = 23;
const MSG_ABS_AN_SENS_DATA: i32 = 24;
const MSG_LIQUID_LEVEL_SENSOR: i32 = 27;

/// 2010-01-01, the start of EGTS time.
const EPOCH_SECONDS: i64 = 1262304000;

struct EgtsFrameDecoder;

impl FrameDecoder for EgtsFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let header_length = buf.get_unsigned_byte(buf.reader_index() + 3)?;
        let frame_length = buf.get_unsigned_short_le(buf.reader_index() + 5)?;

        let length = header_length + frame_length + if frame_length > 0 { 2 } else { 0 };

        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

struct EgtsDecoder {
    use_object_id_as_device_id: bool,
    packet_id: i32,
}

impl Default for EgtsDecoder {
    fn default() -> Self {
        Self { use_object_id_as_device_id: true, packet_id: 0 }
    }
}

/// The positions of one record. Data after a position belongs to it until the next position.
struct Record {
    finished: Vec<Position>,
    current: Position,
    /// Whether the current position is to be reported.
    located: bool,
    adc_offset: i32,
}

impl Record {
    fn new(protocol: &str) -> Self {
        Self { finished: Vec::new(), current: Position::new(protocol), located: false, adc_offset: 0 }
    }

    fn finish_current(&mut self, protocol: &str) {
        let position = std::mem::replace(&mut self.current, Position::new(protocol));
        if std::mem::take(&mut self.located) {
            self.finished.push(position);
        }
        self.adc_offset = 0;
    }
}

/// An ID of fixed length. Java `trim()` removes control characters too, and Netty decodes ASCII one byte per
/// character, so bytes above 127 stay as they are.
fn read_id(buf: &mut ByteBuf, length: i32) -> Result<String> {
    let id = text::decode_latin1(&buf.read_bytes(length)?);
    Ok(id.trim_matches(|c: char| c <= ' ').to_owned())
}

impl EgtsDecoder {
    fn send_response(
        &mut self,
        ctx: &mut Context,
        packet_type: i32,
        index: i32,
        service_type: i32,
        kind: i32,
        content: ByteBuf,
    ) {
        if !ctx.has_channel() {
            return;
        }

        let mut data = ByteBuf::new();
        data.write_byte(kind).write_short_le(content.readable_bytes()).write_buf(&content);

        let mut record = ByteBuf::new();
        if packet_type == PT_RESPONSE {
            record.write_short_le(index).write_byte(0); // success
        }
        record
            .write_short_le(data.readable_bytes())
            .write_short_le(0)
            .write_byte(0) // flags (possibly 1 << 6)
            .write_byte(service_type)
            .write_byte(service_type)
            .write_buf(&data);
        let record_checksum = checksum::crc16(checksum::CRC16_CCITT_FALSE, record.as_slice());

        let mut response = ByteBuf::new();
        response
            .write_byte(1) // protocol version
            .write_byte(0) // security key id
            .write_byte(0) // flags
            .write_byte(5 + 2 + 2 + 2) // header length
            .write_byte(0) // encoding
            .write_short_le(record.readable_bytes())
            .write_short_le(self.packet_id)
            .write_byte(packet_type);
        self.packet_id = self.packet_id.wrapping_add(1);
        response.write_byte(checksum::crc8(checksum::CRC8_EGTS, response.as_slice()));
        response.write_buf(&record).write_short_le(record_checksum);

        ctx.write(response);
    }

    fn decode_identity(&mut self, ctx: &mut Context, buf: &mut ByteBuf, service_type: i32) -> Result<()> {
        self.use_object_id_as_device_id = false;

        buf.read_unsigned_int_le()?; // object id
        let flags = buf.read_unsigned_byte()?;

        if bits::check(flags, 0) {
            buf.read_unsigned_short_le()?; // home dispatcher identifier
        }
        if bits::check(flags, 1) {
            ctx.device_session(&[&read_id(buf, 15)?])?;
        }
        if bits::check(flags, 2) {
            ctx.device_session(&[&read_id(buf, 16)?])?;
        }
        if bits::check(flags, 3) {
            buf.skip_bytes(3)?; // language identifier
        }
        if bits::check(flags, 5) {
            buf.skip_bytes(3)?; // network identifier
        }
        if bits::check(flags, 6) {
            buf.read_unsigned_short_le()?; // buffer size
        }
        if bits::check(flags, 7) {
            ctx.device_session(&[&read_id(buf, 15)?])?;
        }

        self.send_response(ctx, PT_APPDATA, 0, service_type, MSG_RESULT_CODE, ByteBuf::from([0])); // success
        Ok(())
    }
}

fn decode_position(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    position.set_time(Date::from_seconds(buf.read_unsigned_int_le()? + EPOCH_SECONDS));
    position.set_latitude(buf.read_unsigned_int_le()? as f64 * 90.0 / 0xFFFFFFFFu32 as f64)?;
    position.set_longitude(buf.read_unsigned_int_le()? as f64 * 180.0 / 0xFFFFFFFFu32 as f64)?;

    let flags = buf.read_unsigned_byte()?;
    position.set_valid(bits::check(flags, 0));
    if bits::check(flags, 5) {
        position.set_latitude(-position.latitude)?;
    }
    if bits::check(flags, 6) {
        position.set_longitude(-position.longitude)?;
    }

    let speed = buf.read_unsigned_short_le()?;
    position.set_speed(units::knots_from_kph(bits::to(speed, 14) as f64 / 10.0));
    position.set_course((buf.read_unsigned_byte()? + if bits::check(speed, 15) { 0x100 } else { 0 }) as f64);

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium_le()? * 100);
    position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
    position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?);

    if bits::check(flags, 7) {
        let altitude = buf.read_unsigned_medium_le()?;
        position.set_altitude(if bits::check(speed, 14) { -altitude } else { altitude } as f64);
    }
    Ok(())
}

fn decode_extended_position(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let flags = buf.read_unsigned_byte()?;
    for (index, key) in [Position::KEY_VDOP, Position::KEY_HDOP, Position::KEY_PDOP].into_iter().enumerate() {
        if bits::check(flags, index as i32) {
            position.set(key, buf.read_unsigned_short_le()? as f64 / 100.0);
        }
    }
    if bits::check(flags, 3) {
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
    }
    Ok(())
}

fn decode_sensors(buf: &mut ByteBuf, record: &mut Record) -> Result<()> {
    let input_mask = buf.read_unsigned_byte()?;
    record.current.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);
    let adc_mask = buf.read_unsigned_byte()?;

    for i in 0..8 {
        if bits::check(input_mask, i) {
            buf.read_unsigned_byte()?; // input
        }
    }

    for i in 0..8 {
        if bits::check(adc_mask, i) {
            let key = format!("{}{}", Position::PREFIX_ADC, record.adc_offset + i + 1);
            record.current.set(key, buf.read_unsigned_medium_le()?);
        }
    }
    record.adc_offset += 8;
    Ok(())
}

fn decode_liquid_level(buf: &mut ByteBuf, end: i32, position: &mut Position) -> Result<()> {
    let flags = buf.read_unsigned_byte()?;
    let sensor_index = bits::to(flags, 3);

    buf.read_unsigned_short_le()?; // address

    if bits::check(flags, 3) {
        let value = buf.read_hex(end - buf.reader_index())?;
        position.set(format!("liquid{sensor_index}Raw"), value);
    } else {
        let value = buf.read_unsigned_int_le()?;
        if bits::between(flags, 4, 6) == 2 {
            position.set(format!("liquid{sensor_index}"), value as f64 / 10.0);
        } else {
            position.set(format!("liquid{sensor_index}"), value);
        }
    }
    Ok(())
}

impl ProtocolDecoder for EgtsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;
        let protocol = ctx.protocol().to_owned();

        let mut positions = Vec::new();

        let header_length = buf.get_unsigned_byte(buf.reader_index() + 3)?;
        let index = buf.get_unsigned_short_le(buf.reader_index() + 5 + 2)?;
        let packet_type = buf.get_unsigned_byte(buf.reader_index() + 5 + 2 + 2)?;
        buf.skip_bytes(header_length)?;

        if packet_type == PT_RESPONSE {
            return Ok(None);
        }

        let mut object_id = 0;
        while buf.readable_bytes() > 2 {
            let length = buf.read_unsigned_short_le()?;
            let record_index = buf.read_unsigned_short_le()?;
            let record_flags = buf.read_unsigned_byte()?;

            if bits::check(record_flags, 0) {
                object_id = buf.read_unsigned_int_le()?;
            }

            if bits::check(record_flags, 1) {
                buf.read_unsigned_int_le()?; // event id
            }
            if bits::check(record_flags, 2) {
                buf.read_unsigned_int_le()?; // time
            }

            let service_type = buf.read_unsigned_byte()?;
            buf.read_unsigned_byte()?; // recipient service type

            let record_end = buf.reader_index() + length;

            let mut record = Record::new(&protocol);
            let mut session = ctx.existing_session()?;

            let mut response = ByteBuf::new();
            response.write_short_le(record_index).write_byte(0); // success
            self.send_response(ctx, PT_RESPONSE, index, service_type, MSG_RECORD_RESPONSE, response);

            while buf.reader_index() < record_end {
                let kind = buf.read_unsigned_byte()?;
                let end = buf.read_unsigned_short_le()? + buf.reader_index();

                match kind {
                    MSG_TERM_IDENTITY => self.decode_identity(ctx, &mut buf, service_type)?,
                    MSG_POS_DATA => {
                        if record.current.fix_time.is_some() {
                            record.finish_current(&protocol);
                        }
                        decode_position(&mut buf, &mut record.current)?;
                        record.located = service_type == SERVICE_TELEDATA;
                    }
                    MSG_EXT_POS_DATA => decode_extended_position(&mut buf, &mut record.current)?,
                    MSG_AD_SENSORS_DATA => decode_sensors(&mut buf, &mut record)?,
                    MSG_ABS_DIG_SENS_DATA => {
                        let value = buf.read_unsigned_short_le()?;
                        let key = format!("{}{}", Position::PREFIX_IN, bits::from(value, 4));
                        record.current.set(key, bits::to(value, 4));
                    }
                    MSG_ABS_AN_SENS_DATA => {
                        let key = format!("{}{}", Position::PREFIX_ADC, buf.read_unsigned_byte()?);
                        record.current.set(key, buf.read_unsigned_medium_le()?);
                    }
                    MSG_LIQUID_LEVEL_SENSOR => decode_liquid_level(&mut buf, end, &mut record.current)?,
                    _ => {}
                }

                buf.set_reader_index(end)?;
            }

            record.finish_current(&protocol);
            if !record.finished.is_empty() {
                if self.use_object_id_as_device_id && object_id != 0 {
                    session = ctx.device_session(&[&object_id.to_string()])?;
                }
                if let Some(session) = session {
                    record.finished.iter_mut().for_each(|position| position.set_device_id(session.device_id));
                    positions.append(&mut record.finished);
                }
            }
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fleet_core::protocol_test!("egts", |pipeline, class, _args| match class {
    "EgtsFrameDecoder" => {
        pipeline.frame(EgtsFrameDecoder);
    }
    "EgtsProtocolDecoder" => {
        pipeline.decoder(EgtsDecoder::default());
    }
    other => panic!("{other}"),
});
