// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::net::{IpAddr, SocketAddr};

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("t55")
        .tcp(|pipeline, _config| {
            pipeline
                .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
                .string_decoder()
                .string_encoder()
                .decoder(T55Decoder::default());
        })
        .udp(|pipeline, _config| {
            pipeline.string_decoder().string_encoder().decoder(T55Decoder::default());
        })
}

static PATTERN_GPRMC: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .expression("G[PLN]RMC,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d{2,3})(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .expression("[^*]+")
        .text("*")
        .expression("[^,]+")
        .number(",(d+)") // satellites
        .number(",(d+)") // imei
        .expression(",([01])") // ignition
        .number(",(d+)") // fuel
        .number(",(d+)")
        .optional_n(7) // battery
        .number("((?:,d+)+)?") // parameters
        .any()
        .compile()
});

static PATTERN_GPGGA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .expression("G[PLN]GGA,")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+),") // fix quality
        .number("(d+),") // satellites
        .number("(d+.?d*),") // hdop
        .number("(-?d+.?d*),") // altitude
        .any()
        .compile()
});

static PATTERN_GPGLL: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$")
        .expression("G[PLN]GLL,")
        .number("(d+)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d+)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .any()
        .compile()
});

static PATTERN_GPRMA: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMA,")
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),,,")
        .number("(d+.?d*)?,") // speed
        .number("(d+.?d*)?,") // course
        .any()
        .compile()
});

static PATTERN_TRCCR: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$TRCCR,")
        .number("(dddd)(dd)(dd)") // date (yyyymmdd)
        .number("(dd)(dd)(dd).?d*,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(-?d+.d+),") // altitude
        .number("(d+.?d*),") // battery
        .any()
        .compile()
});

static PATTERN_GPIOP: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPIOP,")
        .number("[01]{8},") // inputs
        .number("[01]{8},") // outputs
        .number("d+.d+,") // adc 1
        .number("d+.d+,") // adc 2
        .number("d+.d+,") // adc 3
        .number("d+.d+,") // adc 4
        .number("(d+.d+),") // power
        .number("(d+.d+)") // battery
        .any()
        .compile()
});

static PATTERN_QZE: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("QZE,")
        .number("(d{15}),") // imei
        .number("(d+),") // event
        .number("(dd)(dd)(dddd),") // date (mmddyyyy)
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(d+),") // speed
        .number("(d+),") // course
        .expression("([AV]),") // validity
        .expression("([01])") // ignition
        .compile()
});

static PATTERN_PUBX: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$PUBX,")
        .number("(d+),") // index
        .number("(dd)(dd)(dd).d+,") // time (hhmmss)
        .number("(dd)(dd.d+),([NS]),") // latitude
        .number("(ddd)(dd.d+),([EW]),") // longitude
        .number("(-?d+.d+),") // altitude
        .expression("(..),") // status
        .number("(d+.d+),") // horizontal accuracy
        .number("d+.d+,") // vertical accuracy
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("-?d+.d+,") // vertical velocity
        .expression("[^,]*,") // corrections age
        .number("(d+.d+),") // hdop
        .number("(d+.d+),") // vdop
        .number("d+.d+,") // tdop
        .number("(d+),") // satellites
        .number("(d+),") // device id
        .number("d+")
        .text("*")
        .number("xx") // checksum
        .compile()
});

static PATTERN_GPTXT: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPTXT,")
        .text("NET,")
        .number("(d+),") // device id
        .expression("([^,]+),") // network operator
        .number("(-d+),") // rssi
        .number("(d+) ") // mcc
        .number("(d+)") // mnc
        .text("*")
        .number("xx") // checksum
        .compile()
});

