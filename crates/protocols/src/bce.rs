// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("bce").data_commands(&[Command::TYPE_OUTPUT_CONTROL]).tcp(|pipeline, _config| {
        pipeline.frame(BceFrameDecoder::default()).encoder(BceEncoder).decoder(BceDecoder);
    })
}

const HANDSHAKE_LENGTH: i32 = 7; // "#BCE#\r\n"

#[derive(Default)]
struct BceFrameDecoder {
    handshake_done: bool,
}

impl FrameDecoder for BceFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if !self.handshake_done && buf.readable_bytes() >= HANDSHAKE_LENGTH {
            buf.skip_bytes(HANDSHAKE_LENGTH)?;
            self.handshake_done = true;
        }

        let mut end = 8; // IMEI

        while buf.is_readable_n(end + 2 + 1 + 1 + 1) {
            let start = buf.reader_index();
            end += buf.get_unsigned_short_le(start + end)? + 2;

            if buf.readable_bytes() > end && checksum::sum(buf.bytes(start, end)?) == buf.get_byte(start + end)? {
                return buf.read_slice(end + 1).map(Some);
            }
        }

        Ok(None)
    }
}

const DATA_TYPE: i64 = 7;

const MSG_ASYNC_STACK: i32 = 0xA5;
const MSG_STACK_COFIRM: i32 = 0x19;
const MSG_TIME_TRIGGERED: i32 = 0xA0;
const MSG_OUTPUT_CONTROL: i32 = 0x41;

/// The device's clock starts on 2008-01-01.
const TIME_OFFSET: i64 = 0x47798280;
const TIME_RANGE: i64 = 0x0FFFFFFF * 2;
const TEN_YEARS: i64 = 3650 * 24 * 60 * 60;

struct BceDecoder;

fn read_coordinates(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let start_index = buf.reader_index();
    if position.set_longitude(buf.read_float_le()? as f64).is_ok()
        && position.set_latitude(buf.read_float_le()? as f64).is_ok()
    {
        position.set_valid(true);
        return Ok(());
    }
    buf.set_reader_index(start_index + 8)
}

fn decode_mask1(buf: &mut ByteBuf, mask: i32, position: &mut Position) -> Result<()> {
    if bits::check(mask, 0) {
        read_coordinates(buf, position)?;
        position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));

        let status = buf.read_unsigned_byte()?;
        position.set(Position::KEY_SATELLITES, bits::to(status, 4));
        position.set(Position::KEY_HDOP, bits::from(status, 4));

        position.set_course((buf.read_unsigned_byte()? * 2) as f64);
        position.set_altitude(buf.read_unsigned_short_le()? as f64);

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }

    if bits::check(mask, 1) {
        position.set(Position::KEY_INPUT, buf.read_unsigned_short_le()?);
    }

    for i in 1..=8 {
        if bits::check(mask, i + 1) {
            position.set(format!("{}{i}", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        }
    }

    if bits::check(mask, 10) {
        buf.skip_bytes(4)?;
    }
    if bits::check(mask, 11) {
        buf.skip_bytes(4)?;
    }
    if bits::check(mask, 12) {
        position.set("fuel1", buf.read_unsigned_short()?);
    }
    if bits::check(mask, 13) {
        position.set("fuel2", buf.read_unsigned_short()?);
    }

    if bits::check(mask, 14) {
        let mcc = buf.read_unsigned_short_le()?;
        let mnc = buf.read_unsigned_byte()?;
        let lac = buf.read_unsigned_short_le()?;
        let cid = buf.read_unsigned_short_le()?;
        buf.read_unsigned_byte()?; // time advance
        let rssi = -buf.read_unsigned_byte()?;
        position.set_network(Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi)));
    }

    Ok(())
}

