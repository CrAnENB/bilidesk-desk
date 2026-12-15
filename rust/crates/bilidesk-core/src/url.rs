//! Bilibili URL / plain-text link parsing.
//!
//! Ported from:
//! - `BiliDesk/Utils/UrlParser.cs`        (av↔bv, bvid/uid/article/keyword/query extraction)
//! - `BiliDesk/Utils/LinkParser.cs`       (plain-text link scanner for comments / descriptions)
//! - `BiliDesk/Utils/BiliLinkParser.cs`   (media link → in-app playback target)

use percent_encoding::percent_decode_str;
use serde::Serialize;
use url::Url;

// ---------------------------------------------------------------- av ↔ bv

const BV_XOR_CODE: i64 = 234_428_277_915_79;
const BV_MASK_CODE: i64 = 2_251_799_813_685_247; // 2^51 - 1
const BV_MAX_AID: i64 = 1i64 << 51;
const BV_ALPHABET: &[u8; 58] = b"FcwAPNKTMug3GV5Lj7EJnHpWsx4tb8haYeviqBz6rkCy12mUSDQX9RdoZf";
const BV_ENCODE_MAP: [usize; 9] = [8, 7, 0, 5, 1, 3, 2, 4, 6];

/// avid → bvid (local conversion; the app-style feed only returns `aid`).
pub fn av_to_bv(aid: i64) -> String {
    if aid <= 0 {
        return String::new();
    }
    let mut body = ['\0'; 9];
    let mut tmp = (BV_MAX_AID | aid) ^ BV_XOR_CODE;
    for &pos in BV_ENCODE_MAP.iter() {
        body[pos] = BV_ALPHABET[(tmp % 58) as usize] as char;
        tmp /= 58;
    }
    format!("BV1{}", body.iter().collect::<String>())
}

/// bvid → avid (0 for invalid input).
pub fn bv_to_av(bvid: &str) -> i64 {
    if bvid.len() < 12 || !bvid.starts_with("BV1") {
        return 0;
    }
    let chars: Vec<char> = bvid.chars().collect();
    if chars.len() < 12 {
        return 0;
    }
    let body: Vec<char> = chars[3..12].to_vec();
    let mut tmp: i64 = 0;
    for &pos in BV_ENCODE_MAP.iter().rev() {
        let ch = body[pos];
        let Some(idx) = BV_ALPHABET.iter().position(|&b| b as char == ch) else {
            return 0;
        };
        tmp = tmp * 58 + idx as i64;
    }
    (tmp & BV_MASK_CODE) ^ BV_XOR_CODE
}

/// Parse input that may be a full URL, a protocol-relative URL, or a bare host/path.
fn parse_uri(input: &str) -> Option<Url> {
    let with_scheme = if input.to_ascii_lowercase().starts_with("http") {
        input.to_string()
    } else if let Some(rest) = input.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        format!("https://{input}")
    };
    Url::parse(&with_scheme).ok()
}

fn path_segments(url: &Url) -> Vec<&str> {
    url.path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default()
}

/// Extract the first `/BV...` token from the URL path.
pub fn extract_bvid(url_or_uri: &str) -> Option<String> {
    let url = parse_uri(url_or_uri)?;
    let path = url.path().as_bytes();
    let mut i = 0;
    while i + 3 <= path.len() {
        if path[i] == b'/' && path[i + 1] == b'B' && path[i + 2] == b'V' {
            let rest = &path[i + 1..];
            if rest.len() >= 12 && rest[..12].iter().all(|c| c.is_ascii_alphanumeric()) {
                return Some(String::from_utf8_lossy(&rest[..12]).into_owned());
            }
        }
        i += 1;
    }
    None
}

fn extract_digits_after<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let start = path.find(prefix)? + prefix.len();
    let rest = &path[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(&rest[..end])
    }
}

/// Extract the UP's uid from a space link.
pub fn extract_uid(url_or_uri: &str) -> Option<String> {
    let url = parse_uri(url_or_uri)?;
    if url.host_str().is_some_and(|h| h.eq_ignore_ascii_case("space.bilibili.com")) {
        let segs = path_segments(&url);
        let head = *segs.first()?;
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            return Some(head.to_string());
        }
        return None;
    }
    extract_digits_after(url.path(), "/space/").map(str::to_string)
}

