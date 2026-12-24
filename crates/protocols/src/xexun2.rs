// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 Anton Tananaev (anton@traccar.org),
// 2022 Stefan Clark (stefan@stefanclark.co.uk), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

use crate::eelink::read_mac;

pub fn protocol() -> Protocol {
    Protocol::new("xexun2")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_POSITION_PERIODIC,
            Command::TYPE_POWER_OFF,
            Command::TYPE_REBOOT_DEVICE,
        ])
        .tcp(|pipeline, _config| {
            pipeline
                .frame_encoder(Xexun2FrameEncoder)
                .frame(Xexun2FrameDecoder)
                .decoder(Xexun2Decoder)
                .encoder(Xexun2Encoder);
        })
}

const FLAG: i32 = 0xfaaf;
const MSG_COMMAND: i32 = 0x07;
const MSG_POSITION: i32 = 0x14;

struct Xexun2FrameDecoder;

impl FrameDecoder for Xexun2FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 5 {
            return Ok(None);
        }

        let index = buf.index_of_bytes(&[0xfa, 0xaf], buf.reader_index() + 2, buf.writer_index());
        if index < 0 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() < index + 2 {
            let b = buf.read_unsigned_byte()?;
            if b == 0xfb && next_byte_is(buf, 0xbf)? {
                buf.read_unsigned_byte()?; // skip
                match buf.read_unsigned_byte()? {
                    0x01 => {
                        result.write_byte(0xfa).write_byte(0xaf);
                    }
                    0x02 => {
                        result.write_byte(0xfb).write_byte(0xbf);
                    }
                    _ => {}
                }
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

fn next_byte_is(buf: &ByteBuf, value: i32) -> Result<bool> {
    Ok(buf.is_readable() && buf.get_unsigned_byte(buf.reader_index())? == value)
}

struct Xexun2FrameEncoder;

impl FrameEncoder for Xexun2FrameEncoder {
    fn encode(&mut self, _ctx: &mut Context, mut message: ByteBuf) -> Result<ByteBuf> {
        let mut out = ByteBuf::new();
        out.write_bytes(&message.read_bytes(2)?);

        while message.readable_bytes() > 2 {
            let b = message.read_unsigned_byte()?;
            if b == 0xfa && next_byte_is(&message, 0xaf)? {
                message.read_unsigned_byte()?;
                out.write_byte(0xfb).write_byte(0xbf).write_byte(0x01);
            } else if b == 0xfb && next_byte_is(&message, 0xbf)? {
                message.read_unsigned_byte()?;
                out.write_byte(0xfb).write_byte(0xbf).write_byte(0x02);
            } else {
                out.write_byte(b);
            }
        }

        out.write_bytes(&message.read_bytes(2)?);
        Ok(out)
    }
}

struct Xexun2Decoder;

impl ProtocolDecoder for Xexun2Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // flag
        let kind = buf.read_unsigned_short()?;
        let index = buf.read_unsigned_short()?;

        let imei = buf.read_slice(8)?;
        let Some(session) = ctx.device_session(&[java::substring(&imei.hex_dump(), 0, 15)?])? else {
            return Ok(None);
        };

        let payload_size = buf.read_unsigned_short()? & 0x03ff;
        let checksum = buf.read_unsigned_short()?;

        if checksum != checksum::ip(buf.bytes(buf.reader_index(), payload_size)?) {
            return Ok(None);
        }

        if kind != MSG_COMMAND {
            let mut response = ByteBuf::new();
            response
                .write_short(FLAG)
                .write_short(kind)
                .write_short(index)
                .write_buf(&imei)
                .write_short(1) // attributes / length
                .write_short(0xfffe) // checksum
                .write_byte(1) // response
                .write_short(FLAG);
            ctx.write(response);
        }

        if kind != MSG_POSITION {
            return Ok(None);
        }

        let count = buf.read_unsigned_byte()?;
        let lengths = (0..count).map(|_| buf.read_unsigned_short()).collect::<Result<Vec<_>>>()?;

        let mut positions = Vec::new();
        for length in lengths {
            let end_index = buf.reader_index() + length;
            let mut position = ctx.new_position(&session);
            decode_position(&mut position, &mut buf)?;
            if !position.valid {
                let time = position.device_time;
                ctx.last_location(&mut position, time);
            }
            positions.push(position);
            buf.set_reader_index(end_index)?;
        }
        Ok(Some(positions))
    }
}

fn decode_alarm(value: i64) -> Option<&'static str> {
    if bits::check(value, 0) {
        Some(Position::ALARM_SOS)
    } else if bits::check(value, 1) {
        Some(Position::ALARM_REMOVING)
    } else if bits::check(value, 15) {
        Some(Position::ALARM_FALL_DOWN)
    } else {
        None
    }
}

fn convert_coordinate(value: f64) -> f64 {
    let degrees = (value / 100.0) as i32 as f64;
    let minutes = value - degrees * 100.0;
    degrees + minutes / 60.0
}

