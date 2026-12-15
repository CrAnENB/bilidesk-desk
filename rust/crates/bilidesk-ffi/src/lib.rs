//! C ABI facade over `bilidesk-core`.
//!
//! Every OS Desk shell (Windows WPF, macOS AppKit/SwiftUI, Linux GTK/Qt) links
//! against this library (cdylib / staticlib) or consumes the CLI. All returned
//! `char *` strings are UTF-8 JSON/text owned by the caller and MUST be released
//! with [`bilidesk_string_free`]. Functions returning `NULL` signal an error;
//! call [`bilidesk_last_error`] on the same thread for the message.

use bilidesk_core::api::{BiliClient, ClientConfig};
use bilidesk_core::danmaku::seg::parse_seg_reply;
use bilidesk_core::danmaku::xml as dm_xml;
use bilidesk_core::danmaku::RawDanmaku;
use bilidesk_core::quality::{self, DashVideoTrack};
use bilidesk_core::sponsorblock;
use bilidesk_core::subtitle;
use bilidesk_core::{filename, url, wbi, Error};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::time::Duration;

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::new("").unwrap());
}

fn set_last_error(msg: impl Into<String>) {
    let mut text = msg.into().replace('\0', " ");
    if text.is_empty() {
        text = "unknown error".into();
    }
    LAST_ERROR.with(|slot| {
        if let Ok(c) = CString::new(text) {
            *slot.borrow_mut() = c;
        }
    });
}

fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = CString::new("").unwrap();
    });
}

fn into_c_string(value: String) -> *mut c_char {
    match CString::new(value) {
        Ok(c) => c.into_raw(),
        Err(_) => {
            set_last_error("result contains an interior NUL byte");
            ptr::null_mut()
        }
    }
}

/// Run `f`, converting `Ok(String)` to an owned C string and `Err` to NULL +
/// last-error. Panics never unwind across the FFI boundary.
fn ffi_string<F: FnOnce() -> Result<String, Error>>(f: F) -> *mut c_char {
    clear_last_error();
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(s)) => into_c_string(s),
        Ok(Err(e)) => {
            set_last_error(format!("[{}] {}", e.code(), e));
            ptr::null_mut()
        }
        Err(_) => {
            set_last_error("internal panic in bilidesk-ffi");
            ptr::null_mut()
        }
    }
}

fn json_string<T: Serialize>(value: &T) -> Result<String, Error> {
    serde_json::to_string(value).map_err(|e| Error::Parse(e.to_string()))
}

unsafe fn c_str<'a>(p: *const c_char, name: &str) -> Result<&'a str, Error> {
    if p.is_null() {
        return Err(Error::InvalidInput(format!("{name} is NULL")));
    }
    CStr::from_ptr(p)
        .to_str()
        .map_err(|_| Error::InvalidInput(format!("{name} is not valid UTF-8")))
}

/// Optional C string: NULL or empty → `None`.
unsafe fn opt_c_str(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let s = CStr::from_ptr(p).to_string_lossy();
    if s.is_empty() {
        None
    } else {
        Some(s.into_owned())
    }
}

fn from_json<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_json::from_str(text).map_err(|e| Error::Parse(format!("JSON 解析失败: {e}")))
}

// ------------------------------------------------------------------ basics

/// Core version (same as the upstream release it tracks, `2.0.2`).
#[no_mangle]
pub extern "C" fn bilidesk_version() -> *const c_char {
    static VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
    VERSION.as_ptr() as *const c_char
}

/// Release a string returned by this library. NULL is a no-op.
///
/// # Safety
/// `s` must come from a `bilidesk_*` function or be NULL, and must not be freed twice.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

/// Message for the last failed call on this thread ("" when none).
/// The pointer is valid until the next `bilidesk_*` call on the same thread.
#[no_mangle]
pub extern "C" fn bilidesk_last_error() -> *const c_char {
    LAST_ERROR.with(|slot| slot.borrow().as_ptr())
}

// ------------------------------------------------------------------ pure helpers

#[no_mangle]
pub extern "C" fn bilidesk_av_to_bv(aid: i64) -> *mut c_char {
    ffi_string(|| {
        if aid <= 0 {
            return Err(Error::InvalidInput("aid must be positive".into()));
        }
        Ok(url::av_to_bv(aid))
    })
}