/// Extract a column (`cv`) or opus article id.
pub fn extract_article_id(url_or_uri: &str) -> Option<String> {
    let url = parse_uri(url_or_uri)?;
    let path = url.path();
    if let Some(pos) = path.find("/read/cv") {
        let rest = &path[pos + "/read/cv".len()..];
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end > 0 {
            return Some(rest[..end].to_string());
        }
    }
    if let Some(pos) = path.find("/opus/") {
        let rest = &path[pos + "/opus/".len()..];
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end > 0 {
            return Some(rest[..end].to_string());
        }
    }
    None
}

fn raw_query(url: &Url) -> Option<&str> {
    url.query()
}

fn percent_decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

/// Extract `keyword` from a search URL (percent-decoded, `+` kept literally like
/// `Uri.UnescapeDataString`).
pub fn extract_keyword(url_or_uri: &str) -> Option<String> {
    let url = parse_uri(url_or_uri)?;
    let query = raw_query(&url)?;
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let Some(eq) = pair.find('=') else { continue };
        let key = percent_decode(&pair[..eq]);
        if key == "keyword" {
            return Some(percent_decode(&pair[eq + 1..]));
        }
    }
    None
}

/// Extract an integer query parameter; returns 0 when missing / not an integer.
/// Parameter name comparison is ASCII case-insensitive (used for playurl `deadline`).
pub fn extract_query_long(url_or_uri: &str, key: &str) -> i64 {
    if url_or_uri.is_empty() || key.is_empty() {
        return 0;
    }
    let Some(q) = url_or_uri.find('?') else { return 0 };
    let mut query = &url_or_uri[q + 1..];
    if let Some(hash) = query.find('#') {
        query = &query[..hash];
    }
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let Some(eq) = pair.find('=') else { continue };
        if eq == 0 {
            continue;
        }
        if !pair[..eq].eq_ignore_ascii_case(key) {
            continue;
        }
        let value = &pair[eq + 1..];
        return value.parse::<i64>().unwrap_or(0);
    }
    0
}

// ---------------------------------------------------------------- generic link splitter

/// One segment produced by [`split_links`]: plain text or a clickable URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkSegment {
    pub text: String,
    pub is_link: bool,
    pub url: String,
}

const BARE_HOSTS: [&str; 3] = ["bilibili.com", "b23.tv", "bili2233.cn"];

fn starts_with_ascii_ci(chars: &[char], start: usize, pat: &str) -> bool {
    if start + pat.len() > chars.len() {
        return false;
    }
    chars[start..start + pat.len()]
        .iter()
        .zip(pat.bytes())
        .all(|(&c, p)| c.is_ascii() && (c as u8).eq_ignore_ascii_case(&p))
}

fn match_prefix(chars: &[char], start: usize, prefix: &str) -> Option<usize> {
    if start > 0 {
        let prev = chars[start - 1];
        if prev.is_ascii_alphanumeric() || prev == '@' {
            return None;
        }
    }
    if starts_with_ascii_ci(chars, start, prefix) {
        Some(start + prefix.len())
    } else {
        None
    }
}

fn match_token(chars: &[char], start: usize, prefix: &str) -> Option<usize> {
    if start > 0 {
        let prev = chars[start - 1];
        if prev.is_ascii_alphanumeric() || matches!(prev, '.' | '_' | '-' | '@' | '/' | ':') {
            return None;
        }
    }
    if starts_with_ascii_ci(chars, start, prefix) {
        Some(start + prefix.len())
    } else {
        None
    }
}

fn read_host(chars: &[char], start: usize) -> String {
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if !(c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            break;
        }
        i += 1;
    }
    chars[start..i].iter().collect()
}

fn is_bare_host_start(chars: &[char], start: usize) -> bool {
    if start > 0 {
        let prev = chars[start - 1];
        if prev.is_ascii_alphanumeric() || matches!(prev, '.' | '_' | '-' | '@' | '/' | ':') {
            return false;
        }
    }
    let host = read_host(chars, start).to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    BARE_HOSTS.iter().any(|bare| {
        host == *bare || host.ends_with(&format!(".{bare}"))
    })
}

