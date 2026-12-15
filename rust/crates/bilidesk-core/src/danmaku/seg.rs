//! Protobuf reader for `DmSegMobileReply` (`/x/v2/dm/web/seg.so`), ported from
//! `Helpers/DanmakuParser.cs`. Only varint / 64-bit / length-delimited / 32-bit wire
//! types are needed; no protobuf crate is pulled in.

use super::RawDanmaku;

const WIRE_VARINT: u32 = 0;
const WIRE_64: u32 = 1;
const WIRE_LEN: u32 = 2;
const WIRE_32: u32 = 5;

struct ProtoReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ProtoReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn eof(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_varint(&mut self) -> Result<u64, ()> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        loop {
            let b = *self.buf.get(self.pos).ok_or(())?;
            self.pos += 1;
            result |= ((b & 0x7F) as u64) << shift;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 63 {
                return Err(());
            }
        }
        Ok(result)
    }

    fn read_tag(&mut self) -> Result<Option<(u32, u32)>, ()> {
        if self.eof() {
            return Ok(None);
        }
        let tag = self.read_varint()?;
        Ok(Some(((tag >> 3) as u32, (tag & 0x7) as u32)))
    }

    fn advance(&mut self, n: usize) -> Result<(), ()> {
        self.pos = self.pos.checked_add(n).ok_or(())?;
        if self.pos > self.buf.len() {
            return Err(());
        }
        Ok(())
    }

    fn skip(&mut self, wire: u32) -> Result<(), ()> {
        match wire {
            WIRE_VARINT => {
                self.read_varint()?;
                Ok(())
            }
            WIRE_64 => self.advance(8),
            WIRE_LEN => {
                let len = self.read_varint()? as usize;
                self.advance(len)
            }
            WIRE_32 => self.advance(4),
            _ => Err(()),
        }
    }

    fn read_int32(&mut self, wire: u32) -> Result<i32, ()> {
        if wire != WIRE_VARINT {
            self.skip(wire)?;
            return Ok(0);
        }
        Ok(self.read_varint()? as i32)
    }

    fn read_uint32(&mut self, wire: u32) -> Result<u32, ()> {
        if wire != WIRE_VARINT {
            self.skip(wire)?;
            return Ok(0);
        }
        Ok(self.read_varint()? as u32)
    }

    fn read_bytes(&mut self, wire: u32) -> Result<Option<&'a [u8]>, ()> {
        if wire != WIRE_LEN {
            self.skip(wire)?;
            return Ok(None);
        }
        let len = self.read_varint()? as usize;
        let end = self.pos.checked_add(len).ok_or(())?;
        if end > self.buf.len() {
            return Err(());
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(Some(slice))
    }

    fn read_string(&mut self, wire: u32) -> Result<String, ()> {
        match self.read_bytes(wire)? {
            Some(bytes) if !bytes.is_empty() => Ok(String::from_utf8_lossy(bytes).into_owned()),
            _ => Ok(String::new()),
        }
    }
}

fn parse_elem(bytes: &[u8]) -> Result<RawDanmaku, ()> {
    let mut progress_ms: i32 = 0;
    let mut mode: i32 = 1;
    let mut content = String::new();
    let mut color: u32 = 0xFFFFFF;

    let mut reader = ProtoReader::new(bytes);
    while let Some((field, wire)) = reader.read_tag()? {
        match field {
            2 => progress_ms = reader.read_int32(wire)?,
            3 => mode = reader.read_int32(wire)?,
            5 => color = reader.read_uint32(wire)?,
            7 => content = reader.read_string(wire)?,
            _ => reader.skip(wire)?,
        }
    }

    if mode == 6 {
        mode = 1;
    }
    if color > 0xFFFFFF {
        color = 0xFFFFFF;
    }
    Ok(RawDanmaku {
        time: progress_ms as f64 / 1000.0,
        text: content,
        mode,
        color,
    })
}