fn decode_mask2(buf: &mut ByteBuf, mask: i32, position: &mut Position) -> Result<()> {
    if bits::check(mask, 0) {
        buf.read_unsigned_short_le()?; // wheel speed
    }
    if bits::check(mask, 1) {
        buf.read_unsigned_byte()?; // acceleration pedal
    }
    if bits::check(mask, 2) {
        position.set(Position::KEY_FUEL_USED, buf.read_unsigned_int_le()? as f64 * 0.5);
    }
    if bits::check(mask, 3) {
        position.set(Position::KEY_FUEL, buf.read_unsigned_byte()?);
    }
    if bits::check(mask, 4) {
        position.set(Position::KEY_RPM, buf.read_unsigned_short_le()? as f64 * 0.125);
    }
    if bits::check(mask, 5) {
        position.set(Position::KEY_HOURS, buf.read_unsigned_int_le()?);
    }
    if bits::check(mask, 6) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }
    if bits::check(mask, 7) {
        position.set(Position::KEY_COOLANT_TEMP, buf.read_byte()? - 40);
    }
    if bits::check(mask, 8) {
        position.set("fuel2", buf.read_unsigned_byte()?);
    }
    if bits::check(mask, 9) {
        position.set(Position::KEY_ENGINE_LOAD, buf.read_unsigned_byte()?);
    }
    if bits::check(mask, 10) {
        position.set(Position::KEY_ODOMETER_SERVICE, buf.read_unsigned_short_le()?);
    }
    if bits::check(mask, 11) {
        buf.skip_bytes(8)?; // sensors
    }
    if bits::check(mask, 12) {
        buf.read_unsigned_short_le()?; // ambient air temperature
    }
    if bits::check(mask, 13) {
        buf.skip_bytes(8)?; // trailer id
    }
    if bits::check(mask, 14) {
        position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_short_le()?);
    }
    Ok(())
}

fn decode_mask3(buf: &mut ByteBuf, mask: i32, position: &mut Position) -> Result<()> {
    if bits::check(mask, 0) {
        buf.read_unsigned_short_le()?; // fuel economy
    }
    if bits::check(mask, 1) {
        position.set(Position::KEY_FUEL_CONSUMPTION, buf.read_unsigned_int_le()?);
    }
    if bits::check(mask, 2) {
        position.set(Position::KEY_AXLE_WEIGHT, buf.read_unsigned_medium_le()?);
    }
    if bits::check(mask, 3) {
        buf.read_unsigned_byte()?; // mil status
    }
    if bits::check(mask, 4) {
        buf.skip_bytes(20)?; // dtc
    }
    if bits::check(mask, 5) {
        buf.read_unsigned_short_le()?;
    }
    if bits::check(mask, 6) {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, buf.read_long_le()?.to_string());
    }
    if bits::check(mask, 7) {
        let temperature = buf.read_unsigned_short_le()? as f64 / 10.0 - 273.0;
        position.set(format!("{}1", Position::PREFIX_TEMP), temperature);
    }
    if bits::check(mask, 8) {
        buf.read_unsigned_short_le()?; // dallas humidity
    }
    if bits::check(mask, 9) {
        position.set("fuel1", buf.read_unsigned_short_le()?);
        position.set("fuelTemp1", buf.read_byte()?);
        position.set("fuel2", buf.read_unsigned_short_le()?);
        position.set("fuelTemp2", buf.read_byte()?);
    }
    if bits::check(mask, 10) {
        position.set("fuel3", buf.read_unsigned_short_le()?);
        position.set("fuelTemp3", buf.read_byte()?);
        position.set("fuel4", buf.read_unsigned_short_le()?);
        position.set("fuelTemp4", buf.read_byte()?);
    }
    if bits::check(mask, 11) {
        buf.skip_bytes(21)?; // j1979 group 1
    }
    if bits::check(mask, 12) {
        buf.skip_bytes(20)?; // j1979 dtc
    }
    if bits::check(mask, 13) {
        buf.skip_bytes(9)?; // j1708 group 1
    }
    if bits::check(mask, 14) {
        buf.skip_bytes(21)?; // driving quality
    }
    Ok(())
}

fn decode_mask4(buf: &mut ByteBuf, mask: i32, position: &mut Position) -> Result<()> {
    if bits::check(mask, 0) {
        buf.read_unsigned_int_le()?;
    }
    if bits::check(mask, 1) {
        buf.skip_bytes(30)?; // lls group 3
    }
    if bits::check(mask, 2) {
        buf.read_unsigned_int_le()?; // instant fuel consumption
    }
    if bits::check(mask, 3) {
        buf.skip_bytes(10)?; // axle weight group
    }
    if bits::check(mask, 4) {
        buf.read_unsigned_byte()?;
    }
    if bits::check(mask, 5) {
        buf.read_unsigned_short_le()?;
    }
    if bits::check(mask, 6) {
        position.set("maxAcceleration", buf.read_unsigned_byte()? as f64 / 50.0);
        position.set("maxBraking", buf.read_unsigned_byte()? as f64 / 50.0);
        position.set("maxCornering", buf.read_unsigned_byte()? as f64 / 50.0);
    }
    if bits::check(mask, 7) {
        buf.skip_bytes(16)?;
    }
    if bits::check(mask, 8) {
        for i in 1..=4 {
            let temperature = buf.read_unsigned_short_le()?;
            if temperature > 0 {
                position.set(format!("{}{i}", Position::PREFIX_TEMP), temperature as f64 / 10.0 - 273.0);
            }
            buf.skip_bytes(8)?;
        }
    }
    if bits::check(mask, 9) {
        for key in ["driver1", "driver2"] {
            position.set(key, buf.read_string(16)?.trim_matches(|c: char| c <= ' '));
        }
    }
    if bits::check(mask, 10) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?);
    }
    Ok(())
}