fn is_url_terminator(c: char) -> bool {
    if c.is_whitespace() || c.is_control() {
        return true;
    }
    if (c as u32) < 0x80 {
        return matches!(
            c,
            '<' | '>' | '"' | '\'' | '`' | '\\' | '^' | '{' | '}' | '|' | '*' | '[' | ']'
        );
    }
    let u = c as u32;
    // Emoji / supplementary plane (C# sees a high surrogate → terminator).
    if u > 0xFFFF {
        return true;
    }
    (0x3000..=0x303F).contains(&u) // CJK punctuation
        || (0x3040..=0x30FF).contains(&u) // kana
        || (0x3400..=0x4DBF).contains(&u) // ext A
        || (0x4E00..=0x9FFF).contains(&u) // CJK
        || (0xF900..=0xFAFF).contains(&u) // compatibility ideographs
        || (0xFE30..=0xFE4F).contains(&u) // vertical forms
        || (0xFF00..=0xFFEF).contains(&u) // full-width forms
}

fn count_char(chars: &[char], start: usize, end: usize, target: char) -> usize {
    chars[start..end].iter().filter(|&&c| c == target).count()
}

fn trim_trailing(chars: &[char], start: usize, mut end: usize) -> usize {
    let trailing = [
        '.', ',', ';', ':', '!', '?', '。', '，', '、', '；', '：', '！', '？', '…',
    ];
    while end > start {
        let c = chars[end - 1];
        if trailing.contains(&c) {
            end -= 1;
            continue;
        }
        let open = match c {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            _ => None,
        };
        if let Some(open) = open {
            if count_char(chars, start, end, open) < count_char(chars, start, end, c) {
                end -= 1;
                continue;
            }
        }
        break;
    }
    end
}

fn valid_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    if !host.contains('.') || host.contains("..") {
        return false;
    }
    host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn normalize_url(raw: &str) -> String {
    if raw.starts_with("//") {
        format!("https:{raw}")
    } else if raw.to_ascii_lowercase().starts_with("http") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    }
}

/// Try to match a link starting at char index `start`. Returns `(end_exclusive, url)`.
fn try_match_at(chars: &[char], start: usize) -> Option<(usize, String)> {
    let host_start = if let Some(after) = match_prefix(chars, start, "https://") {
        after
    } else if let Some(after) = match_prefix(chars, start, "http://") {
        after
    } else if let Some(after) = match_token(chars, start, "//") {
        after
    } else if match_token(chars, start, "www.").is_some() {
        start
    } else if is_bare_host_start(chars, start) {
        start
    } else {
        return None;
    };

    let mut body_end = host_start;
    while body_end < chars.len() && !is_url_terminator(chars[body_end]) {
        body_end += 1;
    }
    body_end = trim_trailing(chars, start, body_end);
    if body_end <= host_start {
        return None;
    }

    let mut h = host_start;
    while h < body_end {
        if matches!(chars[h], '/' | '?' | '#' | ':') {
            break;
        }
        h += 1;
    }
    let host: String = chars[host_start..h].iter().collect();
    if !valid_host(&host) {
        return None;
    }
    let raw: String = chars[start..body_end].iter().collect();
    let url = normalize_url(&raw);
    Some((body_end, url))
}

/// Split plain text into plain/link segments. Concatenating `text` reproduces the
/// input exactly. No link → a single plain segment; empty input → empty vec.
pub fn split_links(text: &str) -> Vec<LinkSegment> {
    let chars: Vec<char> = text.chars().collect();
    let mut result = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some((end, url)) = try_match_at(&chars, i) {
            if !plain.is_empty() {
                result.push(LinkSegment {
                    text: std::mem::take(&mut plain),
                    is_link: false,
                    url: String::new(),
                });
            }
            let seg_text: String = chars[i..end].iter().collect();
            result.push(LinkSegment {
                text: seg_text,
                is_link: true,
                url,
            });
            i = end;
            continue;
        }
        plain.push(chars[i]);
        i += 1;
    }
    if !plain.is_empty() {
        result.push(LinkSegment {
            text: plain,
            is_link: false,
            url: String::new(),
        });
    }
    result
}