fn decode_position(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_INDEX, buf.read_unsigned_byte()?);

    position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));

    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);

    let battery = buf.read_unsigned_short()?;
    position.set(Position::KEY_CHARGE, bits::check(battery, 15));
    position.set(Position::KEY_BATTERY_LEVEL, bits::to(battery, 15));

    let mask = buf.read_unsigned_byte()?;

    if bits::check(mask, 0) {
        position.add_alarm(decode_alarm(buf.read_unsigned_int()?));
    }
    if bits::check(mask, 1) {
        decode_location(position, buf)?;
    }
    if bits::check(mask, 3) {
        buf.read_unsigned_int()?; // fingerprint
    }
    if bits::check(mask, 4) {
        buf.skip_bytes(20)?; // version
        buf.skip_bytes(8)?; // imsi
        buf.skip_bytes(10)?; // iccid
    }
    if bits::check(mask, 5) {
        buf.skip_bytes(12)?; // device parameters
    }
    Ok(())
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let mask = buf.read_unsigned_byte()?;
    if bits::check(mask, 0) {
        position.set_valid(true);
        position.set_fix_time(position.device_time);
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set_longitude(convert_coordinate(buf.read_float()? as f64))?;
        position.set_latitude(convert_coordinate(buf.read_float()? as f64))?;
    }
    let mut network = Network::new();
    if bits::check(mask, 1) {
        for _ in 0..buf.read_unsigned_byte()? {
            let mac = read_mac(buf)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, buf.read_byte()?));
        }
    }
    if bits::check(mask, 2) {
        for _ in 0..buf.read_unsigned_byte()? {
            network.add_cell_tower(CellTower::with_signal(
                buf.read_unsigned_short()?,
                buf.read_unsigned_short()?,
                buf.read_int()?,
                buf.read_unsigned_int()?,
                buf.read_byte()?,
            ));
        }
    }
    if network.wifi_access_points.is_some() || network.cell_towers.is_some() {
        position.set_network(network);
    }
    if bits::check(mask, 3) {
        let count = buf.read_unsigned_byte()?;
        buf.skip_bytes(12 * count)?; // tof
    }
    if bits::check(mask, 5) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));
        position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
    }
    if bits::check(mask, 6) {
        position.set_valid(true);
        position.set_fix_time(position.device_time);
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set_longitude(convert_coordinate(buf.read_double()?))?;
        position.set_latitude(convert_coordinate(buf.read_double()?))?;
    }
    if bits::check(mask, 7) && buf.read_unsigned_short()? > 0 {
        let data_type = buf.read_unsigned_byte()?;
        let data_end_index = buf.reader_index() + buf.read_unsigned_short()?;
        if data_type == b'G' as i32 {
            position.set_fix_time(position.device_time);
            position.set_longitude(convert_coordinate(buf.read_double()?))?;
            position.set_latitude(convert_coordinate(buf.read_double()?))?;
            position.set_valid(buf.read_unsigned_byte()? > 0);
            position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
            buf.read_unsigned_byte()?; // satellite signal-to-noise ratio
            position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64 / 10.0));
            position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
            position.set_altitude(buf.read_float()? as f64);
        }
        buf.set_reader_index(data_end_index)?;
    }
    Ok(())
}

struct Xexun2Encoder;

fn encode_content(unique_id: &str, content: &str) -> Result<ByteBuf> {
    let message = ByteBuf::from(content);
    let mut buf = ByteBuf::new();
    buf.write_short(FLAG)
        .write_short(MSG_COMMAND)
        .write_short(1) // index
        .write_bytes(&data::parse_hex(&format!("{unique_id}0"))?)
        .write_short(message.readable_bytes())
        .write_short(checksum::ip(message.as_slice()))
        .write_buf(&message)
        .write_short(FLAG);
    Ok(buf)
}

impl ProtocolEncoder for Xexun2Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let unique_id = ctx.unique_id(command.device_id)?;
        let content = match command.kind.as_str() {
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            Command::TYPE_POSITION_PERIODIC => {
                let frequency = command.get_i32(Command::KEY_FREQUENCY)?;
                format!("tracking_send={frequency},{frequency}")
            }
            Command::TYPE_POWER_OFF => "of=1".to_owned(),
            Command::TYPE_REBOOT_DEVICE => "reset".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(encode_content(&unique_id, &content)?.into()))
    }
}

fleet_core::protocol_test!("xexun2", |pipeline, class, _args| match class {
    "Xexun2FrameDecoder" => {
        pipeline.frame(Xexun2FrameDecoder);
    }
    "Xexun2FrameEncoder" => {
        pipeline.frame_encoder(Xexun2FrameEncoder);
    }
    "Xexun2ProtocolDecoder" => {
        pipeline.decoder(Xexun2Decoder);
    }
    "Xexun2ProtocolEncoder" => {
        pipeline.encoder(Xexun2Encoder);
    }
    other => panic!("{other}"),
});
