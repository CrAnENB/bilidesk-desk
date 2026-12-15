//! Data models and pure parsers for Bilibili API responses.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) fn get_str(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn get_i64(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

/// Upgrade protocol-relative / http URLs to https.
pub fn normalize_url(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    }
}

pub(crate) fn strip_em_tags(s: &str) -> String {
    s.replace("<em class=\"keyword\">", "")
        .replace("</em>", "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoOwner {
    pub mid: i64,
    pub name: String,
    pub face: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoPage {
    pub cid: i64,
    pub page: i32,
    pub part: String,
    pub duration: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VideoStat {
    pub view: i64,
    pub danmaku: i64,
    pub reply: i64,
    pub favorite: i64,
    pub coin: i64,
    pub share: i64,
    pub like: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoInfo {
    pub bvid: String,
    pub aid: i64,
    /// cid of the first page (use `pages` to choose another part).
    pub cid: i64,
    pub title: String,
    pub desc: String,
    pub pic: String,
    /// Total duration in seconds.
    pub duration: i64,
    pub pubdate: i64,
    pub owner: VideoOwner,
    pub stat: VideoStat,
    pub pages: Vec<VideoPage>,
}

/// Parse `/x/web-interface/view` `data`.
pub fn parse_video_info(data: &Value) -> Result<VideoInfo> {
    let bvid = get_str(data, "bvid");
    if bvid.is_empty() {
        return Err(Error::Parse("view 响应缺少 bvid".into()));
    }
    let mut pages = Vec::new();
    if let Some(arr) = data.get("pages").and_then(Value::as_array) {
        for p in arr {
            pages.push(VideoPage {
                cid: get_i64(p, "cid"),
                page: get_i64(p, "page") as i32,
                part: get_str(p, "part"),
                duration: get_i64(p, "duration"),
            });
        }
    }
    let cid = {
        let top = get_i64(data, "cid");
        if top > 0 {
            top
        } else {
            pages.first().map(|p| p.cid).unwrap_or(0)
        }
    };
    let owner_v = data.get("owner").cloned().unwrap_or(Value::Null);
    let stat_v = data.get("stat").cloned().unwrap_or(Value::Null);
    Ok(VideoInfo {
        bvid,
        aid: get_i64(data, "aid"),
        cid,
        title: get_str(data, "title"),
        desc: get_str(data, "desc"),
        pic: normalize_url(&get_str(data, "pic")),
        duration: get_i64(data, "duration"),
        pubdate: get_i64(data, "pubdate"),
        owner: VideoOwner {
            mid: get_i64(&owner_v, "mid"),
            name: get_str(&owner_v, "name"),
            face: normalize_url(&get_str(&owner_v, "face")),
        },
        stat: VideoStat {
            view: get_i64(&stat_v, "view"),
            danmaku: get_i64(&stat_v, "danmaku"),
            reply: get_i64(&stat_v, "reply"),
            favorite: get_i64(&stat_v, "favorite"),
            coin: get_i64(&stat_v, "coin"),
            share: get_i64(&stat_v, "share"),
            like: get_i64(&stat_v, "like"),
        },
        pages,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchItem {
    pub bvid: String,
    pub title: String,
    pub author: String,
    pub mid: i64,
    pub play: i64,
    pub duration: String,
    pub cover: String,
    pub description: String,
}

/// Parse one item of `data.result[]` from `wbi/search/type?search_type=video`.
pub fn parse_search_item(v: &Value) -> Option<SearchItem> {
    let bvid = get_str(v, "bvid");
    if bvid.is_empty() {
        return None;
    }
    let cover = {
        let raw = get_str(v, "pic");
        if raw.is_empty() {
            normalize_url(&get_str(v, "cover"))
        } else {
            normalize_url(&raw)
        }
    };
    Some(SearchItem {
        bvid,
        title: strip_em_tags(&get_str(v, "title")),
        author: get_str(v, "author"),
        mid: get_i64(v, "mid"),
        play: get_i64(v, "play"),
        duration: get_str(v, "duration"),
        cover,
        description: get_str(v, "description"),
    })
}

/// Result of resolving play URLs for one video part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayUrlResult {
    pub bvid: String,
    pub cid: i64,
    /// Actual quality id that was selected (from DASH video id or durl `quality`).
    pub quality: i32,
    /// Selectable qualities, high → low, unsupported tiers (DV/HDR/8K) removed.
    pub qualities: Vec<i32>,
    pub video_url: String,
    pub backup_urls: Vec<String>,
    pub audio_url: Option<String>,
    pub audio_backup_urls: Vec<String>,
    /// `"dash"` or `"durl"`.
    pub source: String,
    pub duration_ms: i64,
    pub last_play_ms: i64,
    pub last_play_cid: i64,
}

/// Result of `player/wbi/v2`: subtitle tracks + whether login is required to see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerInfo {
    pub tracks: Vec<crate::subtitle::SubtitleTrack>,
    pub need_login: bool,
}

/// QR code payload from passport generate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrCodeInfo {
    pub url: String,
    pub qrcode_key: String,
}

/// Extract credential cookies from the `url` query returned on QR login success.
/// Values are percent-decoded; order is preserved.
pub fn parse_qr_cookie_pairs(url: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(q) = url.find('?') else { return out };
    let mut query = &url[q + 1..];
    if let Some(hash) = query.find('#') {
        query = &query[..hash];
    }
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let Some(eq) = pair.find('=') else { continue };
        if eq == 0 {
            continue;
        }
        let name = &pair[..eq];
        let value = percent_encoding::percent_decode_str(&pair[eq + 1..])
            .decode_utf8_lossy()
            .into_owned();
        out.push((name.to_string(), value));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_video_info_from_view_payload() {
        let data = json!({
            "bvid": "BV1xx411c7mD", "aid": 2, "cid": 100, "title": "T", "desc": "D",
            "pic": "//i0.hdslb.com/a.jpg", "duration": 123, "pubdate": 1700000000,
            "owner": {"mid": 42, "name": "UP", "face": "http://i1.hdslb.com/f.jpg"},
            "stat": {"view": 10, "danmaku": 2, "reply": 3, "favorite": 4, "coin": 5, "share": 6, "like": 7},
            "pages": [{"cid": 101, "page": 1, "part": "P1", "duration": 60},
                      {"cid": 102, "page": 2, "part": "P2", "duration": 63}]
        });
        let info = parse_video_info(&data).unwrap();
        assert_eq!(info.bvid, "BV1xx411c7mD");
        assert_eq!(info.cid, 100);
        assert_eq!(info.pic, "https://i0.hdslb.com/a.jpg");
        assert_eq!(info.owner.face, "https://i1.hdslb.com/f.jpg");
        assert_eq!(info.stat.like, 7);
        assert_eq!(info.pages.len(), 2);

        // Missing top-level cid falls back to the first page.
        let mut d2 = data.clone();
        d2.as_object_mut().unwrap().remove("cid");
        assert_eq!(parse_video_info(&d2).unwrap().cid, 101);

        assert!(parse_video_info(&json!({"title": "x"})).is_err());
    }

    #[test]
    fn parse_search_item_cleans_title() {
        let v = json!({
            "bvid": "BV1xx411c7mD", "title": "<em class=\"keyword\">Rust</em> &amp; B站",
            "author": "A", "mid": "123", "play": 99, "duration": "12:34",
            "pic": "//i0.hdslb.com/p.jpg", "description": "d"
        });
        let item = parse_search_item(&v).unwrap();
        assert_eq!(item.title, "Rust & B站");
        assert_eq!(item.mid, 0); // string mid is not coerced here (matches GetLong)
        assert_eq!(item.cover, "https://i0.hdslb.com/p.jpg");
        assert!(parse_search_item(&json!({"title": "no bvid"})).is_none());
    }

    #[test]
    fn qr_cookie_pairs_decode_query() {
        let url = "https://passport.biligame.com/x/passport-login/web/crossDomain?DedeUserID=123&SESSDATA=abc%2Cdef%2C123%2A11&bili_jct=xyz&gourl=https%3A%2F%2Fwww.bilibili.com";
        let pairs = parse_qr_cookie_pairs(url);
        assert_eq!(pairs[0], ("DedeUserID".into(), "123".into()));
        assert_eq!(pairs[1], ("SESSDATA".into(), "abc,def,123*11".into()));
        assert_eq!(pairs[2], ("bili_jct".into(), "xyz".into()));
        assert_eq!(pairs[3].1, "https://www.bilibili.com");
        assert!(parse_qr_cookie_pairs("https://x/y").is_empty());
    }
}
