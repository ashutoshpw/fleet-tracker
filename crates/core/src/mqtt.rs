//! The part of MQTT 3.1.1 that trackers use: connect, subscribe, publish and their replies.

use anyhow::{Context as _, Result, bail};

use crate::buf::ByteBuf;
use crate::context::Context;
use crate::model::Position;
use crate::pipeline::Message;
use crate::session::SessionRef;

const MAX_LENGTH: i32 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum MqttMessage {
    Connect { client_id: String, username: Option<String>, password: Option<String> },
    ConnAck { accepted: bool },
    Publish { topic: String, packet_id: i32, qos: i32, payload: ByteBuf },
    PubAck { packet_id: i32 },
    Subscribe { packet_id: i32, topics: Vec<String> },
    SubAck { packet_id: i32 },
    PingRequest,
    PingResponse,
    Disconnect,
    Other(i32),
}

fn read_text(buf: &mut ByteBuf) -> Result<String> {
    let length = buf.read_unsigned_short()?;
    buf.read_utf8(length)
}

/// Takes one packet from the buffer, or returns `None` until all of it has arrived.
pub fn decode_packet(buf: &mut ByteBuf) -> Result<Option<MqttMessage>> {
    let start = buf.reader_index();
    if buf.readable_bytes() < 2 {
        return Ok(None);
    }
    let head = buf.read_unsigned_byte()?;
    let mut length = 0;
    for i in 0..4 {
        if !buf.is_readable() {
            buf.set_reader_index(start)?;
            return Ok(None);
        }
        let byte = buf.read_unsigned_byte()?;
        length |= (byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            break;
        }
        if i == 3 {
            bail!("invalid MQTT length");
        }
    }
    if length > MAX_LENGTH {
        bail!("MQTT packet is too long");
    }
    if buf.readable_bytes() < length {
        buf.set_reader_index(start)?;
        return Ok(None);
    }
    let mut body = buf.read_slice(length)?;
    let qos = head >> 1 & 3;
    Ok(Some(match head >> 4 {
        1 => {
            read_text(&mut body)?;
            body.skip_bytes(1)?;
            let flags = body.read_unsigned_byte()?;
            body.skip_bytes(2)?;
            let client_id = read_text(&mut body)?;
            if flags & 0x04 != 0 {
                read_text(&mut body)?;
                let will = body.read_unsigned_short()?;
                body.skip_bytes(will)?;
            }
            let username = if flags & 0x80 != 0 { Some(read_text(&mut body)?) } else { None };
            let password = if flags & 0x40 != 0 { Some(read_text(&mut body)?) } else { None };
            MqttMessage::Connect { client_id, username, password }
        }
        2 => MqttMessage::ConnAck { accepted: body.get_unsigned_byte(1)? == 0 },
        3 => {
            let topic = read_text(&mut body)?;
            // Without a packet ID, Netty reports -1.
            let packet_id = if qos > 0 { body.read_unsigned_short()? } else { -1 };
            let rest = body.readable_bytes();
            MqttMessage::Publish { topic, packet_id, qos, payload: body.read_slice(rest)? }
        }
        4 => MqttMessage::PubAck { packet_id: body.read_unsigned_short()? },
        8 => {
            let packet_id = body.read_unsigned_short()?;
            let mut topics = Vec::new();
            while body.is_readable() {
                topics.push(read_text(&mut body)?);
                body.skip_bytes(1)?;
            }
            MqttMessage::Subscribe { packet_id, topics }
        }
        9 => MqttMessage::SubAck { packet_id: body.read_unsigned_short()? },
        12 => MqttMessage::PingRequest,
        13 => MqttMessage::PingResponse,
        14 => MqttMessage::Disconnect,
        kind => MqttMessage::Other(kind),
    }))
}

pub fn encode_packet(message: &MqttMessage) -> Result<ByteBuf> {
    let mut body = ByteBuf::new();
    let head = match message {
        MqttMessage::ConnAck { accepted } => {
            body.write_byte(0).write_byte(if *accepted { 0 } else { 2 });
            0x20
        }
        MqttMessage::PubAck { packet_id } => {
            // A message sent without confirmation has no ID to acknowledge.
            if *packet_id <= 0 {
                return Ok(ByteBuf::new());
            }
            body.write_short(*packet_id);
            0x40
        }
        MqttMessage::SubAck { packet_id } => {
            body.write_short(*packet_id);
            0x90
        }
        MqttMessage::Publish { topic, packet_id, qos, payload } => {
            body.write_short(topic.len() as i32).write_bytes(topic.as_bytes());
            if *qos > 0 {
                body.write_short(*packet_id);
            }
            body.write_buf(payload);
            0x30 | qos << 1
        }
        MqttMessage::PingResponse => 0xd0,
        MqttMessage::PingRequest => 0xc0,
        MqttMessage::Disconnect => 0xe0,
        other => bail!("cannot send {other:?}"),
    };
    let mut out = ByteBuf::new();
    out.write_byte(head);
    let mut length = body.readable_bytes();
    loop {
        let byte = length & 0x7f;
        length >>= 7;
        out.write_byte(if length > 0 { byte | 0x80 } else { byte });
        if length == 0 {
            break;
        }
    }
    out.write_buf(&body);
    Ok(out)
}

/// Java `BaseMqttProtocolDecoder`: answers the protocol's own messages and passes each published
/// payload to `publish(ctx, session, topic, payload)`.
pub fn decode(
    ctx: &mut Context,
    message: Message,
    publish: impl FnOnce(&mut Context, &SessionRef, &str, &mut ByteBuf) -> Result<Option<Vec<Position>>>,
) -> Result<Option<Vec<Position>>> {
    let Message::Mqtt(message) = message else { return Ok(None) };
    match message {
        MqttMessage::Connect { client_id, .. } => {
            let accepted = ctx.device_session(&[&client_id])?.is_some();
            ctx.write(MqttMessage::ConnAck { accepted });
            Ok(None)
        }
        MqttMessage::Subscribe { packet_id, .. } => {
            ctx.write(MqttMessage::SubAck { packet_id });
            Ok(None)
        }
        MqttMessage::Publish { topic, packet_id, mut payload, .. } => {
            let Some(session) = ctx.existing_session()? else { return Ok(None) };
            let result = publish(ctx, &session, &topic, &mut payload).context("MQTT payload")?;
            ctx.write(MqttMessage::PubAck { packet_id });
            Ok(result)
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_survive_a_round_trip() {
        let publish = MqttMessage::Publish { topic: "a/b".into(), packet_id: 7, qos: 1, payload: ByteBuf::from("hi") };
        let mut buf = encode_packet(&publish).unwrap();
        assert_eq!(decode_packet(&mut buf).unwrap(), Some(publish));
        let mut partial = ByteBuf::from_hex("300a00").unwrap();
        assert_eq!(decode_packet(&mut partial).unwrap(), None);
        assert_eq!(partial.reader_index(), 0);
    }
}
