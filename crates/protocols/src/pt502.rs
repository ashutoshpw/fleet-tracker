// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// 2012 Luis Parada (luis.parada@gmail.com), Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("pt502")
        .data_commands(&[
            Command::TYPE_CUSTOM,
            Command::TYPE_SET_TIMEZONE,
            Command::TYPE_ALARM_SPEED,
            Command::TYPE_OUTPUT_CONTROL,
            Command::TYPE_REQUEST_PHOTO,
        ])
        .tcp(|pipeline, _config| {
            pipeline.frame(Pt502FrameDecoder).string_encoder().encoder(Pt502Encoder).decoder(Pt502Decoder::default());
        })
}

const BINARY_HEADER: i32 = 5;

struct Pt502FrameDecoder;

impl FrameDecoder for Pt502FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 10 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let binary = buf.get_unsigned_byte(start)? == 0xbf;
        if binary && buf.bytes(start + BINARY_HEADER, 4)? == b"$PHD" {
            let length = buf.get_unsigned_short_le(start + 3)?;
            if buf.readable_bytes() >= length {
                buf.skip_bytes(BINARY_HEADER)?;
                let result = buf.read_slice(length - BINARY_HEADER - 2)?;
                buf.skip_bytes(2)?; // line break
                return Ok(Some(result));
            }
        } else {
            if binary {
                buf.skip_bytes(BINARY_HEADER)?;
            }

            let mut index = buf.index_of(buf.reader_index(), buf.writer_index(), b'\r');
            if index < 0 {
                index = buf.index_of(buf.reader_index(), buf.writer_index(), b'\n');
            }

            if index > 0 {
                let result = buf.read_slice(index - buf.reader_index())?;
                while matches!(buf.as_slice().first(), Some(b'\r' | b'\n')) {
                    buf.skip_bytes(1)?;
                }
                return Ok(Some(result));
            }
        }

        Ok(None)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

const MAX_CHUNK_SIZE: i32 = 960;

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .any()
        .text("$")
        .expression("([^,]+),") // type
        .number("(d+),") // id
        .number("(dd)(dd)(dd).(ddd),") // time (hhmmss.sss)
        .expression("([AV]),") // validity
        .number("(d+)(dd.dddd),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.dddd),") // longitude
        .expression("([EW]),")
        .number("(d+.d+)?,") // speed
        .number("(d+.d+)?,") // course
        .number("(dd)(dd)(dd),,,?") // date (ddmmyy)
        .expression(".?/")
        .expression("([01]+),") // input
        .expression("([01]+)/") // output
        .expression("([^/]+)?/") // adc
        .number("(d+)") // odometer
        .expression("/([^/]+)?/") // rfid
        .number("(xxx)")
        .optional_n(2) // state
        .any()
        .compile()
});

fn decode_alarm(value: &str) -> Option<&'static str> {
    match value {
        "IN1" => Some(Position::ALARM_SOS),
        "GOF" => Some(Position::ALARM_GEOFENCE),
        "TOW" => Some(Position::ALARM_TOW),
        "HDA" => Some(Position::ALARM_ACCELERATION),
        "HDB" => Some(Position::ALARM_BRAKING),
        "FDA" => Some(Position::ALARM_FATIGUE_DRIVING),
        "SKA" => Some(Position::ALARM_VIBRATION),
        "PMA" => Some(Position::ALARM_MOVEMENT),
        "CPA" => Some(Position::ALARM_POWER_CUT),
        _ => None,
    }
}

fn decode_position(ctx: &mut Context, sentence: &str) -> Decoded {
    let mut parser = Parser::new(&PATTERN, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let alarm = decode_alarm(parser.next_str()?);

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);
    position.add_alarm(alarm);

    let mut date = DateBuilder::new().set_time_millis(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
    );

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    date = date.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
    position.set_time(date.get_date());

    position.set(Position::KEY_INPUT, parser.next_bin_int()?);
    position.set(Position::KEY_OUTPUT, parser.next_bin_int()?);

    if parser.has_next() {
        for (i, value) in java::split(parser.next_str()?, ",").into_iter().enumerate() {
            position.set(format!("{}{}", Position::PREFIX_ADC, i + 1), java::parse_int_radix(value, 16)?);
        }
    }

    position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());

    if parser.has_next() {
        let value = parser.next_hex_int_or(0)?;
        position.set(Position::KEY_BATTERY, value >> 8);
        position.set(Position::KEY_RSSI, (value >> 4) & 0xf);
        position.set(Position::KEY_SATELLITES, value & 0xf);
    }

    Ok(Some(vec![position]))
}

