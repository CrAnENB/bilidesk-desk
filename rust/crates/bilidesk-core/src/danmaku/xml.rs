//! Bilibili-compatible danmaku XML writer/parser (ported from `Helpers/DanmakuXml.cs`).
//! XML (not protobuf) is stored next to downloads so external players can read it.

use super::RawDanmaku;
use quick_xml::events::Event;
use quick_xml::Reader;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><i><chatserver>chat.bilibili.com</chatserver><chatid>0</chatid><mission>0</mission><maxlimit>99999</maxlimit><state>0</state><real_name>0</real_name><source>k-v</source>";

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Serialize danmaku to the Bilibili-compatible XML document.
/// Items with empty text are skipped; mode is clamped to 1..=9; colour 0 → white.
pub fn write<'a, I: IntoIterator<Item = &'a RawDanmaku>>(danmaku: I) -> String {
    let mut out = String::from(HEADER);
    for item in danmaku {
        if item.text.is_empty() {
            continue;
        }
        let time = if item.time.is_finite() { item.time.max(0.0) } else { 0.0 };
        let mode = if (1..=9).contains(&item.mode) { item.mode } else { 1 };
        let color = if item.color == 0 { 0xFFFFFF } else { item.color };
        out.push_str(&format!(
            "<d p=\"{time:.3},1,{mode},{color},0,0,0,0\">{}</d>",
            escape_xml(&item.text)
        ));
    }
    out.push_str("</i>");
    out
}

fn parse_p_attr(attr: &str) -> Option<RawDanmaku> {
    let parts: Vec<&str> = attr.split(',').collect();
    if parts.len() < 4 {
        return None;
    }
    let time: f64 = parts[0].trim().parse().ok()?;
    let _font_size: i32 = parts[1].trim().parse().ok()?;
    let mode: i32 = parts[2].trim().parse().ok()?;
    let color: u32 = parts[3].trim().parse().ok()?;
    Some(RawDanmaku {
        time: time.max(0.0),
        text: String::new(),
        mode,
        color,
    })
}

/// Parse a danmaku XML document. Bad entries are skipped; malformed XML yields an
/// empty list. Result is sorted by time ascending.
pub fn parse(xml: &str) -> Vec<RawDanmaku> {
    if xml.trim().is_empty() {
        return Vec::new();
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut result: Vec<RawDanmaku> = Vec::new();
    let mut current: Option<RawDanmaku> = None;
    let mut inside_d = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"d" => {
                let mut item = None;
                for attr in e.attributes() {
                    let Ok(attr) = attr else { continue };
                    if attr.key.as_ref() == b"p" {
                        if let Ok(value) = attr.unescape_value() {
                            item = parse_p_attr(&value);
                        }
                    }
                }
                current = item;
                inside_d = current.is_some();
            }
            Ok(Event::Text(e)) if inside_d => {
                if let Some(item) = current.as_mut() {
                    if let Ok(text) = e.unescape() {
                        item.text.push_str(&text);
                    }
                }
            }
            Ok(Event::CData(e)) if inside_d => {
                if let Some(item) = current.as_mut() {
                    item.text.push_str(&String::from_utf8_lossy(&e));
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"d" && inside_d => {
                if let Some(item) = current.take() {
                    if !item.text.trim().is_empty() {
                        result.push(item);
                    }
                }
                inside_d = false;
            }
            Ok(Event::Eof) => break,
            Err(_) => return Vec::new(),
            _ => {}
        }
    }
    let _ = &unescape_xml; // text unescaping is handled by quick-xml
    result.sort_by(|a, b| a.time.total_cmp(&b.time));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_round_trip_preserves_time_mode_color() {
        let source = vec![
            RawDanmaku::new(1.234, "第一条", 1, 0xFF0000),
            RawDanmaku::new(9.5, "顶部弹幕", 5, 0xFFFFFF),
        ];
        let xml = write(source.iter());
        let parsed = parse(&xml);
        assert_eq!(parsed.len(), 2);
        assert!((parsed[0].time - 1.234).abs() < 1e-9);
        assert_eq!(parsed[0].text, "第一条");
        assert_eq!(parsed[0].mode, 1);
        assert_eq!(parsed[0].color, 0xFF0000);
        assert_eq!(parsed[1].mode, 5);
        assert_eq!(parsed[1].time, 9.5);
    }

    #[test]
    fn special_chars_are_escaped_and_read_back() {
        let text = "<script> & \"引号\" '单引号'";
        let xml = write([RawDanmaku::new(1.0, text, 1, 0xFFFFFF)].iter());
        let parsed = parse(&xml);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].text, text);
        assert!(!xml.contains("<script>"));
    }

    #[test]
    fn xml_skips_empty_and_normalizes_mode_color() {
        let xml = write(
            [
                RawDanmaku::new(-5.0, "neg", 99, 0),
                RawDanmaku::new(2.0, "", 1, 0xFFFFFF),
            ]
            .iter(),
        );
        assert_eq!(xml.matches("<d p=").count(), 1);
        assert!(xml.contains("<d p=\"0.000,1,1,16777215,0,0,0,0\">neg</d>"));
    }

    #[test]
    fn xml_parse_bad_input_returns_empty_or_skips_bad() {
        assert!(parse("").is_empty());
        assert!(parse("not xml <<<").is_empty());
        let good = "<i><d p=\"3.5,1,1,16777215,0,0,0,0\">b</d><d p=\"1.0,1,4,255,0,0,0,0\">a</d><d p=\"bad\">x</d></i>";
        let parsed = parse(good);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].text, "a");
        assert_eq!(parsed[0].mode, 4);
        assert_eq!(parsed[1].text, "b");
    }
}
