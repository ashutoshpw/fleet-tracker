// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("gt06")
        .data_commands(&[Command::TYPE_ENGINE_STOP, Command::TYPE_ENGINE_RESUME, Command::TYPE_CUSTOM])
        .tcp(|pipeline, _config| {
            pipeline.frame(Gt06FrameDecoder).encoder(Gt06Encoder).decoder(Gt06Decoder::default());
        })
}

pub(crate) struct Gt06FrameDecoder;

impl FrameDecoder for Gt06FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 5 {
            return Ok(None);
        }

        let start = buf.reader_index();
        let mut length = 2 + 2; // head and tail

        if buf.get_byte(start)? == 0x78 {
            length += 1 + buf.get_unsigned_byte(start + 2)?;
        } else {
            length += 2 + buf.get_unsigned_short(start + 2)?;
        }

        if buf.readable_bytes() >= length && buf.get_unsigned_short(start + length - 2)? == 0x0d0a {
            return buf.read_slice(length).map(Some);
        }

        let mut end_index = start - 1;
        loop {
            end_index = buf.index_of(end_index + 1, buf.writer_index(), 0x0d);
            if end_index <= 0 {
                return Ok(None);
            }
            if buf.writer_index() > end_index + 1 && buf.get_byte(end_index + 1)? == 0x0a {
                let frame_length = end_index + 2 - start;
                if frame_length >= length - 3 {
                    return buf.read_slice(frame_length).map(Some);
                }
            }
        }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

const MSG_LOGIN: i32 = 0x01;
const MSG_GPS: i32 = 0x10;
const MSG_GPS_LBS_6: i32 = 0x11;
const MSG_GPS_LBS_1: i32 = 0x12;
const MSG_GPS_LBS_2: i32 = 0x22;
const MSG_GPS_LBS_DRIVER: i32 = 0x25; // XT40
const MSG_GPS_LBS_3: i32 = 0x37;
const MSG_GPS_LBS_4: i32 = 0x2D;
const MSG_STATUS: i32 = 0x13;
const MSG_STRING: i32 = 0x15;
const MSG_GPS_LBS_STATUS_1: i32 = 0x16;
const MSG_WIFI: i32 = 0x17;
const MSG_GPS_LBS_RFID: i32 = 0x17;
const MSG_LBS_ADDRESS_REQUEST: i32 = 0x17;
const MSG_GPS_LBS_STATUS_2: i32 = 0x26;
const MSG_GPS_LBS_STATUS_3: i32 = 0x27;
const MSG_LBS_MULTIPLE_1: i32 = 0x28;
const MSG_LBS_MULTIPLE_2: i32 = 0x2E;
const MSG_LBS_MULTIPLE_3: i32 = 0x24;
const MSG_LBS_WIFI: i32 = 0x2C;
const MSG_LBS_EXTEND: i32 = 0x18;
const MSG_LBS_STATUS: i32 = 0x19;
const MSG_GPS_PHONE: i32 = 0x1A;
const MSG_GPS_LBS_EXTEND: i32 = 0x1E; // JI09
const MSG_HEARTBEAT: i32 = 0x23; // GK310
const MSG_ADDRESS_REQUEST: i32 = 0x2A; // GK310
const MSG_ADDRESS_RESPONSE: i32 = 0x97; // GK310
const MSG_GPS_LBS_5: i32 = 0x31; // AZ735 & SL4X
const MSG_GPS_LBS_STATUS_4: i32 = 0x32; // AZ735 & SL4X
const MSG_WIFI_5: i32 = 0x33; // AZ735 & SL4X
const MSG_LBS_3: i32 = 0x34; // SL4X
const MSG_AZ735_GPS: i32 = 0x32; // AZ735 (extended)
const MSG_AZ735_ALARM: i32 = 0x33; // AZ735 (only extended)
const MSG_X1_GPS: i32 = 0x34;
const MSG_X1_PHOTO_INFO: i32 = 0x35;
const MSG_X1_PHOTO_DATA: i32 = 0x36;
const MSG_LOCATION_RFID: i32 = 0x36; // TRX16i
const MSG_STATUS_2: i32 = 0x36; // Jimi IoT 4G
const MSG_ALARM_MODULE: i32 = 0x39; // Jimi IoT 4G
const MSG_WIFI_ALARM: i32 = 0xA9; // Jimi IoT 4G
const MSG_BLUETOOTH_CLOCK: i32 = 0xB2; // Jimi IoT 4G
const MSG_DEVICE_STATUS: i32 = 0xF1; // Jimi IoT 4G
const MSG_WIFI_2: i32 = 0x69;
const MSG_GPS_MODULAR: i32 = 0x70;
const MSG_WIFI_4: i32 = 0xF3;
const MSG_COMMAND_0: i32 = 0x80;
const MSG_COMMAND_1: i32 = 0x81;
const MSG_COMMAND_2: i32 = 0x82;
const MSG_TIME_REQUEST: i32 = 0x8A; // GK310
const MSG_INFO: i32 = 0x94;
const MSG_SERIAL: i32 = 0x9B;
const MSG_STRING_INFO: i32 = 0x21;
const MSG_GPS_LBS_7: i32 = 0xA0; // GK310 & JM-VL03
const MSG_LBS_2: i32 = 0xA1; // GK310
const MSG_WIFI_3: i32 = 0xA2; // GK310
const MSG_GPS_LBS_STATUS_5: i32 = 0xA2; // LWxG
/// `MSG_FENCE_SINGLE` of GK310.
const MSG_STATUS_3: i32 = 0xA3; // GL21L
const MSG_FENCE_MULTI: i32 = 0xA4; // GK310 & JM-LL301
const MSG_LBS_ALARM: i32 = 0xA5; // GK310 & JM-LL301
const MSG_LBS_ADDRESS: i32 = 0xA7; // GK310
const MSG_OBD: i32 = 0x8C; // FM08ABC
const MSG_BMS: i32 = 0x40; // WD-209
const MSG_MULTIMEDIA: i32 = 0x41; // WD-209
const MSG_ALARM: i32 = 0x95; // JC100
const MSG_PERIPHERAL: i32 = 0xF2; // VL842
const MSG_GPS_LBS_8: i32 = 0x38;
const MSG_IBUTTON: i32 = 0x61;

const NT_MODELS: [&str; 7] = ["NT11", "NT20", "NT26", "NT40", "NT46", "VL100", "XT40"];
const VL_MODELS: [&str; 4] = ["VL103", "LL303", "VL512", "G18"];

/// Device family, guessed from the type and length of each message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Variant {
    Vxt01,
    WanwayS20,
    Sr411Mini,
    Gt06eCard,
    Benway,
    S5,
    Space10x,
    #[default]
    Standard,
    Obd6,
    Wetrust,
    Jc400,
    Sl4x,
    Seeworld,
    Rfid,
    Lw4g,
    Trx16i,
}

impl Variant {
    fn detect(buf: &ByteBuf) -> Result<Self> {
        let start = buf.reader_index();
        if buf.get_unsigned_short(start)? != 0x7878 {
            buf.get_unsigned_short(start + 2)?; // length
            buf.get_unsigned_byte(start + 2 + 2)?; // type
            return Ok(Self::Standard);
        }
        let length = buf.get_unsigned_byte(start + 2)?;
        Ok(match (buf.get_unsigned_byte(start + 2 + 1)?, length) {
            (MSG_GPS_LBS_1 | MSG_GPS_LBS_STATUS_1, 0x24) => Self::Vxt01,
            (MSG_LBS_MULTIPLE_3, 0x31) => Self::WanwayS20,
            (MSG_LBS_MULTIPLE_3, 0x2e) => Self::Sr411Mini,
            (MSG_GPS_LBS_1, 0x71..) => Self::Gt06eCard,
            (MSG_GPS_LBS_1, 0x21) => Self::Benway,
            (MSG_GPS_LBS_1, 0x2b) => Self::S5,
            (MSG_LBS_STATUS, 0x17..) => Self::Space10x,
            (MSG_STATUS, 0x13) => Self::Obd6,
            (MSG_GPS_LBS_1, 0x29) => Self::Wetrust,
            (MSG_ALARM, _) if buf.get_unsigned_short(start + 4)? == 0xffff => Self::Jc400,
            (MSG_LBS_3, 0x37) | (MSG_GPS_LBS_5, 0x2a) | (MSG_GPS_LBS_STATUS_4, 0x27 | 0x29) => Self::Sl4x,
            (MSG_GPS_LBS_2, 0x2f) | (MSG_GPS_LBS_STATUS_1, 0x26) | (MSG_STATUS_3, 0x0c | 0x18) => Self::Seeworld,
            (MSG_GPS_LBS_RFID, 0x28) => Self::Rfid,
            (MSG_GPS_LBS_STATUS_5, 0x40) => Self::Lw4g,
            (MSG_LOCATION_RFID, 0x35) | (MSG_GPS_LBS_STATUS_1, 0x2D) => Self::Trx16i,
            _ => Self::Standard,
        })
    }
}

/// Model families that Traccar tells apart by the configured device model.
#[derive(Default)]
struct Model {
    name: Option<String>,
    lw: bool,
    seeworld: bool,
    nt: bool,
    vl: bool,
}

impl Model {
    fn new(name: Option<String>) -> Self {
        let Some(name) = name.map(|name| name.to_uppercase()) else { return Self::default() };
        Self {
            lw: name.starts_with("LW"),
            seeworld: name == "SEEWORLD",
            nt: NT_MODELS.contains(&name.as_str()),
            vl: VL_MODELS.contains(&name.as_str()),
            name: Some(name),
        }
    }

    fn is(&self, name: &str) -> bool {
        self.name.as_deref() == Some(name)
    }
}

static PATTERN_FUEL: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("!AIOIL,")
        .number("d+,") // device address
        .number("d+.d+,") // output value
        .number("(d+.d+),") // temperature
        .expression("[^,]+,") // version
        .number("dd") // back wave
        .number("d") // software status code
        .number("d,") // hardware status code
        .number("(d+.d+),") // measured value
        .expression("[01],") // movement status
        .number("d+,") // excited wave times
        .number("xx") // checksum
        .compile()
});

