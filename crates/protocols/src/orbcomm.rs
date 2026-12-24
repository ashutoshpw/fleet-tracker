// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("orbcomm").client(|pipeline, config| {
        pipeline.http_client(MAX_HTTP_LENGTH).decoder(OrbcommDecoder).poller(OrbcommPoller::new(config));
    })
}

static DATE_FORMAT: LazyLock<DateFormat> =
    LazyLock::new(|| DateFormat::new("yyyy-MM-dd HH:mm:ss").with_zone(TimeZone::UTC));

/// Where the next poll starts, once the service has said so.
#[derive(Default)]
struct NextStart(Option<Date>);

struct OrbcommDecoder;

impl ProtocolDecoder for OrbcommDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let Message::HttpResponse(response) = message else { bail!("expected an HTTP response") };
        let json = json::parse(&response.body.to_utf8())?;

        if ctx.has_channel() {
            let next_start = json.string("NextStartUTC")?;
            if !next_start.is_empty() {
                ctx.state::<NextStart>().0 = Some(DATE_FORMAT.parse(next_start)?);
            }
        }

        let messages = json.child("Messages")?;
        if messages.is_null() {
            return Ok(None);
        }

        let mut positions = Vec::new();
        for message in messages.as_array().context("messages are not an array")? {
            if let Some(session) = ctx.device_session(&[message.string("MobileID")?])? {
                positions.push(decode_message(ctx, &session, message)?);
            }
        }
        Ok((!positions.is_empty()).then_some(positions))
    }
}

fn decode_message(ctx: &Context, session: &DeviceSession, message: &Json) -> Result<Position> {
    let mut position = ctx.new_position(session);

    position.set_device_time(DATE_FORMAT.parse(message.string("MessageUTC")?)?);

    let fields = message.child("Payload")?.child("Fields")?;
    for field in fields.as_array().context("fields are not an array")? {
        let value = field.string("Value")?;
        match field.string("Name")?.to_lowercase().as_str() {
            "eventtime" => position.set_device_time(Date::from_seconds(java::parse_long(value)?)),
            "latitude" => position.set_latitude(java::parse_int(value)? as f64 / 60000.0)?,
            "longitude" => position.set_longitude(java::parse_int(value)? as f64 / 60000.0)?,
            "speed" => position.set_speed(units::knots_from_kph(java::parse_int(value)? as f64)),
            "heading" => {
                let heading = java::parse_int(value)?;
                position.set_course(if heading <= 360 { heading as f64 } else { 0.0 });
            }
            _ => {}
        }
    }

    let time = position.device_time;
    if position.latitude != 0.0 && position.longitude != 0.0 {
        position.set_valid(true);
        position.set_fix_time(time);
    } else {
        ctx.last_location(&mut position, time);
    }

    Ok(position)
}

struct OrbcommPoller {
    interval: i64,
    access_id: Option<String>,
    password: Option<String>,
    host: Option<String>,
    start_time: Date,
}

impl OrbcommPoller {
    fn new(config: &Config) -> Self {
        Self {
            interval: config.get_i64(&keys::PROTOCOL_INTERVAL.with_prefix("orbcomm")),
            access_id: config.get_string(&keys::ORBCOMM_ACCESS_ID),
            password: config.get_string(&keys::ORBCOMM_PASSWORD),
            host: config.get_string(&keys::PROTOCOL_ADDRESS.with_prefix("orbcomm")),
            start_time: Date::now(),
        }
    }
}

/// Netty's `QueryStringEncoder`: every other byte of UTF-8 as `%XX`, a space included.
fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.*~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

impl Poller for OrbcommPoller {
    fn interval(&self) -> i64 {
        self.interval
    }

    fn send_request(&mut self, ctx: &mut Context) -> Result<()> {
        let start_time = DATE_FORMAT.format(ctx.state::<NextStart>().0.unwrap_or(self.start_time));

        let parameters = [
            ("access_id", self.access_id.as_deref()),
            ("password", self.password.as_deref()),
            ("start_utc", Some(start_time.as_str())),
        ];
        // A setting that is missing leaves only its name in the query
        let query = parameters.map(|(name, value)| match value {
            Some(value) => format!("{name}={}", encode_component(value)),
            None => name.to_owned(),
        });

        let uri = format!("/GLGW/2/RestMessages.svc/JSON/get_return_messages/?{}", query.join("&"));
        let mut request = HttpRequest::new("GET", &uri);
        request.headers.push(("host".to_owned(), self.host.clone().context("orbcomm.address is not set")?));
        request.headers.push(("content-length".to_owned(), "0".to_owned()));
        ctx.write(request);
        Ok(())
    }
}

fleet_core::protocol_test!("orbcomm", |pipeline, class, _args| match class {
    "OrbcommProtocolDecoder" => {
        pipeline.decoder(OrbcommDecoder);
    }
    other => panic!("{other}"),
});
