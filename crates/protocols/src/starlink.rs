// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use prost::Message as _;

use crate::h02::{java_trim, tower_from_lac_cid};

pub fn protocol() -> Protocol {
    Protocol::new("starlink").tcp(|pipeline, config| {
        pipeline
            .frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH))
            .string_encoder()
            .string_decoder()
            .decoder(StarLinkDecoder::new(config, "starlink"));
    })
}

const MSG_EVENT_REPORT: i32 = 6;

const DEFAULT_FORMAT: &str = "#EDT#,#EID#,#PDT#,#LAT#,#LONG#,#SPD#,#HEAD#,#ODO#,\
    #IN1#,#IN2#,#IN3#,#IN4#,#OUT1#,#OUT2#,#OUT3#,#OUT4#,#LAC#,#CID#,#VIN#,#VBAT#,#DEST#,#IGN#,#ENG#";

static PATTERN: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .expression(".") // protocol head
        .text("SLU") // message head
        .number("(x{6}|d{15}),") // id
        .number("(d+),") // type
        .number("(d+),") // index
        .expression("(.+)") // data
        .text("*")
        .number("xx") // checksum
        .compile()
});

/// `mEventReport_TDx` of Traccar's `starlink.proto`, with the fields that are used.
#[derive(Clone, PartialEq, prost::Message)]
struct SensorReport {
    #[prost(uint32, optional, tag = "1")]
    sensor_number: Option<u32>,
    /// Text that may hold bytes outside UTF-8.
    #[prost(bytes = "vec", optional, tag = "3")]
    sensor_id: Option<Vec<u8>>,
    #[prost(sint32, optional, tag = "4")]
    temperature: Option<i32>,
    #[prost(uint32, optional, tag = "9")]
    voltage: Option<u32>,
}

struct StarLinkDecoder {
    format: String,
    date_format: DateFormat,
}

fn date_format(pattern: &str) -> DateFormat {
    DateFormat::new(pattern).with_zone(TimeZone::UTC)
}

fn parse_coordinate(value: &str) -> Result<f64> {
    let minutes_index = value.chars().position(|c| c == '.').map_or(-1, |i| i as i32) - 2;
    let mut result = java::parse_double(java::substring(value, 1, minutes_index)?)?;
    result += java::parse_double(java::substring_from(value, minutes_index)?)? / 60.0;
    Ok(if value.starts_with('+') { result } else { -result })
}

fn decode_alarm(event: i32) -> Option<&'static str> {
    Some(match event {
        6 => Position::ALARM_OVERSPEED,
        7 => Position::ALARM_GEOFENCE_ENTER,
        8 => Position::ALARM_GEOFENCE_EXIT,
        9 => Position::ALARM_POWER_CUT,
        11 => Position::ALARM_LOW_BATTERY,
        26 => Position::ALARM_TOW,
        36 => Position::ALARM_SOS,
        42 => Position::ALARM_JAMMING,
        _ => return None,
    })
}

fn decode_sensor(position: &mut Position, value: &str) -> Result<()> {
    let report = SensorReport::decode(data::parse_base64(value)?.as_slice())?;
    let number = report.sensor_number.context("sensor report without a number")? as i32;
    let temperature = report.temperature.unwrap_or(0) as f64 / 10.0;
    let id = report.sensor_id.unwrap_or_default();
    position.set(format!("sensor{number}Id"), String::from_utf8_lossy(&id).into_owned());
    position.set(format!("sensor{number}Temp"), temperature);
    // Traccar stores the temperature as humidity.
    position.set(format!("sensor{number}Humidity"), temperature);
    position.set(format!("sensor{number}Voltage"), report.voltage.unwrap_or(0) as i32 as f64 / 1000.0);
    Ok(())
}

impl StarLinkDecoder {
    fn new(config: &Config, protocol: &str) -> Self {
        let pattern = config.get_string_or(&keys::PROTOCOL_DATE_FORMAT.with_prefix(protocol), "yyMMddHHmmss");
        Self {
            format: config.get_string_or(&keys::PROTOCOL_FORMAT.with_prefix(protocol), DEFAULT_FORMAT),
            date_format: date_format(&pattern),
        }
    }
}