static PATTERN_LOCATION: LazyLock<Pattern> = LazyLock::new(|| {
    PatternBuilder::new()
        .text("Current position!")
        .number("Lat:([NS])(d+.d+),") // latitude
        .number("Lon:([EW])(d+.d+),") // longitude
        .text("Course:")
        .number("(d+.d+),") // course
        .text("Speed:")
        .number("(d+.d+),") // speed
        .text("DateTime:")
        .number("(dddd)-(dd)-(dd) +") // date
        .number("(dd):(dd):(dd)") // time
        .compile()
});

fn send_response(ctx: &mut Context, extended: bool, kind: i32, index: i32, content: &[u8]) {
    let mut response = ByteBuf::new();
    let length = 5 + content.len() as i32;
    if extended {
        response.write_short(0x7979).write_short(length);
    } else {
        response.write_short(0x7878).write_byte(length);
    }
    response.write_byte(kind).write_bytes(content).write_short(index);
    write_tail(&mut response);
    ctx.write(response);
}

/// Checksum of everything after the header, and the line end.
fn write_tail(buf: &mut ByteBuf) {
    let checksum = checksum::crc16(checksum::CRC16_X25, buf.as_full_slice().get(2..).unwrap_or_default());
    buf.write_short(checksum).write_string("\r\n");
}

/// Year, month, day, hour, minute and second in UTC.
pub(crate) fn utc_fields(date: Date) -> Result<[i32; 6]> {
    let text = date.to_iso();
    let number = |from, to| java::parse_int(java::substring(&text, from, to)?);
    Ok([number(0, 4)?, number(5, 7)?, number(8, 10)?, number(11, 13)?, number(14, 16)?, number(17, 19)?])
}

pub(crate) fn read_mac(buf: &mut ByteBuf) -> Result<String> {
    let bytes = buf.read_bytes(6)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"))
}

/// Differences between the location blocks of message types.
#[derive(Clone, Copy)]
pub(crate) struct GpsFormat {
    has_length: bool,
    has_satellites: bool,
    has_speed: bool,
    long_speed: bool,
    swap_flags: bool,
}

impl Default for GpsFormat {
    fn default() -> Self {
        Self { has_length: false, has_satellites: true, has_speed: true, long_speed: false, swap_flags: false }
    }
}

/// Reads time and location. Returns `false` when the block announces that it holds no location.
pub(crate) fn decode_gps(
    position: &mut Position,
    buf: &mut ByteBuf,
    format: GpsFormat,
    zone: TimeZone,
) -> Result<bool> {
    position.set_time(decode_date(buf, zone)?);

    if format.has_length && buf.read_unsigned_byte()? == 0 {
        return Ok(false);
    }

    if format.has_satellites {
        position.set(Position::KEY_SATELLITES, bits::to(buf.read_unsigned_byte()?, 4));
    }

    let latitude = read_coordinate(buf)?;
    let longitude = read_coordinate(buf)?;

    let mut flags = 0;
    if format.swap_flags {
        flags = buf.read_unsigned_short()?;
    }
    if format.has_speed {
        let speed = if format.long_speed { buf.read_unsigned_short()? } else { buf.read_unsigned_byte()? };
        position.set_speed(units::knots_from_kph(speed as f64));
    }
    if !format.swap_flags {
        flags = buf.read_unsigned_short()?;
    }

    apply_flags(position, latitude, longitude, flags)?;

    if bits::check(flags, 14) {
        position.set(Position::KEY_IGNITION, bits::check(flags, 15));
    }

    Ok(true)
}

fn read_coordinate(buf: &mut ByteBuf) -> Result<f64> {
    Ok(buf.read_unsigned_int()? as f64 / 60.0 / 30000.0)
}

fn apply_flags(position: &mut Position, latitude: f64, longitude: f64, flags: i32) -> Result<()> {
    position.set_course(bits::to(flags, 10) as f64);
    position.set_valid(bits::check(flags, 12));
    position.set_latitude(if bits::check(flags, 10) { latitude } else { -latitude })?;
    position.set_longitude(if bits::check(flags, 11) { -longitude } else { longitude })
}

fn decode_date(buf: &mut ByteBuf, zone: TimeZone) -> Result<Date> {
    let builder = DateBuilder::with_zone(zone)
        .set_date(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?)
        .set_time(buf.read_unsigned_byte()?, buf.read_unsigned_byte()?, buf.read_unsigned_byte()?);
    Ok(builder.get_date())
}

fn prefixed(prefix: &str, index: impl std::fmt::Display) -> String {
    format!("{prefix}{index}")
}

/// Hundredths, as devices send voltages.
fn read_hundredths(buf: &mut ByteBuf) -> Result<f64> {
    Ok(buf.read_unsigned_short()? as f64 / 100.0)
}

fn read_hex(buf: &mut ByteBuf, length: i32) -> Result<String> {
    Ok(data::print_hex(&buf.read_bytes(length)?))
}

fn trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

/// Sets the driver from a card number, unless it is all zeros.
fn set_card_driver(position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
    let rfid = read_hex(buf, 8)?;
    if rfid.bytes().any(|b| b != b'0') {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, rfid);
    }
    Ok(())
}

/// One message after its header.
struct Packet {
    buf: ByteBuf,
    extended: bool,
    length: i32,
    kind: i32,
    session: SessionRef,
    zone: TimeZone,
    model: Model,
}

impl Packet {
    fn data_length(&self) -> i32 {
        self.length - 5
    }

    fn is_address_request(&self) -> bool {
        let expected = |mcc| if bits::check(mcc, 15) { 0x25 } else { 0x24 };
        self.length == self.buf.readable_bytes() - 1
            && self.buf.get_unsigned_short(self.buf.reader_index()).is_ok_and(|mcc| self.length == expected(mcc))
    }

    fn decode_date(&mut self) -> Result<Date> {
        decode_date(&mut self.buf, self.zone)
    }

    fn decode_gps(&mut self, position: &mut Position) -> Result<()> {
        decode_gps(position, &mut self.buf, GpsFormat::default(), self.zone)?;
        Ok(())
    }

    /// Confirms the message with its own type and index.
    fn acknowledge(&self, ctx: &mut Context, extended: bool) -> Result<()> {
        let index = self.buf.get_short(self.buf.writer_index() - 6)?;
        send_response(ctx, extended, self.kind, index, &[]);
        Ok(())
    }

    /// `MSG_GPS_LBS_2` and `MSG_GPS_LBS_DRIVER` have their own layout on some models.
    fn is_nt_location(&self) -> bool {
        self.model.nt && matches!(self.kind, MSG_GPS_LBS_2 | MSG_GPS_LBS_DRIVER)
    }
}

/// What to do after a message was read.
enum Outcome {
    /// It holds no position.
    Nothing,
    /// The position is complete, and any reply was already sent.
    Position,
    /// The position is complete, and the message still has to be confirmed.
    Acknowledge,
}

#[derive(Default)]
struct Gt06Decoder {
    variant: Variant,
    /// Announced size of the photo in the media buffer.
    photo_size: Option<i32>,
}

impl ProtocolDecoder for Gt06Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        self.variant = Variant::detect(&buf)?;

        let extended = buf.read_short()? != 0x7878;
        let length = if extended { buf.read_unsigned_short()? } else { buf.read_unsigned_byte()? };
        let kind = buf.read_unsigned_byte()?;

        if kind == MSG_LOGIN {
            decode_login(ctx, &mut buf, length - 5)?;
            return Ok(None);
        }

        let Some(session) = ctx.existing_session()? else { return Ok(None) };
        let zone = session.get(DeviceSession::KEY_TIMEZONE).unwrap_or_else(|| {
            let zone = ctx.time_zone(session.device_id);
            session.set(DeviceSession::KEY_TIMEZONE, zone);
            zone
        });
        let model = Model::new(ctx.session_model(&session));
        let mut position = ctx.new_position(&session);
        let mut packet = Packet { buf, extended, length, kind, session, zone, model };

        match self.decode_packet(ctx, &mut packet, &mut position)? {
            Outcome::Nothing => return Ok(None),
            Outcome::Position => {}
            Outcome::Acknowledge => packet.acknowledge(ctx, false)?,
        }
        Ok(Some(vec![position]))
    }
}

fn decode_login(ctx: &mut Context, buf: &mut ByteBuf, data_length: i32) -> Result<()> {
    let id = read_hex(buf, 8)?;
    buf.read_unsigned_short()?; // type

    let Some(session) = ctx.device_session(&[java::substring_from(&id, 1)?])? else { return Ok(()) };

    let mut zone = ctx.configured_time_zone(session.device_id);
    if zone.is_none() && data_length > 10 {
        let extension_bits = buf.read_unsigned_short()?;
        let hours = (extension_bits >> 4) / 100;
        let minutes = (extension_bits >> 4) % 100;
        let offset = (hours * 60 + minutes) * 60;
        zone = Some(TimeZone::from_seconds(if extension_bits & 0x8 != 0 { -offset } else { offset }));
    }
    match zone {
        Some(zone) => session.set(DeviceSession::KEY_TIMEZONE, zone),
        None => session.remove(DeviceSession::KEY_TIMEZONE),
    }

    let index = buf.get_short(buf.writer_index() - 6)?;
    send_response(ctx, false, MSG_LOGIN, index, &[]);
    Ok(())
}

