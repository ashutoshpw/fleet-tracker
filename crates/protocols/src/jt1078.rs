// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use std::collections::HashSet;

use fleet_core::context::VideoFrame;
use fleet_core::prelude::*;

use crate::jt808;

pub fn protocol() -> Protocol {
    Protocol::new("jt1078").tcp(|pipeline, _config| {
        pipeline.frame(Jt1078FrameDecoder).decoder(Jt1078Decoder::default());
    })
}

struct Jt1078FrameDecoder;

impl FrameDecoder for Jt1078FrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < 34 {
            return Ok(None);
        }

        let start_index = buf.reader_index();
        let id_length = if buf.get_unsigned_short(start_index + 8)? == 0 { 10 } else { 6 };
        let mut index = start_index + 9 + id_length; // skip header

        let kind = bits::from(buf.get_unsigned_byte(index)?, 4);
        index += 1 + 8; // data type + timestamp

        if kind <= 2 {
            index += 4; // i-frame interval + frame interval
        }

        if buf.readable_bytes() < index - start_index + 2 {
            return Ok(None);
        }

        let body_length = buf.get_unsigned_short(index)?;
        index += 2;

        let length = index - start_index + body_length;
        if buf.readable_bytes() < length {
            return Ok(None);
        }

        buf.read_slice(length).map(Some)
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

const MAX_FRAME_SIZE: i32 = 10 * 1024 * 1024;

/// Position of a packet's data within a video frame.
const PACKET_WHOLE: i32 = 0;
const PACKET_FIRST: i32 = 1;
const PACKET_LAST: i32 = 2;
const PACKET_MIDDLE: i32 = 3;

/// A video frame that arrives in several packets.
struct PartialFrame {
    data: ByteBuf,
    data_type: i32,
    timestamp: i64,
    payload_type: i32,
}

#[derive(Default)]
struct Jt1078Decoder {
    frame: Option<PartialFrame>,
    streams: HashSet<(i64, i32)>,
}

impl ProtocolDecoder for Jt1078Decoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        buf.read_unsigned_int()?; // header
        buf.read_unsigned_byte()?; // V/P/X/CC
        let payload_type = buf.read_unsigned_byte()? & 0x7F; // M/PT
        buf.read_unsigned_short()?; // index

        let id_length = if buf.get_unsigned_short(buf.reader_index())? == 0 { 10 } else { 6 };
        let unique_id = jt808::decode_id(&buf.read_slice(id_length)?)?;
        let channel = buf.read_unsigned_byte()?;
        let raw_type = buf.read_unsigned_byte()?;
        let data_type = bits::from(raw_type, 4);
        let packet = bits::to(raw_type, 4);
        let timestamp = buf.read_long()?;

        if data_type <= 2 {
            buf.skip_bytes(4)?; // i-frame interval + frame interval
        }

        let body_length = buf.read_unsigned_short()?;

        if body_length == 0 || data_type > 2 {
            return Ok(None);
        }

        let Some(session) = ctx.media_device_session(&[&unique_id])? else { return Ok(None) };

        let device_id = session.device_id;
        self.streams.insert((device_id, channel));

        let body = buf.read_slice(body_length)?;

        match packet {
            PACKET_WHOLE => {
                let frame = PartialFrame { data: body, data_type, timestamp, payload_type };
                send_frame(ctx, device_id, channel, &frame)?;
            }
            PACKET_FIRST => self.frame = Some(PartialFrame { data: body, data_type, timestamp, payload_type }),
            PACKET_MIDDLE | PACKET_LAST => {
                if let Some(frame) = &mut self.frame {
                    if body_length > MAX_FRAME_SIZE - frame.data.readable_bytes() {
                        ctx.close();
                        bail!("video frame exceeds {MAX_FRAME_SIZE} bytes");
                    }
                    frame.data.write_buf(&body);
                    if packet == PACKET_LAST
                        && let Some(frame) = self.frame.take()
                    {
                        send_frame(ctx, device_id, channel, &frame)?;
                    }
                }
            }
            _ => {}
        }

        Ok(None)
    }

    fn sends_queued_commands(&self) -> bool {
        true
    }

    fn closed(&mut self, ctx: &mut Context) {
        for (device_id, channel) in self.streams.drain() {
            ctx.video_end(device_id, channel);
        }
        self.frame = None;
    }
}

/// The server refuses a frame when a video segment grows too long, which ends the connection.
fn send_frame(ctx: &mut Context, device_id: i64, channel: i32, frame: &PartialFrame) -> Result<()> {
    let result = ctx.video_frame(VideoFrame {
        device_id,
        channel,
        payload_type: frame.payload_type,
        timestamp: frame.timestamp,
        key_frame: frame.data_type == 0,
        data: frame.data.as_slice(),
    });
    if result.is_err() {
        ctx.close();
    }
    result
}

// Traccar has no tests for the decoder, so the vectors only cover frames.
fleet_core::protocol_test!("jt1078", |pipeline, class, _args| match class {
    "Jt1078FrameDecoder" => {
        pipeline.frame(Jt1078FrameDecoder);
    }
    other => panic!("{other}"),
});