/// Parse a `DmSegMobileReply` payload. Truncated/corrupt input returns the items
/// decoded so far; empty content items are dropped. `max_count` caps the result.
pub fn parse_seg_reply(data: &[u8], max_count: usize) -> Vec<RawDanmaku> {
    let mut list = Vec::new();
    if data.is_empty() {
        return list;
    }
    let mut reader = ProtoReader::new(data);
    loop {
        match reader.read_tag() {
            Ok(Some((1, WIRE_LEN))) => {
                if list.len() >= max_count {
                    break;
                }
                match reader.read_bytes(WIRE_LEN) {
                    Ok(Some(elem_bytes)) => match parse_elem(elem_bytes) {
                        Ok(elem) => {
                            if !elem.text.is_empty() {
                                list.push(elem);
                            }
                        }
                        Err(()) => break,
                    },
                    Ok(None) => {}
                    Err(()) => break,
                }
            }
            Ok(Some((_, wire))) => {
                if reader.skip(wire).is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(()) => break,
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal protobuf writer used only by tests, so expectations do not depend on
    // the production decoder.
    fn varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn field_varint(field: u32, v: u64, out: &mut Vec<u8>) {
        varint(((field << 3) | 0) as u64, out);
        varint(v, out);
    }

    fn field_bytes(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
        varint(((field << 3) | 2) as u64, out);
        varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    fn elem(progress_ms: u64, mode: u64, color: u64, content: &str) -> Vec<u8> {
        let mut e = Vec::new();
        field_varint(1, 123456, &mut e);
        field_varint(2, progress_ms, &mut e);
        field_varint(3, mode, &mut e);
        field_varint(4, 25, &mut e);
        field_varint(5, color, &mut e);
        field_bytes(6, b"deadbeef", &mut e);
        field_bytes(7, content.as_bytes(), &mut e);
        field_varint(8, 1700000000, &mut e);
        e
    }

    fn reply(elems: &[Vec<u8>]) -> Vec<u8> {
        let mut r = Vec::new();
        for e in elems {
            field_bytes(1, e, &mut r);
        }
        r
    }

    #[test]
    fn parses_basic_reply() {
        let data = reply(&[
            elem(1500, 1, 0xFFFFFF, "hello"),
            elem(250, 4, 0xFF0000, "bottom"),
            elem(9999, 5, 0x00FF00, "top"),
        ]);
        let list = parse_seg_reply(&data, usize::MAX);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0], RawDanmaku::new(1.5, "hello", 1, 0xFFFFFF));
        assert_eq!(list[1], RawDanmaku::new(0.25, "bottom", 4, 0xFF0000));
        assert_eq!(list[2], RawDanmaku::new(9.999, "top", 5, 0x00FF00));
    }

    #[test]
    fn normalizes_mode_6_and_invalid_color() {
        let data = reply(&[
            elem(1000, 6, 255255255, "reverse"),
            elem(2000, 1, 0, "zero"),
        ]);
        let list = parse_seg_reply(&data, usize::MAX);
        assert_eq!(list[0].mode, 1);
        assert_eq!(list[0].color, 0xFFFFFF);
        assert_eq!(list[1].color, 0);
    }

    #[test]
    fn skips_empty_and_limits_count() {
        let data = reply(&[
            elem(1000, 1, 0xFFFFFF, ""),
            elem(2000, 1, 0xFFFFFF, "a"),
            elem(3000, 1, 0xFFFFFF, "b"),
            elem(4000, 1, 0xFFFFFF, "c"),
        ]);
        let all = parse_seg_reply(&data, usize::MAX);
        assert_eq!(all.iter().map(|d| d.text.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c"]);
        let limited = parse_seg_reply(&data, 2);
        assert_eq!(limited.len(), 2);
        assert_eq!(limited[1].text, "b");
    }

    #[test]
    fn unknown_fields_and_truncated_data_do_not_panic() {
        let mut e = elem(1000, 1, 0xFFFFFF, "ok");
        field_varint(99, 42, &mut e);
        field_bytes(100, b"junk", &mut e);
        let data = reply(&[e.clone(), elem(2000, 1, 0xFFFFFF, "second")]);
        assert_eq!(parse_seg_reply(&data, usize::MAX).len(), 2);

        // Truncated in the middle of the second element: keep the first.
        let truncated = &data[..data.len() - 5];
        let list = parse_seg_reply(truncated, usize::MAX);
        assert!(!list.is_empty());
        assert_eq!(list[0].text, "ok");

        assert!(parse_seg_reply(&[], usize::MAX).is_empty());
        assert!(parse_seg_reply(&[0xFF, 0xFF, 0xFF], usize::MAX).is_empty());
    }
}
