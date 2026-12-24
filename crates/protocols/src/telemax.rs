// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("telemax").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(TelemaxDecoder);
    })
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("yyMMddHHmmss").with_zone(TimeZone::UTC));

/// Reads fields of a fixed length one after another.
struct Reader<'a> {
    sentence: &'a str,
    index: i32,
}

impl<'a> Reader<'a> {
    fn text(&mut self, length: i32) -> Result<&'a str> {
        let value = java::substring(self.sentence, self.index, self.index.wrapping_add(length))?;
        self.index += length;
        Ok(value)
    }

    fn hex(&mut self, length: i32) -> Result<i32> {
        java::parse_int_radix(self.text(length)?, 16)
    }
}

struct TelemaxDecoder;

impl ProtocolDecoder for TelemaxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with('%') {
            let length = java::parse_int(java::substring(&sentence, 1, 3)?)?;
            ctx.device_session(&[java::substring(&sentence, 3, 3 + length)?])?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut reader = Reader { sentence: &sentence, index: 0 };

        if reader.text(1)? != "Y" {
            return Ok(None);
        }

        reader.text(8)?; // command id
        reader.text(6)?; // password
        let id_length = reader.hex(2)?;
        reader.text(id_length)?; // unit id
        reader.text(2)?; // frame count

        reader.text(2)?; // data format

        let interval = reader.hex(4)?;

        reader.text(2)?; // info flags
        reader.text(2)?; // version

        let count = reader.hex(2)?;

        let mut time = Date::new(0);
        let mut positions = Vec::new();

        for i in 0..count {
            let mut position = ctx.new_position(&session);

            let speed = reader.hex(2)?;

            position.set_valid(bits::check(speed, 7));
            position.set_speed(bits::to(speed, 7) as f64);

            position.set_longitude((reader.hex(6)? - 5400000) as f64 / 30000.0)?;
            position.set_latitude((reader.hex(6)? - 5400000) as f64 / 30000.0)?;

            if i == 0 || i == count - 1 {
                time = DATE_FORMAT.parse(reader.text(12)?)?;
                position.set(Position::KEY_STATUS, reader.text(8)?);
            } else {
                time = time.plus_millis(interval as i64 * 1000);
            }

            position.set_time(time);

            positions.push(position);
        }

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("telemax", |pipeline, class, _args| match class {
    "TelemaxProtocolDecoder" => {
        pipeline.decoder(TelemaxDecoder);
    }
    other => panic!("{other}"),
});
