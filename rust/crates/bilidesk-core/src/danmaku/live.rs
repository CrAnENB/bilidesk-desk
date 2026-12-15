//! Bilibili live danmaku WebSocket protocol, ported from
//! `Helpers/LiveDanmakuProtocol.cs`: packet framing, zlib/brotli nested packets,
//! auth/heartbeat packets, `DANMU_MSG` parsing.
//!
//! Packet layout (big-endian):
//!   0..4 total length | 4..6 header length (16) | 6..8 protocol | 8..12 op | 12..16 seq

use crate::danmaku::RawDanmaku;
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const HEADER_SIZE: usize = 16;

pub const OP_HEARTBEAT: i32 = 2;
pub const OP_HEARTBEAT_REPLY: i32 = 3;
pub const OP_MESSAGE: i32 = 5;
pub const OP_AUTH: i32 = 7;
pub const OP_AUTH_REPLY: i32 = 8;

const PROTO_PLAIN: i16 = 0;
const PROTO_ZLIB: i16 = 2;
const PROTO_BROTLI: i16 = 3;

const MAX_PACKET_BYTES: usize = 8 * 1024 * 1024;
const MAX_DECODE_DEPTH: u32 = 4;
const MAX_TEXT_CHARS: usize = 100;

/// Decoded protocol packet: operation code + raw body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePacket {
    pub operation: i32,
    pub body: Vec<u8>,
}

/// Parsed live chat danmaku message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveDanmakuItem {
    pub text: String,
    pub mode: i32,
    pub color: u32,
    pub user_name: String,
    pub medal_level: i32,
    pub medal_name: String,
    pub medal_color: u32,
    pub is_admin: bool,
    pub user_level: i32,
}

impl LiveDanmakuItem {
    /// Convert to the common danmaku item used by the renderer.
    pub fn to_raw(&self) -> RawDanmaku {
        RawDanmaku::new(0.0, self.text.clone(), self.mode, self.color)
    }
}

/// Build a packet with protocol version 1 (plain JSON), used for auth & heartbeat.
pub fn build_packet(operation: i32, body: &[u8], sequence: i32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER_SIZE + body.len());
    packet.extend_from_slice(&((HEADER_SIZE + body.len()) as i32).to_be_bytes());
    packet.extend_from_slice(&(HEADER_SIZE as i16).to_be_bytes());
    packet.extend_from_slice(&1i16.to_be_bytes());
    packet.extend_from_slice(&operation.to_be_bytes());
    packet.extend_from_slice(&sequence.to_be_bytes());
    packet.extend_from_slice(body);
    packet
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

/// Auth packet; `protover` must be 3 (brotli) so the server sends brotli-encoded frames.
pub fn build_auth_packet(room_id: i64, uid: i64, token: &str, buvid: &str) -> Vec<u8> {
    let json = format!(
        "{{\"uid\":{uid},\"roomid\":{room_id},\"protover\":{PROTO_BROTLI},\"buvid\":{},\"platform\":\"web\",\"type\":2,\"key\":{}}}",
        json_string(buvid),
        json_string(token)
    );
    build_packet(OP_AUTH, json.as_bytes(), 1)
}

/// Heartbeat packet; the body is Bilibili's placeholder string.
pub fn build_heartbeat_packet() -> Vec<u8> {
    build_packet(OP_HEARTBEAT, b"[Object object]", 1)
}

fn decompress(body: &[u8], zlib: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut reader: Box<dyn Read> = if zlib {
        Box::new(ZlibDecoder::new(body))
    } else {
        Box::new(brotli::Decompressor::new(body, 4096))
    };
    // Cap decompressed size while reading to defuse decompression bombs.
    if reader
        .by_ref()
        .take(MAX_PACKET_BYTES as u64 + 1)
        .read_to_end(&mut out)
        .is_err()
    {
        return Vec::new();
    }
    if out.len() > MAX_PACKET_BYTES {
        Vec::new()
    } else {
        out
    }
}

fn decode_into(data: &[u8], output: &mut Vec<LivePacket>, depth: u32) {
    if depth > MAX_DECODE_DEPTH {
        return;
    }
    let mut offset = 0usize;
    while data.len() - offset >= HEADER_SIZE {
        let span = &data[offset..];
        let packet_len = i32::from_be_bytes(span[0..4].try_into().unwrap());
        let header_len = i16::from_be_bytes(span[4..6].try_into().unwrap());
        let protocol = i16::from_be_bytes(span[6..8].try_into().unwrap());
        let operation = i32::from_be_bytes(span[8..12].try_into().unwrap());

        if packet_len < HEADER_SIZE as i32
            || packet_len as usize > span.len()
            || packet_len as usize > MAX_PACKET_BYTES
        {
            return;
        }
        if (header_len as usize) < HEADER_SIZE || header_len > packet_len as i16 {
            return;
        }
        let body = &span[header_len as usize..packet_len as usize];

        if protocol == PROTO_ZLIB || protocol == PROTO_BROTLI {
            let decompressed = decompress(body, protocol == PROTO_ZLIB);
            if !decompressed.is_empty() {
                decode_into(&decompressed, output, depth + 1);
            }
        } else if protocol == PROTO_PLAIN || protocol == 1 {
            output.push(LivePacket {
                operation,
                body: body.to_vec(),
            });
        }
        // Unknown protocol versions are skipped (never parsed as plaintext).
        offset += packet_len as usize;
    }
}

