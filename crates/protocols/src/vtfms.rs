// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("vtfms")
        .tcp(|pipeline, _config| {
            pipeline.frame(VtfmsFrameDecoder).string_decoder().decoder(VtfmsDecoder);
        })
        .udp(|pipeline, _config| {
            pipeline.string_decoder().decoder(VtfmsDecoder);
        })
}

struct VtfmsFrameDecoder;

impl FrameDecoder for VtfmsFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        let mut end_index = buf.index_of(buf.reader_index(), buf.writer_index(), b')');
        if end_index > 0 {
            end_index += 1 + 3;
            if buf.writer_index() >= end_index {
                return buf.read_slice(end_index - buf.reader_index()).map(Some);
            }
        }
        Ok(None)
    }
}

const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("(")
        .number("(d{15}),") // imei
        .number("[0-9A-Z]{3}dd,") // packet count
        .number("(dd),") // packet id
        .number("[^,]*,") // reserved
        .number("(d+)?,") // rssi
        .number("(?:d+)?,") // fix status
        .number("(d+)?,") // satellites
        .number("[^,]*,") // reserved
        .expression("([AV]),") // validity
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .number("(dd)(dd)(dd),") // time (ddmmyy)
        .number("(-?d+.d+),") // latitude
        .number("(-?d+.d+),") // longitude
        .number("(?:(d+)|([NESW]{1,2})),") // course
        .number("(d+),") // speed
        .number("(d+),") // hours
        .number("(d+),") // idle hours
        .expression("[KNT],") // antenna status
        .number("(d+),") // odometer
        .expression("([01]),") // power status
        .number("(d+.d+),") // power voltage
        .number("[^,]*,") // reserved
        .number("(d+)?,") // fuel level
        .number("(d+.d+)?,") // adc 1
        .number("[^,]*,") // reserved
        .number("(d+.d+)?,") // adc 2
        .expression("([01]),") // di 1
        .expression("([01]),") // di 2
        .expression("([01]),") // di 3
        .expression("([01]),") // di 4
        .expression("([01]),") // do 1
        .expression("([01]),") // do 2
        .expression("([01]),") // do 3
        .number("[^,]*,") // reserved
        .number("[^,]*") // reserved
        .text(")")
        .number("ddd") // checksum
        .compile()
});

fn decode_alarm(value: i32) -> Option<&'static str> {
    Some(match value {
        10 => Position::ALARM_OVERSPEED,
        14 => Position::ALARM_POWER_CUT,
        15 => Position::ALARM_POWER_RESTORED,
        32 => Position::ALARM_BRAKING,
        33 => Position::ALARM_ACCELERATION,
        _ => return None,
    })
}

fn convert_to_degrees(value: f64) -> f64 {
    let degrees = (value / 100.0).floor();
    degrees + (value - degrees * 100.0) / 60.0
}

struct VtfmsDecoder;

impl ProtocolDecoder for VtfmsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, &sentence);
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };
        let mut position = ctx.new_position(&session);

        position.add_alarm(decode_alarm(parser.next_int_or(0)?));
        position.set(Position::KEY_RSSI, parser.next_int()?);
        position.set(Position::KEY_SATELLITES, parser.next_int()?);

        position.set_valid(parser.next() == Some("A"));
        position.set_time(parser.next_date_time_as(DateTimeFormat::HmsDmy)?);

        let latitude = parser.next_double_or(0.0)?;
        let longitude = parser.next_double_or(0.0)?;
        if latitude.abs() > 90.0 || longitude.abs() > 180.0 {
            position.set_latitude(convert_to_degrees(latitude))?;
            position.set_longitude(convert_to_degrees(longitude))?;
        } else {
            position.set_latitude(latitude)?;
            position.set_longitude(longitude)?;
        }

        position.set_course(parser.next_double_or(0.0)?);
        if parser.has_next() {
            let direction = parser.next_str()?;
            if let Some(index) = DIRECTIONS.iter().position(|name| *name == direction) {
                position.set_course(index as f64 * 45.0);
            }
        }

        position.set_speed(units::knots_from_kph(parser.next_double_or(0.0)?));

        position.set(Position::KEY_HOURS, units::ms_from_hours(parser.next_int_or(0)? as i64));
        position.set("idleHours", parser.next_int()?);
        position.set(Position::KEY_ODOMETER, parser.next_int_or(0)?.wrapping_mul(100));
        position.set(Position::KEY_CHARGE, parser.next() == Some("1"));
        position.set(Position::KEY_POWER, parser.next_double()?);
        position.set(Position::KEY_FUEL, parser.next_int()?);
        for i in 1..=2 {
            position.set(format!("{}{i}", Position::PREFIX_ADC), parser.next_double()?);
        }
        for i in 1..=4 {
            position.set(format!("{}{i}", Position::PREFIX_IN), parser.next_int()?);
        }
        for i in 1..=3 {
            position.set(format!("{}{i}", Position::PREFIX_OUT), parser.next_int()?);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("vtfms", |pipeline, class, _args| match class {
    "VtfmsFrameDecoder" => {
        pipeline.frame(VtfmsFrameDecoder);
    }
    "VtfmsProtocolDecoder" => {
        pipeline.decoder(VtfmsDecoder);
    }
    other => panic!("{other}"),
});