static PATTERN_WMCS: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$ID,")
        .number("(d+),") // imei
        .expression(".*?")
        .expression("ALARM,(0x[0-9a-fA-F]+),")
        .optional() // alarm
        .expression(".*?")
        .text("GPSE")
        .expression("[XHTD],")
        .expression("([AV])") // validity
        .number(",D,(dd)(dd)(dd)")
        .optional() // date (ddmmyy)
        .number(",T,(dd)(dd)(dd)")
        .optional() // time (hhmmss)
        .number(",S,(d+):(d+)")
        .optional() // satellites
        .number(",La,(-?d+.d+),([NS])")
        .optional() // latitude
        .number(",Lo,(-?d+.d+),([EW])")
        .optional() // longitude
        .number(",H,(d+.d+)")
        .optional() // heading
        .number(",V,(d+.d+)")
        .optional() // speed (km/h)
        .number(",DD,(d+)")
        .optional() // total distance
        .any()
        .compile()
});

#[derive(Default)]
struct T55Decoder {
    /// A location that arrived before the device's ID.
    position: Option<Position>,
}

impl ProtocolDecoder for T55Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let message = message.into_text()?;
        let mut sentence = message.trim_matches(|c: char| c <= ' ');

        let mut session;
        if let Some((mut id, _)) = sentence.split_once('$')
            && !id.is_empty()
        {
            sentence = &sentence[id.len()..];
            if let Some(prefix) = id.strip_suffix(',') {
                id = prefix;
            } else if let Some(prefix) = id.strip_suffix('/') {
                id = prefix.split_once('/').context("no device id")?.1;
            }
            session = ctx.device_session(&[id])?;
        } else {
            session = ctx.existing_session()?;
            if session.is_none()
                && let Some(address) = ctx.remote_address()
            {
                session = ctx.device_session(&[&host_string(address)])?;
            }
        }

        let id = if sentence.starts_with("$PGID") {
            java::substring(sentence, 6, java::len(sentence) - 3)?
        } else if sentence.starts_with("$DEVID") {
            java::substring(sentence, 7, last_index_of(sentence, '*'))?
        } else if sentence.starts_with("$PCPTI") {
            java::substring(sentence, 7, index_of(sentence, ',', 7))?
        } else if sentence.starts_with("IMEI") {
            java::substring_from(sentence, 5)?
        } else if sentence.starts_with("$IMEI") {
            java::substring_from(sentence, 6)?
        } else if sentence.starts_with("$PSIWMDID") {
            java::substring(sentence, 10, last_index_of(sentence, '*'))?
        } else if sentence.starts_with("$CONNECT,") {
            java::substring(sentence, 9, index_of(sentence, ',', 9))?
        } else if sentence.starts_with("$GPFID") {
            if let Some(session) = ctx.device_session(&[java::substring_from(sentence, 7)?])?
                && let Some(mut position) = self.position.take()
            {
                position.set_device_id(session.device_id);
                return Ok(Some(vec![position]));
            }
            return Ok(None);
        } else if !sentence.is_empty() && sentence.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F')) {
            sentence
        } else {
            let position = self.decode_location(ctx, session, sentence)?;
            return Ok(position.map(|position| vec![position]));
        };

        ctx.device_session(&[id])?;
        Ok(None)
    }
}

/// Java `InetSocketAddress.getHostString()` for an address without a name.
fn host_string(address: SocketAddr) -> String {
    match address.ip().to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => ip.segments().map(|segment| format!("{segment:x}")).join(":"),
    }
}

/// Java `text.indexOf(c, from)`.
fn index_of(text: &str, c: char, from: usize) -> i32 {
    text.chars().skip(from).position(|other| other == c).map_or(-1, |index| (index + from) as i32)
}

/// Java `text.lastIndexOf(c)`.
fn last_index_of(text: &str, c: char) -> i32 {
    text.rfind(c).map_or(-1, |index| text[..index].chars().count() as i32)
}

type DecodedPosition = Result<Option<Position>>;