/// Decode one WebSocket binary frame into business packets, transparently
/// decompressing zlib/brotli and nested packets.
pub fn decode(data: &[u8]) -> Vec<LivePacket> {
    let mut packets = Vec::new();
    decode_into(data, &mut packets, 0);
    packets
}

/// Parse a `DANMU_MSG` business JSON (cmd may carry a `:4:0:2:2:2:0` suffix).
pub fn try_parse_danmaku(json: &str) -> Option<LiveDanmakuItem> {
    if json.is_empty() {
        return None;
    }
    let root: serde_json::Value = serde_json::from_str(json).ok()?;
    let root = root.as_object()?;
    let cmd = root.get("cmd")?.as_str()?;
    if !cmd.starts_with("DANMU_MSG") {
        return None;
    }
    let info = root.get("info")?.as_array()?;
    if info.len() < 3 {
        return None;
    }

    let mut mode = 1i32;
    let mut color = 0xFFFFFFu32;
    if let Some(head) = info[0].as_array() {
        if head.len() > 3 {
            if let Some(m) = head[1].as_i64() {
                mode = m as i32;
            }
            if let Some(c) = head[3].as_i64() {
                if c > 0 && c <= 0xFFFFFF {
                    color = c as u32;
                }
            }
        }
    }
    // Live chat only supports the three normal modes; everything else scrolls.
    if mode != 4 && mode != 5 {
        mode = 1;
    }

    let text_raw = info[1].as_str()?;
    if text_raw.trim().is_empty() {
        return None;
    }
    let text: String = text_raw.trim().chars().take(MAX_TEXT_CHARS).collect();

    let user_info = info.get(2).and_then(|v| v.as_array());
    let user_name = user_info
        .and_then(|a| a.get(1))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let is_admin = user_info
        .and_then(|a| a.get(2))
        .and_then(|v| v.as_i64())
        .map(|v| v == 1)
        .unwrap_or(false);

    let mut medal_level = 0;
    let mut medal_name = String::new();
    let mut medal_color = 0u32;
    if let Some(medal) = info.get(3).and_then(|v| v.as_array()) {
        if medal.len() >= 5 {
            medal_level = medal[0].as_i64().unwrap_or(0) as i32;
            medal_name = medal[1].as_str().unwrap_or("").to_string();
            if let Some(c) = medal[4].as_i64() {
                if c > 0 && c <= 0xFFFFFF {
                    medal_color = c as u32;
                }
            }
        }
    }

    let user_level = info
        .get(4)
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as i32;

    Some(LiveDanmakuItem {
        text,
        mode,
        color,
        user_name,
        medal_level,
        medal_name,
        medal_color,
        is_admin,
        user_level,
    })
}

