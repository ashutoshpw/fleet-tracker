// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("thinkrace").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH, 2 + 12 + 1 + 1, 2, 2, 0))
            .decoder(ThinkRaceDecoder);
    })
}

const MSG_LOGIN: i32 = 0x80;
const MSG_GPS: i32 = 0x90;

fn convert_coordinate(raw: i64, negative: bool) -> f64 {
    let degrees = raw / 1000000;
    let minutes = (raw % 1000000) as f64 / 10000.0;
    let result = degrees as f64 + minutes / 60.0;
    if negative { -result } else { result }
}

struct ThinkRaceDecoder;

impl ProtocolDecoder for ThinkRaceDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        let id = buf.read_slice(12)?;
        buf.read_unsigned_byte()?; // separator
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_short()?; // length

        match kind {
            MSG_LOGIN => {
                let command = buf.read_unsigned_byte()?; // 0x00 - heartbeat

                if command == 0x01 {
                    let imei = buf.get_string(buf.reader_index(), 15)?;
                    if ctx.device_session(&[&imei])?.is_some() {
                        let mut response = ByteBuf::new();
                        response
                            .write_byte(0x48) // header
                            .write_byte(0x52) // header
                            .write_buf(&id)
                            .write_byte(0x2c) // separator
                            .write_byte(kind)
                            .write_short(0x0002) // length
                            .write_short(0x8000)
                            .write_short(0x0000); // checksum
                        ctx.write(response);
                    }
                }

                Ok(None)
            }
            MSG_GPS => {
                let Some(session) = ctx.existing_session()? else { return Ok(None) };
                let mut position = ctx.new_position(&session);

                position.set_time(Date::from_seconds(buf.read_unsigned_int()?));

                let flags = buf.read_unsigned_byte()?;

                position.set_valid(true);
                position.set_latitude(convert_coordinate(buf.read_unsigned_int()?, !bits::check(flags, 0)))?;
                position.set_longitude(convert_coordinate(buf.read_unsigned_int()?, !bits::check(flags, 1)))?;

                position.set_speed(buf.read_unsigned_byte()? as f64);
                position.set_course(buf.read_unsigned_byte()? as f64);

                position.set_network(Network::from(CellTower::new(
                    ctx.config().get_i32(&keys::GEOLOCATION_MCC),
                    ctx.config().get_i32(&keys::GEOLOCATION_MNC),
                    buf.read_unsigned_short()?,
                    buf.read_unsigned_short()? as i64,
                )));

                Ok(Some(vec![position]))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("thinkrace", |pipeline, class, _args| match class {
    "ThinkRaceProtocolDecoder" => {
        pipeline.decoder(ThinkRaceDecoder);
    }
    other => panic!("{other}"),
});
