// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Live video of devices as HTTP Live Streaming: MPEG-TS segments that are kept in memory.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Result, bail};
use fleet_core::context::VideoFrame;
use fleet_core::java;
use fleet_core::util::checksum;

const MAX_SEGMENTS: usize = 5;
const MAX_SEGMENT_SIZE: usize = 5 * 1024 * 1024;
const EMPTY_PLAYLIST: &str = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:5\n#EXT-X-MEDIA-SEQUENCE:0\n";

/// Streams by device and channel.
#[derive(Default)]
pub struct VideoStreams {
    streams: Mutex<HashMap<(i64, i32), DeviceStream>>,
}

impl VideoStreams {
    fn lock(&self) -> MutexGuard<'_, HashMap<(i64, i32), DeviceStream>> {
        self.streams.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add_frame(&self, frame: VideoFrame<'_>) -> Result<()> {
        self.lock().entry((frame.device_id, frame.channel)).or_default().add_frame(frame)
    }

    pub fn remove(&self, device_id: i64, channel: i32) {
        self.lock().remove(&(device_id, channel));
    }

    pub fn playlist(&self, device_id: i64, channel: i32) -> String {
        self.lock().get(&(device_id, channel)).map_or_else(|| EMPTY_PLAYLIST.to_owned(), DeviceStream::playlist)
    }

    pub fn segment(&self, device_id: i64, channel: i32, index: u32) -> Option<Arc<[u8]>> {
        self.lock().get(&(device_id, channel))?.segments.iter().find(|s| s.index == index).map(|s| s.data.clone())
    }
}

struct Segment {
    index: u32,
    data: Arc<[u8]>,
    /// Milliseconds.
    duration: i64,
}

#[derive(Default)]
struct DeviceStream {
    writer: SegmentWriter,
    segments: VecDeque<Segment>,
    current: Option<Vec<u8>>,
    next_index: u32,
    first_timestamp: i64,
    segment_timestamp: i64,
    /// Set after a segment that grew too long. The stream then stays empty until the device starts a new one.
    released: bool,
}

impl DeviceStream {
    fn add_frame(&mut self, frame: VideoFrame<'_>) -> Result<()> {
        if self.released || (self.current.is_none() && !frame.key_frame) {
            return Ok(());
        }
        if frame.key_frame && frame.timestamp > self.segment_timestamp {
            self.finish_segment(frame.timestamp);
        }
        if self.current.is_none() {
            self.segment_timestamp = frame.timestamp;
            if self.next_index == 0 {
                self.first_timestamp = frame.timestamp;
            }
        }
        let output = self.current.get_or_insert_default();
        let time = frame.timestamp.wrapping_sub(self.first_timestamp);
        self.writer.write(output, frame.data, time, frame.key_frame, frame.payload_type);
        if output.len() > MAX_SEGMENT_SIZE {
            self.released = true;
            self.current = None;
            self.segments.clear();
            bail!("video segment exceeds {MAX_SEGMENT_SIZE} bytes");
        }
        Ok(())
    }

    fn finish_segment(&mut self, timestamp: i64) {
        let Some(data) = self.current.take() else { return };
        let duration = timestamp.wrapping_sub(self.segment_timestamp);
        self.segments.push_back(Segment { index: self.next_index, data: data.into(), duration });
        self.next_index += 1;
        while self.segments.len() > MAX_SEGMENTS {
            self.segments.pop_front();
        }
    }

    fn playlist(&self) -> String {
        let Some(first) = self.segments.front() else { return EMPTY_PLAYLIST.to_owned() };
        let mut text =
            format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:5\n#EXT-X-MEDIA-SEQUENCE:{}\n", first.index);
        for segment in &self.segments {
            let seconds = java::double_to_string(segment.duration as f64 / 1000.0);
            let _ = write!(text, "#EXTINF:{seconds},\n{}.ts\n", segment.index);
        }
        text
    }
}

