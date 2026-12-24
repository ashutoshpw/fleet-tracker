// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

const NAME: &str = "genx";

pub fn protocol() -> Protocol {
    Protocol::new(NAME).tcp(|pipeline, config| {
        pipeline.frame(LineBasedFrameDecoder::new(MAX_FRAME_LENGTH)).string_decoder().decoder(GenxDecoder::new(config));
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("MM/dd/yyyy HH:mm:ss").with_zone(TimeZone::UTC));

struct GenxDecoder {
    /// Meaning of each column. An error in the configuration is reported for each message.
    report_columns: Result<Vec<i32>, String>,
}

fn parse_columns(format: &str) -> Result<Vec<i32>, String> {
    let columns: Result<Vec<i32>> = java::split(format, ",").into_iter().map(java::parse_int).collect();
    columns.map_err(|error| format!("invalid report columns {format:?}: {error}"))
}

impl GenxDecoder {
    fn new(config: &Config) -> Self {
        let format = config.get_string(&keys::PROTOCOL_REPORT_COLUMNS.with_prefix(NAME)).unwrap_or_default();
        Self { report_columns: parse_columns(&format) }
    }
}

impl ProtocolDecoder for GenxDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let sentence = message.into_text()?;
        let values = java::split(&sentence, ",");
        let columns = self.report_columns.as_ref().map_err(|error| anyhow!("{error}"))?;

        let mut position = Position::new(ctx.protocol());
        position.set_valid(true);

        for (&value, column) in values.iter().zip(columns) {
            match column {
                1 | 28 => {
                    if let Some(session) = ctx.device_session(&[value])? {
                        position.set_device_id(session.device_id);
                    }
                }
                2 => position.set_time(DATE_FORMAT.parse(value)?),
                3 => position.set_latitude(java::parse_double(value)?)?,
                4 => position.set_longitude(java::parse_double(value)?)?,
                11 => position.set(Position::KEY_IGNITION, value == "ON"),
                13 => position.set_speed(units::knots_from_kph(java::parse_int(value)? as f64)),
                17 => position.set_course(java::parse_int(value)? as f64),
                23 => position.set(Position::KEY_ODOMETER, java::parse_double(value)? * 1000.0),
                27 => position.set_altitude(units::meters_from_feet(java::parse_int(value)? as f64)),
                46 => position.set(Position::KEY_SATELLITES, java::parse_int(value)?),
                _ => {}
            }
        }

        Ok((position.device_id != 0).then(|| vec![position]))
    }

    fn configure(&mut self, setting: &str, value: &Value) -> Result<()> {
        match setting {
            "setReportColumns" => self.report_columns = parse_columns(&value.to_string()),
            _ => bail!("no setting {setting}"),
        }
        Ok(())
    }
}

fleet_core::protocol_test!("genx", |pipeline, class, _args| match class {
    "GenxProtocolDecoder" => {
        pipeline.decoder(GenxDecoder::new(&Config::new()));
    }
    other => panic!("{other}"),
});