impl T55Decoder {
    fn decode_location(&mut self, ctx: &mut Context, session: Option<SessionRef>, sentence: &str) -> DecodedPosition {
        let kind = java::substring(sentence, 3, 6).unwrap_or_default();
        match session {
            session if kind == "RMC" => self.decode_gprmc(ctx, session, sentence),
            Some(session) if kind == "GGA" => decode_gpgga(ctx, &session, sentence),
            Some(session) if kind == "GLL" => decode_gpgll(ctx, &session, sentence),
            Some(session) if sentence.starts_with("$GPRMA") => decode_gprma(ctx, &session, sentence),
            Some(session) if sentence.starts_with("$TRCCR") => decode_trccr(ctx, &session, sentence),
            session if sentence.starts_with("$GPIOP") => decode_gpiop(ctx, session, sentence),
            _ if sentence.starts_with("QZE") => decode_qze(ctx, sentence),
            _ if sentence.starts_with("$PUBX") => decode_pubx(ctx, sentence),
            _ if sentence.starts_with("$GPTXT") => decode_gptxt(ctx, sentence),
            _ if sentence.starts_with("$ID,") => decode_wmcs(ctx, sentence),
            _ => Ok(None),
        }
    }

    fn decode_gprmc(&mut self, ctx: &mut Context, mut session: Option<SessionRef>, sentence: &str) -> DecodedPosition {
        if let Some(session) = &session
            && ctx.channel().is_some_and(|channel| !channel.datagram)
            && ctx.lookup_bool(&keys::PROTOCOL_ACK.with_prefix(ctx.protocol()), session.device_id)
        {
            ctx.write("OK1\r\n");
        }

        let mut parser = Parser::new(&PATTERN_GPRMC, sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let mut position = Position::new(ctx.protocol());
        if let Some(session) = &session {
            position.set_device_id(session.device_id);
        }

        let time = DateBuilder::new().set_time(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);

        position.set_valid(parser.next_str()? == "A");
        position.set_latitude(parser.next_coordinate()?)?;
        position.set_longitude(parser.next_coordinate()?)?;
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_course(parser.next_double_or(0.0)?);

        let time = time.set_date_reverse(parser.next_int_or(0)?, parser.next_int_or(0)?, parser.next_int_or(0)?);
        position.set_time(time.get_date());

        if parser.has_next_n(5) {
            position.set(Position::KEY_SATELLITES, parser.next_int()?);

            session = ctx.device_session(&[parser.next_str()?])?;
            let Some(session) = &session else { return Ok(None) };
            position.set_device_id(session.device_id);

            position.set(Position::KEY_IGNITION, parser.has_next() && parser.next_str()? == "1");
            position.set(Position::KEY_FUEL, parser.next_int_or(0)?);
            position.set(Position::KEY_BATTERY, parser.next_int()?);
        }

        if parser.has_next() {
            for (i, parameter) in java::split(parser.next_str()?, ",").into_iter().enumerate().skip(1) {
                position.set(format!("{}{i}", Position::PREFIX_IO), parameter);
            }
        }

        if session.is_some() {
            Ok(Some(position))
        } else {
            self.position = Some(position);
            Ok(None)
        }
    }
}

fn decode_gpgga(ctx: &Context, session: &DeviceSession, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_GPGGA, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    let time = DateBuilder::new().set_current_date().set_time(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
    );
    position.set_time(time.get_date());

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_valid(parser.next_int_or(0)? > 0);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_HDOP, parser.next_double()?);
    position.set_altitude(parser.next_double_or(0.0)?);

    Ok(Some(position))
}

fn decode_gpgll(ctx: &Context, session: &DeviceSession, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_GPGLL, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;

    let time = DateBuilder::new().set_current_date().set_time(
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
        parser.next_int_or(0)?,
    );
    position.set_time(time.get_date());

    position.set_valid(parser.next_str()? == "A");

    Ok(Some(position))
}

