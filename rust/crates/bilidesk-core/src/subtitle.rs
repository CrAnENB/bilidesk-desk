//! Video subtitles (CC / AI): track parsing, cue selection, SRT import/export.
//! Ported from `Models/SubtitleModels.cs` and `Helpers/SubtitleExport.cs`.
//!
//! Key behaviour preserved:
//! - `subtitle_url` (v1, plain + auth_key) is preferred; `subtitle_url_v2` is only a
//!   fallback and must look like a legitimate URL (v2 obfuscated paths return HTTP 400).
//! - Protocol-relative URLs (`//...`) are completed with `https:`.
//! - Tracks are deduplicated by `(id, url)` preserving order; empty URLs are dropped.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One subtitle track from `player/wbi/v2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub id: String,
    pub lan: String,
    pub lan_doc: String,
    pub is_ai: bool,
    pub url: String,
}

fn has_visible_text(s: &str) -> bool {
    s.chars().any(|c| {
        if c.is_whitespace() || c.is_control() {
            return false;
        }
        // Approximate Unicode Cf (format) characters: zero-width, bidi controls, BOM.
        let u = c as u32;
        !matches!(u, 0x00AD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFEFF)
    })
}

impl SubtitleTrack {
    /// Display name for the track picker: `lan_doc` → `lan` → "未知字幕", and append
    /// " · AI" for AI tracks unless the name already contains "AI".
    pub fn display_name(&self) -> String {
        let name = if has_visible_text(&self.lan_doc) {
            self.lan_doc.trim().to_string()
        } else if has_visible_text(&self.lan) {
            self.lan.trim().to_string()
        } else {
            "未知字幕".to_string()
        };
        if self.is_ai && !name.contains("AI") {
            format!("{name} · AI")
        } else {
            name
        }
    }
}

/// One subtitle cue; times are milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub from_ms: i64,
    pub to_ms: i64,
    pub content: String,
}

fn get_str(e: &Value, name: &str) -> String {
    match e.get(name) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn get_f64(e: &Value, name: &str) -> f64 {
    e.get(name).and_then(Value::as_f64).unwrap_or(0.0)
}

fn is_plausible_subtitle_url(url: &str) -> bool {
    let Ok(uri) = url::Url::parse(url) else {
        return false;
    };
    if uri.host_str().unwrap_or("").is_empty() {
        return false;
    }
    uri.as_str()
        .chars()
        .all(|c| !((c as u32) < 0x20 && c != '\n'))
}

fn pick_url(e: &Value) -> String {
    for name in ["subtitle_url", "subtitle_url_v2"] {
        let raw = get_str(e, name);
        if raw.is_empty() || raw == "/" {
            continue;
        }
        let url = if let Some(rest) = raw.strip_prefix("//") {
            format!("https://{rest}")
        } else {
            raw
        };
        if is_plausible_subtitle_url(&url) {
            return url;
        }
    }
    String::new()
}

/// Parse subtitle tracks from the `data` object of `player/wbi/v2`.
/// Sets `need_login` from `need_login_subtitle` (tracks may exist but require login).
pub fn parse_tracks(data: &Value, need_login: &mut bool) -> Vec<SubtitleTrack> {
    *need_login = data
        .get("need_login_subtitle")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut list = Vec::new();
    let Some(arr) = data
        .get("subtitle")
        .and_then(|s| s.get("subtitles"))
        .and_then(Value::as_array)
    else {
        return list;
    };
    for e in arr {
        let url = pick_url(e);
        if url.is_empty() {
            continue;
        }
        let lan = get_str(e, "lan");
        let id = match get_str(e, "id_str") {
            s if !s.is_empty() => s,
            _ => get_str(e, "id"),
        };
        let track = SubtitleTrack {
            id,
            is_ai: lan.to_ascii_lowercase().starts_with("ai"),
            lan,
            lan_doc: get_str(e, "lan_doc"),
            url,
        };
        if !list
            .iter()
            .any(|t: &SubtitleTrack| t.id == track.id && t.url == track.url)
        {
            list.push(track);
        }
    }
    list
}

/// Parse the subtitle body JSON (`{ body: [ { from, to, content } ] }`) into cues.
/// `from`/`to` are seconds; values are converted to ms and sorted by `from_ms`.
pub fn parse_body(root: &Value) -> Vec<SubtitleCue> {
    let mut list = Vec::new();
    let Some(arr) = root.get("body").and_then(Value::as_array) else {
        return list;
    };
    for e in arr {
        let content = get_str(e, "content");
        if content.trim().is_empty() {
            continue;
        }
        let from = get_f64(e, "from");
        let to = get_f64(e, "to");
        if to <= from {
            continue;
        }
        list.push(SubtitleCue {
            from_ms: (from * 1000.0).round_ties_even() as i64,
            to_ms: (to * 1000.0).round_ties_even() as i64,
            content: content.trim().to_string(),
        });
    }
    list.sort_by_key(|c| c.from_ms);
    list
}

fn is_chinese(t: &SubtitleTrack) -> bool {
    t.lan.to_ascii_lowercase().contains("zh")
}

/// Preferred track: last user-selected language → human Chinese → AI Chinese → first.
pub fn pick_preferred<'a>(tracks: &'a [SubtitleTrack], preferred_lan: &str) -> Option<&'a SubtitleTrack> {
    if tracks.is_empty() {
        return None;
    }
    if !preferred_lan.trim().is_empty() {
        if let Some(last) = tracks
            .iter()
            .find(|t| t.lan.eq_ignore_ascii_case(preferred_lan.trim()))
        {
            return Some(last);
        }
    }
    if let Some(t) = tracks.iter().find(|t| !t.is_ai && is_chinese(t)) {
        return Some(t);
    }
    if let Some(t) = tracks.iter().find(|t| t.is_ai && is_chinese(t)) {
        return Some(t);
    }
    tracks.first()
}