impl Gt06Decoder {
    /// Types repeat between device families, so the order of the arms matters.
    fn decode_packet(&mut self, ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        let variant = self.variant;
        match packet.kind {
            MSG_HEARTBEAT => decode_heartbeat(ctx, packet, position),
            MSG_ADDRESS_REQUEST => Ok(answer_address_request(ctx)),
            MSG_LBS_ADDRESS_REQUEST if packet.is_address_request() => Ok(answer_address_request(ctx)),
            MSG_TIME_REQUEST => answer_time_request(ctx),
            MSG_X1_GPS if variant != Variant::Sl4x => decode_x1_gps(packet, position),
            MSG_X1_PHOTO_INFO => self.decode_photo_info(ctx, packet),
            MSG_WIFI if variant != Variant::Rfid => decode_wifi(ctx, packet, position),
            MSG_WIFI_2 | MSG_WIFI_4 => decode_wifi(ctx, packet, position),
            MSG_INFO if !packet.extended => {
                ctx.last_location(position, None);
                position.set(Position::KEY_POWER, packet.buf.read_short()? as f64 / 100.0);
                Ok(Outcome::Position)
            }
            MSG_LBS_MULTIPLE_3 if variant == Variant::Sr411Mini => {
                packet.decode_gps(position)?;
                self.decode_lbs(position, packet, false)?;
                position.set(Position::KEY_IGNITION, packet.buf.read_unsigned_byte()? > 0);
                position.set(Position::KEY_POWER, read_hundredths(&mut packet.buf)?);
                position.set(Position::KEY_BATTERY, read_hundredths(&mut packet.buf)?);
                Ok(Outcome::Position)
            }
            MSG_LBS_MULTIPLE_1 | MSG_LBS_MULTIPLE_2 | MSG_LBS_MULTIPLE_3 | MSG_LBS_EXTEND | MSG_LBS_WIFI
            | MSG_LBS_2 | MSG_LBS_3 | MSG_WIFI_ALARM => self.decode_cells(ctx, packet, position),
            MSG_WIFI_3 if variant != Variant::Lw4g => self.decode_cells(ctx, packet, position),
            MSG_WIFI_5 if !packet.extended => self.decode_cells(ctx, packet, position),
            MSG_BLUETOOTH_CLOCK => decode_bluetooth_clock(ctx, packet, position),
            MSG_STRING => decode_string(ctx, packet, position),
            MSG_BMS => decode_battery_system(ctx, packet, position),
            MSG_STATUS if packet.buf.readable_bytes() == 22 => decode_long_status(ctx, packet, position),
            MSG_IBUTTON => {
                packet.buf.skip_bytes(8)?; // imei
                packet.decode_gps(position)?;
                self.decode_lbs(position, packet, false)?;
                let driver = packet.buf.read_unsigned_int()? << 16 | packet.buf.read_unsigned_short()? as i64;
                position.set(Position::KEY_DRIVER_UNIQUE_ID, driver.to_string());
                Ok(Outcome::Acknowledge)
            }
            MSG_LOCATION_RFID if variant == Variant::Trx16i => self.decode_location_rfid(packet, position),
            kind if self.is_supported(kind, &packet.model)
                && !(packet.extended && matches!(kind, MSG_GPS_LBS_STATUS_4 | MSG_STATUS_2)) =>
            {
                self.decode_common(ctx, packet, position)
            }
            MSG_ALARM => self.decode_alarm_event(ctx, packet, position),
            MSG_STRING_INFO => decode_string_info(ctx, packet, position),
            MSG_INFO => decode_info(ctx, packet, position),
            MSG_X1_PHOTO_DATA => self.decode_photo_data(ctx, packet),
            MSG_AZ735_GPS | MSG_AZ735_ALARM => self.decode_az735(ctx, packet, position),
            MSG_OBD => decode_obd(ctx, packet, position),
            MSG_GPS_MODULAR => decode_modular(ctx, packet, position),
            MSG_MULTIMEDIA => self.decode_multimedia(ctx, packet, position),
            MSG_SERIAL => decode_serial(ctx, packet, position),
            MSG_PERIPHERAL | MSG_DEVICE_STATUS => decode_device_status(ctx, packet, position),
            MSG_GPS_LBS_8 => {
                packet.decode_gps(position)?;
                packet.buf.read_unsigned_byte()?; // data upload mode
                packet.buf.read_unsigned_byte()?; // re-upload
                self.decode_lbs(position, packet, false)?;
                Ok(Outcome::Position)
            }
            kind => {
                if packet.data_length() > 0 {
                    packet.buf.skip_bytes(packet.data_length())?;
                }
                if !packet.extended && !matches!(kind, MSG_COMMAND_0 | MSG_COMMAND_1 | MSG_COMMAND_2) {
                    packet.acknowledge(ctx, false)?;
                }
                Ok(Outcome::Nothing)
            }
        }
    }

    fn is_supported(&self, kind: i32, model: &Model) -> bool {
        self.has_gps(kind) || self.has_lbs(kind) || self.has_status(kind, model)
    }

    fn has_gps(&self, kind: i32) -> bool {
        match kind {
            MSG_GPS | MSG_GPS_LBS_1 | MSG_GPS_LBS_2 | MSG_GPS_LBS_DRIVER | MSG_GPS_LBS_3 | MSG_GPS_LBS_4
            | MSG_GPS_LBS_5 | MSG_GPS_LBS_6 | MSG_GPS_LBS_STATUS_1 | MSG_GPS_LBS_STATUS_2 | MSG_GPS_LBS_STATUS_3
            | MSG_GPS_LBS_STATUS_4 | MSG_GPS_LBS_STATUS_5 | MSG_GPS_PHONE | MSG_GPS_LBS_EXTEND | MSG_GPS_LBS_7
            | MSG_GPS_LBS_RFID | MSG_FENCE_MULTI | MSG_ALARM_MODULE => true,
            MSG_STATUS_3 => self.variant != Variant::Seeworld,
            _ => false,
        }
    }

    fn has_lbs(&self, kind: i32) -> bool {
        match kind {
            MSG_LBS_STATUS | MSG_GPS_LBS_1 | MSG_GPS_LBS_2 | MSG_GPS_LBS_DRIVER | MSG_GPS_LBS_3 | MSG_GPS_LBS_4
            | MSG_GPS_LBS_5 | MSG_GPS_LBS_6 | MSG_GPS_LBS_STATUS_1 | MSG_GPS_LBS_STATUS_2 | MSG_GPS_LBS_STATUS_3
            | MSG_GPS_LBS_STATUS_4 | MSG_GPS_LBS_STATUS_5 | MSG_GPS_LBS_7 | MSG_GPS_LBS_RFID | MSG_FENCE_MULTI
            | MSG_ALARM_MODULE | MSG_LBS_ALARM | MSG_LBS_ADDRESS => true,
            MSG_STATUS_3 => self.variant != Variant::Seeworld,
            _ => false,
        }
    }

    fn has_status(&self, kind: i32, model: &Model) -> bool {
        match kind {
            MSG_STATUS | MSG_STATUS_2 | MSG_LBS_STATUS | MSG_GPS_LBS_STATUS_1 | MSG_GPS_LBS_STATUS_2
            | MSG_GPS_LBS_STATUS_3 | MSG_GPS_LBS_STATUS_4 | MSG_GPS_LBS_STATUS_5 | MSG_FENCE_MULTI
            | MSG_ALARM_MODULE | MSG_LBS_ALARM => true,
            MSG_GPS_LBS_2 | MSG_GPS_LBS_DRIVER => model.nt,
            MSG_STATUS_3 => self.variant == Variant::Seeworld,
            _ => false,
        }
    }

    fn decode_lbs(&self, position: &mut Position, packet: &mut Packet, has_length: bool) -> Result<bool> {
        let (kind, variant, buf) = (packet.kind, self.variant, &mut packet.buf);

        let mut length = 0;
        if has_length {
            length = buf.read_unsigned_byte()?;
            if length == 0 {
                let start = buf.reader_index();
                let mut zeroed_data = true;
                for i in start + 9..(start + 45).min(buf.writer_index()) {
                    if buf.get_byte(i)? != 0 {
                        zeroed_data = false;
                        break;
                    }
                }
                if zeroed_data {
                    buf.skip_bytes(buf.readable_bytes().min(45))?;
                }
                return Ok(false);
            }
        }

        let module = matches!(kind, MSG_GPS_LBS_8 | MSG_ALARM_MODULE);
        let long_lbs = kind == MSG_GPS_LBS_6 && buf.readable_bytes() != 14;
        let cell_type = if module { buf.read_unsigned_byte()? } else { 0 };
        let wide = cell_type >= 3 || matches!(kind, MSG_LBS_ALARM | MSG_GPS_LBS_7 | MSG_GPS_LBS_STATUS_5);

        let mcc = buf.read_unsigned_short()?;
        let mnc = if bits::check(mcc, 15) || long_lbs || variant == Variant::Sl4x {
            buf.read_unsigned_short()?
        } else {
            buf.read_unsigned_byte()?
        };
        let lac = if wide { buf.read_int()? } else { buf.read_unsigned_short()? };
        let cid = if wide || variant == Variant::Sl4x {
            buf.read_long()?
        } else if long_lbs
            || matches!(kind, MSG_IBUTTON | MSG_GPS_LBS_DRIVER)
            || variant == Variant::Seeworld
            || (variant == Variant::Trx16i && kind == MSG_LOCATION_RFID)
        {
            buf.read_unsigned_int()?
        } else {
            buf.read_unsigned_medium()? as i64
        };
        if cell_type >= 3 {
            buf.read_unsigned_short()?; // rssi
        } else if module {
            buf.read_unsigned_byte()?; // rssi
        }

        position.set_network(Network::from(CellTower::new(bits::to(mcc, 15), mnc, lac, cid)));

        if length > 9 {
            buf.skip_bytes(length - 9)?;
        }

        Ok(true)
    }

    fn decode_status(&self, position: &mut Position, buf: &mut ByteBuf) -> Result<()> {
        let status = buf.read_unsigned_byte()?;

        position.set(Position::KEY_STATUS, status);
        position.set(Position::KEY_IGNITION, bits::check(status, 1));
        position.set(Position::KEY_CHARGE, bits::check(status, 2));
        position.set(Position::KEY_BLOCKED, bits::check(status, 7));

        position.add_alarm(match bits::between(status, 3, 6) {
            1 => Some(Position::ALARM_VIBRATION),
            2 => Some(Position::ALARM_POWER_CUT),
            3 => Some(Position::ALARM_LOW_BATTERY),
            4 => Some(Position::ALARM_SOS),
            6 => Some(Position::ALARM_GEOFENCE),
            7 if self.variant == Variant::Vxt01 => Some(Position::ALARM_OVERSPEED),
            7 => Some(Position::ALARM_REMOVING),
            _ => None,
        });
        Ok(())
    }