impl ProtocolDecoder for StarLinkDecoder {
    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setFormat" => self.format = value.to_string(),
            "setDateFormat" => self.date_format = date_format(&value.to_string()),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }

    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        let mut parser = Parser::new(&PATTERN, java_trim(&text));
        if !parser.matches() {
            return Ok(None);
        }

        let Some(session) = ctx.device_session(&[parser.next_str()?])? else { return Ok(None) };

        let kind = parser.next_int_or(0)?;
        if kind != MSG_EVENT_REPORT {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);
        position.set_valid(true);

        position.set(Position::KEY_INDEX, parser.next_int_or(0)?);

        let values = java::split(parser.next_str()?, ",");
        let mut lac = None;
        let mut cid = None;
        let mut event = 0;

        let format_key = keys::PROTOCOL_FORMAT.with_prefix(ctx.protocol());
        let format = ctx.lookup_string(&format_key, session.device_id);
        let tags = java::split(format.as_deref().unwrap_or(&self.format), ",");

        let date_format_key = keys::PROTOCOL_DATE_FORMAT.with_prefix(ctx.protocol());
        let device_date_format = ctx.lookup_string(&date_format_key, session.device_id).map(|p| date_format(&p));
        let date_format = device_date_format.as_ref().unwrap_or(&self.date_format);

        for (&value, &tag) in values.iter().zip(&tags) {
            if value.is_empty() {
                continue;
            }
            match tag {
                "#ALT#" | "#ALTD#" => position.set_altitude(java::parse_double(value)?),
                "#DAL#" | "#DID#" => position.set(Position::KEY_DRIVER_UNIQUE_ID, value),
                "#EDT#" => position.set_device_time(date_format.parse(value)?),
                "#EDV1#" => position.set("external1", value),
                "#EDV2#" => position.set("external2", value),
                "#EID#" => {
                    event = java::parse_int(value)?;
                    position.add_alarm(decode_alarm(event));
                    position.set(Position::KEY_EVENT, event);
                    if event == 24 {
                        position.set(Position::KEY_IGNITION, true);
                    } else if event == 25 {
                        position.set(Position::KEY_IGNITION, false);
                    }
                }
                "#EDSC#" => position.set("reason", value),
                "#IARM#" => position.set(Position::KEY_ARMED, java::parse_int(value)? > 0),
                "#PDT#" => position.set_fix_time(date_format.parse(value)?),
                "#LAT#" => position.set_latitude(parse_coordinate(value)?)?,
                "#LONG#" => position.set_longitude(parse_coordinate(value)?)?,
                "#SPD#" => position.set_speed(java::parse_double(value)?),
                "#SPDK#" => position.set_speed(units::knots_from_kph(java::parse_double(value)?)),
                "#HEAD#" => position.set_course(java::parse_int(value)? as f64),
                "#ODO#" | "#ODOD#" => {
                    position.set(Position::KEY_ODOMETER, (java::parse_double(value)? * 1000.0) as i64);
                }
                "#BATC#" => position.set(Position::KEY_BATTERY_LEVEL, java::parse_int(value)?),
                "#BATH#" => position.set("batteryHealth", java::parse_int(value)?),
                "#TVI#" => position.set(Position::KEY_DEVICE_TEMP, java::parse_double(value)?),
                "#CFL#" => position.set(Position::KEY_FUEL, java::parse_int(value)?),
                "#CFL2#" => position.set("fuel2", java::parse_int(value)?),
                "#IN1#" | "#IN2#" | "#IN3#" | "#IN4#" => {
                    let number = java::char_at(tag, 3)?;
                    position.set(format!("{}{number}", Position::PREFIX_IN), java::parse_int(value)?);
                }
                "#OUT1#" | "#OUT2#" | "#OUT3#" | "#OUT4#" => {
                    let number = java::char_at(tag, 4)?;
                    position.set(format!("{}{number}", Position::PREFIX_OUT), java::parse_int(value)?);
                }
                "#OUTA#" | "#OUTB#" | "#OUTC#" | "#OUTD#" => {
                    let number = java::char_at(tag, 4)? as i32 - 'A' as i32 + 1;
                    position.set(format!("{}{number}", Position::PREFIX_OUT), java::parse_int(value)?);
                }
                "#PDOP#" => position.set(Position::KEY_PDOP, java::parse_double(value)?),
                "#LAC#" => lac = Some(java::parse_int(value)?),
                "#CID#" => cid = Some(java::parse_int(value)?),
                "#CSS#" => position.set(Position::KEY_RSSI, java::parse_int(value)?),
                "#VIN#" => position.set(Position::KEY_POWER, java::parse_double(value)?),
                "#VBAT#" => position.set(Position::KEY_BATTERY, java::parse_double(value)?),
                "#DEST#" => position.set("destination", value),
                "#IGN#" | "#IGNL#" | "#ENG#" => position.set(Position::KEY_IGNITION, java::parse_int(value)? > 0),
                "#DUR#" | "#TDUR#" => position.set(Position::KEY_HOURS, java::parse_int(value)?),
                "#SAT#" | "#SATN#" => position.set(Position::KEY_SATELLITES_VISIBLE, java::parse_int(value)?),
                "#SATU#" => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
                "#STRT#" => position.set("starter", java::parse_double(value)?),
                "#TS1#" => position.set("sensor1State", java::parse_int(value)?),
                "#TS2#" => position.set("sensor2State", java::parse_int(value)?),
                "#V3#" => position.set(format!("{}1", Position::PREFIX_ADC), java::parse_double(value)?),
                "#V4#" => position.set(format!("{}2", Position::PREFIX_ADC), java::parse_double(value)?),
                "#TD1#" | "#TD2#" => decode_sensor(&mut position, value)?,
                _ => {}
            }
        }

        if position.fix_time.is_none() {
            ctx.last_location(&mut position, None);
        }

        if let (Some(lac), Some(cid)) = (lac, cid) {
            position.set_network(Network::from(tower_from_lac_cid(ctx, lac, cid as i64)));
        }

        if event == 20 {
            let last = values.len() as i32 - 1;
            let mut rfid = java::at(&values, last)?;
            if !rfid.is_empty() && rfid.bytes().all(|b| b == b'0') {
                rfid = java::at(&values, last - 1)?;
            }
            position.set(Position::KEY_DRIVER_UNIQUE_ID, rfid);
        }

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("starlink", |pipeline, class, _args| match class {
    "StarLinkProtocolDecoder" => {
        pipeline.decoder(StarLinkDecoder::new(&Config::new(), "starlink"));
    }
    other => panic!("{other}"),
});