/// Returns the av number, or 0 when `bvid` is invalid.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_bv_to_av(bvid: *const c_char) -> i64 {
    let Ok(s) = c_str(bvid, "bvid") else {
        set_last_error("bvid is NULL or not UTF-8");
        return 0;
    };
    let av = url::bv_to_av(s);
    if av <= 0 {
        set_last_error("invalid bvid");
    }
    av
}

/// Extract the first BV id from text or URL; NULL when absent.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_extract_bvid(text: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let s = c_str(text, "text")?;
        url::extract_bvid(s)
            .ok_or_else(|| Error::InvalidInput("文本中没有 BV 号".into()))
            .map(|b| b.to_string())
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_sanitize_filename(name: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let s = c_str(name, "name")?;
        Ok(filename::sanitize(s, "video"))
    })
}

/// Quality label for a qn (`80` → `"1080P"`).
#[no_mangle]
pub extern "C" fn bilidesk_quality_label(qn: i32) -> *mut c_char {
    ffi_string(|| Ok(quality::label_of(qn).to_string()))
}

/// 32-character WBI mixin key derived from nav img/sub filenames.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_wbi_mixin_key(
    img_key: *const c_char,
    sub_key: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let img = c_str(img_key, "img_key")?;
        let sub = c_str(sub_key, "sub_key")?;
        let mixin = wbi::mixin_key(img, sub);
        if mixin.is_empty() {
            return Err(Error::WbiKeyUnavailable);
        }
        Ok(mixin)
    })
}

/// Sign a query object (`{"k":"v"}`) with WBI keys. Returns `k=v&...&wts=..&w_rid=..`.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_wbi_sign_query(
    img_key: *const c_char,
    sub_key: *const c_char,
    query_json: *const c_char,
    wts: i64,
) -> *mut c_char {
    ffi_string(|| {
        let img = c_str(img_key, "img_key")?;
        let sub = c_str(sub_key, "sub_key")?;
        let query = c_str(query_json, "query_json")?;
        let mut map: BTreeMap<String, String> = from_json(query)?;
        let mixin = wbi::mixin_key(img, sub);
        if mixin.is_empty() {
            return Err(Error::WbiKeyUnavailable);
        }
        let wts = if wts > 0 {
            wts
        } else {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        };
        wbi::sign_params(&mut map, &mixin, wts);
        Ok(map
            .iter()
            .map(|(k, v)| format!("{k}={}", wbi::encode_param(v)))
            .collect::<Vec<_>>()
            .join("&"))
    })
}

// ------------------------------------------------------------------ danmaku / subtitle / sponsor

#[no_mangle]
pub unsafe extern "C" fn bilidesk_danmaku_xml_to_json(xml: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let s = c_str(xml, "xml")?;
        json_string(&dm_xml::parse(s))
    })
}

/// Input: JSON array of `RawDanmaku`; output: Bilibili danmaku XML.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_danmaku_xml_from_json(json: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let list: Vec<RawDanmaku> = from_json(c_str(json, "json")?)?;
        Ok(dm_xml::write(list.iter()))
    })
}

/// Parse one `seg.so` protobuf body into a JSON array of `RawDanmaku`.
///
/// # Safety
/// `data` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_parse_protobuf_segments_json(
    data: *const u8,
    len: usize,
    max_count: usize,
) -> *mut c_char {
    ffi_string(|| {
        if data.is_null() && len > 0 {
            return Err(Error::InvalidInput("data is NULL".into()));
        }
        let bytes = if len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(data, len)
        };
        let max = if max_count == 0 { usize::MAX } else { max_count };
        json_string(&parse_seg_reply(bytes, max))
    })
}

/// Input: subtitle body JSON (`{"body":[{"from":..,"to":..,"content":".."}]}`).
#[no_mangle]
pub unsafe extern "C" fn bilidesk_subtitle_json_to_srt(json: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let root: serde_json::Value = from_json(c_str(json, "json")?)?;
        let cues = subtitle::parse_body(&root);
        Ok(subtitle::to_srt(&cues))
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_subtitle_json_to_text(json: *const c_char) -> *mut c_char {
    ffi_string(|| {
        let root: serde_json::Value = from_json(c_str(json, "json")?)?;
        let cues = subtitle::parse_body(&root);
        Ok(subtitle::to_text(&cues))
    })
}

/// Input: raw SponsorBlock API JSON; output: filtered JSON array of `SponsorSegment`.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_sponsorblock_filter_json(
    json: *const c_char,
    cid: i64,
    categories_csv: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let raw = c_str(json, "json")?;
        let cats = opt_c_str(categories_csv).unwrap_or_default();
        let segments = sponsorblock::parse_segments(raw)
            .ok_or_else(|| Error::Parse("SponsorBlock 响应格式错误".into()))?;
        json_string(&sponsorblock::select_segments(&segments, cid, &cats))
    })
}