    fn decode_alarm(&self, value: i32, model: &Model) -> Option<&'static str> {
        let trx = self.variant == Variant::Trx16i;
        Some(match value {
            0x01 => Position::ALARM_SOS,
            0x02 => Position::ALARM_POWER_CUT,
            0x03 => Position::ALARM_VIBRATION,
            0x04 => Position::ALARM_GEOFENCE_ENTER,
            0x05 => Position::ALARM_GEOFENCE_EXIT,
            0x06 => Position::ALARM_OVERSPEED,
            0x09 if trx => Position::ALARM_GEOFENCE,
            0x09 if model.vl => Position::ALARM_TOW,
            0x09 => Position::ALARM_VIBRATION,
            0x0E if trx => Position::ALARM_LOW_POWER,
            0x0E | 0x0F => Position::ALARM_LOW_BATTERY,
            0x11 => Position::ALARM_POWER_OFF,
            0x0C | 0x13 | 0x25 | 0x32 => Position::ALARM_TAMPERING,
            0x14 => Position::ALARM_DOOR,
            0x18 if model.lw => Position::ALARM_ACCIDENT,
            0x18 => Position::ALARM_REMOVING,
            0x19 if model.lw => Position::ALARM_ACCELERATION,
            0x19 => Position::ALARM_LOW_BATTERY,
            0x1A | 0x27 | 0xF1 => Position::ALARM_BRAKING,
            0x1B | 0x2A | 0x2B | 0x2E => Position::ALARM_CORNERING,
            0x23 => Position::ALARM_FALL_DOWN,
            0x26 | 0xF0 => Position::ALARM_ACCELERATION,
            0x28 if model.seeworld => Position::ALARM_CORNERING,
            0x28 if model.vl => Position::ALARM_POWER_OFF,
            0x28 => Position::ALARM_BRAKING,
            0x29 if model.seeworld => Position::ALARM_ACCIDENT,
            0x29 => Position::ALARM_ACCELERATION,
            0x2C | 0xF2 => Position::ALARM_ACCIDENT,
            0x30 if model.vl => Position::ALARM_BRAKING,
            0x30 => Position::ALARM_JAMMING,
            0x33 => Position::ALARM_LOCK,
            0x34 => Position::ALARM_UNLOCK,
            0x53 => Position::ALARM_FUEL_LEAK,
            0x5B | 0x5C => Position::ALARM_TEMPERATURE,
            0xC9 => Position::ALARM_IDLE,
            0x0107 | 0x010B => Position::ALARM_JAMMING,
            _ => return None,
        })
    }

    /// Several cell towers, sometimes with Wi-Fi access points.
    fn decode_cells(&self, ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        let (kind, variant) = (packet.kind, self.variant);

        let date = packet.decode_date()?;
        ctx.last_location(position, date);

        let buf = &mut packet.buf;
        if matches!(variant, Variant::WanwayS20 | Variant::Sl4x) {
            buf.read_unsigned_byte()?; // ta
        }

        let mcc = buf.read_unsigned_short()?;
        let mnc = if bits::check(mcc, 15) || variant == Variant::Sl4x {
            buf.read_unsigned_short()?
        } else {
            buf.read_unsigned_byte()?
        };
        let mut network = Network::new();

        let cell_4g = kind == MSG_WIFI_ALARM && buf.read_unsigned_byte()? > 0;
        let shared_lac = kind == MSG_LBS_EXTEND && packet.length == 0x25;
        let short_cell_id = kind == MSG_LBS_MULTIPLE_1 && buf.readable_bytes() == 36;
        let mut lac = if shared_lac { buf.read_unsigned_short()? } else { 0 };

        let counted =
            variant == Variant::WanwayS20 || kind == MSG_WIFI_ALARM || (variant == Variant::Sl4x && kind == MSG_LBS_3);
        let cell_count = if counted {
            buf.read_unsigned_byte()?
        } else if kind == MSG_WIFI_5 || short_cell_id {
            6
        } else {
            7
        };
        for _ in 0..cell_count {
            let cid;
            if shared_lac {
                cid = buf.read_unsigned_short()?;
            } else if matches!(kind, MSG_LBS_2 | MSG_WIFI_3) || cell_4g {
                lac = buf.read_int()?;
                cid = buf.read_long()? as i32;
            } else if matches!(kind, MSG_WIFI_5 | MSG_LBS_3) {
                lac = buf.read_unsigned_short()?;
                cid = buf.read_unsigned_int()? as i32;
            } else {
                lac = buf.read_unsigned_short()?;
                cid = if short_cell_id { buf.read_unsigned_short()? } else { buf.read_unsigned_medium()? };
            }
            let rssi = -buf.read_unsigned_byte()?;
            if cid > 0 {
                network.add_cell_tower(CellTower::with_signal(bits::to(mcc, 15), mnc, lac, cid as i64, rssi));
            }
        }

        if !shared_lac && !short_cell_id && !matches!(variant, Variant::WanwayS20 | Variant::Sl4x) {
            buf.read_unsigned_byte()?; // ta
        }

        let cells_only =
            matches!(kind, MSG_LBS_MULTIPLE_1 | MSG_LBS_MULTIPLE_2 | MSG_LBS_MULTIPLE_3 | MSG_LBS_2 | MSG_LBS_3);
        if !shared_lac && !cells_only {
            let wifi_count = buf.read_unsigned_byte()?;
            for _ in 0..wifi_count {
                let mac = read_mac(buf)?;
                network.add_wifi_access_point(WifiAccessPoint::new(mac, buf.read_unsigned_byte()?));
            }
        }

        position.set_network(network);

        if kind == MSG_WIFI_ALARM {
            let alarm = buf.read_unsigned_byte()?;
            let language = buf.read_unsigned_byte()?;
            position.add_alarm(self.decode_alarm((language >> 4) << 8 | alarm, &packet.model));
        }
        Ok(Outcome::Acknowledge)
    }

    fn decode_location_rfid(&self, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        packet.decode_gps(position)?;
        self.decode_lbs(position, packet, false)?;

        let buf = &mut packet.buf;
        position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);
        position.set("uploadMode", buf.read_unsigned_byte()?);
        position.set(Position::KEY_ARCHIVE, buf.read_unsigned_byte()? > 0);

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?); // unit unconfirmed
        position.set(Position::KEY_POWER, read_hundredths(buf)?);
        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? as f64 / 10.0);
        position.set(Position::KEY_HOURS, buf.read_unsigned_medium()? as i64 * 60 * 1000);

        set_card_driver(position, buf)?;
        Ok(Outcome::Acknowledge)
    }

    /// The usual message: location, cell tower and status, each present or not by message type.
    fn decode_common(&self, ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        let (kind, variant) = (packet.kind, self.variant);
        let nt_location = packet.is_nt_location();
        let has_status = self.has_status(kind, &packet.model);

        if kind == MSG_LBS_STATUS && variant == Variant::Space10x {
            return Ok(Outcome::Nothing); // multi-lbs message
        }

        position.set(Position::KEY_TYPE, kind);

        if kind == MSG_GPS_LBS_1 && packet.model.is("QH302R") {
            packet.buf.skip_bytes(8)?; // imei
        }
        if nt_location {
            packet.buf.read_unsigned_byte()?; // location source type
            packet.buf.skip_bytes(8)?; // imei
            position.set_device_time(packet.decode_date()?);
        }

        if kind == MSG_GPS_LBS_6 && packet.length == 0x13 {
            let date = packet.decode_date()?;
            ctx.last_location(position, date);
        } else if self.has_gps(kind) {
            packet.decode_gps(position)?;
        } else {
            ctx.last_location(position, None);
        }

        if self.has_lbs(kind) && packet.buf.readable_bytes() > 6 {
            let has_length = has_status
                && !matches!(kind, MSG_LBS_STATUS | MSG_LBS_ALARM | MSG_ALARM_MODULE | MSG_GPS_LBS_STATUS_5)
                && (kind != MSG_GPS_LBS_STATUS_1 || variant != Variant::Vxt01);
            self.decode_lbs(position, packet, has_length)?;
        }

        if has_status {
            self.decode_status_block(packet, position)?;
        }

        let buf = &mut packet.buf;

        if matches!(
            kind,
            MSG_STATUS_2 | MSG_GPS_LBS_STATUS_5 | MSG_GPS_LBS_STATUS_3 | MSG_FENCE_MULTI | MSG_ALARM_MODULE
        ) || nt_location
        {
            buf.read_unsigned_byte()?; // language
        }

        if kind == MSG_GPS_LBS_STATUS_1 && variant == Variant::Trx16i {
            buf.read_unsigned_byte()?; // language
            set_card_driver(position, buf)?;
        }

        if matches!(kind, MSG_STATUS_2 | MSG_ALARM_MODULE) {
            while buf.readable_bytes() > 6 {
                let module_type = buf.read_unsigned_short()?;
                let module_length = buf.read_unsigned_byte()?;
                match module_type {
                    0x0018 => position.set(Position::KEY_BATTERY, read_hundredths(buf)?),
                    0x0032 => position.set("startupStatus", buf.read_unsigned_byte()?),
                    0x006A => position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?),
                    _ => buf.skip_bytes(module_length)?,
                }
            }
        }

        if kind == MSG_GPS_LBS_STATUS_5 {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
            position.set(Position::KEY_HOURS, buf.read_unsigned_int()? * 1000);
            buf.skip_bytes(8)?; // terminal id
            position.set(Position::KEY_INPUT, buf.read_unsigned_short()?);
        }

        if kind == MSG_GPS_LBS_1 {
            self.decode_location_extension(packet, position)?;
        }
        let buf = &mut packet.buf;

        if kind == MSG_GPS_LBS_2 && variant == Variant::Seeworld {
            position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);
            buf.read_unsigned_byte()?; // reporting mode
            buf.read_unsigned_byte()?; // supplementary transmission
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
            buf.read_unsigned_int()?; // travel time
            let mut temperature = buf.read_unsigned_short()?;
            if bits::check(temperature, 15) {
                temperature = -bits::to(temperature, 15);
            }
            position.set(prefixed(Position::PREFIX_TEMP, 1), temperature as f64 / 100.0);
            position.set(Position::KEY_HUMIDITY, read_hundredths(buf)?);
        }

        if kind == MSG_GPS_LBS_STATUS_4 && variant == Variant::Sl4x {
            position.set_altitude(buf.read_short()? as f64);
        }

        if matches!(kind, MSG_GPS_LBS_2 | MSG_GPS_LBS_3 | MSG_GPS_LBS_4 | MSG_GPS_LBS_5)
            && buf.readable_bytes() >= 3 + 6
            && !packet.model.nt
        {
            position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);
            position.set(Position::KEY_EVENT, buf.read_unsigned_byte()?); // reason
            position.set(Position::KEY_ARCHIVE, buf.read_unsigned_byte()? > 0);
            if variant == Variant::Sl4x {
                if buf.readable_bytes() > 2 + 6 {
                    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
                }
                position.set_altitude(buf.read_short()? as f64);
            }
        }

        if kind == MSG_GPS_LBS_3 {
            let module = buf.read_unsigned_short()?;
            let length = buf.read_unsigned_byte()?;
            match module {
                0x0027 => position.set(Position::KEY_POWER, read_hundredths(buf)?),
                0x002E => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?),
                0x003B => position.set_accuracy(read_hundredths(buf)?),
                _ => buf.skip_bytes(length)?,
            }
        }

        if kind == MSG_GPS_LBS_RFID {
            position.set(Position::KEY_DRIVER_UNIQUE_ID, read_hex(buf, 8)?);
            buf.read_unsigned_byte()?; // validity
        }

        if nt_location {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_medium()?);
            position.set(Position::KEY_HOURS, buf.read_unsigned_medium()? as i64 * 60 * 1000);
        }

        if nt_location && kind == MSG_GPS_LBS_DRIVER {
            let driver_length = buf.read_unsigned_byte()?;
            if driver_length > 0 {
                buf.read_unsigned_byte()?; // driver identifier type
                position.set(Position::KEY_DRIVER_UNIQUE_ID, read_hex(buf, driver_length - 1)?);
            }
        }

        if buf.readable_bytes() == 3 + 6 || buf.readable_bytes() == 3 + 4 + 6 {
            position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);
            buf.read_unsigned_byte()?; // upload mode
            position.set(Position::KEY_ARCHIVE, (buf.read_unsigned_byte()? > 0).then_some(true));
        }

        if buf.readable_bytes() == 4 + 6 {
            position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
        }

        if matches!(kind, MSG_GPS_LBS_STATUS_3 | MSG_FENCE_MULTI) {
            position.set(Position::KEY_GEOFENCE, buf.read_unsigned_byte()?);
        }
        Ok(Outcome::Acknowledge)
    }

    fn decode_status_block(&self, packet: &mut Packet, position: &mut Position) -> Result<()> {
        let (kind, variant) = (packet.kind, self.variant);
        let nt_location = packet.is_nt_location();
        let (buf, model) = (&mut packet.buf, &packet.model);

        if kind == MSG_GPS_LBS_STATUS_5 {
            buf.read_unsigned_byte()?; // network indicator
        }
        self.decode_status(position, buf)?;

        if variant == Variant::Obd6 {
            let signal = buf.read_unsigned_short()?;
            let satellites = bits::between(signal, 10, 15) + bits::between(signal, 5, 10);
            position.set(Position::KEY_SATELLITES, satellites);
            position.set(Position::KEY_RSSI, bits::to(signal, 5));
            position.add_alarm(self.decode_alarm(buf.read_unsigned_byte()?, model));
            buf.read_unsigned_byte()?; // language
            position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            let mode = buf.read_unsigned_byte()?;
            position.set(Position::KEY_POWER, read_hundredths(buf)?);
            buf.read_unsigned_byte()?; // reserved
            buf.read_unsigned_short()?; // working time
            if mode == 4 {
                position.set(prefixed(Position::PREFIX_TEMP, 1), buf.read_short()? as f64 / 10.0);
            }
            return Ok(());
        }

        if variant == Variant::Seeworld && packet.length == 0x18 {
            buf.read_unsigned_short()?; // extension bit status
            buf.read_unsigned_byte()?; // voltage level
            position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
            position.set(Position::KEY_POWER, buf.read_unsigned_byte()? as f64);
            buf.read_unsigned_byte()?; // language
            buf.read_unsigned_byte()?; // sound switch
            buf.read_unsigned_byte()?; // light switch
            position.set(Position::KEY_STEPS, buf.read_unsigned_int()?);
            position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);
            position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? == 1);
            position.set(Position::KEY_MOTION, buf.read_unsigned_byte()? == 1);
            return Ok(());
        }

        if kind == MSG_GPS_LBS_STATUS_5 || nt_location {
            position.set(Position::KEY_POWER, read_hundredths(buf)?);
        }
        if kind == MSG_STATUS && model.is("R11") {
            position.set(Position::KEY_POWER, read_hundredths(buf)?);
        } else {
            let battery = buf.read_unsigned_byte()?;
            if nt_location {
                position.set(Position::KEY_BATTERY, battery as f64 / 10.0);
            } else if battery <= 6 {
                position.set(Position::KEY_BATTERY_LEVEL, battery * 100 / 6);
            } else if battery <= 100 {
                position.set(Position::KEY_BATTERY_LEVEL, battery);
            }
        }
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
        if kind == MSG_STATUS && model.lw {
            position.set(Position::KEY_POWER, bits::to(buf.read_unsigned_short()?, 12) as f64 / 10.0);
            return Ok(());
        }

        let mut extension = buf.read_unsigned_byte()?;
        if matches!(kind, MSG_GPS_LBS_STATUS_3 | MSG_FENCE_MULTI | MSG_ALARM_MODULE) {
            extension += (buf.get_unsigned_byte(buf.reader_index())? >> 4) << 8;
        }
        if kind == MSG_STATUS && model.seeworld {
            position.set(Position::KEY_POWER, extension as f64);
        } else if variant != Variant::Vxt01 {
            position.add_alarm(self.decode_alarm(extension, model));
            if variant == Variant::Trx16i {
                position.set(Position::KEY_EVENT, extension);
            }
        }
        Ok(())
    }

    /// What device families add to `MSG_GPS_LBS_1`.
    fn decode_location_extension(&self, packet: &mut Packet, position: &mut Position) -> Result<()> {
        let (buf, model) = (&mut packet.buf, &packet.model);
        match self.variant {
            Variant::Gt06eCard => {
                position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
                let length = buf.read_unsigned_byte()?;
                let card = buf.read_string(length)?;
                buf.read_unsigned_byte()?; // alarm
                buf.read_unsigned_byte()?; // swiped
                position.set(Position::KEY_CARD, trim(&card));
            }
            Variant::Benway => {
                let mask = buf.read_unsigned_short()?;
                position.set(Position::KEY_IGNITION, bits::check(mask, 8 + 7));
                position.set(prefixed(Position::PREFIX_IN, 2), bits::check(mask, 8 + 6));
                if bits::check(mask, 8 + 4) {
                    let value = bits::to(mask, 8 + 1);
                    let value = if bits::check(mask, 8 + 1) { -value } else { value };
                    position.set(prefixed(Position::PREFIX_TEMP, 1), value);
                } else {
                    let value = bits::to(mask, 8 + 2);
                    if bits::check(mask, 8 + 5) {
                        position.set(prefixed(Position::PREFIX_ADC, 1), value);
                    } else {
                        position.set(prefixed(Position::PREFIX_ADC, 1), value as f64 / 10.0);
                    }
                }
            }
            Variant::Vxt01 => {
                self.decode_status(position, buf)?;
                position.set(Position::KEY_POWER, read_hundredths(buf)?);
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                buf.read_unsigned_byte()?; // alarm extension
            }
            Variant::S5 => {
                self.decode_status(position, buf)?;
                position.set(Position::KEY_POWER, read_hundredths(buf)?);
                position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
                position.add_alarm(self.decode_alarm(buf.read_unsigned_byte()?, model));
                position.set("oil", buf.read_unsigned_short()?);
                let mut temperature = buf.read_unsigned_byte()?;
                if bits::check(temperature, 7) {
                    temperature = -bits::to(temperature, 7);
                }
                position.set(prefixed(Position::PREFIX_TEMP, 1), temperature);
                position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()? * 10);
            }
            Variant::Wetrust => {
                position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);
                let length = buf.read_unsigned_byte()?;
                position.set(Position::KEY_CARD, buf.read_string(length)?);
                position.add_alarm((buf.read_unsigned_byte()? > 0).then_some(Position::ALARM_GENERAL));
                position.set("cardStatus", buf.read_unsigned_byte()?);
                position.set(Position::KEY_DRIVING_TIME, buf.read_unsigned_short()?);
            }
            _ => {}
        }
        Ok(())
    }

    fn decode_alarm_event(&self, ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        let jc400 = self.variant == Variant::Jc400;
        let extended_alarm = packet.data_length() > 7;
        if extended_alarm {
            if jc400 {
                packet.buf.read_unsigned_short()?; // marker
                packet.buf.read_unsigned_byte()?; // version
            }
            let format = GpsFormat {
                has_length: false,
                has_satellites: jc400,
                has_speed: jc400,
                long_speed: jc400,
                swap_flags: jc400,
            };
            decode_gps(position, &mut packet.buf, format, packet.zone)?;
        } else {
            let date = packet.decode_date()?;
            ctx.last_location(position, date);
        }

        let buf = &mut packet.buf;
        if jc400 {
            position.set(Position::KEY_POWER, buf.read_unsigned_short()? as f64 / 10.0);
        }
        let event = buf.read_unsigned_byte()?;
        position.set(Position::KEY_EVENT, event);
        position.set("eventData", buf.read_unsigned_short()?);
        position.add_alarm(match event {
            0x01 if extended_alarm => Some(Position::ALARM_SOS),
            0x01 => Some(Position::ALARM_GENERAL),
            0x0E => Some(Position::ALARM_LOW_POWER),
            0x76 => Some(Position::ALARM_TEMPERATURE),
            0x80 => Some(Position::ALARM_VIBRATION),
            0x87 => Some(Position::ALARM_OVERSPEED),
            0x88 => Some(Position::ALARM_POWER_CUT),
            0x90 => Some(Position::ALARM_ACCELERATION),
            0x91 => Some(Position::ALARM_BRAKING),
            0x92 => Some(Position::ALARM_CORNERING),
            0x93 => Some(Position::ALARM_ACCIDENT),
            _ => None,
        });

        let files_length = buf.readable_bytes() - 6;
        if files_length > 0 {
            position.set("eventFiles", buf.read_string(files_length)?);
        }
        Ok(Outcome::Acknowledge)
    }

    fn decode_az735(&self, ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
        let format = GpsFormat { has_length: true, ..GpsFormat::default() };
        if !decode_gps(position, &mut packet.buf, format, packet.zone)? {
            let time = position.device_time;
            ctx.last_location(position, time);
        }

        if self.decode_lbs(position, packet, true)? {
            position.set(Position::KEY_RSSI, packet.buf.read_unsigned_byte()?);
        }

        let buf = &mut packet.buf;
        skip_block(buf)?; // additional cell towers
        skip_block(buf)?; // wifi access point

        let status = buf.read_unsigned_byte()?;
        position.set(Position::KEY_STATUS, status);

        if packet.kind == MSG_AZ735_ALARM {
            match status {
                0xA0 => position.set(Position::KEY_ARMED, true),
                0xA1 => position.set(Position::KEY_ARMED, false),
                0xA2 | 0xA3 => position.add_alarm(Position::ALARM_LOW_BATTERY),
                0xA4 => position.add_alarm(Position::ALARM_GENERAL),
                0xA5 => position.add_alarm(Position::ALARM_DOOR),
                _ => {}
            }
        }

        skip_block(buf)?; // reserved extension

        packet.acknowledge(ctx, true)?;
        Ok(Outcome::Position)
    }

    // ---- photos ----

    fn start_photo(&mut self, ctx: &mut Context, size: i32) -> Result<()> {
        self.photo_size = None;
        ctx.new_media_buffer_sized(size)?;
        self.photo_size = Some(size);
        Ok(())
    }

    /// Bytes received so far, and bytes still missing.
    fn photo_progress(&self, ctx: &mut Context) -> Result<(i32, i32)> {
        let (Some(size), Some(photo)) = (self.photo_size, ctx.media_buffer()) else { bail!("no photo in progress") };
        Ok((photo.writer_index(), size - photo.writer_index()))
    }

    /// Adds a part and returns the number of bytes still missing.
    fn append_photo(&self, ctx: &mut Context, part: &[u8]) -> Result<i32> {
        let (_, missing) = self.photo_progress(ctx)?;
        if part.len() as i32 > missing {
            bail!("photo is larger than announced");
        }
        ctx.append_media(part)?;
        Ok(missing - part.len() as i32)
    }

    fn finish_photo(&mut self, ctx: &mut Context, session: &DeviceSession) -> Result<Option<String>> {
        self.photo_size = None;
        ctx.write_media_buffer(&session.unique_id, "jpg")
    }

    fn send_photo_request(&self, ctx: &mut Context, picture_id: i32) -> Result<()> {
        let (received, missing) = self.photo_progress(ctx)?;
        let mut content = ByteBuf::new();
        content.write_int(picture_id).write_int(received).write_short(missing.min(1024));
        send_response(ctx, false, MSG_X1_PHOTO_DATA, 0, content.as_slice());
        Ok(())
    }

    fn decode_photo_info(&mut self, ctx: &mut Context, packet: &mut Packet) -> Result<Outcome> {
        let buf = &mut packet.buf;
        buf.skip_bytes(6)?; // time
        buf.read_unsigned_byte()?; // fix status
        buf.read_unsigned_int()?; // latitude
        buf.read_unsigned_int()?; // longitude
        buf.read_unsigned_byte()?; // camera id
        buf.read_unsigned_byte()?; // photo source
        buf.read_unsigned_byte()?; // picture format

        self.start_photo(ctx, buf.read_int()?)?;
        self.send_photo_request(ctx, buf.read_int()?)?;
        Ok(Outcome::Nothing)
    }

    /// Traccar stores the photo, but doesn't report a position for it.
    fn decode_photo_data(&mut self, ctx: &mut Context, packet: &mut Packet) -> Result<Outcome> {
        let buf = &mut packet.buf;
        let picture_id = buf.read_int()?;
        buf.read_unsigned_int()?; // offset
        let length = buf.read_unsigned_short()?;
        if self.append_photo(ctx, &buf.read_bytes(length)?)? > 0 {
            self.send_photo_request(ctx, picture_id)?;
        } else {
            self.finish_photo(ctx, &packet.session)?;
        }
        Ok(Outcome::Nothing)
    }

    fn decode_multimedia(
        &mut self,
        ctx: &mut Context,
        packet: &mut Packet,
        position: &mut Position,
    ) -> Result<Outcome> {
        let buf = &mut packet.buf;
        buf.skip_bytes(8)?; // serial number
        let time = Date::from_seconds(buf.read_unsigned_int()?);
        buf.skip_bytes(4 + 4 + 2 + 1 + 1 + 2)?; // gps
        buf.skip_bytes(2 + 2 + 2 + 2)?; // cell

        buf.read_int()?; // media id
        let media_length = buf.read_int()?;
        let media_type = buf.read_unsigned_byte()?;
        let media_format = buf.read_unsigned_byte()?;

        if media_type == 0 && media_format == 0 {
            buf.read_unsigned_byte()?; // event

            if buf.read_unsigned_short()? == 0 {
                self.start_photo(ctx, media_length)?;
            }
            if self.photo_size.is_some() {
                let part = buf.read_bytes(buf.readable_bytes() - 3 * 2)?;
                if self.append_photo(ctx, &part)? == 0 {
                    ctx.last_location(position, time);
                    position.set(Position::KEY_IMAGE, self.finish_photo(ctx, &packet.session)?);
                }
            }
        }

        packet.acknowledge(ctx, true)?;
        Ok(Outcome::Position)
    }
}