fn decode_gprma(ctx: &Context, session: &DeviceSession, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_GPRMA, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_time(Date::now());
    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);

    Ok(Some(position))
}

fn decode_trccr(ctx: &Context, session: &DeviceSession, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_TRCCR, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(session);

    position.set_time(parser.next_date_time()?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(parser.next_double_or(0.0)?);
    position.set_course(parser.next_double_or(0.0)?);
    position.set_altitude(parser.next_double_or(0.0)?);

    position.set(Position::KEY_BATTERY, parser.next_double()?);

    Ok(Some(position))
}

fn decode_gpiop(ctx: &Context, session: Option<SessionRef>, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_GPIOP, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&*session.context("report from an unknown device")?);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_POWER, parser.next_double()?);
    position.set(Position::KEY_BATTERY, parser.next_double()?);

    Ok(Some(position))
}

fn decode_qze(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_QZE, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    position.set(Position::KEY_EVENT, parser.next_int()?);

    position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    position.set_latitude(parser.next_double_or(0.0)?)?;
    position.set_longitude(parser.next_double_or(0.0)?)?;
    position.set_speed(units::knots_from_kph(parser.next_int_or(0)? as f64));
    position.set_course(parser.next_int_or(0)? as f64);
    position.set_valid(parser.next_str()? == "A");

    position.set(Position::KEY_IGNITION, parser.next_int_or(0)? > 0);

    Ok(Some(position))
}

fn decode_gptxt(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_GPTXT, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    ctx.last_location(&mut position, None);

    position.set(Position::KEY_OPERATOR, parser.next());
    position.set(Position::KEY_RSSI, parser.next_int()?);
    position.set("mcc", parser.next_int()?);
    position.set("mnc", parser.next_int()?);

    Ok(Some(position))
}

fn decode_pubx(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_PUBX, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = Position::new(ctx.protocol());

    position.set(Position::KEY_INDEX, parser.next_int()?);

    position.set_time(parser.next_date_time_as(DateTimeFormat::Hms)?);
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_altitude(parser.next_double_or(0.0)?);
    position.set_valid(parser.next_str()? != "NF");
    position.set_accuracy(parser.next_double_or(0.0)?);
    position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    position.set_course(parser.next_double_or(0.0)?);

    position.set(Position::KEY_HDOP, parser.next_double()?);
    position.set(Position::KEY_VDOP, parser.next_double()?);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);

    let session = ctx.device_session(&[parser.next_str()?])?;
    Ok(session.map(|session| {
        position.set_device_id(session.device_id);
        position
    }))
}

fn decode_wmcs(ctx: &mut Context, sentence: &str) -> DecodedPosition {
    let mut parser = Parser::new(&PATTERN_WMCS, sentence);
    if !parser.matches() {
        return Ok(None);
    }

    let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
    let mut position = ctx.new_position(&session);

    if parser.has_next() {
        position.set(Position::KEY_ALARM, parser.next());
    }

    position.set_valid(parser.next_str()? == "A");

    if parser.has_next_n(6) {
        position.set_time(parser.next_date_time_as(DateTimeFormat::DmyHms)?);
    } else {
        ctx.last_location(&mut position, None);
    }

    if parser.has_next_n(2) {
        position.set(Position::KEY_SATELLITES_VISIBLE, parser.next_int()?);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);
    }

    if parser.has_next_n(2) {
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    }
    if parser.has_next_n(2) {
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::DegHem)?)?;
    }

    if parser.has_next() {
        position.set_course(parser.next_double_or(0.0)?);
    }
    if parser.has_next() {
        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));
    }
    if parser.has_next() {
        position.set(Position::KEY_TOTAL_DISTANCE, parser.next_double()?);
    }

    Ok(Some(position))
}

fleet_core::protocol_test!("t55", |pipeline, class, _args| match class {
    "T55ProtocolDecoder" => {
        pipeline.decoder(T55Decoder::default());
    }
    other => panic!("{other}"),
});