/// Input: JSON array of `DashVideoTrack`; output: the chosen track JSON or NULL.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_select_dash_video_json(
    tracks_json: *const c_char,
    requested_qn: i32,
) -> *mut c_char {
    ffi_string(|| {
        let tracks: Vec<DashVideoTrack> = from_json(c_str(tracks_json, "tracks_json")?)?;
        let chosen = quality::select_dash_video(&tracks, requested_qn)
            .ok_or_else(|| Error::InvalidInput("没有可用的 DASH 视频流".into()))?;
        json_string(chosen)
    })
}

// ------------------------------------------------------------------ HTTP client

/// Opaque client handle.
pub struct BiliDeskClient {
    inner: BiliClient,
}

/// Create a client. `api_base` / `passport_base` NULL → production defaults;
/// `cookie` NULL → empty; `wbi_img` + `wbi_sub` NULL → keys fetched from `nav`.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_new(
    api_base: *const c_char,
    passport_base: *const c_char,
    cookie: *const c_char,
    timeout_ms: u64,
    wbi_img: *const c_char,
    wbi_sub: *const c_char,
) -> *mut BiliDeskClient {
    let result = catch_unwind(|| {
        let mut cfg = ClientConfig::new();
        if let Some(base) = opt_c_str(api_base) {
            cfg = cfg.api_base(base);
        }
        if let Some(base) = opt_c_str(passport_base) {
            cfg = cfg.passport_base(base);
        }
        if let Some(c) = opt_c_str(cookie) {
            cfg = cfg.cookie(c);
        }
        if timeout_ms > 0 {
            cfg = cfg.timeout(Duration::from_millis(timeout_ms));
        }
        if let (Some(img), Some(sub)) = (opt_c_str(wbi_img), opt_c_str(wbi_sub)) {
            cfg = cfg.wbi_keys(img, sub);
        }
        Box::into_raw(Box::new(BiliDeskClient {
            inner: BiliClient::new(cfg),
        }))
    });
    match result {
        Ok(p) => p,
        Err(_) => {
            set_last_error("internal panic in bilidesk_client_new");
            ptr::null_mut()
        }
    }
}

/// # Safety
/// `client` must be a pointer returned by `bilidesk_client_new` (or NULL).
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_free(client: *mut BiliDeskClient) {
    if !client.is_null() {
        drop(Box::from_raw(client));
    }
}

unsafe fn client_ref<'a>(client: *mut BiliDeskClient) -> Result<&'a BiliClient, Error> {
    if client.is_null() {
        return Err(Error::InvalidInput("client is NULL".into()));
    }
    Ok(&(*client).inner)
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_set_cookie(
    client: *mut BiliDeskClient,
    cookie: *const c_char,
) {
    if let Ok(c) = client_ref(client) {
        c.set_cookie(opt_c_str(cookie).unwrap_or_default());
    }
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_nav_json(client: *mut BiliDeskClient) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        json_string(&c.nav()?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_view_json(
    client: *mut BiliDeskClient,
    bvid: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let bvid = c_str(bvid, "bvid")?;
        json_string(&c.view(bvid)?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_playurl_json(
    client: *mut BiliDeskClient,
    bvid: *const c_char,
    cid: i64,
    qn: i32,
    high_quality_audio: i32,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let bvid = c_str(bvid, "bvid")?;
        if cid <= 0 {
            return Err(Error::InvalidInput("cid must be positive".into()));
        }
        json_string(&c.playurl(bvid, cid, qn, high_quality_audio != 0)?)
    })
}

/// Muxed (single MP4 with audio) playback URL for in-app players.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_playurl_muxed_json(
    client: *mut BiliDeskClient,
    bvid: *const c_char,
    cid: i64,
    qn: i32,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let bvid = c_str(bvid, "bvid")?;
        if cid <= 0 {
            return Err(Error::InvalidInput("cid must be positive".into()));
        }
        json_string(&c.playurl_muxed(bvid, cid, qn)?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_search_json(
    client: *mut BiliDeskClient,
    keyword: *const c_char,
    page: u32,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let keyword = c_str(keyword, "keyword")?;
        json_string(&c.search(keyword, page)?)
    })
}

/// PGC bangumi recommendations. `season_type`: 1 anime / 2 movie / 3 documentary /
/// 5 teleplay / 7 variety; `order`: 0 updated / 1 danmaku / 2 plays / 3 follows /
/// 4 score / 5 air date. Returns `BangumiPage` JSON.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_bangumi_recommend_json(
    client: *mut BiliDeskClient,
    season_type: i32,
    order: i32,
    page: u32,
    ps: i32,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        json_string(&c.bangumi_recommend(season_type, order, page, ps)?)
    })
}