/// Parse `code` from an auth reply; -1 when the body is not a valid JSON object with numeric code.
pub fn parse_auth_code(body: &[u8]) -> i32 {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("code").and_then(|c| c.as_i64()))
        .map(|c| c as i32)
        .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn packet(operation: i32, body: &[u8], protocol: i16, sequence: i32) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&((HEADER_SIZE + body.len()) as i32).to_be_bytes());
        p.extend_from_slice(&(HEADER_SIZE as i16).to_be_bytes());
        p.extend_from_slice(&protocol.to_be_bytes());
        p.extend_from_slice(&operation.to_be_bytes());
        p.extend_from_slice(&sequence.to_be_bytes());
        p.extend_from_slice(body);
        p
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn brotli_compress(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
            writer.write_all(data).unwrap();
        }
        out
    }

    const DANMAKU_JSON: &str = r#"{"cmd":"DANMU_MSG","info":[[0,1,25,16711680,1700000000000,0,0,"",0,0,0],"前方高能",[12345,"测试用户",0,0]]}"#;

    #[test]
    fn heartbeat_packet_layout() {
        let p = build_heartbeat_packet();
        assert_eq!(i32::from_be_bytes(p[0..4].try_into().unwrap()), p.len() as i32);
        assert_eq!(i16::from_be_bytes(p[4..6].try_into().unwrap()), 16);
        assert_eq!(i16::from_be_bytes(p[6..8].try_into().unwrap()), 1);
        assert_eq!(i32::from_be_bytes(p[8..12].try_into().unwrap()), OP_HEARTBEAT);
        assert_eq!(&p[16..], b"[Object object]");
    }

    #[test]
    fn auth_packet_contains_room_key_and_protover3() {
        let p = build_auth_packet(545068, 8739477, "tok\"en", "buvid3-abc");
        assert_eq!(i32::from_be_bytes(p[8..12].try_into().unwrap()), OP_AUTH);
        let v: serde_json::Value = serde_json::from_slice(&p[16..]).unwrap();
        assert_eq!(v["roomid"], 545068);
        assert_eq!(v["uid"], 8739477);
        assert_eq!(v["protover"], 3);
        assert_eq!(v["platform"], "web");
        assert_eq!(v["type"], 2);
        assert_eq!(v["key"], "tok\"en");
        assert_eq!(v["buvid"], "buvid3-abc");
    }

    #[test]
    fn decode_single_plain_packet() {
        let p = packet(OP_MESSAGE, DANMAKU_JSON.as_bytes(), 1, 1);
        let decoded = decode(&p);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].operation, OP_MESSAGE);
        assert_eq!(decoded[0].body, DANMAKU_JSON.as_bytes());
    }

    #[test]
    fn decode_multiple_packets_in_one_frame() {
        let mut frame = packet(OP_MESSAGE, b"{\"a\":1}", 0, 1);
        frame.extend_from_slice(&packet(OP_HEARTBEAT_REPLY, b"heartbeat", 1, 2));
        let decoded = decode(&frame);
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].body, b"{\"a\":1}");
        assert_eq!(decoded[1].operation, OP_HEARTBEAT_REPLY);
    }

    #[test]
    fn decode_zlib_and_brotli_nested_packets() {
        let inner = packet(OP_MESSAGE, b"{\"cmd\":\"X\"}", 1, 1);
        let compressed = packet(OP_MESSAGE, &zlib(&inner), PROTO_ZLIB, 0);
        let decoded = decode(&compressed);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].body, b"{\"cmd\":\"X\"}");

        let inner2 = packet(OP_MESSAGE, b"{\"cmd\":\"Y\"}", 1, 1);
        let compressed2 = packet(OP_MESSAGE, &brotli_compress(&inner2), PROTO_BROTLI, 0);
        let decoded = decode(&compressed2);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].body, b"{\"cmd\":\"Y\"}");
    }

    #[test]
    fn decode_malformed_packet_does_not_panic() {
        assert!(decode(&[]).is_empty());
        let mut bad = packet(OP_MESSAGE, b"abc", 1, 1);
        bad[0..4].copy_from_slice(&9999i32.to_be_bytes());
        assert!(decode(&bad).is_empty());
        let mut bad_header = packet(OP_MESSAGE, b"abc", 1, 1);
        bad_header[4..6].copy_from_slice(&(8i16).to_be_bytes());
        assert!(decode(&bad_header).is_empty());
        // Unknown protocol version is skipped.
        assert!(decode(&packet(OP_MESSAGE, b"abc", 9, 1)).is_empty());
        // Broken compressed body is dropped.
        assert!(decode(&packet(OP_MESSAGE, b"not-zlib", PROTO_ZLIB, 1)).is_empty());
    }

    #[test]
    fn parse_danmaku_message_fields() {
        let item = try_parse_danmaku(DANMAKU_JSON).unwrap();
        assert_eq!(item.text, "前方高能");
        assert_eq!(item.mode, 1);
        assert_eq!(item.color, 0xFF0000);
        assert_eq!(item.user_name, "测试用户");
        assert!(!item.is_admin);
        assert_eq!(item.user_level, 0);
    }

    #[test]
    fn parse_danmaku_with_suffix_and_medal() {
        let json = r#"{"cmd":"DANMU_MSG:4:0:2:2:2:0","info":[[0,5,25,16777215,1,0,0,"",0,0,0],"  顶部  ",["uid","up",1,0],[21,"粉丝牌","主播",123,16711680], [9,0,0]]}"#;
        let item = try_parse_danmaku(json).unwrap();
        assert_eq!(item.text, "顶部");
        assert_eq!(item.mode, 5);
        assert_eq!(item.color, 0xFFFFFF);
        assert_eq!(item.user_name, "up");
        assert!(item.is_admin);
        assert_eq!(item.medal_level, 21);
        assert_eq!(item.medal_name, "粉丝牌");
        assert_eq!(item.medal_color, 16711680);
        assert_eq!(item.user_level, 9);
    }

    #[test]
    fn rejects_non_danmaku_and_malformed() {
        assert!(try_parse_danmaku("").is_none());
        assert!(try_parse_danmaku("not json").is_none());
        assert!(try_parse_danmaku(r#"{"cmd":"SEND_GIFT","info":[]}"#).is_none());
        assert!(try_parse_danmaku(r#"{"cmd":"DANMU_MSG","info":[[],""]}"#).is_none());
        assert!(try_parse_danmaku(r#"{"cmd":"DANMU_MSG","info":[[], "   ", []]}"#).is_none());
    }

    #[test]
    fn auth_code_parse() {
        assert_eq!(parse_auth_code(b"{\"code\":0}"), 0);
        assert_eq!(parse_auth_code(b"{\"code\":-101}"), -101);
        assert_eq!(parse_auth_code(b"{}"), -1);
        assert_eq!(parse_auth_code(b"not json"), -1);
    }
}
