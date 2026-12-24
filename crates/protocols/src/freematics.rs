// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("freematics").udp(|pipeline, _config| {
        pipeline.string_encoder().string_decoder().decoder(FreematicsDecoder);
    })
}

struct FreematicsDecoder;

fn decode_event(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut session = None;
    let mut event = None;
    let mut time = None;
    let mut vin = None;

    for pair in java::split(sentence, ",") {
        let data = java::split(pair, "=");
        let key = java::at(&data, 0)?;
        let value = java::at(&data, 1)?;
        match key {
            "ID" if session.is_none() => session = ctx.device_session(&[value])?,
            "VIN" => vin = Some(value),
            "EV" => event = Some(value),
            "TS" => time = Some(value),
            _ => {}
        }
    }

    let Some(session) = session else { return Ok(None) };

    if let (Some(event), Some(time)) = (event, time) {
        let mut message = format!("1#EV={event},RX=1,TS={time}");
        // The checksum is that of the ASCII form, where other characters are `?`.
        let checksum = checksum::sum_text(&ByteBuf::from(message.as_str()).to_ascii());
        message.push('*');
        message.push_str(&checksum);
        ctx.write(message);
    }

    let Some(vin) = vin else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    ctx.last_location(&mut position, None);
    position.set(Position::KEY_VIN, vin);
    Ok(Some(vec![position]))
}

/// Java `pair.split("[=:]")`.
fn split_pair(pair: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = pair.split(['=', ':']).collect();
    if parts.len() > 1 {
        while parts.last().is_some_and(|part| part.is_empty()) {
            parts.pop();
        }
    }
    parts
}

/// Pads with zeros on the left, or cuts, to the last `length` characters.
fn last_digits(value: &str, length: i32) -> Result<String> {
    let padded = "0".repeat(length as usize) + value;
    java::substring_from(&padded, java::len(value)).map(str::to_owned)
}

fn digits(value: &str, from: i32, to: i32) -> Result<i32> {
    java::parse_int(java::substring(value, from, to)?)
}

fn decode_field(position: &mut Position, date_builder: &mut DateBuilder, key: i32, value: &str) -> Result<()> {
    match key {
        0x11 => {
            let value = last_digits(value, 6)?;
            *date_builder = date_builder.clone().set_date_reverse(
                digits(&value, 0, 2)?,
                digits(&value, 2, 4)?,
                digits(&value, 4, 6)?,
            );
        }
        0x10 => {
            let value = last_digits(value, 8)?;
            *date_builder = date_builder.clone().set_time_millis(
                digits(&value, 0, 2)?,
                digits(&value, 2, 4)?,
                digits(&value, 4, 6)?,
                digits(&value, 6, 8)? * 10,
            );
        }
        0xA => {
            position.set_valid(true);
            position.set_latitude(java::parse_double(value)?)?;
        }
        0xB => {
            position.set_valid(true);
            position.set_longitude(java::parse_double(value)?)?;
        }
        0xC => position.set_altitude(java::parse_double(value)?),
        0xD => position.set_speed(units::knots_from_kph(java::parse_double(value)?)),
        0xE => position.set_course(java::parse_int(value)? as f64),
        0xF => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
        0x12 => position.set(Position::KEY_HDOP, java::parse_int(value)?),
        0x20 => position.set(Position::KEY_ACCELERATION, value),
        0x24 => position.set(Position::KEY_BATTERY, java::parse_int(value)? as f64 / 100.0),
        0x81 => position.set(Position::KEY_RSSI, java::parse_int(value)?),
        0x82 => position.set(Position::KEY_DEVICE_TEMP, java::parse_double(value)? / 10.0),
        0x104 => position.set(Position::KEY_ENGINE_LOAD, java::parse_int(value)?),
        0x105 => position.set(Position::KEY_COOLANT_TEMP, java::parse_int(value)?),
        0x10c => position.set(Position::KEY_RPM, java::parse_int(value)?),
        0x10d => position.set(Position::KEY_OBD_SPEED, java::parse_int(value)?),
        0x111 => position.set(Position::KEY_THROTTLE, java::parse_int(value)?),
        _ => position.set(format!("{}{key}", Position::PREFIX_IO), value),
    }
    Ok(())
}

fn decode_position(ctx: &mut Context, sentence: &str, id: &str) -> Decoded {
    let Some(session) = ctx.device_session(&[id])? else { return Ok(None) };

    let mut positions = Vec::new();
    let mut current: Option<(Position, DateBuilder)> = None;

    for pair in java::split(sentence, ",") {
        let data = split_pair(pair);
        let Ok(key) = java::parse_int_radix(java::at(&data, 0)?, 16) else { continue };
        let value = java::at(&data, 1)?;
        if key == 0x0 {
            let next = (ctx.new_position(&session), DateBuilder::from_date(Date::now()));
            if let Some((mut position, date_builder)) = current.replace(next) {
                position.set_time(date_builder.get_date());
                positions.push(position);
            }
        } else if let Some((position, date_builder)) = &mut current {
            decode_field(position, date_builder, key, value)?;
        }
    }

    if let Some((mut position, date_builder)) = current {
        if !position.valid {
            ctx.last_location(&mut position, None);
        }
        position.set_time(date_builder.get_date());
        positions.push(position);
    }

    Ok((!positions.is_empty()).then_some(positions))
}

impl ProtocolDecoder for FreematicsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;
        let (Some(start @ 1..), Some(end @ 1..)) = (message.find('#'), message.find('*')) else { return Ok(None) };

        let id = &message[..start];
        let sentence = message.get(start + 1..end).context("checksum before data")?;

        if sentence.starts_with("EV") { decode_event(ctx, sentence) } else { decode_position(ctx, sentence, id) }
    }
}

fleet_core::protocol_test!("freematics", |pipeline, class, _args| match class {
    "FreematicsProtocolDecoder" => {
        pipeline.decoder(FreematicsDecoder);
    }
    other => panic!("{other}"),
});