/// PGC bangumi detail + episode list. Pass `season_id` (and ep_id = 0) or
/// `ep_id` (and season_id = 0). Returns `BangumiDetail` JSON.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_bangumi_detail_json(
    client: *mut BiliDeskClient,
    season_id: i64,
    ep_id: i64,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        json_string(&c.bangumi_detail(season_id, ep_id)?)
    })
}

/// Creator series / "course" attached to a video. Returns `CourseInfo` JSON, or
/// the literal `null` (non-NULL pointer) when the video is not in a series.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_course_json(
    client: *mut BiliDeskClient,
    bvid: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let bvid = c_str(bvid, "bvid")?;
        match c.course(bvid)? {
            Some(info) => json_string(&info),
            None => Ok("null".to_string()),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_danmaku_json(
    client: *mut BiliDeskClient,
    cid: i64,
    duration_sec: i32,
    max: i32,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        if cid <= 0 {
            return Err(Error::InvalidInput("cid must be positive".into()));
        }
        json_string(&c.danmaku(cid, duration_sec, max))
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_player_info_json(
    client: *mut BiliDeskClient,
    bvid: *const c_char,
    cid: i64,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let bvid = c_str(bvid, "bvid")?;
        if cid <= 0 {
            return Err(Error::InvalidInput("cid must be positive".into()));
        }
        json_string(&c.player_info(bvid, cid)?)
    })
}