/// Index of the first cue visible at `time_ms` (`from <= t < to`), if any.
pub fn find_visible(cues: &[SubtitleCue], time_ms: i64) -> Option<usize> {
    // Binary search for the first cue with from_ms > time_ms; only the prefix can match.
    let mut lo = 0usize;
    let mut hi = cues.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if cues[mid].from_ms > time_ms {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (0..hi).find(|&i| cues[i].from_ms <= time_ms && cues[i].to_ms > time_ms)
}

/// All cue texts visible at `time_ms`, joined with `\n` (overlapping cues are kept).
pub fn visible_text(cues: &[SubtitleCue], time_ms: i64) -> String {
    cues.iter()
        .take_while(|c| c.from_ms <= time_ms)
        .filter(|c| c.to_ms > time_ms)
        .map(|c| c.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------- SRT

fn try_parse_srt_time(text: &str) -> Option<i64> {
    let mut value = text.trim();
    if let Some(space) = value.find(' ') {
        if space > 0 {
            value = &value[..space];
        }
    }
    let value = value.replace('.', ",");
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    let sec_parts: Vec<&str> = parts[2].split(',').collect();
    if sec_parts.is_empty() || sec_parts.len() > 2 {
        return None;
    }
    let seconds: i64 = sec_parts[0].parse().ok()?;
    let millis: i64 = if sec_parts.len() == 2 {
        let ms = sec_parts[1].trim();
        let ms: String = ms.chars().take(3).collect();
        let padded = format!("{ms:0<3}");
        padded.parse().ok()?
    } else {
        0
    };
    if hours < 0 || minutes < 0 || seconds < 0 {
        return None;
    }
    Some(((hours * 3600 + minutes * 60 + seconds) * 1000) + millis)
}

/// Tolerant SRT parser: missing indices, extra spaces and `,`/`.` millisecond
/// separators are accepted; bad blocks are skipped. Result is sorted by `from_ms`.
pub fn parse_srt(srt: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    if srt.trim().is_empty() {
        return cues;
    }
    let normalized = srt.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        if block.is_empty() {
            continue;
        }
        let lines: Vec<&str> = block.split('\n').collect();
        let Some(time_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        if time_idx + 1 >= lines.len() {
            continue;
        }
        let range: Vec<&str> = lines[time_idx].splitn(2, "-->").map(str::trim).collect();
        if range.len() != 2 {
            continue;
        }
        let (Some(from), Some(to)) = (try_parse_srt_time(range[0]), try_parse_srt_time(range[1])) else {
            continue;
        };
        if to <= from {
            continue;
        }
        let content = lines[time_idx + 1..]
            .join("\n")
            .trim_matches(|c| c == '\n' || c == ' ')
            .to_string();
        if content.trim().is_empty() {
            continue;
        }
        cues.push(SubtitleCue {
            from_ms: from,
            to_ms: to,
            content,
        });
    }
    cues.sort_by_key(|c| c.from_ms);
    cues
}

fn srt_timestamp(ms: i64) -> String {
    let ms = ms.max(0);
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1_000) % 60,
        ms % 1_000
    )
}

/// Serialize cues to SRT (CRLF block separators, blank lines inside a cue removed).
pub fn to_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    let mut number = 0;
    for cue in cues {
        let from = cue.from_ms.max(0);
        if cue.to_ms <= from || cue.content.trim().is_empty() {
            continue;
        }
        number += 1;
        out.push_str(&format!("{number}\r\n"));
        out.push_str(&format!("{} --> {}\r\n", srt_timestamp(from), srt_timestamp(cue.to_ms)));
        let normalized = cue.content.replace("\r\n", "\n").replace('\r', "\n");
        for line in normalized.split('\n') {
            if !line.trim().is_empty() {
                out.push_str(line);
                out.push_str("\r\n");
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// Plain-text export: each non-empty cue content on its own line (CRLF).
pub fn to_text(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for cue in cues {
        if !cue.content.trim().is_empty() {
            out.push_str(&cue.content.replace("\r\n", "\n").replace('\n', "\r\n"));
            out.push_str("\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PLAYER_DATA: &str = r#"{
      "need_login_subtitle": false,
      "subtitle": {"subtitles": [
        {"id": 11, "id_str": "11", "lan": "zh-Hans", "lan_doc": "中文(简体)",
         "subtitle_url": "//aisubtitle.hdslb.com/bfs/cc/11.json", "type": 0},
        {"id": 22, "id_str": "22", "lan": "ai-zh", "lan_doc": "中文(自动生成)",
         "subtitle_url_v2": "//aisubtitle.hdslb.com/bfs/ai_subtitle/prod/22.json", "type": 1},
        {"id": 33, "id_str": "33", "lan": "en-US", "lan_doc": "英语(机器翻译)",
         "subtitle_url": "/", "type": 1}
      ]}
    }"#;

    #[test]
    fn parse_tracks_prefers_v1_and_filters_empty_url() {
        let data: Value = serde_json::from_str(PLAYER_DATA).unwrap();
        let mut need_login = true;
        let tracks = parse_tracks(&data, &mut need_login);
        assert!(!need_login);
        assert_eq!(tracks.len(), 2);
        let zh = tracks.iter().find(|t| t.lan == "zh-Hans").unwrap();
        assert_eq!(zh.url, "https://aisubtitle.hdslb.com/bfs/cc/11.json");
        assert!(!zh.is_ai);
        let ai = tracks.iter().find(|t| t.lan == "ai-zh").unwrap();
        assert_eq!(ai.url, "https://aisubtitle.hdslb.com/bfs/ai_subtitle/prod/22.json");
        assert!(ai.is_ai);
        assert!(ai.display_name().contains("AI"));
    }

    #[test]
    fn parse_tracks_v2_obfuscated_falls_back_to_v1() {
        let json = json!({"subtitle": {"subtitles": [{
            "id_str": "1", "lan": "ai-zh",
            "subtitle_url_v2": "//subtitle.bilibili.com/%01%1B%5C=_%04%12%12%049f",
            "subtitle_url": "//aisubtitle.hdslb.com/bfs/ai_subtitle/prod/ok.json?auth_key=1"
        }]}});
        let tracks = parse_tracks(&json, &mut false);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].url, "https://aisubtitle.hdslb.com/bfs/ai_subtitle/prod/ok.json?auth_key=1");
    }

    #[test]
    fn parse_tracks_v2_plain_only_is_usable() {
        let json = json!({"subtitle": {"subtitles": [
            {"id_str": "1", "lan": "zh", "subtitle_url_v2": "//aisubtitle.hdslb.com/bfs/cc/9.json"}
        ]}});
        let tracks = parse_tracks(&json, &mut false);
        assert_eq!(tracks[0].url, "https://aisubtitle.hdslb.com/bfs/cc/9.json");
    }

    #[test]
    fn parse_tracks_need_login_and_empty() {
        let json: Value = serde_json::from_str(r#"{"need_login_subtitle": true, "subtitle": {"subtitles": []}}"#).unwrap();
        let mut need = false;
        let tracks = parse_tracks(&json, &mut need);
        assert!(need && tracks.is_empty());

        let tracks = parse_tracks(&json!({"subtitle": {"subtitles": []}}), &mut false);
        assert!(tracks.is_empty());
        let tracks = parse_tracks(&json!({"aid": 170001}), &mut false);
        assert!(tracks.is_empty());
    }

    #[test]
    fn parse_tracks_dedup_and_display_name() {
        let json = json!({"subtitle": {"subtitles": [
            {"id_str": "1", "lan": "zh", "subtitle_url": "//a/1.json"},
            {"id_str": "1", "lan": "zh", "subtitle_url": "//a/1.json"},
            {"id_str": "2", "lan": "en", "subtitle_url": "//a/2.json"}
        ]}});
        let tracks = parse_tracks(&json, &mut false);
        assert_eq!(tracks.len(), 2);

        let t = SubtitleTrack { id: "1".into(), lan: "en".into(), lan_doc: "\u{200B} ".into(), is_ai: true, url: "u".into() };
        assert_eq!(t.display_name(), "en · AI");
        let t = SubtitleTrack { id: "1".into(), lan: "".into(), lan_doc: "".into(), is_ai: true, url: "u".into() };
        assert_eq!(t.display_name(), "未知字幕 · AI");
        let t = SubtitleTrack { id: "1".into(), lan: "zh".into(), lan_doc: "AI 中文".into(), is_ai: true, url: "u".into() };
        assert_eq!(t.display_name(), "AI 中文");
    }

    #[test]
    fn parse_body_converts_seconds_sorts_and_filters() {
        let root = json!({"body": [
            {"from": 2.5, "to": 4.0, "content": " 第二条 "},
            {"from": 0.0005, "to": 1.2345, "content": "第一条"},
            {"from": 5.0, "to": 5.0, "content": "坏数据"},
            {"from": 6.0, "to": 7.0, "content": "   "}
        ]});
        let cues = parse_body(&root);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].content, "第一条");
        // C# Math.Round uses banker's rounding: 0.5 → 0, 1234.5 → 1234.
        assert_eq!(cues[0].from_ms, 0);
        assert_eq!(cues[0].to_ms, 1234);
        assert_eq!(cues[1].content, "第二条");
        assert_eq!(cues[1].from_ms, 2500);
    }

    fn track(lan: &str, lan_doc: &str, is_ai: bool) -> SubtitleTrack {
        SubtitleTrack { id: lan.into(), lan: lan.into(), lan_doc: lan_doc.into(), is_ai, url: "u".into() }
    }

    #[test]
    fn pick_preferred_order() {
        let tracks = vec![
            track("en-US", "English", false),
            track("ai-zh", "中文(自动生成)", true),
            track("zh-Hans", "中文(简体)", false),
        ];
        assert_eq!(pick_preferred(&tracks, "").unwrap().lan, "zh-Hans");
        assert_eq!(pick_preferred(&tracks, "en-us").unwrap().lan, "en-US");
        assert_eq!(pick_preferred(&tracks, "ja").unwrap().lan, "zh-Hans");

        let ai_only = vec![track("en", "English", false), track("ai-zh", "AI 中文", true)];
        assert_eq!(pick_preferred(&ai_only, "").unwrap().lan, "ai-zh");
        let none = vec![track("en", "English", false)];
        assert_eq!(pick_preferred(&none, "zh").unwrap().lan, "en");
        assert!(pick_preferred(&[], "zh").is_none());
    }

    #[test]
    fn find_visible_and_overlap() {
        let cues = vec![
            SubtitleCue { from_ms: 1000, to_ms: 4000, content: "长句".into() },
            SubtitleCue { from_ms: 2000, to_ms: 3000, content: "短句".into() },
            SubtitleCue { from_ms: 5000, to_ms: 6000, content: "后句".into() },
        ];
        assert_eq!(find_visible(&cues, 999), None);
        assert_eq!(find_visible(&cues, 1000), Some(0));
        assert_eq!(find_visible(&cues, 2500), Some(0));
        assert_eq!(find_visible(&cues, 4000), None);
        assert_eq!(find_visible(&cues, 5500), Some(2));
        assert_eq!(visible_text(&cues, 2500), "长句\n短句");
        assert_eq!(visible_text(&cues, 6000), "");
    }

    #[test]
    fn srt_parse_and_export_round_trip() {
        let srt = "1\r\n00:00:01,000 --> 00:00:02,500\r\n第一行\r\n第二行\r\n\r\n2\r\n00:00:03.000 --> 00:00:04,000\r\nHi\r\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].from_ms, 1000);
        assert_eq!(cues[0].to_ms, 2500);
        assert_eq!(cues[0].content, "第一行\n第二行");
        assert_eq!(cues[1].from_ms, 3000);
        let out = to_srt(&cues);
        assert!(out.contains("00:00:01,000 --> 00:00:02,500\r\n"));
        assert!(out.contains("第一行\r\n第二行\r\n\r\n"));
        let reparsed = parse_srt(&out);
        assert_eq!(reparsed, cues);
        assert_eq!(to_text(&cues), "第一行\r\n第二行\r\nHi\r\n");
    }

    #[test]
    fn srt_tolerates_bad_blocks_and_timestamps() {
        let srt = "\n\n00:00:01,5 --> 00:00:02,000 X1:0 X2:0\nshort ms\n\nbad block\n\n3\n00:00:05,000 --> 00:00:04,000\nbackwards\n\n4\n00:00:06,000 --> 00:00:07,000\nok\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].from_ms, 1500);
        assert_eq!(cues[0].content, "short ms");
        assert_eq!(cues[1].content, "ok");

        let cues = vec![
            SubtitleCue { from_ms: -5, to_ms: 1000, content: "neg".into() },
            SubtitleCue { from_ms: 100, to_ms: 100, content: "zero".into() },
            SubtitleCue { from_ms: 0, to_ms: 3_600_000 * 25 + 1, content: "long".into() },
        ];
        let out = to_srt(&cues);
        assert!(out.contains("00:00:00,000 --> 00:00:01,000"));
        assert!(out.contains("00:00:00,000 --> 25:00:00,001"));
        assert!(!out.contains("zero"));
    }
}
