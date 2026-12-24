// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2018 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    // Traccar lists the engine commands but leaves the encoder out of the pipeline, so they are never sent.
    Protocol::new("its").data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME]).tcp(
        |pipeline, _config| {
            pipeline.frame(ItsFrameDecoder).string_encoder().string_decoder().decoder(ItsDecoder);
        },
    )
}

const MINIMUM_LENGTH: i32 = 20;

struct ItsFrameDecoder;

fn read_frame(buf: &mut ByteBuf, delimiter_index: i32, skip: i32) -> Result<ByteBuf> {
    let start = buf.reader_index();
    let header_index = buf.index_of(start + 1, buf.writer_index(), b'$');
    if header_index > 0 && header_index < delimiter_index {
        buf.read_slice(header_index - start)
    } else {
        let frame = buf.read_slice(delimiter_index - start)?;
        buf.skip_bytes(skip)?;
        Ok(frame)
    }
}

impl FrameDecoder for ItsFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        while buf.is_readable() && buf.get_byte(buf.reader_index())? != b'$' as i32 {
            buf.skip_bytes(1)?;
        }

        // Traccar compares the minimum with a position in the buffer, not with the length of the message.
        let delimiter_index = buf.index_of_bytes(b"\r\n", buf.reader_index(), buf.writer_index());
        if delimiter_index > MINIMUM_LENGTH {
            return read_frame(buf, delimiter_index, 2).map(Some);
        }

        let mut delimiter_index = buf.index_of(buf.reader_index(), buf.writer_index(), b'*');
        if delimiter_index > MINIMUM_LENGTH {
            if buf.writer_index() > delimiter_index + 1 && buf.get_byte(delimiter_index + 1)? == b'*' as i32 {
                delimiter_index += 1;
            }
            return if buf.get_byte(delimiter_index - 2)? == b',' as i32 {
                read_frame(buf, delimiter_index - 1, 2).map(Some) // skip binary checksum
            } else {
                read_frame(buf, delimiter_index, 1).map(Some)
            };
        }

        Ok(None)
    }
}

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("ddMMyyyyHHmmss").with_zone(TimeZone::UTC));

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[^$]*")
        .text("$")
        .expression(",?[^,]+,") // event
        .group_begin()
        .expression("[^,]*,") // vendor
        .expression("[^,]+,") // firmware version
        .expression("(..),") // status
        .number("(d+),")
        .optional() // event
        .expression("([LH]),") // history
        .or()
        .expression("([^,]+),") // type
        .group_end()
        .number("(d{15}),") // imei
        .group_begin()
        .expression("([^,]{2}),") // status
        .or()
        .expression("[^,]*,") // vehicle registration
        .number("([01]),")
        .optional() // valid
        .group_end()
        .number("(dd),?(dd),?(d{2,4}),?") // date (ddmmyyyy)
        .number("(dd),?(dd),?(dd),") // time (hhmmss)
        .expression("([01AV]),")
        .optional() // valid
        .number("(d+.d+),([NS]),") // latitude
        .number("(d+.d+),([EW]),") // longitude
        .group_begin()
        .number("(d+.?d*),") // speed
        .number("(d+.?d*),") // course
        .number("(d+),") // satellites
        .group_begin()
        .number("(d+.?d*),") // altitude
        .number("(d+.?d*),") // pdop
        .number("(d+.?d*),") // hdop
        .expression("([^,]+)?,") // operator
        .number("([01]),") // ignition
        .number("([01]),") // charging
        .number("(d+.?d*),") // power
        .number("(d+.?d*),") // battery
        .number("([01]),") // emergency
        .expression("[COYN]?,") // tamper
        .expression("(.*),") // cells
        .number("([012]{4}),") // inputs
        .number("([01]{2}),") // outputs
        .group_begin()
        .number("d+,") // index
        .number("(d+.?d*),") // odometer
        .number("(d+.?d*),") // adc1
        .number("(-?d+.?d*),") // acceleration x
        .number("(-?d+.?d*),") // acceleration y
        .number("(-?d+.?d*),") // acceleration z
        .number("(-?d+),") // tilt y
        .number("(-?d+),") // tilt x
        .or()
        .number("d+,") // index
        .number("(d+.?d*),") // odometer
        .number("x+,") // checksum
        .or()
        .number("d+,") // index
        .number("(d+.?d*),") // adc1
        .number("(d+.?d*),") // adc2
        .or()
        .number("(d+.d+),") // adc1
        .number("(d+),") // odometer
        .number("(d{6}),") // index
        .expression("([^,]+),") // response format
        .expression("([^,]+),") // response
        .group_end_with("?")
        .group_end_with("?")
        .or()
        .number("(-?d+.d+),") // altitude
        .number("(d+.d+),") // speed
        .group_end()
        .any()
        .compile()
});

fn decode_alarm(status: &str) -> Option<&'static str> {
    match status {
        "WD" | "EA" => Some(Position::ALARM_SOS),
        "BL" => Some(Position::ALARM_LOW_BATTERY),
        "HB" => Some(Position::ALARM_BRAKING),
        "HA" => Some(Position::ALARM_ACCELERATION),
        "RT" => Some(Position::ALARM_CORNERING),
        "OS" => Some(Position::ALARM_OVERSPEED),
        "TA" => Some(Position::ALARM_TAMPERING),
        "BD" => Some(Position::ALARM_POWER_CUT),
        "BR" => Some(Position::ALARM_POWER_RESTORED),
        _ => None,
    }
}

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing number")
}

fn next_double(parser: &mut Parser) -> Result<f64> {
    parser.next_double()?.context("missing number")
}

struct ItsDecoder;

