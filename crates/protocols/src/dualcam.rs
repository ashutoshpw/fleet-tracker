// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2021 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("dualcam").tcp(|pipeline, _config| {
        pipeline.frame(DualcamFrameDecoder).decoder(DualcamDecoder::default());
    })
}

const MESSAGE_MINIMUM_LENGTH: i32 = 4;

struct DualcamFrameDecoder;

impl FrameDecoder for DualcamFrameDecoder {
    fn decode(&mut self, _ctx: &mut Context, buf: &mut ByteBuf) -> Result<Option<ByteBuf>> {
        if buf.readable_bytes() < MESSAGE_MINIMUM_LENGTH {
            return Ok(None);
        }
        let start = buf.reader_index();
        let length = if buf.get_unsigned_short(start)? == 0 { 16 } else { 4 + buf.get_unsigned_short(start + 2)? };
        if buf.readable_bytes() >= length { buf.read_slice(length).map(Some) } else { Ok(None) }
    }

    fn max_frame_length(&self) -> i32 {
        MAX_FRAME_LENGTH_LARGE
    }
}

const MSG_INIT: i32 = 0;
const MSG_START: i32 = 1;
const MSG_RESUME: i32 = 2;
const MSG_DATA: i32 = 4;
const MSG_COMPLETE: i32 = 5;
const MSG_FILE_REQUEST: i32 = 8;
const MSG_INIT_REQUEST: i32 = 9;
const MSG_PATH_REQUEST: i32 = 0x000C;
const MSG_PATH_RESPONSE: i32 = 0x000D;

#[derive(Default)]
struct DualcamDecoder {
    unique_id: String,
    data_size: i32,
    data_current: i32,
    video: bool,
}

impl ProtocolDecoder for DualcamDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let mut buf = message.into_binary()?;

        let kind = buf.read_unsigned_short()?;

        if kind != MSG_INIT && ctx.media_device_session(&[])?.is_none() {
            return Ok(None);
        }

        match kind {
            MSG_INIT => self.decode_init(ctx, &mut buf)?,
            MSG_START => {
                buf.read_unsigned_short()?; // length
                self.data_size = buf.read_int()?;
                self.data_current = if self.is_packet_data() { 1 } else { 0 };
                ctx.new_media_buffer();
                let mut response = ByteBuf::new();
                response.write_short(MSG_RESUME).write_short(4).write_int(self.data_current);
                ctx.write(response);
            }
            MSG_DATA => {
                let length = buf.read_unsigned_short()? - 2;
                ctx.append_media(&buf.read_bytes(length)?)?;
                let finished = if self.is_packet_data() {
                    let finished = self.data_current == self.data_size;
                    self.data_current += 1;
                    finished
                } else {
                    self.data_current += length;
                    self.data_current == self.data_size
                };
                if finished {
                    return self.complete_media(ctx);
                }
            }
            MSG_COMPLETE => {
                if ctx.media_buffer().is_some() {
                    return self.complete_media(ctx);
                }
            }
            MSG_PATH_RESPONSE => {
                let length = buf.read_unsigned_short()?;
                let file = buf.read_string(length)?;
                ctx.write(file_request(&file));
            }
            _ => {}
        }

        Ok(None)
    }

    fn sends_queued_commands(&self) -> bool {
        true
    }
}

fn file_request(file: &str) -> ByteBuf {
    let mut request = ByteBuf::new();
    request.write_short(MSG_FILE_REQUEST).write_short(java::len(file)).write_string(file);
    request
}

impl DualcamDecoder {
    /// Whether progress is counted in packets instead of bytes.
    fn is_packet_data(&self) -> bool {
        self.data_size < 8192
    }

    fn decode_init(&mut self, ctx: &mut Context, buf: &mut ByteBuf) -> Result<()> {
        buf.read_unsigned_short()?; // protocol id
        self.unique_id = buf.read_long()?.to_string();
        if ctx.media_device_session(&[&self.unique_id])?.is_none() {
            return Ok(());
        }
        let settings = buf.read_unsigned_int()?;
        if !ctx.has_channel() {
            return Ok(());
        }
        let mut response = ByteBuf::new();
        if bits::check(settings, 25) {
            response.write_short(MSG_PATH_REQUEST).write_short(2).write_short(0);
        } else if bits::between_long(settings, 26, 30) > 0 {
            let file = if bits::check(settings, 26) {
                "%photof"
            } else if bits::check(settings, 27) {
                "%photor"
            } else if bits::check(settings, 28) {
                "%videof"
            } else {
                "%videor"
            };
            self.video = file.starts_with("%video");
            response = file_request(file);
        } else {
            response.write_short(MSG_INIT);
        }
        ctx.write(response);
        Ok(())
    }

    fn complete_media(&self, ctx: &mut Context) -> Decoded {
        let session = ctx.media_device_session(&[])?.context("no device")?;
        let mut position = ctx.new_position(&session);
        ctx.last_location(&mut position, None);
        if self.video {
            position.set(Position::KEY_VIDEO, ctx.write_media_buffer(&self.unique_id, "h265")?);
        } else {
            position.set(Position::KEY_IMAGE, ctx.write_media_buffer(&self.unique_id, "jpg")?);
        }
        let mut response = ByteBuf::new();
        response.write_short(MSG_INIT_REQUEST);
        ctx.write(response);
        Ok(Some(vec![position]))
    }
}

fleet_core::protocol_test!("dualcam", |pipeline, class, _args| match class {
    "DualcamFrameDecoder" => {
        pipeline.frame(DualcamFrameDecoder);
    }
    "DualcamProtocolDecoder" => {
        pipeline.decoder(DualcamDecoder::default());
    }
    other => panic!("{other}"),
});