/// Times wrap around, so the first one within the last ten years is taken.
fn decode_time(value: i64) -> Date {
    let mut time = (value >> 4 << 1) + TIME_OFFSET;
    let threshold = Date::now().millis() / 1000 - TEN_YEARS;
    while time < threshold {
        time += TIME_RANGE;
    }
    Date::from_seconds(time)
}

fn decode_record(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let time = buf.read_unsigned_int_le()?;
    if (time & 0x0f) != DATA_TYPE {
        return Ok(());
    }
    position.set_time(decode_time(time));

    let mut masks = Vec::new();
    loop {
        let mask = buf.read_unsigned_short_le()?;
        masks.push(mask);
        if !bits::check(mask, 15) {
            break;
        }
    }

    let decoders = [decode_mask1, decode_mask2, decode_mask3, decode_mask4];
    for (decode_mask, mask) in decoders.into_iter().zip(masks) {
        decode_mask(buf, mask, position)?;
    }
    Ok(())
}

impl ProtocolDecoder for BceDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let imei = buf.read_long_le()?;
        let Some(session) = ctx.device_session(&[&format!("{imei:015}")])? else { return Ok(None) };

        let mut positions = Vec::new();

        while buf.readable_bytes() > 1 {
            let data_end = buf.read_unsigned_short_le()? + buf.reader_index();
            let kind = buf.read_unsigned_byte()?;

            if kind != MSG_ASYNC_STACK && kind != MSG_TIME_TRIGGERED {
                return Ok(None);
            }

            let confirm_key = buf.read_unsigned_byte()? & 0x7F;

            while buf.reader_index() < data_end {
                let mut position = ctx.new_position(&session);

                let struct_end = buf.read_unsigned_byte()? + buf.reader_index();
                decode_record(&mut buf, &mut position)?;
                buf.set_reader_index(struct_end)?;

                if position.valid {
                    positions.push(position);
                } else if !position.attributes.is_empty() {
                    ctx.last_location(&mut position, None);
                    positions.push(position);
                }
            }

            if kind == MSG_ASYNC_STACK {
                let mut response = ByteBuf::new();
                response.write_long_le(imei).write_short_le(2).write_byte(MSG_STACK_COFIRM).write_byte(confirm_key);
                let checksum = checksum::sum(response.as_slice());
                response.write_byte(checksum);
                ctx.write(response);
            }
        }

        Ok(Some(positions))
    }
}

struct BceEncoder;

impl ProtocolEncoder for BceEncoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        if command.kind != Command::TYPE_OUTPUT_CONTROL {
            return Ok(None);
        }

        let unique_id = java::parse_long(&ctx.unique_id(command.device_id)?)?;
        let enabled = java::parse_int(&command.text(Command::KEY_DATA))? > 0;

        let mut buf = ByteBuf::new();
        buf.write_long_le(unique_id)
            .write_short_le(1 + 1 + 3 + 1) // length
            .write_byte(MSG_OUTPUT_CONTROL)
            .write_byte(if command.get_i32(Command::KEY_INDEX)? == 1 { 0x0A } else { 0x0B })
            .write_byte(0xFF) // index
            .write_byte(0x00) // form id
            .write_short_le(if enabled { 0x0055 } else { 0x0000 });
        let checksum = checksum::sum(buf.as_slice());
        buf.write_byte(checksum);
        Ok(Some(buf.into()))
    }
}

fleet_core::protocol_test!("bce", |pipeline, class, _args| match class {
    "BceFrameDecoder" => {
        pipeline.frame(BceFrameDecoder::default());
    }
    "BceProtocolDecoder" => {
        pipeline.decoder(BceDecoder);
    }
    "BceProtocolEncoder" => {
        pipeline.encoder(BceEncoder);
    }
    other => panic!("{other}"),
});
