// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("radar").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 12, 2, -14, 0))
            .decoder(RadarDecoder);
    })
}

const MSG_TRACKING: i32 = 0x4C;

struct RadarDecoder;

fn decode_record(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set(Position::KEY_EVENT, buf.read_unsigned_short()?);

    let mask_length = buf.read_unsigned_byte()?;
    let mask = buf.read_bytes(mask_length)?;
    let has = |bit: usize| mask.get(bit / 8).is_some_and(|byte| byte >> (bit % 8) & 1 != 0);

    buf.read_unsigned_short()?; // length

    if has(0) {
        position.set_device_time(Date::from_seconds(buf.read_unsigned_int()?));
    }
    if has(1) {
        position.set_fix_time(Date::from_seconds(buf.read_unsigned_int()?));
    }
    if has(2) {
        position.set_latitude(buf.read_int()? as f64 / 360000.0)?;
    }
    if has(3) {
        position.set_longitude(buf.read_int()? as f64 / 360000.0)?;
    }
    if has(4) {
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short()? as f64));
    }
    if has(5) {
        position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
    }
    if has(6) {
        position.set_altitude(buf.read_short()? as f64);
    }
    if has(7) {
        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 0));
        position.set(Position::KEY_SATELLITES, bits::from(flags, 4));
    }
    if has(8) {
        let flags = buf.read_unsigned_int()?;
        position.set(Position::KEY_IGNITION, bits::check(flags, 0));
        position.set(Position::KEY_CHARGE, bits::check(flags, 1));
        position.set(Position::KEY_MOTION, bits::check(flags, 2));
        for i in 0..3 {
            position.set(format!("{}{i}", Position::PREFIX_IN), bits::check(flags, 4 + i));
        }
    }
    if has(9) {
        let flags = buf.read_unsigned_short()?;
        position.set(Position::KEY_BLOCKED, bits::check(flags, 0));
        position.set(format!("{}0", Position::PREFIX_IN), bits::check(flags, 4));
    }
    for i in 10..=14 {
        if has(i) {
            buf.read_unsigned_short()?; // reserved
        }
    }
    if has(15) {
        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 100);
    }
    if has(16) {
        buf.read_unsigned_int()?; // reserved
    }
    for i in 17..=27 {
        if has(i) {
            buf.read_unsigned_byte()?; // reserved
        }
    }
    for i in (28..=37).step_by(2) {
        if has(i) {
            buf.skip_bytes(12)?; // reserved
        }
        if has(i + 1) {
            buf.read_unsigned_byte()?; // reserved
        }
    }
    if has(38) {
        buf.skip_bytes(6)?; // driver id
    }
    if has(39) {
        buf.read_unsigned_short()?; // hardware problems
    }
    if has(40) {
        buf.read_short()?; // acceleration x
    }
    if has(41) {
        buf.read_short()?; // acceleration y
    }
    if has(42) {
        buf.read_short()?; // acceleration z
    }
    if has(43) {
        buf.skip_bytes(10)?; // operator
    }
    if has(44) {
        buf.read_unsigned_short()?; // power
    }
    for i in 45..=49 {
        if has(i) {
            buf.read_unsigned_byte()?; // reserved
        }
    }
    if has(50) {
        buf.read_short()?; // tilt
    }
    if has(51) {
        buf.read_unsigned_int()?; // partial hours
    }
    if has(52) {
        buf.read_unsigned_int()?; // accumulated hours
    }
    Ok(())
}

impl ProtocolDecoder for RadarDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // product id
        buf.read_unsigned_byte()?; // product version

        let serial_number = buf.read_unsigned_int()?.to_string();
        let Some(session) = ctx.device_session(&[&serial_number])? else { return Ok(None) };

        buf.read_unsigned_byte()?; // index
        buf.read_unsigned_int()?; // timestamp
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length

        if kind != MSG_TRACKING {
            return Ok(None);
        }

        buf.read_unsigned_short()?; // memory count
        buf.read_unsigned_short()?; // memory index
        let count = buf.read_unsigned_short()?;
        buf.read_unsigned_short()?; // first index

        let mut positions = Vec::new();

        for _ in 0..count {
            let mut position = ctx.new_position(&session);
            decode_record(&mut position, &mut buf)?;
            if position.device_time.is_some() && position.fix_time.is_some() {
                positions.push(position);
            }
        }

        // ACK 0x9C

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fleet_core::protocol_test!("radar", |pipeline, class, _args| match class {
    "RadarProtocolDecoder" => {
        pipeline.decoder(RadarDecoder);
    }
    other => panic!("{other}"),
});
