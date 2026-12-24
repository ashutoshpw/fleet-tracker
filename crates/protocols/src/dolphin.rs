// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2021 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;
use prost::Message as _;

pub fn protocol() -> Protocol {
    Protocol::new("dolphin").tcp(|pipeline, _config| {
        pipeline
            .frame(LengthFieldBasedFrameDecoder::with_adjustment(MAX_FRAME_LENGTH_LARGE, 20, 4, 4, 0).little_endian())
            .decoder(DolphinDecoder);
    })
}

const DATA_PACK_REQUEST: i32 = 1;
const DATA_PACK_RESPONSE: i32 = 2;
const DATA_PACK_OK: i32 = 1;

// The parts of Traccar's `DolphinMessages.proto` that the decoder uses. Other fields are skipped.

#[derive(Clone, PartialEq, prost::Message)]
struct DataPoint {
    #[prost(float, tag = "1")]
    latitude: f32,
    #[prost(float, tag = "2")]
    longitude: f32,
    #[prost(float, tag = "3")]
    altitude: f32,
    #[prost(uint32, tag = "4")]
    satellites: u32,
    #[prost(float, tag = "5")]
    speed: f32,
    #[prost(float, tag = "6")]
    bearing: f32,
    #[prost(uint32, tag = "7")]
    hdop: u32,
    #[prost(fixed32, tag = "8")]
    timestamp: u32,
    #[prost(int32, repeated, tag = "11")]
    io_list_id: Vec<i32>,
    #[prost(uint64, repeated, tag = "12")]
    io_list_value: Vec<u64>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct DataPackRequest {
    #[prost(message, repeated, tag = "1")]
    points: Vec<DataPoint>,
}

#[derive(Clone, PartialEq, prost::Message)]
struct DataPackResponse {
    #[prost(int32, tag = "1")]
    response: i32,
}

struct DolphinDecoder;

impl ProtocolDecoder for DolphinDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_short()?; // header
        let index = buf.read_unsigned_int_le()? as i32;
        buf.read_unsigned_short()?; // version
        buf.read_unsigned_short()?; // flags
        let kind = buf.read_unsigned_short_le()?;

        let Some(session) = ctx.device_session(&[&buf.read_long_le()?.to_string()])? else { return Ok(None) };

        let length = buf.read_unsigned_int_le()? as i32;
        buf.read_unsigned_int()?; // reserved

        if kind != DATA_PACK_REQUEST {
            return Ok(None);
        }

        let request = DataPackRequest::decode(buf.bytes(buf.reader_index(), length)?)?;

        let data = DataPackResponse { response: DATA_PACK_OK }.encode_to_vec();
        let mut response = ByteBuf::new();
        response
            .write_short(0xABAB) // header
            .write_int_le(index)
            .write_short(0) // flags
            .write_short_le(DATA_PACK_RESPONSE)
            .write_int_le(data.len() as i32)
            .write_int_le(0) // reserved
            .write_bytes(&data);
        ctx.write(response);

        let mut positions = Vec::new();

        for point in &request.points {
            let mut position = ctx.new_position(&session);

            position.set_valid(true);
            position.set_time(Date::from_seconds(point.timestamp as i32 as i64));
            position.set_latitude(point.latitude as f64)?;
            position.set_longitude(point.longitude as f64)?;
            position.set_altitude(point.altitude as f64);
            position.set_speed(units::knots_from_kph(point.speed as f64));
            position.set_course(point.bearing as f64);

            position.set(Position::KEY_SATELLITES, point.satellites as i32);
            position.set(Position::KEY_HDOP, point.hdop as i32);

            for (i, id) in point.io_list_id.iter().enumerate() {
                let value = point.io_list_value.get(i).context("input without a value")?;
                position.set(format!("{}{id}", Position::PREFIX_IO), *value as i64);
            }

            positions.push(position);
        }

        Ok(Some(positions))
    }
}

fleet_core::protocol_test!("dolphin", |pipeline, class, _args| match class {
    "DolphinProtocolDecoder" => {
        pipeline.decoder(DolphinDecoder);
    }
    other => panic!("{other}"),
});