/// Cheap pre-check before running [`split_links`].
pub fn might_contain_link(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.contains("//") || text.to_ascii_lowercase().contains("www.") {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    BARE_HOSTS.iter().any(|h| lower.contains(h))
}

/// Return the normalized URL when the whole string is exactly one link.
pub fn try_get_url(text: &str) -> Option<String> {
    let segments = split_links(text);
    if segments.len() == 1 && segments[0].is_link {
        Some(segments[0].url.clone())
    } else {
        None
    }
}

// ---------------------------------------------------------------- Bilibili media links

/// Kind of Bilibili media a link points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BiliMediaKind {
    None,
    Video,
    BangumiEpisode,
    BangumiSeason,
    Live,
}

/// Parsed playback target. Only fields relevant to `kind` are populated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BiliMediaTarget {
    pub kind: BiliMediaKind,
    pub bvid: String,
    pub page: i32,
    pub ep_id: i64,
    pub season_id: i64,
    pub room_id: i64,
}

fn try_absolute_web_url(url: &str) -> Option<Url> {
    let u = Url::parse(url.trim()).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    if u.host_str().unwrap_or("").is_empty() {
        return None;
    }
    Some(u)
}

/// Whether `url` is a short link (`b23.tv` / `bili2233.cn`) that needs a redirect resolve.
pub fn is_short_link(url: &str) -> bool {
    let Some(u) = try_absolute_web_url(url) else {
        return false;
    };
    let host = u.host_str().unwrap_or("");
    ["b23.tv", "bili2233.cn"]
        .iter()
        .any(|h| host.eq_ignore_ascii_case(h))
}

fn digits_after<'a>(path: &'a str, prefix: &str) -> Option<i64> {
    let idx = path.find(prefix)? + prefix.len();
    let rest = &path[idx..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        rest[..end].parse::<i64>().ok().filter(|v| *v > 0)
    }
}