const TS_PACKET_SIZE: usize = 188;
const PMT_PID: u16 = 0x1000;
const VIDEO_PID: u16 = 0x0100;
const STREAM_TYPE_H264: u8 = 0x1B;
const STREAM_TYPE_H265: u8 = 0x24;

/// Wraps video frames in MPEG transport stream packets.
#[derive(Default)]
struct SegmentWriter {
    pat_counter: u8,
    pmt_counter: u8,
    video_counter: u8,
}

fn next(counter: &mut u8) -> u8 {
    let value = *counter & 0x0F;
    *counter = counter.wrapping_add(1);
    value
}

fn put_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_be_bytes());
}

impl SegmentWriter {
    /// `pts` is in milliseconds.
    fn write(&mut self, output: &mut Vec<u8>, data: &[u8], pts: i64, key_frame: bool, payload_type: i32) {
        let h265 = payload_type == 99;
        if key_frame {
            self.write_pat(output);
            self.write_pmt(output, h265);
        }
        let pts90k = pts.wrapping_mul(90);
        self.write_packets(output, &create_pes(data, pts90k, h265), key_frame, pts90k);
    }

    fn write_pat(&mut self, output: &mut Vec<u8>) {
        let start = output.len();
        output.extend_from_slice(&[0x47, 0x40, 0x00, 0x10 | next(&mut self.pat_counter), 0x00]);
        let table = output.len();
        output.push(0x00); // table id
        put_u16(output, 0xB00D); // section length 13
        put_u16(output, 0x0001); // transport stream id
        output.extend_from_slice(&[0xC1, 0x00, 0x00]); // current version, sections 0 to 0
        put_u16(output, 0x0001); // program number
        put_u16(output, 0xE000 | PMT_PID);
        finish_table(output, start, table);
    }

    fn write_pmt(&mut self, output: &mut Vec<u8>, h265: bool) {
        let start = output.len();
        output.push(0x47);
        put_u16(output, 0x4000 | PMT_PID);
        output.extend_from_slice(&[0x10 | next(&mut self.pmt_counter), 0x00]);
        let table = output.len();
        output.push(0x02); // table id
        put_u16(output, 0xB012); // section length 18
        put_u16(output, 0x0001); // program number
        output.extend_from_slice(&[0xC1, 0x00, 0x00]);
        put_u16(output, 0xE000 | VIDEO_PID); // the video carries the clock
        put_u16(output, 0xF000);
        output.push(if h265 { STREAM_TYPE_H265 } else { STREAM_TYPE_H264 });
        put_u16(output, 0xE000 | VIDEO_PID);
        put_u16(output, 0xF000);
        finish_table(output, start, table);
    }

    fn write_packets(&mut self, output: &mut Vec<u8>, pes: &[u8], key_frame: bool, pts90k: i64) {
        let mut offset = 0;
        while offset < pes.len() {
            let start = output.len();
            let first = offset == 0;
            output.push(0x47);
            put_u16(output, VIDEO_PID | if first { 0x4000 } else { 0 });
            let counter = next(&mut self.video_counter);
            let remaining = pes.len() - offset;
            let available = TS_PACKET_SIZE - 4;

            if first && key_frame {
                // Adaptation field with the clock and the random access mark.
                output.extend_from_slice(&[0x30 | counter, 0x07, 0x50]);
                output.extend_from_slice(&[25, 17, 9, 1].map(|shift| (pts90k >> shift) as u8));
                output.extend_from_slice(&[(((pts90k & 1) << 7) | 0x7E) as u8, 0x00]);
            } else if remaining < available {
                output.push(0x30 | counter);
                let stuffing = available - remaining;
                output.push((stuffing - 1) as u8);
                if stuffing > 1 {
                    output.push(0x00);
                    output.resize(output.len() + stuffing - 2, 0xFF);
                }
            } else {
                output.push(0x10 | counter);
            }

            let size = remaining.min(TS_PACKET_SIZE - (output.len() - start));
            output.extend_from_slice(&pes[offset..offset + size]);
            output.resize(start + TS_PACKET_SIZE, 0xFF);
            offset += size;
        }
    }
}

