// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("maxpb").tcp(|pipeline, _config| {
        pipeline.frame(MaxPbFrameDecoder).decoder(MaxPbDecoder);
    })
}

struct MaxPbFrameDecoder;

impl FrameDecoder for MaxPbFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 6 {
            return Ok(None);
        }

        let length = 6 + buf.get_unsigned_short_le(buf.reader_index() + 4)?;
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }
}

/// The parts of Traccar's `MaxPbMessage.proto` that the decoder reads. Other fields are skipped.
///
/// Java has no unsigned numbers, so values are read here as `i32` and `i64`, which have the same encoding.
mod proto {
    use prost::Message;

    #[derive(Clone, PartialEq, Message)]
    pub struct IdPack {
        /// Bytes, because Java accepts text that isn't valid UTF-8.
        #[prost(bytes = "vec", optional, tag = "1")]
        pub imei: Option<Vec<u8>>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct PositionInfo {
        #[prost(sfixed32, optional, tag = "3")]
        pub latitude: Option<i32>,
        #[prost(sfixed32, optional, tag = "4")]
        pub longitude: Option<i32>,
        #[prost(sint32, optional, tag = "5")]
        pub altitude: Option<i32>,
        #[prost(int32, optional, tag = "6")]
        pub estimated_position_error: Option<i32>,
        #[prost(int32, optional, tag = "7")]
        pub direction_degrees: Option<i32>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct GpsInfo {
        #[prost(int32, optional, tag = "2")]
        pub fix_state: Option<i32>,
        #[prost(int32, optional, tag = "3")]
        pub svn: Option<i32>,
        #[prost(int32, optional, tag = "5")]
        pub hdop: Option<i32>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct IosInfo {
        #[prost(int32, optional, tag = "1")]
        pub ignition_state: Option<i32>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct DeviceInfo {
        #[prost(int32, optional, tag = "2")]
        pub ext_power_value: Option<i32>,
        #[prost(int32, optional, tag = "4")]
        pub batt_percent: Option<i32>,
        #[prost(int32, optional, tag = "5")]
        pub batt_value: Option<i32>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct Flags {
        #[prost(message, optional, tag = "1")]
        pub device_info: Option<DeviceInfo>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct ReportData {
        #[prost(int64, optional, tag = "3")]
        pub date_time: Option<i64>,
        #[prost(message, optional, tag = "4")]
        pub position_info: Option<PositionInfo>,
        #[prost(message, optional, tag = "5")]
        pub gps: Option<GpsInfo>,
        #[prost(message, optional, tag = "6")]
        pub ios: Option<IosInfo>,
        #[prost(message, optional, tag = "7")]
        pub flags: Option<Flags>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct MultipleReportData {
        #[prost(int64, optional, tag = "1")]
        pub device_id: Option<i64>,
        #[prost(message, optional, tag = "3")]
        pub identification_pack: Option<IdPack>,
        #[prost(message, optional, tag = "4")]
        pub new_report_data: Option<ReportData>,
        #[prost(message, repeated, tag = "5")]
        pub old_report_data: Vec<ReportData>,
    }

    #[derive(Clone, PartialEq, Message)]
    pub struct ReportStatus {
        #[prost(int64, optional, tag = "1")]
        pub device_id: Option<i64>,
        #[prost(message, optional, tag = "3")]
        pub identification_pack: Option<IdPack>,
    }
}

const MSG_POSITION: i32 = 0x0001;
const MSG_STATUS: i32 = 0x0011;

fn find_session(ctx: &mut Context, device_id: i64, id_pack: Option<proto::IdPack>) -> Result<Option<SessionRef>> {
    let device_id = device_id.to_string();
    match id_pack.and_then(|pack| pack.imei) {
        Some(imei) => ctx.device_session(&[&String::from_utf8_lossy(&imei), &device_id]),
        None => ctx.device_session(&[&device_id]),
    }
}

fn decode_report(ctx: &Context, session: &DeviceSession, report: &proto::ReportData) -> Result<Option<Position>> {
    let Some(info) = &report.position_info else { return Ok(None) };

    let mut position = ctx.new_position(session);

    position.set_time(report.date_time.map_or_else(Date::now, Date::from_seconds));

    position.set_latitude(info.latitude() as f64 / 10000000.0)?;
    position.set_longitude(info.longitude() as f64 / 10000000.0)?;
    position.set_altitude(info.altitude() as f64);
    position.set_course(info.direction_degrees() as f64);
    position.set_accuracy(info.estimated_position_error() as f64);

    if let Some(gps) = &report.gps {
        position.set_valid(gps.fix_state() >= 2);
        position.set(Position::KEY_SATELLITES, gps.svn());
        position.set(Position::KEY_HDOP, gps.hdop() as f64 / 10.0);
    } else {
        position.set_valid(true);
    }

    if let Some(ios) = &report.ios {
        position.set(Position::KEY_IGNITION, ios.ignition_state() != 0);
    }

    if let Some(info) = report.flags.as_ref().and_then(|flags| flags.device_info.as_ref()) {
        position.set(Position::KEY_POWER, info.ext_power_value() as f64 / 1000.0);
        position.set(Position::KEY_BATTERY, info.batt_value() as f64 / 1000.0);
        position.set(Position::KEY_BATTERY_LEVEL, info.batt_percent());
    }

    Ok(Some(position))
}

struct MaxPbDecoder;

impl ProtocolDecoder for MaxPbDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        use prost::Message as _;

        let mut buf = message.into_binary()?;

        buf.skip_bytes(4)?; // header
        buf.read_unsigned_short_le()?; // size
        buf.read_unsigned_short_le()?; // crc
        let kind = buf.read_unsigned_short_le()?;
        let format = buf.read_unsigned_short_le()?;
        if format != 0 {
            return Ok(None);
        }

        match kind {
            MSG_POSITION => {
                let message = proto::MultipleReportData::decode(buf.as_slice())?;
                let device_id = message.device_id();
                let Some(session) = find_session(ctx, device_id, message.identification_pack)? else {
                    return Ok(None);
                };

                let mut positions = Vec::new();
                for report in message.old_report_data.iter().chain(&message.new_report_data) {
                    positions.extend(decode_report(ctx, &session, report)?);
                }
                Ok((!positions.is_empty()).then_some(positions))
            }
            MSG_STATUS => {
                let message = proto::ReportStatus::decode(buf.as_slice())?;
                let device_id = message.device_id();
                find_session(ctx, device_id, message.identification_pack)?;
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("maxpb", |pipeline, class, _args| match class {
    "MaxPbFrameDecoder" => {
        pipeline.frame(MaxPbFrameDecoder);
    }
    "MaxPbProtocolDecoder" => {
        pipeline.decoder(MaxPbDecoder);
    }
    other => panic!("{other}"),
});
