// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2018 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use aes::Aes128;
use cbc::cipher::generic_array::GenericArray;
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("at2000").tcp(|pipeline, _config| {
        pipeline.frame(At2000FrameDecoder::default()).decoder(At2000Decoder::default());
    })
}

const BLOCK_LENGTH: i32 = 16;
const ACK_LENGTH: i32 = 496;

const MSG_ACKNOWLEDGEMENT: i32 = 0x00;
const MSG_DEVICE_ID: i32 = 0x01;
const MSG_TRACK_REQUEST: i32 = 0x88;
const MSG_TRACK_RESPONSE: i32 = 0x89;

#[derive(Default)]
struct At2000FrameDecoder {
    started: bool,
    /// Bytes confirmed in the current buffer. Netty starts a new buffer once all bytes are read,
    /// and Java compares buffers to notice that. `None` stands for a new buffer.
    acknowledged_bytes: Option<i32>,
}

fn send_acknowledgement(ctx: &mut Context) -> Result<()> {
    let mut response = ByteBuf::new();
    response.write_byte(MSG_ACKNOWLEDGEMENT).write_medium(1).write_byte(0x00); // success
    response.set_writer_index(2 * BLOCK_LENGTH)?;
    ctx.write(response);
    Ok(())
}

impl FrameDecoder for At2000FrameDecoder {
    fn decode(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 5 {
            return Ok(None);
        }

        let offset = if self.started { 1 } else { 2 };
        self.started = true;
        let mut length = buf.get_unsigned_medium_le(buf.reader_index() + offset)?;

        length += BLOCK_LENGTH;
        if length % BLOCK_LENGTH != 0 {
            length = (length / BLOCK_LENGTH + 1) * BLOCK_LENGTH;
        }

        let available = buf.readable_bytes();
        if (available >= length || available % ACK_LENGTH == 0)
            && self.acknowledged_bytes.is_none_or(|acknowledged| available > acknowledged)
        {
            send_acknowledgement(ctx)?;
            self.acknowledged_bytes = Some(available);
        }

        if available >= length {
            let frame = buf.read_slice(length)?;
            if !buf.is_readable() {
                self.acknowledged_bytes = None;
            }
            return Ok(Some(frame));
        }

        Ok(None)
    }
}

/// Java `Cipher.update` for `AES/CBC/NoPadding`: keeps its state, and an incomplete block, between calls.
struct TrackCipher {
    decryptor: cbc::Decryptor<Aes128>,
    pending: Vec<u8>,
}

impl TrackCipher {
    const KEY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

    fn new(iv: &[u8]) -> Result<Self> {
        let decryptor =
            cbc::Decryptor::new_from_slices(&Self::KEY, iv).map_err(|_| anyhow!("invalid initialization vector"))?;
        Ok(Self { decryptor, pending: Vec::new() })
    }

    fn update(&mut self, data: &[u8]) -> Vec<u8> {
        self.pending.extend_from_slice(data);
        let complete = self.pending.len() - self.pending.len() % BLOCK_LENGTH as usize;
        let rest = self.pending.split_off(complete);
        let mut out = std::mem::replace(&mut self.pending, rest);
        for block in out.chunks_exact_mut(BLOCK_LENGTH as usize) {
            self.decryptor.decrypt_block_mut(GenericArray::from_mut_slice(block));
        }
        out
    }
}

#[derive(Default)]
struct At2000Decoder {
    cipher: Option<TrackCipher>,
}

fn send_request(ctx: &mut Context) -> Result<()> {
    let mut response = ByteBuf::new();
    response.write_byte(MSG_TRACK_REQUEST).write_medium(0);
    response.set_writer_index(BLOCK_LENGTH)?;
    ctx.write(response);
    Ok(())
}

fn decode_position(mut position: Position, buf: &mut ByteBuf) -> Result<Position> {
    buf.read_unsigned_short_le()?; // index
    buf.read_unsigned_short_le()?; // reserved

    position.set_valid(true);

    position.set_time(Date::from_seconds(buf.read_long_le()?));

    position.set_latitude(buf.read_float_le()? as f64)?;
    position.set_longitude(buf.read_float_le()? as f64)?;
    position.set_altitude(buf.read_float_le()? as f64);
    position.set_speed(units::knots_from_kph(buf.read_float_le()? as f64));
    position.set_course(buf.read_float_le()? as f64);

    buf.read_unsigned_int_le()?; // geozone event
    buf.read_unsigned_int_le()?; // io events
    buf.read_unsigned_int_le()?; // geozone value
    buf.read_unsigned_int_le()?; // io values
    buf.read_unsigned_short_le()?; // operator

    position.set(format!("{}1", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);
    position.set(format!("{}2", Position::PREFIX_ADC), buf.read_unsigned_short_le()?);

    position.set(Position::KEY_POWER, buf.read_unsigned_short_le()? as f64 / 1000.0);

    buf.read_unsigned_short_le()?; // cid
    position.set(Position::KEY_RSSI, buf.read_unsigned_byte()?);
    buf.read_unsigned_byte()?; // current profile

    position.set(Position::KEY_BATTERY, buf.read_unsigned_byte()?);
    position.set(format!("{}1", Position::PREFIX_TEMP), buf.read_unsigned_byte()?);
    position.set(Position::KEY_SATELLITES, buf.read_unsigned_byte()?);

    Ok(position)
}

impl ProtocolDecoder for At2000Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        if buf.get_unsigned_byte(buf.reader_index())? == 0x01 {
            buf.read_unsigned_byte()?; // codec id
        }

        let kind = buf.read_unsigned_byte()?;
        buf.read_unsigned_medium_le()?; // length
        buf.skip_bytes(BLOCK_LENGTH - 1 - 3)?;

        if kind == MSG_DEVICE_ID {
            let imei = buf.read_string(15)?;
            if ctx.device_session(&[&imei])?.is_some() {
                let mut cipher = TrackCipher::new(&buf.read_bytes(BLOCK_LENGTH)?)?;
                let data = buf.read_bytes(BLOCK_LENGTH);
                // Java keeps the cipher even if the block after the vector is missing.
                if let Ok(data) = &data {
                    cipher.update(data);
                }
                self.cipher = Some(cipher);
                data?;
            }

            send_request(ctx)?;
        } else if kind == MSG_TRACK_RESPONSE {
            let Some(session) = ctx.existing_session()? else { return Ok(None) };

            if buf.writer_index() <= BLOCK_LENGTH {
                return Ok(None); // empty message
            }

            let data = buf.read_bytes(buf.writer_index() - BLOCK_LENGTH)?;
            let cipher = self.cipher.as_mut().context("track before device id")?;
            let mut buf = ByteBuf::from(cipher.update(&data));

            let mut positions = Vec::new();
            while buf.readable_bytes() >= 63 {
                positions.push(decode_position(ctx.new_position(&session), &mut buf)?);
            }
            return Ok(Some(positions));
        }

        Ok(None)
    }
}

fleet_core::protocol_test!("at2000", |pipeline, class, _args| match class {
    "At2000FrameDecoder" => {
        pipeline.frame(At2000FrameDecoder::default());
    }
    "At2000ProtocolDecoder" => {
        pipeline.decoder(At2000Decoder::default());
    }
    other => panic!("{other}"),
});