/// Skips a block that starts with its length.
fn skip_block(buf: &mut ByteBuf) -> Result<()> {
    let length = buf.read_unsigned_byte()?;
    buf.skip_bytes(length)
}

fn decode_heartbeat(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    ctx.last_location(position, None);

    let buf = &mut packet.buf;
    let status = buf.read_unsigned_byte()?;
    position.set(Position::KEY_ARMED, bits::check(status, 0));
    position.set(Position::KEY_IGNITION, bits::check(status, 1));
    position.set(Position::KEY_CHARGE, bits::check(status, 2));

    if buf.readable_bytes() >= 2 + 6 {
        position.set(Position::KEY_BATTERY, read_hundredths(buf)?);
    }
    if buf.readable_bytes() > 6 {
        position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    }
    Ok(Outcome::Acknowledge)
}

fn answer_address_request(ctx: &mut Context) -> Outcome {
    let response = "NA&&NA&&0##";
    let mut content = ByteBuf::new();
    content.write_byte(java::len(response)).write_int(0).write_string(response);
    send_response(ctx, true, MSG_ADDRESS_RESPONSE, 0, content.as_slice());
    Outcome::Nothing
}

fn answer_time_request(ctx: &mut Context) -> Result<Outcome> {
    let [year, month, day, hour, minute, second] = utc_fields(Date::now())?;
    let content = [year - 2000, month, day, hour, minute, second].map(|field| field as u8);
    send_response(ctx, false, MSG_TIME_REQUEST, 0, &content);
    Ok(Outcome::Nothing)
}