/// Adds the checksum of a table and fills its packet.
fn finish_table(output: &mut Vec<u8>, start: usize, table: usize) {
    let checksum = checksum::crc32(checksum::CRC32_MPEG2, &output[table..]);
    output.extend_from_slice(&(checksum as u32).to_be_bytes());
    output.resize(start + TS_PACKET_SIZE, 0xFF);
}

fn create_pes(data: &[u8], pts90k: i64, h265: bool) -> Vec<u8> {
    // Access unit delimiter, which marks the start of a frame.
    let delimiter: &[u8] = if h265 { &[0, 0, 0, 1, 0x46, 0x01, 0x50] } else { &[0, 0, 0, 1, 0x09, 0xF0] };
    let mut pes = Vec::with_capacity(data.len() + 32);
    pes.extend_from_slice(&[0x00, 0x00, 0x01, 0xE0]);
    let length = data.len() + 8 + delimiter.len();
    put_u16(&mut pes, u16::try_from(length).unwrap_or(0));
    pes.extend_from_slice(&[0x80, 0x80, 0x05]);
    pes.extend_from_slice(&[
        0x21 | ((pts90k >> 29) & 0x0E) as u8,
        (pts90k >> 22) as u8,
        0x01 | ((pts90k >> 14) & 0xFE) as u8,
        (pts90k >> 7) as u8,
        0x01 | ((pts90k << 1) & 0xFE) as u8,
    ]);
    pes.extend_from_slice(delimiter);
    pes.extend_from_slice(data);
    pes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(data: &[u8], timestamp: i64, key_frame: bool) -> VideoFrame<'_> {
        VideoFrame { device_id: 1, channel: 2, payload_type: 98, timestamp, key_frame, data }
    }

    #[test]
    fn cuts_segments_at_key_frames() {
        let streams = VideoStreams::default();
        assert_eq!(streams.playlist(1, 2), EMPTY_PLAYLIST);
        streams.add_frame(frame(&[1; 10], 500, false)).unwrap();
        assert_eq!(streams.playlist(1, 2), EMPTY_PLAYLIST);
        for index in 0..8 {
            streams.add_frame(frame(&[1; 1000], 1000 + index * 2000, true)).unwrap();
            streams.add_frame(frame(&[2; 100], 2000 + index * 2000, false)).unwrap();
        }
        let playlist = streams.playlist(1, 2);
        assert!(playlist.contains("#EXT-X-MEDIA-SEQUENCE:2\n#EXTINF:2.0,\n2.ts\n"), "{playlist}");
        assert!(playlist.ends_with("6.ts\n"));
        assert!(streams.segment(1, 2, 1).is_none());
        let segment = streams.segment(1, 2, 2).unwrap();
        assert_eq!(segment.len() % TS_PACKET_SIZE, 0);
        assert!(segment.chunks(TS_PACKET_SIZE).all(|packet| packet[0] == 0x47));
        streams.remove(1, 2);
        assert_eq!(streams.playlist(1, 2), EMPTY_PLAYLIST);
    }

    #[test]
    fn drops_a_stream_that_never_sends_key_frames() {
        let streams = VideoStreams::default();
        streams.add_frame(frame(&[0; 100], 1000, true)).unwrap();
        assert!(streams.add_frame(frame(&vec![0; MAX_SEGMENT_SIZE], 2000, false)).is_err());
        streams.add_frame(frame(&[0; 100], 3000, true)).unwrap();
        streams.add_frame(frame(&[0; 100], 4000, true)).unwrap();
        assert_eq!(streams.playlist(1, 2), EMPTY_PLAYLIST);
    }

    /// The same table as other tools write for these settings, with its well-known checksum.
    #[test]
    fn writes_the_tables() {
        let mut output = Vec::new();
        SegmentWriter::default().write_pat(&mut output);
        assert_eq!(hex::encode(&output[..21]), "474000100000b00d0001c100000001f0002ab104b2");
        assert!(output[21..].iter().all(|b| *b == 0xFF));
    }
}
