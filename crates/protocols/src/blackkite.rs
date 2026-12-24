// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2013 - 2018 Anton Tananaev (anton@traccar.org),
// Copyright 2015 Vijay Kumar (vijaykumar@zilogic.com), Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashSet;

use fleet_core::prelude::*;

use crate::galileo::{GalileoFrameDecoder, read_location, send_response};

pub fn protocol() -> Protocol {
    Protocol::new("blackkite").tcp(|pipeline, _config| {
        pipeline.frame(GalileoFrameDecoder).decoder(BlackKiteDecoder);
    })
}

const TAG_IMEI: i32 = 0x03;
const TAG_DATE: i32 = 0x20;
const TAG_COORDINATES: i32 = 0x30;
const TAG_SPEED_COURSE: i32 = 0x33;
const TAG_ALTITUDE: i32 = 0x34;
const TAG_STATUS: i32 = 0x40;
const TAG_DIGITAL_OUTPUTS: i32 = 0x45;
const TAG_DIGITAL_INPUTS: i32 = 0x46;
const TAG_INPUT_VOLTAGE1: i32 = 0x50;
const TAG_INPUT_VOLTAGE4: i32 = 0x53;
const TAG_XT1: i32 = 0x60;
const TAG_XT3: i32 = 0x62;

struct BlackKiteDecoder;

impl ProtocolDecoder for BlackKiteDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header
        let length = (buf.read_unsigned_short_le()? & 0x7fff) + 3;

        let mut positions = Vec::new();
        let mut tags = HashSet::new();
        let mut has_location = false;
        let mut position = Position::new(ctx.protocol());

        while buf.reader_index() < length {
            // Check if new message started
            let tag = buf.read_unsigned_byte()?;
            if tags.contains(&tag) {
                let finished = std::mem::replace(&mut position, Position::new(ctx.protocol()));
                if has_location && finished.fix_time.is_some() {
                    positions.push(finished);
                }
                tags.clear();
                has_location = false;
            }
            tags.insert(tag);

            match tag {
                TAG_IMEI => {
                    ctx.device_session(&[&buf.read_string(15)?])?;
                }
                TAG_COORDINATES => {
                    has_location = true;
                    read_location(&mut position, &mut buf)?;
                }
                _ => decode_tag(&mut position, &mut buf, tag)?,
            }
        }

        if has_location && position.fix_time.is_some() {
            positions.push(position);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        send_response(ctx, 0x02, buf.read_unsigned_short_le()?);

        for position in &mut positions {
            position.set_device_id(session.device_id);
        }

        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_tag(position: &mut Position, buf: &mut ByteBuf, tag: i32) -> Result<()> {
    match tag {
        TAG_DATE => position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?)),
        TAG_SPEED_COURSE => {
            position.set_speed(buf.read_unsigned_short_le()? as f64 * 0.0539957);
            position.set_course(buf.read_unsigned_short_le()? as f64 / 10.0);
        }
        TAG_ALTITUDE => position.set_altitude(buf.read_short_le()? as f64),
        TAG_STATUS => {
            let status = buf.read_unsigned_short_le()?;
            position.set(Position::KEY_IGNITION, bits::check(status, 9));
            if bits::check(status, 15) {
                position.add_alarm(Position::ALARM_GENERAL);
            }
            position.set(Position::KEY_CHARGE, bits::check(status, 2));
        }
        TAG_DIGITAL_INPUTS | TAG_DIGITAL_OUTPUTS => {
            let first = if tag == TAG_DIGITAL_INPUTS { 1 } else { 17 };
            let value = buf.read_unsigned_short_le()?;
            for i in 0..16 {
                position.set(format!("{}{}", Position::PREFIX_IO, i + first), bits::check(value, i));
            }
        }
        TAG_INPUT_VOLTAGE1..=TAG_INPUT_VOLTAGE4 => position.set(
            format!("{}{}", Position::PREFIX_ADC, tag - TAG_INPUT_VOLTAGE1 + 1),
            buf.read_unsigned_short_le()? as f64 / 1000.0,
        ),
        TAG_XT1..=TAG_XT3 => buf.skip_bytes(16)?,
        _ => {}
    }
    Ok(())
}

fleet_core::protocol_test!("blackkite", |pipeline, class, _args| match class {
    "BlackKiteProtocolDecoder" => {
        pipeline.decoder(BlackKiteDecoder);
    }
    other => panic!("{other}"),
});