fn decode_x1_gps(packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    packet.buf.read_unsigned_int()?; // data and alarm

    packet.decode_gps(position)?;

    let buf = &mut packet.buf;
    buf.read_unsigned_short()?; // terminal info

    position.set(Position::KEY_ODOMETER, buf.read_unsigned_int()?);

    position.set_network(Network::from(CellTower::new(
        buf.read_unsigned_short()?,
        buf.read_unsigned_byte()?,
        buf.read_unsigned_short()?,
        buf.read_unsigned_int()?,
    )));

    let driver_id = buf.read_unsigned_int()?;
    if driver_id > 0 {
        position.set(Position::KEY_DRIVER_UNIQUE_ID, driver_id.to_string());
    }

    position.set(Position::KEY_BATTERY, read_hundredths(buf)?);
    position.set(Position::KEY_POWER, read_hundredths(buf)?);

    let port_info = buf.read_unsigned_int()?;

    position.set(Position::KEY_INPUT, buf.read_unsigned_byte()?);
    position.set(Position::KEY_OUTPUT, buf.read_unsigned_byte()?);

    for i in 1..=bits::between_long(port_info, 20, 24) {
        position.set(prefixed(Position::PREFIX_ADC, i), read_hundredths(buf)?);
    }
    Ok(Outcome::Position)
}