/// Fetch a subtitle body URL and return SRT text.
#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_fetch_subtitle_srt(
    client: *mut BiliDeskClient,
    url: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let url = c_str(url, "url")?;
        let cues = c.fetch_subtitle(url)?;
        Ok(subtitle::to_srt(&cues))
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_qr_generate_json(client: *mut BiliDeskClient) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        json_string(&c.qr_login_generate()?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn bilidesk_client_qr_poll_json(
    client: *mut BiliDeskClient,
    qrcode_key: *const c_char,
) -> *mut c_char {
    ffi_string(|| {
        let c = client_ref(client)?;
        let key = c_str(qrcode_key, "qrcode_key")?;
        json_string(&c.qr_login_poll(key))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn take(p: *mut c_char) -> String {
        assert!(!p.is_null(), "unexpected NULL: {}", unsafe {
            CStr::from_ptr(bilidesk_last_error()).to_string_lossy()
        });
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        unsafe { bilidesk_string_free(p) };
        s
    }

    fn cstring(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    #[test]
    fn version_and_error_channel() {
        let v = unsafe { CStr::from_ptr(bilidesk_version()) }.to_str().unwrap();
        assert!(!v.is_empty());
        assert_eq!(unsafe { bilidesk_bv_to_av(ptr::null()) }, 0);
        let err = unsafe { CStr::from_ptr(bilidesk_last_error()) }.to_str().unwrap();
        assert!(err.contains("NULL"));
        let bad = cstring("not-a-bv");
        assert_eq!(unsafe { bilidesk_bv_to_av(bad.as_ptr()) }, 0);
        let err = unsafe { CStr::from_ptr(bilidesk_last_error()) }.to_str().unwrap();
        assert!(err.contains("invalid"));
    }

    #[test]
    fn pure_helpers_round_trip() {
        let bv = take(bilidesk_av_to_bv(2));
        assert_eq!(bv, "BV1xx411c7mD");
        let c = cstring(&bv);
        assert_eq!(unsafe { bilidesk_bv_to_av(c.as_ptr()) }, 2);

        let text = cstring("https://www.bilibili.com/video/BV17x411w7KC?p=1");
        assert_eq!(take(unsafe { bilidesk_extract_bvid(text.as_ptr()) }), "BV17x411w7KC");

        let name = cstring("a/b:c*?\"<>| ");
        assert_eq!(take(unsafe { bilidesk_sanitize_filename(name.as_ptr()) }), "a_b_c______");
        assert_eq!(take(bilidesk_quality_label(80)), "1080P");
    }

    #[test]
    fn wbi_mixin_key_export_matches_core() {
        let img = cstring("7cd084941338484aae1ad9425b84077c");
        let sub = cstring("4932caff0ff746eab6f01bf08b70ac45");
        let key = take(unsafe { bilidesk_wbi_mixin_key(img.as_ptr(), sub.as_ptr()) });
        assert_eq!(key, "ea1db124af3c7062474693fa704f4ff8");
        assert_eq!(key.len(), 32);
        let null = unsafe { bilidesk_wbi_mixin_key(img.as_ptr(), ptr::null()) };
        assert!(null.is_null());
        // Short names are padded with '0' in C# too — same result, 32 chars.
        let short = cstring("abc");
        let short_sub = cstring("def");
        let s = take(unsafe { bilidesk_wbi_mixin_key(short.as_ptr(), short_sub.as_ptr()) });
        assert_eq!(s.len(), 32);
        assert_eq!(s, wbi::mixin_key("abc", "def"));
    }

    #[test]
    fn wbi_sign_query_matches_core() {
        let img = cstring("7cd084941338484aae1ad9425b84077c");
        let sub = cstring("4932caff0ff746eab6f01bf08b70ac45");
        let q = cstring(r#"{"foo":"bar","z":"1"}"#);
        let signed = take(unsafe { bilidesk_wbi_sign_query(img.as_ptr(), sub.as_ptr(), q.as_ptr(), 1700000000) });
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        map.insert("foo".into(), "bar".into());
        map.insert("z".into(), "1".into());
        wbi::sign_params(&mut map, &wbi::mixin_key("7cd084941338484aae1ad9425b84077c", "4932caff0ff746eab6f01bf08b70ac45"), 1700000000);
        let expected = map
            .iter()
            .map(|(k, v)| format!("{k}={}", wbi::encode_param(v)))
            .collect::<Vec<_>>()
            .join("&");
        assert_eq!(signed, expected);
        assert!(signed.contains("w_rid="));
    }

    #[test]
    fn danmaku_xml_and_protobuf_bridge() {
        let xml = cstring("<i><d p=\"1.5,1,25,16777215,0,0,0,0\">前方高能</d></i>");
        let json = take(unsafe { bilidesk_danmaku_xml_to_json(xml.as_ptr()) });
        let list: Vec<RawDanmaku> = serde_json::from_str(&json).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text, "前方高能");
        assert_eq!(list[0].time, 1.5);

        let back = cstring(&json);
        let out_xml = take(unsafe { bilidesk_danmaku_xml_from_json(back.as_ptr()) });
        assert!(out_xml.contains("前方高能"));

        // Empty protobuf body is valid and yields an empty list.
        let empty = take(unsafe { bilidesk_parse_protobuf_segments_json(ptr::null(), 0, 0) });
        assert_eq!(empty, "[]");
    }

    #[test]
    fn json_helpers_and_null_client() {
        let sub = cstring(r#"{"body":[{"from":0,"to":1.5,"content":"hi"}]}"#);
        let srt = take(unsafe { bilidesk_subtitle_json_to_srt(sub.as_ptr()) });
        assert!(srt.contains("00:00:00,000 --> 00:00:01,500"));
        assert!(srt.contains("hi"));

        let sb = cstring(r#"[{"segment":[0.0,5.5],"category":"sponsor","actionType":"skip","UUID":"u","videoDuration":60,"votes":1}]"#);
        let cats = cstring("sponsor");
        let filtered = take(unsafe { bilidesk_sponsorblock_filter_json(sb.as_ptr(), 100, cats.as_ptr()) });
        let arr: Value = serde_json::from_str(&filtered).unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 1);

        let tracks = cstring(r#"[{"id":80,"codecs":"hev1.2.4.L120","bandwidth":1000,"base_url":"https://cdn/80.m4s","backup_urls":[]},{"id":64,"codecs":"avc1.4D401F","bandwidth":900,"base_url":"https://cdn/64.m4s","backup_urls":[]}]"#);
        let chosen = take(unsafe { bilidesk_select_dash_video_json(tracks.as_ptr(), 80) });
        let v: Value = serde_json::from_str(&chosen).unwrap();
        assert_eq!(v["id"], 80);

        assert!(unsafe { bilidesk_client_view_json(ptr::null_mut(), tracks.as_ptr()) }.is_null());
        let err = unsafe { CStr::from_ptr(bilidesk_last_error()) }.to_str().unwrap();
        assert!(err.contains("client is NULL"));
    }
}