impl ProtocolDecoder for ItsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        if sentence.starts_with("$,01,") {
            ctx.write("$,1,*");
        } else if sentence.starts_with("$,LGN,") {
            ctx.write(format!("$LGN{}*", DATE_FORMAT.format(Date::now())));
        } else if sentence.starts_with("$,HBT,") {
            ctx.write("$HBT*");
        }

        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut status = parser.next();
        let event = parser.next_int()?;
        let history = parser.next() == Some("H");
        let kind = parser.next();

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        if kind == Some("EMR") {
            position.add_alarm(Position::ALARM_SOS);
        }

        position.set(Position::KEY_EVENT, event);
        if history {
            position.set(Position::KEY_ARCHIVE, true);
        }

        if parser.has_next() {
            status = parser.next();
        }
        match status {
            Some("IN") => position.set(Position::KEY_IGNITION, true),
            Some("IF") => position.set(Position::KEY_IGNITION, false),
            Some(status) => position.add_alarm(decode_alarm(status)),
            None => {}
        }

        if parser.has_next() {
            position.set_valid(next_int(&mut parser)? == 1);
        }
        let zone = ctx.time_zone(session.device_id);
        position.set_time(parser.next_date_time_in(DateTimeFormat::DmyHms, zone)?);
        if parser.has_next() {
            position.set_valid(matches!(parser.next(), Some("1" | "A")));
        }
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;

        if parser.has_next_n(3) {
            position.set_speed(units::knots_from_kph(next_double(&mut parser)?));
            position.set_course(next_double(&mut parser)?);
            position.set(Position::KEY_SATELLITES, parser.next_int()?);
        }

        if parser.has_next_n(8) {
            position.set_altitude(next_double(&mut parser)?);
            position.set(Position::KEY_PDOP, parser.next_double()?);
            position.set(Position::KEY_HDOP, parser.next_double()?);
            position.set(Position::KEY_OPERATOR, parser.next());
            position.set(Position::KEY_IGNITION, next_int(&mut parser)? > 0);
            position.set(Position::KEY_CHARGE, next_int(&mut parser)? > 0);
            position.set(Position::KEY_POWER, parser.next_double()?);
            position.set(Position::KEY_BATTERY, parser.next_double()?);

            position.set("emergency", next_int(&mut parser)? > 0);

            let cells = parser.next_str()?;
            if !cells.contains('x') {
                position.set_network(decode_cells(cells)?);
            }

            // A last digit of 2 counts as 0.
            let input = parser.next_str()?;
            let input = input.strip_suffix('2').map_or(input.to_owned(), |rest| format!("{rest}0"));
            position.set(Position::KEY_INPUT, java::parse_int_radix(&input, 2)?);
            position.set(Position::KEY_OUTPUT, parser.next_bin_int()?);
        }

        if parser.has_next_n(7) {
            position.set(Position::KEY_ODOMETER, next_double(&mut parser)? * 1000.0);
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            let mut axis = || next_double(&mut parser).map(java::double_to_string);
            position.set(Position::KEY_G_SENSOR, format!("[{},{},{}]", axis()?, axis()?, axis()?));
            position.set("tiltY", parser.next_int()?);
            position.set("tiltX", parser.next_int()?);
        }

        if parser.has_next() {
            position.set(Position::KEY_ODOMETER, next_double(&mut parser)? * 1000.0);
        }

        if parser.has_next_n(2) {
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(format!("{}2", Position::PREFIX_ADC), parser.next_double()?);
        }

        if parser.has_next_n(5) {
            position.set(format!("{}1", Position::PREFIX_ADC), parser.next_double()?);
            position.set(Position::KEY_ODOMETER, parser.next_int()?);
            position.set(Position::KEY_INDEX, parser.next_int()?);
            position.set("responseFormat", parser.next());
            position.set("response", parser.next());
        }

        if parser.has_next_n(2) {
            position.set_altitude(next_double(&mut parser)?);
            position.set_speed(units::knots_from_kph(next_double(&mut parser)?));
        }

        Ok(Some(vec![position]))
    }
}

fn decode_cells(text: &str) -> Result<Network> {
    let cells = java::split(text, ",");
    let number = |index, radix| java::parse_int_radix(java::at(&cells, index)?, radix);

    let (mcc, mnc) = (number(1, 10)?, number(2, 10)?);
    let (lac, cid) = (number(3, 16)?, number(4, 16)?);
    let mut network = Network::from(CellTower::with_signal(mcc, mnc, lac, cid as i64, number(0, 10)?));

    if cells.get(5).is_some_and(|cell| !cell.starts_with('(')) {
        for i in 0..4 {
            let lac = number(5 + 3 * i + 1, 16)?;
            let cid = number(5 + 3 * i + 2, 16)?;
            if lac > 0 && cid > 0 {
                network.add_cell_tower(CellTower::new(mcc, mnc, lac, cid as i64));
            }
        }
    }

    Ok(network)
}

#[cfg_attr(not(test), allow(dead_code))]
struct ItsEncoder;

impl ProtocolEncoder for ItsEncoder {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => Some("@SET#RLP,OP1,".into()),
            Command::TYPE_ENGINE_RESUME => Some("@CLR#RLP,OP1,".into()),
            _ => None,
        })
    }
}

fleet_core::protocol_test!("its", |pipeline, class, _args| match class {
    "ItsFrameDecoder" => {
        pipeline.frame(ItsFrameDecoder);
    }
    "ItsProtocolDecoder" => {
        pipeline.decoder(ItsDecoder);
    }
    "ItsProtocolEncoder" => {
        pipeline.encoder(ItsEncoder);
    }
    other => panic!("{other}"),
});
