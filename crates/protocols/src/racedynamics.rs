// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2019 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("racedynamics").tcp(|pipeline, _config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH_LARGE))
            .string_encoder()
            .string_decoder()
            .decoder(RaceDynamicsDecoder::default());
    })
}

const MSG_LOGIN: i32 = 12;
const MSG_LOCATION: i32 = 15;

static DATE_FORMAT: LazyLock<DateFormat> = LazyLock::new(|| DateFormat::new("ddMMyy,HHmmss").with_zone(TimeZone::UTC));

static PATTERN_LOGIN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("$GPRMC,")
        .number("d+,") // type
        .number("d{6},") // date
        .number("d{6},") // time
        .number("(d{15}),")
        .compile()
});

static PATTERN_LOCATION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .number("(dd)(dd)(dd),") // time (hhmmss)
        .expression("([AV]),") // validity
        .number("(dd)(dd.d+),") // latitude
        .expression("([NS]),")
        .number("(ddd)(dd.d+),") // longitude
        .expression("([EW]),")
        .number("(d+),") // speed
        .number("(dd)(dd)(dd),") // date (ddmmyy)
        .number("(-?d+),") // altitude
        .number("(d+),") // satellites
        .number("([01]),") // ignition
        .number("(d+),") // index
        .text("%,")
        .number("([^,]+),") // ibutton
        .number("d+,") // acceleration
        .number("d+,") // deceleration
        .number("[01],") // cruise control
        .number("[01],") // seat belt
        .number("[01],") // wrong ibutton
        .number("(d+),") // power
        .number("[01],") // power status
        .number("(d+),") // battery
        .number("([01]),") // panic
        .number("d+,")
        .number("d+,")
        .number("(d),") // overspeed
        .number("d+,") // speed limit
        .number("d+,") // tachometer
        .number("d+,d+,d+,") // aux
        .number("d+,") // geofence id
        .number("d+,") // road speed type
        .number("d+,") // ibutton count
        .number("(d),") // overdriver alert
        .any()
        .compile()
});

#[derive(Default)]
struct RaceDynamicsDecoder {
    imei: Option<String>,
}

impl RaceDynamicsDecoder {
    fn send_response(&self, ctx: &mut Context, kind: i32) {
        let time = DATE_FORMAT.format(Date::now());
        // Java prints a missing value as "null".
        let imei = self.imei.as_deref().unwrap_or("null");
        ctx.write(format!("$GPRMC,{kind},{time},{imei},\r\n"));
    }
}

impl ProtocolDecoder for RaceDynamicsDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;

        let kind = java::parse_int(java::substring(&sentence, 7, 9)?)?;

        if kind == MSG_LOGIN {
            let mut parser = Parser::new(&PATTERN_LOGIN, &sentence);
            if parser.matches() {
                let imei = parser.next_str()?;
                self.imei = Some(imei.to_owned());
                ctx.device_session(&[imei])?;
                self.send_response(ctx, kind);
            }
            return Ok(None);
        }

        if kind != MSG_LOCATION {
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };

        let mut positions = Vec::new();
        for data in java::split(java::substring(&sentence, 17, java::len(&sentence) - 3)?, ",#,#,") {
            let mut parser = Parser::new(&PATTERN_LOCATION, data);
            if parser.matches() {
                let mut position = ctx.new_position(&session);
                decode_location(&mut position, &mut parser)?;
                positions.push(position);
            }
        }

        self.send_response(ctx, kind);

        Ok(Some(positions))
    }
}

fn next_int(parser: &mut Parser) -> Result<i32> {
    parser.next_int()?.context("missing number")
}

fn decode_location(position: &mut Position, parser: &mut Parser) -> Result<()> {
    let time = DateBuilder::new().set_time(next_int(parser)?, next_int(parser)?, next_int(parser)?);

    position.set_valid(parser.next_str()? == "A");
    position.set_latitude(parser.next_coordinate()?)?;
    position.set_longitude(parser.next_coordinate()?)?;
    position.set_speed(parser.next_double()?.context("missing speed")?);

    let date = time.set_date_reverse(next_int(parser)?, next_int(parser)?, next_int(parser)?);
    position.set_time(date.get_date());

    position.set_altitude(next_int(parser)? as f64);
    position.set(Position::KEY_SATELLITES, parser.next_int()?);
    position.set(Position::KEY_IGNITION, next_int(parser)? == 1);
    position.set(Position::KEY_INDEX, parser.next_int()?);
    position.set(Position::KEY_DRIVER_UNIQUE_ID, parser.next());
    position.set(Position::KEY_POWER, next_int(parser)? as f64 / 100.0);
    position.set(Position::KEY_BATTERY, next_int(parser)? as f64 / 100.0);
    position.add_alarm((next_int(parser)? > 0).then_some(Position::ALARM_SOS));
    position.add_alarm((next_int(parser)? > 0).then_some(Position::ALARM_OVERSPEED));

    let over_driver = next_int(parser)?;
    if over_driver > 0 {
        position.set("overDriver", over_driver);
    }

    Ok(())
}

fleet_core::protocol_test!("racedynamics", |pipeline, class, _args| match class {
    "RaceDynamicsProtocolDecoder" => {
        pipeline.decoder(RaceDynamicsDecoder::default());
    }
    other => panic!("{other}"),
});
