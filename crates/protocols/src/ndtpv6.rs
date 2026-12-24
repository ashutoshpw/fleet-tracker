// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

// Traccar also has an encoder class for this protocol, but never adds it to the pipeline and declares no commands.
pub fn protocol() -> Protocol {
    Protocol::new("ndtpv6").tcp(|pipeline, _config| {
        pipeline.string_encoder().decoder(NdtpV6Decoder);
    })
}

const NPL_FLAG_CRC: i32 = 2;
const NPH_RESULT_OK: i32 = 0;
const NPL_TYPE_NPH: i32 = 2;
const NPL_ADDRESS_SERVER: i32 = 0;

const NPH_RESULT: i32 = 0;

const NPH_SRV_GENERIC_CONTROLS: i32 = 0;
const NPH_SRV_NAVDATA: i32 = 1;

const NPH_SGC_RESULT: i32 = NPH_RESULT;
const NPH_SGC_CONN_REQUEST: i32 = 100;

const NPH_SND_RESULT: i32 = NPH_RESULT;

const MAIN_NAV_DATA: i32 = 0;
const ADDITIONAL_NAV_DATA: i32 = 2;

fn send_response(ctx: &mut Context, service_id: i32, request_id: i64) {
    let mut content = ByteBuf::new();
    content
        .write_short_le(service_id)
        .write_int_le(NPH_SND_RESULT)
        .write_int_le(request_id as i32)
        .write_int_le(NPH_RESULT_OK);

    let mut response = ByteBuf::new();
    response
        .write_bytes(&[0x7E, 0x7E]) // signature
        .write_short_le(content.readable_bytes())
        .write_short_le(NPL_FLAG_CRC) // flags
        .write_short(checksum::crc16(checksum::CRC16_MODBUS, content.as_slice()))
        .write_byte(NPL_TYPE_NPH) // type
        .write_int_le(NPL_ADDRESS_SERVER) // peer address
        .write_short_le(0) // request id
        .write_buf(&content);
    ctx.write(response);
}

fn decode_data(buf: &mut ByteBuf, position: &mut Position) -> Result<()> {
    let item_type = buf.read_unsigned_byte()?;
    let item_index = buf.read_unsigned_byte()?;
    if item_type == MAIN_NAV_DATA && (item_index == 0 || item_index == 1) {
        position.set_time(Date::from_seconds(buf.read_unsigned_int_le()?));
        position.set_longitude(buf.read_int_le()? as f64 / 10000000.0)?;
        position.set_latitude(buf.read_int_le()? as f64 / 10000000.0)?;

        let flags = buf.read_unsigned_byte()?;
        position.set_valid(bits::check(flags, 7));
        if bits::check(flags, 1) {
            position.add_alarm(Position::ALARM_GENERAL);
        }

        position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()? * 20);
        position.set(Position::KEY_OBD_SPEED, buf.read_unsigned_short_le()?);
        position.set_speed(units::knots_from_kph(buf.read_unsigned_short_le()? as f64));
        position.set_course(buf.read_unsigned_short_le()? as f64);

        position.set(Position::KEY_ODOMETER, buf.read_unsigned_short_le()?);
        position.set_altitude(buf.read_short_le()? as f64);
        position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);
        position.set(Position::KEY_PDOP, buf.read_unsigned_byte()?);
    }

    let item_type = buf.read_unsigned_byte()?;
    let item_index = buf.read_unsigned_byte()?;
    if item_type == ADDITIONAL_NAV_DATA && item_index == 0 {
        position.set(Position::KEY_BATTERY_LEVEL, ((buf.read_unsigned_short_le()? - 3600) / 6).max(100));
        position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        position.set(format!("{}3", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
        position.set(format!("{}4", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);

        buf.read_unsigned_byte()?; // inputs
        buf.read_unsigned_byte()?; // outputs
        buf.read_unsigned_short_le()?; // in1 count
        buf.read_unsigned_short_le()?; // in2 count
        buf.read_unsigned_short_le()?; // in3 count
        buf.read_unsigned_short_le()?; // in4 count
        buf.read_unsigned_int_le()?; // track length

        position.set(Position::KEY_ANTENNA, buf.read_unsigned_byte()?);
        position.set(Position::KEY_GPS, buf.read_unsigned_byte()?);
        position.set(Position::KEY_ACCELERATION, buf.read_unsigned_byte()?);
        position.set(Position::KEY_POWER, buf.read_unsigned_byte()? * 200);
    }
    Ok(())
}

struct NdtpV6Decoder;

impl ProtocolDecoder for NdtpV6Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let session = ctx.existing_session()?;

        buf.skip_bytes(2)?; // signature
        buf.read_unsigned_short_le()?; // length
        buf.read_unsigned_short_le()?; // connection flags
        buf.read_unsigned_short_le()?; // checksum
        buf.read_unsigned_byte()?; // type
        buf.read_unsigned_int_le()?; // address
        buf.read_unsigned_short_le()?; // identification

        let service_id = buf.read_unsigned_short_le()?;
        let service_type = buf.read_unsigned_short_le()?;
        buf.read_unsigned_short_le()?; // request flags
        let request_id = buf.read_unsigned_int_le()?;

        match (session, service_id, service_type) {
            (None, NPH_SRV_GENERIC_CONTROLS, NPH_SGC_CONN_REQUEST) => {
                buf.read_unsigned_short_le()?; // version major
                buf.read_unsigned_short_le()?; // version minor
                buf.read_unsigned_short_le()?; // connection flags

                let device_id = buf.read_unsigned_short_le()?.to_string();
                let session = ctx.device_session(&[&device_id])?.context("unknown device")?;
                let mut position = ctx.new_position(&session);

                send_response(ctx, service_id, request_id);

                position.set(Position::KEY_RESULT, NPH_SGC_RESULT.to_string());
                position.set_time(Date::now());
                ctx.last_location(&mut position, Date::now());
                position.set_valid(false);

                Ok(Some(vec![position]))
            }
            (Some(session), NPH_SRV_NAVDATA, _) => {
                let mut position = ctx.new_position(&session);

                send_response(ctx, service_id, request_id);

                decode_data(&mut buf, &mut position)?;

                Ok(Some(vec![position]))
            }
            _ => Ok(None),
        }
    }
}

fleet_core::protocol_test!("ndtpv6", |pipeline, class, _args| match class {
    "NdtpV6ProtocolDecoder" => {
        pipeline.decoder(NdtpV6Decoder);
    }
    other => panic!("{other}"),
});