/// Parse a link into a playback target. Non-Bilibili hosts and non-media pages
/// return `None`; short links are reported by [`is_short_link`] and never guessed.
pub fn parse_media_link(url: &str) -> Option<BiliMediaTarget> {
    let u = try_absolute_web_url(url)?;
    let host = u.host_str()?.to_ascii_lowercase();
    let is_bili = host == "bilibili.com" || host.ends_with(".bilibili.com");
    if !is_bili {
        return None;
    }

    let empty = |kind| BiliMediaTarget {
        kind,
        bvid: String::new(),
        page: 0,
        ep_id: 0,
        season_id: 0,
        room_id: 0,
    };

    if host == "live.bilibili.com" {
        let room_id = u
            .path()
            .split('/')
            .filter(|s| !s.is_empty())
            .find_map(|s| s.parse::<i64>().ok().filter(|v| *v > 0))?;
        return Some(BiliMediaTarget {
            room_id,
            ..empty(BiliMediaKind::Live)
        });
    }

    let path = u.path();
    if let Some(ep_id) = digits_after(path, "/bangumi/play/ep") {
        return Some(BiliMediaTarget {
            ep_id,
            ..empty(BiliMediaKind::BangumiEpisode)
        });
    }
    if let Some(season_id) = digits_after(path, "/bangumi/play/ss") {
        return Some(BiliMediaTarget {
            season_id,
            ..empty(BiliMediaKind::BangumiSeason)
        });
    }

    let bvid = match extract_bvid(url) {
        Some(b) => b,
        None => {
            let av = digits_after(path, "/video/av")?;
            let computed = av_to_bv(av);
            if computed.is_empty() {
                return None;
            }
            computed
        }
    };
    let page = u
        .query_pairs()
        .find(|(k, _)| k == "p")
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .map(|v| v.clamp(0, i32::MAX as i64) as i32)
        .unwrap_or(0);
    let page = if page < 1 { 0 } else { page };
    Some(BiliMediaTarget {
        bvid,
        page,
        ..empty(BiliMediaKind::Video)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- UrlParserTests ----

    #[test]
    fn extract_bvid_standard_and_bare_paths() {
        for (url, expected) in [
            ("https://www.bilibili.com/video/BV1xx411c7mD", Some("BV1xx411c7mD")),
            ("https://www.bilibili.com/video/BV1xx411c7mD?p=1", Some("BV1xx411c7mD")),
            ("https://www.bilibili.com/video/BV1xx411c7mD/?spm_id_from=xxx", Some("BV1xx411c7mD")),
            ("//www.bilibili.com/video/BV1xx411c7mD", Some("BV1xx411c7mD")),
            ("b23.tv 不会匹配 /video/ 路径之外的 BV", None),
        ] {
            assert_eq!(extract_bvid(url).as_deref(), expected, "url={url}");
        }
    }

    #[test]
    fn extract_bvid_invalid_returns_none() {
        assert_eq!(extract_bvid(""), None);
        assert_eq!(extract_bvid("不是链接"), None);
        assert_eq!(extract_bvid("https://www.bilibili.com/video/"), None);
    }

    #[test]
    fn av_bv_known_vectors() {
        assert_eq!(av_to_bv(170001), "BV17x411w7KC");
        assert_eq!(av_to_bv(2), "BV1xx411c7mD");
        assert_eq!(av_to_bv(0), "");
        assert_eq!(av_to_bv(-1), "");
        for aid in [1, 2, 170001, 123_456_789] {
            let bvid = av_to_bv(aid);
            assert_eq!(bv_to_av(&bvid), aid, "aid={aid} bvid={bvid}");
        }
        for bad in ["", "BV", "not-a-bvid"] {
            assert_eq!(bv_to_av(bad), 0);
        }
    }

    #[test]
    fn extract_uid_works() {
        assert_eq!(extract_uid("https://space.bilibili.com/12345").as_deref(), Some("12345"));
        assert_eq!(extract_uid("https://space.bilibili.com/12345/dynamic").as_deref(), Some("12345"));
        assert_eq!(extract_uid("//space.bilibili.com/12345").as_deref(), Some("12345"));
        assert_eq!(extract_uid("https://www.bilibili.com/space/12345").as_deref(), Some("12345"));
        for bad in ["https://www.bilibili.com/", "https://space.bilibili.com/", ""] {
            assert_eq!(extract_uid(bad), None, "url={bad}");
        }
    }

    #[test]
    fn extract_keyword_works() {
        assert_eq!(extract_keyword("https://search.bilibili.com/all?keyword=test").as_deref(), Some("test"));
        assert_eq!(
            extract_keyword("https://search.bilibili.com/all?keyword=%E9%AC%BC%E7%95%9C").as_deref(),
            Some("鬼畜")
        );
        assert_eq!(
            extract_keyword("https://search.bilibili.com/all?order=click&keyword=abc&duration=0").as_deref(),
            Some("abc")
        );
        assert_eq!(extract_keyword("https://search.bilibili.com/all?order=click"), None);
    }

    #[test]
    fn extract_query_long_reads_deadline() {
        let url = "https://upos-sz-mirrorcoso1.bilivideo.com/upgcxcode/14/22/1/1-1-30077.m4s?e=ig8euxZM2rNcNbdlhoNvNC8BqJIzNbfqXBvEqxTEto8BTrNvN0GvT90W5JZMkX&uipk=5&oi=665884983&deadline=1794634123&upsig=d220e0ed&uparams=e,uipk,deadline";
        assert_eq!(extract_query_long(url, "deadline"), 1_794_634_123);
        assert_eq!(extract_query_long("https://x.com/a.m4s?deadline=abc", "deadline"), 0);
        assert_eq!(extract_query_long("https://x.com/a.m4s?other=1", "deadline"), 0);
        assert_eq!(extract_query_long("https://x.com/a.m4s", "deadline"), 0);
        assert_eq!(extract_query_long("", "deadline"), 0);
        assert_eq!(extract_query_long("https://x.com/a?Deadline=42", "deadline"), 42);
        assert_eq!(extract_query_long("https://x.com/a?deadline=7&deadline=9", "deadline"), 7);
        assert_eq!(extract_query_long("https://x.com/a?deadline=8#frag", "deadline"), 8);
    }

    // ---- LinkParserTests ----

    fn round_trip(text: &str) -> String {
        split_links(text).into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn link_parser_recognizes_and_normalizes() {
        for (input, expected) in [
            ("https://www.bilibili.com/video/BV1xx411c7mD", "https://www.bilibili.com/video/BV1xx411c7mD"),
            ("http://example.com/a", "http://example.com/a"),
            ("//www.bilibili.com/video/BV1xx411c7mD", "https://www.bilibili.com/video/BV1xx411c7mD"),
            ("www.example.com/path", "https://www.example.com/path"),
            ("b23.tv/abc123", "https://b23.tv/abc123"),
            ("bilibili.com/video/BV1xx411c7mD", "https://bilibili.com/video/BV1xx411c7mD"),
            ("space.bilibili.com/12345", "https://space.bilibili.com/12345"),
            ("HTTPS://Example.COM/A", "HTTPS://Example.COM/A"),
        ] {
            let segs = split_links(input);
            assert_eq!(segs.len(), 1, "input={input}");
            assert!(segs[0].is_link);
            assert_eq!(segs[0].url, expected, "input={input}");
            assert_eq!(segs[0].text, input);
        }
    }

    #[test]
    fn link_parser_chinese_adjacent() {
        let segs = split_links("链接https://b23.tv/abc看看");
        assert_eq!(segs.len(), 3);
        assert!(!segs[0].is_link);
        assert_eq!(segs[0].text, "链接");
        assert!(segs[1].is_link);
        assert_eq!(segs[1].url, "https://b23.tv/abc");
        assert_eq!(segs[2].text, "看看");
    }

    #[test]
    fn link_parser_trims_trailing_punctuation_and_brackets() {
        for (input, expected) in [
            ("看这个 https://b23.tv/abc。", "https://b23.tv/abc"),
            ("看这个 https://b23.tv/abc，真的", "https://b23.tv/abc"),
            ("(https://b23.tv/abc)", "https://b23.tv/abc"),
            ("https://b23.tv/abc!!!", "https://b23.tv/abc"),
            ("https://b23.tv/abc?t=1", "https://b23.tv/abc?t=1"),
        ] {
            let link = split_links(input).into_iter().find(|s| s.is_link).unwrap();
            assert_eq!(link.url, expected, "input={input}");
        }
    }

    #[test]
    fn link_parser_boundaries() {
        let segs = split_links("地址https://b23.tv/abc，然后再说别的");
        let link = segs.iter().find(|s| s.is_link).unwrap();
        assert_eq!(link.text, "https://b23.tv/abc");
        assert!(segs.iter().any(|s| !s.is_link && s.text.contains("然后再说别的")));

        let link = split_links("https://zh.wikipedia.org/wiki/Foo_(bar)")
            .into_iter()
            .find(|s| s.is_link)
            .unwrap();
        assert_eq!(link.url, "https://zh.wikipedia.org/wiki/Foo_(bar)");

        let segs = split_links("看 https://b23.tv/abc[doge] 这个");
        let link = segs.iter().find(|s| s.is_link).unwrap();
        assert_eq!(link.text, "https://b23.tv/abc");
        assert!(segs.iter().any(|s| !s.is_link && s.text.contains("[doge]")));

        let link = split_links("https://a.com/x?a=1[b]")
            .into_iter()
            .find(|s| s.is_link)
            .unwrap();
        assert_eq!(link.url, "https://a.com/x?a=1");
    }

    #[test]
    fn link_parser_rejects_non_web_links() {
        for input in [
            "javascript:alert(1)",
            "ftp://example.com/a",
            "file:///C:/Windows",
            "这不是链接",
            "文件名.txt",
            "someone@example.com",
            "a@b.c",
            "1.2.3",
        ] {
            assert!(split_links(input).iter().all(|s| !s.is_link), "input={input}");
        }
        let input = "联系 someone@example.com 谢谢";
        assert!(split_links(input).iter().all(|s| !s.is_link));
        assert_eq!(round_trip(input), input);
    }

    #[test]
    fn link_parser_round_trip_exact() {
        for input in [
            "",
            "纯文字没有链接",
            "两个链接 https://a.com/x 和 https://b.com/y 结束",
            "表情[doge]和链接https://b23.tv/x混排",
            "多行\n文本 https://b23.tv/x\n第二行",
        ] {
            assert_eq!(round_trip(input), input, "input={input}");
        }
        let segs = split_links("https://a.com/x 和 https://b.com/y");
        let links: Vec<_> = segs.iter().filter(|s| s.is_link).collect();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].url, "https://a.com/x");
        assert_eq!(links[1].url, "https://b.com/y");
    }

    #[test]
    fn link_parser_might_contain_and_try_get() {
        assert!(might_contain_link("https://x.com"));
        assert!(might_contain_link("看 b23.tv/abc"));
        assert!(might_contain_link("www.example.com"));
        assert!(!might_contain_link("纯文字"));
        assert!(!might_contain_link(""));
        assert_eq!(try_get_url("https://b23.tv/abc").as_deref(), Some("https://b23.tv/abc"));
        assert_eq!(try_get_url("看 https://b23.tv/abc"), None);
        assert_eq!(try_get_url("纯文字"), None);
    }

    // ---- BiliLinkParserTests ----

    #[test]
    fn media_video_links() {
        for (url, bvid, page) in [
            ("https://www.bilibili.com/video/BV1xx411c7mD", "BV1xx411c7mD", 0),
            ("https://www.bilibili.com/video/BV1xx411c7mD/", "BV1xx411c7mD", 0),
            ("https://www.bilibili.com/video/BV1xx411c7mD?spm_id_from=333", "BV1xx411c7mD", 0),
            ("https://www.bilibili.com/video/BV1xx411c7mD?p=2", "BV1xx411c7mD", 2),
            ("https://www.bilibili.com/video/BV1xx411c7mD/?p=12&vd_source=x", "BV1xx411c7mD", 12),
            ("https://m.bilibili.com/video/BV1xx411c7mD", "BV1xx411c7mD", 0),
            ("http://bilibili.com/video/BV1xx411c7mD", "BV1xx411c7mD", 0),
        ] {
            let t = parse_media_link(url).unwrap_or_else(|| panic!("url={url}"));
            assert_eq!(t.kind, BiliMediaKind::Video);
            assert_eq!(t.bvid, bvid);
            assert_eq!(t.page, page);
        }
        let t = parse_media_link("https://www.bilibili.com/video/av170001").unwrap();
        assert_eq!(t.bvid, av_to_bv(170001));
        let t = parse_media_link("https://www.bilibili.com/video/BV1xx411c7mD?p=0").unwrap();
        assert_eq!(t.page, 0);
        let t = parse_media_link("https://www.bilibili.com/video/BV1xx411c7mD?p=abc").unwrap();
        assert_eq!(t.page, 0);
    }

    #[test]
    fn media_bangumi_and_live_links() {
        let t = parse_media_link("https://www.bilibili.com/bangumi/play/ep733316?from_spmid=x").unwrap();
        assert_eq!(t.kind, BiliMediaKind::BangumiEpisode);
        assert_eq!(t.ep_id, 733316);
        let t = parse_media_link("https://www.bilibili.com/bangumi/play/ss28747").unwrap();
        assert_eq!(t.kind, BiliMediaKind::BangumiSeason);
        assert_eq!(t.season_id, 28747);
        for (url, room) in [
            ("https://live.bilibili.com/22603245", 22603245),
            ("https://live.bilibili.com/22603245?broadcast_type=0", 22603245),
            ("https://live.bilibili.com/blanc/22603245", 22603245),
        ] {
            let t = parse_media_link(url).unwrap();
            assert_eq!(t.kind, BiliMediaKind::Live);
            assert_eq!(t.room_id, room);
        }
    }

    #[test]
    fn media_short_links_and_rejections() {
        assert!(is_short_link("https://b23.tv/abc123"));
        assert!(is_short_link("https://bili2233.cn/BV1xx411c7mD"));
        assert!(!is_short_link("https://www.bilibili.com/video/BV1xx411c7mD"));
        assert!(!is_short_link("https://example.com/b23.tv"));
        assert!(parse_media_link("https://b23.tv/abc123").is_none());

        for url in [
            "https://example.com/video/BV1xx411c7mD",
            "https://notbilibili.com/video/BV1xx411c7mD",
            "https://www.bilibili.com/read/cv12345",
            "https://space.bilibili.com/12345",
            "https://www.bilibili.com/",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "",
        ] {
            assert!(parse_media_link(url).is_none(), "url={url}");
        }
    }
}
