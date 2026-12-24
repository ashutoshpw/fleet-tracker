// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("smokey").udp(|pipeline, _config| {
        pipeline.decoder(SmokeyDecoder);
    })
}

const MSG_DATE_RECORD: i32 = 0;
const MSG_DATE_RECORD_ACK: i32 = 1;

/// 2000-01-01 in milliseconds.
const EPOCH: i64 = 946_684_800_000;

fn send_response(ctx: &mut Context, id: &ByteBuf, index: i32, report: i32) -> Result<()> {
    let mut response = ByteBuf::new();
    response
        .write_string("SM")
        .write_byte(3) // protocol version
        .write_byte(MSG_DATE_RECORD_ACK)
        .write_buf(id)
        .write_int(((Date::now().millis() - EPOCH) / 1000) as i32)
        .write_byte(index)
        .write_byte(report - 0x200);

    let mut checksum = 0xF5A0;
    for i in (0..response.readable_bytes()).step_by(2) {
        checksum ^= response.get_unsigned_short_le(i)?;
    }
    response.write_short(checksum);

    ctx.write(response);
    Ok(())
}

struct SmokeyDecoder;

impl ProtocolDecoder for SmokeyDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.skip_bytes(2)?; // header
        buf.read_unsigned_byte()?; // protocol version

        let kind = buf.read_unsigned_byte()?;

        let id = buf.read_slice(8)?;
        let Some(session) = ctx.device_session(&[&id.hex_dump()])? else { return Ok(None) };

        if kind != MSG_DATE_RECORD {
            return Ok(None);
        }

        let mut position = ctx.new_position(&session);

        position.set(Position::KEY_VERSION_FW, buf.read_unsigned_short()?);

        position.set(Position::KEY_STATUS, buf.read_unsigned_short()?);

        let time = Date::new(EPOCH).plus_millis(buf.read_unsigned_int()? * 1000);
        ctx.last_location(&mut position, time);

        let index = buf.read_unsigned_byte()?;
        position.set(Position::KEY_INDEX, index);

        let report = buf.read_unsigned_short()?;

        buf.read_unsigned_short()?; // length

        position.set(Position::KEY_BATTERY, buf.read_unsigned_short()?);

        let mut network = Network::new();

        if report != 0x0203 {
            let count = if report != 0x0200 { buf.read_unsigned_byte()? } else { 1 };

            for i in 0..count {
                let mcc = buf.read_unsigned_short()?;
                let mnc = buf.read_unsigned_short()?;
                let lac = buf.read_unsigned_short()?;
                let cid = buf.read_unsigned_short()?;
                if i == 0 {
                    buf.read_byte()?; // timing advance
                }
                let rssi = buf.read_byte()?;
                network.add_cell_tower(CellTower::with_signal(mcc, mnc, lac, cid as i64, rssi));
            }
        }

        if report == 0x0202 || report == 0x0203 {
            let count = buf.read_unsigned_byte()?;

            for _ in 0..count {
                buf.set_reader_index(buf.index_of(buf.reader_index(), buf.writer_index(), 0) + 1)?; // ssid

                let mac: Vec<String> = buf.read_bytes(6)?.iter().map(|b| format!("{b:02x}")).collect();
                network.add_wifi_access_point(WifiAccessPoint::new(mac.join(":"), buf.read_byte()?));
            }
        }

        position.set_network(network);

        send_response(ctx, &id, index, report)?;

        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("smokey", |pipeline, class, _args| match class {
    "SmokeyProtocolDecoder" => {
        pipeline.decoder(SmokeyDecoder);
    }
    other => panic!("{other}"),
});
