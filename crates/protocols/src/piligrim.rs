// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("piligrim").tcp(|pipeline, _config| {
        pipeline.http(MAX_HTTP_LENGTH).decoder(PiligrimDecoder);
    })
}

const MSG_GPS: i32 = 0xF1;
const MSG_GPS_SENSORS: i32 = 0xF2;
const MSG_EVENTS: i32 = 0xF3;

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression("[^$]+")
        .text("$GPRMC,")
        .number("(dd)(dd)(dd).d+,") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(d{2,3})(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+.d+),") // speed
        .number("(d+.d+),") // course
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .any()
        .compile()
});

struct PiligrimDecoder;

impl ProtocolDecoder for PiligrimDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;
        let uri = request.uri.as_str();

        if uri.starts_with("/config") {
            ctx.send_response_body(200, "CONFIG: OK");
        } else if uri.starts_with("/addlog") {
            ctx.send_response_body(200, "ADDLOG: OK");
        } else if uri.starts_with("/inform") {
            ctx.send_response_body(200, "INFORM: OK");
        } else if uri.starts_with("/bingps") {
            ctx.send_response_body(200, "BINGPS: OK");
            return decode_binary(ctx, request);
        } else if uri.starts_with("/push.do") {
            ctx.send_response_body(200, "PUSH.DO: OK");
            return decode_push(ctx, &request);
        }

        Ok(None)
    }
}

fn decode_binary(ctx: &mut Context, request: HttpRequest) -> Decoded {
    let params = request.query();
    let imei = http::first(&params, "imei").context("missing imei")?;
    let Some(session) = ctx.device_session(&[imei])? else { return Ok(None) };

    let mut positions = Vec::new();
    let mut buf = request.body;

    while buf.readable_bytes() > 2 {
        buf.read_unsigned_byte()?; // header
        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_byte()?; // length

        if kind == MSG_GPS || kind == MSG_GPS_SENSORS {
            let mut position = ctx.new_position(&session);
            decode_location(&mut position, &mut buf, kind)?;
            positions.push(position);
        } else if kind == MSG_EVENTS {
            buf.skip_bytes(13)?;
        }
    }

    Ok(Some(positions))
}

fn read_coordinate(buf: &mut ByteBuf) -> Result<f64> {
    let mut value = buf.read_unsigned_byte()? as f64;
    value += buf.read_unsigned_byte()? as f64 / 60.0;
    value += buf.read_unsigned_byte()? as f64 / 6000.0;
    value += buf.read_unsigned_byte()? as f64 / 600000.0;
    Ok(value)
}

fn read_voltage(buf: &mut ByteBuf) -> Result<f64> {
    let mut value = buf.read_unsigned_byte()? as f64;
    value += (buf.read_unsigned_byte()? << 8) as f64;
    Ok(value / 100.0)
}

fn decode_location(position: &mut Position, buf: &mut ByteBuf, kind: i32) -> Result<()> {
    let day = buf.read_unsigned_byte()?;
    let month_and_year = buf.read_unsigned_byte()?;
    let date = DateBuilder::new()
        .set_day(day)
        .set_month(month_and_year & 0x0f)
        .set_year(2010 + (month_and_year >> 4))
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    position.set_time(date.get_date());

    let latitude = read_coordinate(buf)?;
    let longitude = read_coordinate(buf)?;

    let flags = buf.read_unsigned_byte()?;
    position.set_latitude(if bits::check(flags, 0) { -latitude } else { latitude })?;
    position.set_longitude(if bits::check(flags, 1) { -longitude } else { longitude })?;

    let satellites = buf.read_unsigned_byte()?;
    position.set(Position::KEY_SATELLITES, satellites);
    position.set_valid(satellites >= 3);

    position.set_speed(buf.read_unsigned_byte()? as f64);

    let mut course = (buf.read_unsigned_byte()? << 1) as f64;
    course += ((flags >> 2) & 1) as f64;
    course += buf.read_unsigned_byte()? as f64 / 100.0;
    position.set_course(course);

    if kind == MSG_GPS_SENSORS {
        position.set(Position::KEY_POWER, read_voltage(buf)?);
        position.set(Position::KEY_BATTERY, read_voltage(buf)?);
        buf.skip_bytes(6)?;
    }

    Ok(())
}

fn decode_push(ctx: &mut Context, request: &HttpRequest) -> Decoded {
    let sentence = request.body.to_ascii();

    let parts = java::split(&sentence, "&");
    let phone = java::substring_from(java::at(&parts, 1)?, 16)?;
    let Some(session) = ctx.device_session(&[phone])? else { return Ok(None) };

    let mut parser = Parser::new(&PATTERN, java::at(&parts, 2)?);
    if !parser.matches() {
        return Ok(None);
    }

    let mut position = ctx.new_position(&session);

    let time = DateBuilder::new().set_time(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double()?.context("missing speed")?);
    position.set_course(parser.next_double()?.context("missing course")?);

    let date = time.set_date_reverse(next_int(&mut parser)?, next_int(&mut parser)?, next_int(&mut parser)?);
    position.set_time(date.get_date());

    Ok(Some(vec![position]))
}

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing number")
}

fleet_core::protocol_test!("piligrim", |pipeline, class, _args| match class {
    "PiligrimProtocolDecoder" => {
        pipeline.decoder(PiligrimDecoder);
    }
    other => panic!("{other}"),
});