fn decode_wifi(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let (kind, buf) = (packet.kind, &mut packet.buf);

    let time_bytes = buf.read_bytes(6)?;
    let mut time = ByteBuf::from(time_bytes.as_slice());
    let date = DateBuilder::new()
        .set_year(bcd::read_integer(&mut time, 2)?)
        .set_month(bcd::read_integer(&mut time, 2)?)
        .set_day(bcd::read_integer(&mut time, 2)?)
        .set_hour(bcd::read_integer(&mut time, 2)?)
        .set_minute(bcd::read_integer(&mut time, 2)?)
        .set_second(bcd::read_integer(&mut time, 2)?);
    ctx.last_location(position, date.get_date());

    let mut network = Network::new();

    if kind == MSG_WIFI_4 {
        for _ in 0..buf.read_unsigned_byte()? {
            buf.skip_bytes(2)?;
            let mac_address = Some(read_mac(buf)?);
            network.add_wifi_access_point(WifiAccessPoint { mac_address, ..WifiAccessPoint::default() });
        }
    } else {
        // These messages have the number of access points in place of their length.
        for _ in 0..buf.get_unsigned_byte(2)? {
            let mac = read_mac(buf)?;
            network.add_wifi_access_point(WifiAccessPoint::new(mac, buf.read_unsigned_byte()?));
        }

        let cell_count = buf.read_unsigned_byte()?;
        let mcc = buf.read_unsigned_short()?;
        let mnc = buf.read_unsigned_byte()?;
        for _ in 0..cell_count {
            network.add_cell_tower(CellTower::with_signal(
                mcc,
                mnc,
                buf.read_unsigned_short()?,
                buf.read_unsigned_short()? as i64,
                buf.read_unsigned_byte()?,
            ));
        }

        let mut response = ByteBuf::new();
        response.write_short(0x7878).write_byte(0).write_byte(kind).write_bytes(&time_bytes).write_string("\r\n");
        ctx.write(response);
    }

    position.set_network(network);
    Ok(Outcome::Position)
}

fn decode_bluetooth_clock(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let date = packet.decode_date()?;
    ctx.last_location(position, date);

    let buf = &mut packet.buf;
    position.set(Position::KEY_RSSI, buf.read_byte()?);
    position.set("tagMac", read_hex(buf, 6)?);
    position.set("tagUuid", read_hex(buf, 16)?);
    position.set("tagMajor", buf.read_unsigned_short()?);
    position.set("tagMinor", buf.read_unsigned_short()?);
    position.set("tagBattery", read_hundredths(buf)?);
    position.set("clock", bits::between(buf.read_unsigned_byte()?, 2, 6));
    Ok(Outcome::Acknowledge)
}

fn decode_string(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    ctx.last_location(position, None);

    let buf = &mut packet.buf;
    let command_length = buf.read_unsigned_byte()?;

    if command_length > 0 {
        buf.read_unsigned_int()?; // server flag (reserved)
        let text = buf.read_string(command_length - 4)?;
        if text.starts_with("<ICCID:") {
            position.set(Position::KEY_ICCID, java::substring(&text, 7, 27)?);
        } else {
            position.set(Position::KEY_RESULT, text);
        }
    }
    Ok(Outcome::Acknowledge)
}

fn decode_battery_system(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let buf = &mut packet.buf;
    buf.skip_bytes(8)?; // serial number

    ctx.last_location(position, Date::from_seconds(buf.read_unsigned_int()?));

    position.set("relativeCapacity", buf.read_unsigned_byte()?);
    position.set("remainingCapacity", buf.read_unsigned_short()?);
    position.set("absoluteCapacity", buf.read_unsigned_byte()?);
    position.set("fullCapacity", buf.read_unsigned_short()?);
    position.set("batteryHealth", buf.read_unsigned_byte()?);
    position.set("batteryTemp", buf.read_unsigned_short()? as f64 / 10.0 - 273.1);
    position.set("current", buf.read_unsigned_short()?);
    position.set(Position::KEY_BATTERY, buf.read_unsigned_short()? as f64 / 1000.0);
    position.set("cycleIndex", buf.read_unsigned_short()?);
    for i in 1..=14 {
        position.set(prefixed("batteryCell", i), buf.read_unsigned_short()? as f64 / 1000.0);
    }
    position.set("currentChargeInterval", buf.read_unsigned_short()?);
    position.set("maxChargeInterval", buf.read_unsigned_short()?);
    position.set("barcode", trim(&buf.read_string(16)?));
    position.set("batteryVersion", buf.read_unsigned_short()?);
    position.set("manufacturer", trim(&buf.read_string(16)?));
    position.set("batteryStatus", buf.read_unsigned_int()?);

    position.set("controllerStatus", buf.read_unsigned_int()?);
    position.set("controllerFault", buf.read_unsigned_int()?);
    Ok(Outcome::Acknowledge)
}

fn decode_long_status(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    ctx.last_location(position, None);

    let buf = &mut packet.buf;
    buf.read_unsigned_byte()?; // information content
    buf.read_unsigned_short()?; // satellites
    buf.read_unsigned_byte()?; // alarm
    buf.read_unsigned_byte()?; // language

    position.set(Position::KEY_BATTERY_LEVEL, buf.read_unsigned_byte()?);

    buf.read_unsigned_byte()?; // working mode
    buf.read_unsigned_short()?; // working voltage
    buf.read_unsigned_byte()?; // reserved
    buf.read_unsigned_short()?; // working times
    buf.read_unsigned_short()?; // working time

    let value = buf.read_unsigned_short()?;
    let temperature = bits::to(value, 15) as f64 / 10.0;
    let temperature = if bits::check(value, 15) { temperature } else { -temperature };
    position.set(prefixed(Position::PREFIX_TEMP, 1), temperature);
    Ok(Outcome::Acknowledge)
}

fn decode_string_info(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let buf = &mut packet.buf;
    buf.read_unsigned_int()?; // server flag
    let ascii = buf.read_unsigned_byte()? == 1;
    let length = buf.readable_bytes() - 6;
    let text = if ascii { buf.read_string(length)? } else { text::decode_utf16_be(&buf.read_bytes(length)?) };

    let mut parser = Parser::new(&PATTERN_LOCATION, &text);
    if parser.matches() {
        position.set_valid(true);
        position.set_latitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_longitude(parser.next_coordinate_as(CoordinateFormat::HemDeg)?)?;
        position.set_course(parser.next_double_or(0.0)?);
        position.set_speed(parser.next_double_or(0.0)?);
        position.set_time(parser.next_date_time_as(DateTimeFormat::YmdHms)?);
    } else {
        ctx.last_location(position, None);
        position.set(Position::KEY_RESULT, text);
    }
    Ok(Outcome::Position)
}

fn decode_info(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let sub_type = packet.buf.read_unsigned_byte()?;

    ctx.last_location(position, None);

    match sub_type {
        0x00 => position.set(prefixed(Position::PREFIX_ADC, 1), read_hundredths(&mut packet.buf)?),
        0x04 => decode_info_statuses(&mut packet.buf, position)?,
        0x05 => {
            if packet.buf.readable_bytes() >= 6 + 1 + 6 {
                position.set_device_time(packet.decode_date()?);
            }
            let flags = packet.buf.read_unsigned_byte()?;
            position.set(Position::KEY_DOOR, bits::check(flags, 0));
            position.set(prefixed(Position::PREFIX_IO, 1), bits::check(flags, 2));
        }
        0x0a => {
            let buf = &mut packet.buf;
            if buf.readable_bytes() > 16 {
                buf.skip_bytes(8)?; // imei
                buf.skip_bytes(8)?; // imsi
            }
            position.set(Position::KEY_ICCID, text::strip_trailing('f', &read_hex(buf, 10)?));
        }
        0x0b => match packet.length - 6 {
            1 => position.set("networkTechnology", if packet.buf.read_byte()? > 0 { "4G" } else { "2G" }),
            2 => position.set(Position::KEY_POWER, read_hundredths(&mut packet.buf)?),
            _ => {}
        },
        0x0d => {
            let buf = &mut packet.buf;
            if buf.get_byte(buf.reader_index())? != '!' as i32 {
                buf.skip_bytes(6)?;
            }
            let text = buf.get_string(buf.reader_index(), buf.readable_bytes() - 4 - 2)?;
            let mut parser = Parser::new(&PATTERN_FUEL, &text);
            if !parser.matches() {
                return Ok(Outcome::Nothing);
            }
            position.set(prefixed(Position::PREFIX_TEMP, 1), parser.next_double_or(0.0)?);
            position.set(Position::KEY_FUEL, parser.next_double_or(0.0)?);
        }
        0x15 => {
            let buf = &mut packet.buf;
            for i in 1..=buf.read_unsigned_byte()? {
                buf.skip_bytes(8)?; // sensor id
                position.set(prefixed(Position::PREFIX_TEMP, i), buf.read_short()? as f64 / 100.0);
            }
        }
        0x1b => {
            let buf = &mut packet.buf;
            if (buf.get_unsigned_byte(buf.reader_index())? as u8 as char).is_alphabetic() {
                position.set("serial", trim(&buf.read_string(buf.readable_bytes() - 6)?));
            } else {
                buf.read_unsigned_byte()?; // header
                buf.read_unsigned_byte()?; // type
                position.set(Position::KEY_DRIVER_UNIQUE_ID, read_hex(buf, 4)?);
                buf.read_unsigned_byte()?; // checksum
                buf.read_unsigned_byte()?; // footer
            }
        }
        0x1e => {
            position.set(prefixed(Position::PREFIX_TEMP, 1), packet.buf.read_int()? as f64 / 10.0);
            position.set(Position::KEY_HUMIDITY, packet.buf.read_int()? as f64 / 10.0);
        }
        _ => return Ok(Outcome::Nothing),
    }
    Ok(Outcome::Position)
}

fn decode_info_statuses(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let content = buf.read_string(buf.readable_bytes() - 4 - 2)?;
    for value in java::split(&content, ";") {
        let pair = java::split(value, "=");
        let number = || java::parse_int_radix(java::at(&pair, 1)?, 16);
        match java::at(&pair, 0)? {
            name @ ("ALM1" | "ALM2" | "ALM3" | "ALM4") => {
                position.set(format!("alarm{}Status", java::char_at(name, 3)?), number()?);
            }
            "STA1" => position.set("otherStatus", number()?),
            "DYD" => position.set("engineStatus", number()?),
            _ => {}
        }
    }
    Ok(())
}

