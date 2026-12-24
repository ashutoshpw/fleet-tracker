// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("wli").tcp(|pipeline, _config| {
        pipeline.frame(WliFrameDecoder).decoder(WliDecoder);
    })
}

struct WliFrameDecoder;

impl FrameDecoder for WliFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 2 {
            return Ok(None);
        }

        let index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), 0x03);
        if index == -1 {
            return Ok(None);
        }

        let mut result = ByteBuf::new();
        while buf.reader_index() <= index {
            let b = buf.read_unsigned_byte()?;
            if b == 0xDB {
                match buf.read_unsigned_byte()? {
                    0xD2 => result.write_byte(0x02),
                    0xD3 => result.write_byte(0x03),
                    0xDD => result.write_byte(0xDB),
                    _ => continue,
                };
            } else {
                result.write_byte(b);
            }
        }
        Ok(Some(result))
    }
}

struct WliDecoder;

impl ProtocolDecoder for WliDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_byte()?; // header

        match buf.read_unsigned_byte()? as u8 {
            b'1' => decode_report(ctx, &mut buf),
            b'2' => {
                let id = text::decode_latin1(buf.bytes(buf.reader_index(), buf.readable_bytes() - 1)?);
                ctx.device_session(&[java::substring_from(&id, java::len("wli:"))?])?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

fn decode_report(ctx: &mut Context, buf: &mut ByteBuf) -> Decoded {
    let Some(session) = ctx.existing_session()? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    let mut cell_tower = CellTower::default();

    position.set(Position::KEY_INDEX, buf.read_unsigned_short()?);

    buf.read_unsigned_short()?; // length
    buf.read_unsigned_short()?; // checksum
    let kind = buf.read_unsigned_byte()?;
    buf.read_unsigned_byte()?; // delimiter

    let network_fields_offset = match kind {
        0xE4 => 10,
        0xCB => 80,
        0x1E => 182,
        _ => 35,
    };

    while buf.readable_bytes() > 1 {
        let field_number = buf.read_unsigned_byte()?;

        buf.read_unsigned_byte()?; // delimiter

        if buf.get_unsigned_byte(buf.reader_index())? == 0xFF {
            buf.read_unsigned_byte()?; // binary type indication
            let end_index = buf.read_unsigned_short()? + buf.reader_index();

            if field_number == 52 {
                decode_location(&mut position, buf)?;
            }

            buf.set_reader_index(end_index)?;
        } else {
            let end_index = buf.index_of(buf.reader_index(), buf.writer_index(), 0);
            let value = text::decode_latin1(&buf.read_bytes(end_index - buf.reader_index())?);

            match (field_number - network_fields_offset, field_number) {
                (0, _) => cell_tower.mobile_country_code = Some(java::parse_int(&value)?),
                (1, _) => cell_tower.mobile_network_code = Some(java::parse_int(&value)?),
                (2, _) => cell_tower.location_area_code = Some(java::parse_int(&value)?),
                (3, _) => cell_tower.cell_id = Some(java::parse_long(&value)?),
                (4, _) => cell_tower.set_signal_strength(java::parse_int(&value)?),
                (5..=9, _) => {}
                (_, 246) => {
                    let values = java::split(&value, ",");
                    position.set(Position::KEY_POWER, java::parse_int(java::at(&values, 2)?)? as f64 / 100.0);
                    position.set(Position::KEY_BATTERY, java::parse_int(java::at(&values, 3)?)? as f64 / 100.0);
                }
                (_, 255) => position.set_device_time(Date::from_seconds(java::parse_long(&value)?)),
                _ => {}
            }
        }

        buf.read_unsigned_byte()?; // delimiter
    }

    let device_time = position.device_time;
    if kind == 0xE4 {
        ctx.last_location(&mut position, device_time);
    }

    if cell_tower.cell_id.is_some() {
        position.set_network(Network::from(cell_tower));
    }

    if !position.valid {
        ctx.last_location(&mut position, device_time);
    }

    Ok(Some(vec![position]))
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    position.set_valid(true);
    buf.read_unsigned_byte()?; // reason
    buf.read_unsigned_byte()?; // century
    let builder = DateBuilder::new()
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_fix_time(builder.get_date());
    position.set_latitude(buf.read_int()? as f64 / 600000.0)?;
    position.set_longitude(buf.read_int()? as f64 / 600000.0)?;
    position.set_speed(buf.read_unsigned_short()? as f64);
    position.set_course(buf.read_unsigned_short()? as f64 / 10.0);
    position.set(Position::KEY_ODOMETER, units::meters_from_feet(buf.read_unsigned_int()? as f64));
    position.set_altitude(buf.read_int()? as f64 / 10.0);
    Ok(())
}

fleet_core::protocol_test!("wli", |pipeline, class, _args| match class {
    "WliFrameDecoder" => {
        pipeline.frame(WliFrameDecoder);
    }
    "WliProtocolDecoder" => {
        pipeline.decoder(WliDecoder);
    }
    other => panic!("{other}"),
});
