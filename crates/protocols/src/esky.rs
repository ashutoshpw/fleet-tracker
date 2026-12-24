// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2020 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("esky")
        .tcp(|pipeline, _config| {
            pipeline.frame(EskyFrameDecoder).string_encoder().string_decoder().decoder(EskyDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().decoder(EskyDecoder);
        })
}

struct EskyFrameDecoder;

impl FrameDecoder for EskyFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let start_index = buf.index_of(buf.reader_index(), buf.writer_index(), b'E');
        if start_index < 0 {
            return Ok(None);
        }

        buf.set_reader_index(start_index)?;
        let end_index = buf.index_of(buf.reader_index() + 1, buf.writer_index(), b'E');
        let length = if end_index > 0 {
            end_index - buf.reader_index()
        } else {
            buf.readable_bytes() // assume full frame
        };
        buf.read_slice(length).map(Some)
    }
}

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("..;") // header
        .number("d+;")
        .number("(d+);") // imei
        .text("R;") // data type
        .number("(d+)[+;]") // satellites
        .number("(dd)(dd)(dd)") // date
        .number("(dd)(dd)(dd)[+;]") // time
        .number("(-?d+.d+)[+;]") // latitude
        .number("(-?d+.d+)[+;]") // longitude
        .number("(d+.d+)[+;]") // speed
        .number("(d+)[+;]") // course
        .group_begin()
        .text("0x")
        .number("(x+)[+;]") // input
        .number("(d+)[+;]") // message type
        .number("(d+)[+;]") // odometer
        .group_end_with("?")
        .number("(d+)[+;]") // adc 1
        .number("(d+)") // voltage
        .any()
        .compile()
});

struct EskyDecoder;

impl ProtocolDecoder for EskyDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_SATELLITES, parser.next_int()?);

        position.set_valid(true);
        position.set_time(parser.next_date_time()?);
        position.set_latitude(parser.next_double_or(0.0)?)?;
        position.set_longitude(parser.next_double_or(0.0)?)?;
        position.set_speed(units::knots_from_mps(parser.next_double_or(0.0)?));
        position.set_course(parser.next_double_or(0.0)?);

        if parser.has_next_n(3) {
            let input = parser.next_hex_int_or(0)?;
            position.set(Position::KEY_IGNITION, !bits::check(input, 0));
            position.set(format!("{}1", Position::PREFIX_IN), !bits::check(input, 1));
            position.set(format!("{}2", Position::PREFIX_IN), !bits::check(input, 2));
            position.set(Position::KEY_EVENT, parser.next_int()?);
            position.set(Position::KEY_ODOMETER, parser.next_int()?);
        }

        position.set(format!("{}1", Position::PREFIX_ADC), parser.next_int()?);
        position.set(Position::KEY_BATTERY, parser.next_int_or(0)? as f64 / 100.0);

        if let Some((start, index)) = sentence.rsplit_once('+')
            && !start.is_empty()
            && ctx.channel().is_some_and(|channel| channel.datagram)
        {
            ctx.write(format!("ACK,{index}#"));
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("esky", |pipeline, class, _args| match class {
    "EskyFrameDecoder" => {
        pipeline.frame(EskyFrameDecoder);
    }
    "EskyProtocolDecoder" => {
        pipeline.decoder(EskyDecoder);
    }
    other => panic!("{other}"),
});