fn decode_obd(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let date = packet.decode_date()?;
    ctx.last_location(position, date);

    let buf = &mut packet.buf;
    position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0);

    let content = buf.read_string(buf.readable_bytes() - 18)?;
    for pair in java::split(&content, ",") {
        let values = java::split(pair, "=");
        let &[name, value, ..] = values.as_slice() else { continue };
        let key = match java::parse_int_radix(java::substring(name, 0, 2)?, 16)? {
            40 => Position::KEY_ODOMETER,
            43 => Position::KEY_FUEL,
            45 => Position::KEY_COOLANT_TEMP,
            53 => Position::KEY_OBD_SPEED,
            54 => Position::KEY_RPM,
            71 => Position::KEY_FUEL_USED,
            73 => Position::KEY_HOURS,
            74 => {
                position.set(Position::KEY_VIN, value);
                continue;
            }
            _ => continue,
        };
        position.set(key, java::parse_int_radix(value, 16)? as f64 / 100.0);
    }
    Ok(Outcome::Position)
}

fn decode_modular(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let buf = &mut packet.buf;
    while buf.readable_bytes() > 6 {
        let module_type = buf.read_unsigned_short()?;
        let module_length = buf.read_unsigned_short()?;

        match module_type {
            0x03 => position.set(Position::KEY_ICCID, read_hex(buf, 10)?),
            0x09 => position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?),
            0x0a => position.set(Position::KEY_SATELLITES_VISIBLE, buf.read_unsigned_byte()?),
            0x11 => {
                let mcc = buf.read_unsigned_short()?;
                let mnc = buf.read_unsigned_short()?;
                let lac = buf.read_unsigned_short()?;
                let cid = buf.read_unsigned_medium()?;
                let tower = CellTower::with_signal(mcc, mnc, lac, cid as i64, buf.read_unsigned_byte()?);
                if cid > 0 {
                    position.set_network(Network::from(tower));
                }
            }
            0x18 => position.set(Position::KEY_BATTERY, read_hundredths(buf)?),
            0x28 => position.set(Position::KEY_HDOP, buf.read_unsigned_byte()? as f64 / 10.0),
            0x29 => position.set(Position::KEY_INDEX, buf.read_unsigned_int()?),
            0x2a => {
                let input = buf.read_unsigned_byte()?;
                position.set(Position::KEY_DOOR, bits::to(input, 4) > 0);
                position.set("tamper", bits::from(input, 4) > 0);
            }
            0x2b => position.set("bootReason", buf.read_unsigned_byte()?),
            0x2e => position.set(Position::KEY_ODOMETER, buf.read_unsigned_int_le()?),
            0x33 => {
                position.set_time(Date::from_seconds(buf.read_unsigned_int()?));
                position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
                position.set_altitude(buf.read_short()? as f64);

                let latitude = read_coordinate(buf)?;
                let longitude = read_coordinate(buf)?;
                position.set_speed(units::knots_from_kph(buf.read_unsigned_byte()? as f64));
                apply_flags(position, latitude, longitude, buf.read_unsigned_short()?)?;
            }
            0x34 => {
                let event = buf.read_unsigned_byte()?;
                position.add_alarm(match event {
                    0x10 => Some(Position::ALARM_DOOR),
                    0x12 => Some(Position::ALARM_REMOVING),
                    0x14 => Some(Position::ALARM_GEOFENCE_ENTER),
                    0x15 => Some(Position::ALARM_GEOFENCE_EXIT),
                    0x16 => Some(Position::ALARM_TEMPERATURE),
                    0x1A => Some(Position::ALARM_LOW_BATTERY),
                    0x1B => Some(Position::ALARM_OVERSPEED),
                    0x1C => Some(Position::ALARM_POWER_ON),
                    0x1D => Some(Position::ALARM_POWER_OFF),
                    0x20 => Some(Position::ALARM_VIBRATION),
                    0x21 => Some(Position::ALARM_POWER_CUT),
                    0x23 => Some(Position::ALARM_TAMPERING),
                    _ => None,
                });
                position.set(Position::KEY_EVENT, event);
                buf.read_unsigned_int_le()?; // time
                skip_block(buf)?; // content
            }
            0x7f => {
                position.set("tag1Id", read_hex(buf, 6)?);
                position.set("tag1Battery", buf.read_unsigned_short()? as f64 / 1000.0);
                position.set("tag1BatteryLevel", buf.read_unsigned_byte()?);
                position.set("tag1Temp", buf.read_short()? as f64 / 10.0);
                position.set("tag1Humidity", buf.read_short()?);
                position.set("tag1Status", buf.read_unsigned_byte()?);
            }
            _ => buf.skip_bytes(module_length)?,
        }
    }

    if position.fix_time.is_none() {
        ctx.last_location(position, None);
    }

    send_response(ctx, false, MSG_GPS_MODULAR, buf.read_unsigned_short()?, &[]);
    Ok(Outcome::Position)
}

fn decode_serial(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    ctx.last_location(position, None);

    let buf = &mut packet.buf;
    buf.read_unsigned_byte()?; // external device type code

    let content = buf.read_slice(buf.readable_bytes() - 6)?; // index + checksum + footer
    // Bytes above 127 are negative in Java, so they don't count as printable.
    let printable = content.as_slice().iter().all(|&b| (b as i8) >= 32 || b == b'\r' || b == b'\n');
    if printable {
        position.set(Position::KEY_RESULT, trim(&content.to_ascii()));
    } else {
        position.set(Position::KEY_RESULT, data::print_hex(content.as_slice()));
    }
    Ok(Outcome::Position)
}

fn decode_device_status(ctx: &mut Context, packet: &mut Packet, position: &mut Position) -> Result<Outcome> {
    let buf = &mut packet.buf;
    ctx.last_location(position, Date::from_seconds(buf.read_unsigned_int()?));

    while buf.readable_bytes() > 6 {
        let status_id = buf.read_unsigned_short()?;
        if packet.kind == MSG_PERIPHERAL {
            decode_peripheral(status_id, buf, position)?;
            continue;
        }
        let status_length = buf.read_unsigned_byte()?;
        match status_id {
            0x0001 => position.set(Position::KEY_MOTION, matches!(buf.read_unsigned_byte()?, 0x02 | 0x04)),
            0x0002 => position.set(Position::KEY_ARMED, buf.read_unsigned_byte()? > 0),
            0x0004 => position.set(Position::KEY_IGNITION, buf.read_unsigned_byte()? > 0),
            0x0005 => position.set(Position::KEY_POWER, read_hundredths(buf)?),
            0x0007 => position.set(Position::KEY_CHARGE, buf.read_unsigned_byte()? > 0),
            0x000A => position.set("chargeVoltage", buf.read_unsigned_short()?),
            0x000B => position.set("batteryTemp", buf.read_unsigned_short()? as f64 / 10.0),
            _ => buf.skip_bytes(status_length)?,
        }
    }
    Ok(Outcome::Acknowledge)
}

fn decode_peripheral(status_id: i32, buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    match status_id {
        0x000A => {
            let status_length = buf.read_unsigned_short()?;
            buf.read_unsigned_byte()?; // mac address type
            position.set("mac", read_hex(buf, 6)?);
            let event = buf.read_unsigned_byte()?;
            position.set(Position::KEY_EVENT, event);
            let event_data = buf.read_unsigned_byte()?;
            position.set("eventData", (event > 0).then_some(event_data));
            position.set("dataType", buf.read_unsigned_byte()?);
            position.set("dataDetails", read_hex(buf, status_length - 10)?);
        }
        0x000C => {
            buf.read_unsigned_byte()?; // length
            position.set("externalBatteryLevel", buf.read_unsigned_byte()?);
            position.set("externalBatteryCharge", (buf.read_unsigned_byte()? > 0).then_some(true));
            position.set("externalBatteryCycles", buf.read_unsigned_short()?);
            buf.skip_bytes(6)?;
        }
        _ => {
            let mut status_length = buf.read_unsigned_byte()?;
            if status_length == 0 {
                status_length = buf.read_unsigned_byte()?;
            }
            buf.skip_bytes(status_length)?;
        }
    }
    Ok(())
}

struct Gt06Encoder;

fn encode_content(content: &str, language: bool) -> ByteBuf {
    let length = java::len(content);
    let mut buf = ByteBuf::new();
    buf.write_short(0x7878)
        .write_byte(1 + 1 + 4 + length + 2 + 2 + if language { 2 } else { 0 }) // message length
        .write_byte(MSG_COMMAND_0)
        .write_byte(4 + length) // command length
        .write_int(0)
        .write_string(content); // command
    if language {
        buf.write_short(2); // english language
    }
    buf.write_short(0); // message index
    write_tail(&mut buf);
    buf
}

impl ProtocolEncoder for Gt06Encoder {
    fn encode(&mut self, ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        let device_id = command.device_id;
        let alternative = ctx.lookup_bool(&keys::PROTOCOL_ALTERNATIVE.with_prefix(ctx.protocol()), device_id);
        let password = ctx.device_password(device_id, Some("123456")).unwrap_or_default();
        let g109 = ctx.device_model(device_id).as_deref() == Some("G109");

        let content = match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP if g109 => "DYD#".to_owned(),
            Command::TYPE_ENGINE_STOP if alternative => format!("DYD,{password}#"),
            Command::TYPE_ENGINE_STOP => "Relay,1#".to_owned(),
            Command::TYPE_ENGINE_RESUME if g109 => "HFYD#".to_owned(),
            Command::TYPE_ENGINE_RESUME if alternative => format!("HFYD,{password}#"),
            Command::TYPE_ENGINE_RESUME => "Relay,0#".to_owned(),
            Command::TYPE_CUSTOM => command.get_string(Command::KEY_DATA).context("command has no data")?,
            _ => return Ok(None),
        };
        let language = ctx.lookup_bool(&keys::PROTOCOL_LANGUAGE.with_prefix(ctx.protocol()), device_id);
        Ok(Some(encode_content(&content, language).into()))
    }
}

fleet_core::protocol_test!("gt06", |pipeline, class, _args| match class {
    "Gt06FrameDecoder" => {
        pipeline.frame(Gt06FrameDecoder);
    }
    "Gt06ProtocolDecoder" => {
        pipeline.decoder(Gt06Decoder::default());
    }
    "Gt06ProtocolEncoder" => {
        pipeline.encoder(Gt06Encoder);
    }
    other => panic!("{other}"),
});