#[derive(Default)]
struct Pt502Decoder {
    /// Size of the photo that the device announced.
    photo_size: i32,
}

impl Pt502Decoder {
    fn request_photo_fragment(&self, ctx: &mut Context) {
        let offset = ctx.media_buffer().map_or(0, |photo| photo.writer_index());
        let size = (self.photo_size - offset).min(MAX_CHUNK_SIZE);
        ctx.write(format!("#PHD{offset},{size}\r\n"));
    }

    fn decode_photo(&mut self, ctx: &mut Context, data: &[u8]) -> Decoded {
        let Some(photo) = ctx.media_buffer() else { return Ok(None) };

        if photo.writer_index() as i64 + data.len() as i64 > self.photo_size as i64 {
            bail!("photo exceeds the announced {} bytes", self.photo_size);
        }
        photo.write_bytes(data);

        if photo.writer_index() < self.photo_size {
            self.request_photo_fragment(ctx);
            return Ok(None);
        }

        let session = ctx.existing_session()?.context("photo from an unknown device")?;
        let mut position = ctx.new_position(&session);
        ctx.last_location(&mut position, None);
        position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&session.unique_id, "jpg")?);
        Ok(Some(vec![position]))
    }
}

impl ProtocolDecoder for Pt502Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let type_end = buf.index_of(buf.reader_index(), buf.writer_index(), b',');
        let kind = buf.get_string(buf.reader_index(), type_end - buf.reader_index())?;

        if kind.starts_with("$PHD") {
            let data_index = buf.index_of(type_end + 1, buf.writer_index(), b',') + 1;
            buf.set_reader_index(data_index)?;
            return self.decode_photo(ctx, buf.as_slice());
        }

        if kind.starts_with("$PHO") {
            let size = java::parse_int(java::substring_from(java::at(&java::split(&kind, "-"), 0)?, 4)?)?;
            if size > 0 {
                ctx.new_media_buffer_sized(size)?;
                self.photo_size = size;
                self.request_photo_fragment(ctx);
            }
        }

        decode_position(ctx, &buf.to_ascii())
    }
}

struct Pt502Encoder;

impl ProtocolEncoder for Pt502Encoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let data = command.text(Command::KEY_DATA);
        let text = match command.kind.as_str() {
            Command::TYPE_CUSTOM => format!("{data}\r\n"),
            Command::TYPE_OUTPUT_CONTROL => format!("#OPC{},{data}\r\n", command.text(Command::KEY_INDEX)),
            Command::TYPE_SET_TIMEZONE => {
                let zone = command.attributes.get(Command::KEY_TIMEZONE).and_then(Value::as_str);
                let zone = TimeZone::get(zone.context("command has no time zone")?);
                format!("#TMZ{}\r\n", zone.raw_offset() / 3600000)
            }
            Command::TYPE_ALARM_SPEED => format!("#SPD{data}\r\n"),
            Command::TYPE_REQUEST_PHOTO => "#PHO\r\n".to_owned(),
            _ => return Ok(None),
        };
        Ok(Some(text.into()))
    }
}

fleet_core::protocol_test!("pt502", |pipeline, class, _args| match class {
    "Pt502FrameDecoder" => {
        pipeline.frame(Pt502FrameDecoder);
    }
    "Pt502ProtocolDecoder" => {
        pipeline.decoder(Pt502Decoder::default());
    }
    "Pt502ProtocolEncoder" => {
        pipeline.encoder(Pt502Encoder);
    }
    other => panic!("{other}"),
});
