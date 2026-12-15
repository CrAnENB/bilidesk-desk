//! HTTP-level tests for `BiliClient` against a local mock server. No external
//! network is touched; each test asserts both request shape and parsed response.

use bilidesk_core::api::{BiliClient, ClientConfig, QrLoginState};
use bilidesk_core::wbi;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use url::Url;

const IMG: &str = "7cd084941338484aae1ad9425b84077c";
const SUB: &str = "4932caff0ff746eab6f01bf08b70ac45";
const MIXIN: &str = "ea1db124af3c7062474693fa704f4ff8";

#[derive(Clone)]
struct MockResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl MockResponse {
    fn json(v: Value) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::to_vec(&v).unwrap(),
        }
    }

    fn bytes(status: u16, headers: &[(&str, &str)], body: Vec<u8>) -> Self {
        Self {
            status,
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body,
        }
    }
}

#[derive(Clone, Debug)]
struct Captured {
    target: String,
    path: String,
    query: Vec<(String, String)>,
    headers: HashMap<String, String>,
}

impl Captured {
    fn q(&self, key: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

struct MockServer {
    base: String,
    captured: Arc<Mutex<Vec<Captured>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        304 => "Not Modified",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Status",
    }
}

impl MockServer {
    fn start(responses: Vec<MockResponse>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let cap = captured.clone();
        let stop_flag = stop.clone();
        let handle = thread::spawn(move || {
            let mut idx = 0usize;
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        handle_conn(stream, &responses, &mut idx, &cap);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base: format!("http://{addr}"),
            captured,
            stop,
            handle: Some(handle),
        }
    }

    fn requests(&self) -> Vec<Captured> {
        self.captured.lock().unwrap().clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_conn(
    mut stream: TcpStream,
    responses: &[MockResponse],
    idx: &mut usize,
    captured: &Arc<Mutex<Vec<Captured>>>,
) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let first = text.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in text.lines().skip(1) {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let parsed = Url::parse(&format!("http://placeholder{target}")).unwrap();
    let query: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    captured.lock().unwrap().push(Captured {
        target,
        path: parsed.path().to_string(),
        query,
        headers,
    });

    let resp = responses.get(*idx).cloned().unwrap_or(MockResponse::bytes(
        500,
        &[],
        b"unexpected request".to_vec(),
    ));
    *idx += 1;

    let mut head = format!("HTTP/1.1 {} {}\r\n", resp.status, reason(resp.status));
    for (k, v) in &resp.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        resp.body.len()
    ));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&resp.body);
    let _ = stream.flush();
}

fn client_for(server: &MockServer, wbi: bool) -> BiliClient {
    let mut cfg = ClientConfig::new()
        .api_base(&server.base)
        .passport_base(&server.base)
        .timeout(Duration::from_secs(5))
        .risk_policy(2, Duration::from_millis(1));
    if wbi {
        cfg = cfg.wbi_keys(IMG, SUB);
    }
    BiliClient::new(cfg)
}

fn nav_json() -> Value {
    json!({
        "code": -101, "message": "账号未登录",
        "data": {
            "isLogin": false,
            "wbi_img": {
                "img_url": format!("https://i0.hdslb.com/bfs/wbi/{IMG}.png"),
                "sub_url": format!("https://i0.hdslb.com/bfs/wbi/{SUB}.png")
            }
        }
    })
}

fn verify_wbi_signature(req: &Captured, mixin: &str) {
    let mut map = BTreeMap::new();
    let mut w_rid: Option<String> = None;
    let mut wts: Option<i64> = None;
    for (k, v) in &req.query {
        if k == "w_rid" {
            w_rid = Some(v.clone());
        } else if k == "wts" {
            wts = Some(v.parse::<i64>().unwrap());
        } else {
            map.insert(k.clone(), v.clone());
        }
    }
    let wts = wts.expect("wts missing");
    map.insert("wts".into(), wts.to_string());
    wbi::sign_params(&mut map, mixin, wts);
    assert_eq!(
        map.get("w_rid").cloned(),
        w_rid,
        "w_rid must match md5(sorted query + mixin)"
    );
}

fn view_json() -> Value {
    json!({
        "code": 0, "message": "0",
        "data": {
            "bvid": "BV1xx411c7mD", "aid": 2, "cid": 100, "title": "测试视频",
            "desc": "简介", "pic": "//i0.hdslb.com/a.jpg", "duration": 90, "pubdate": 1700000000,
            "owner": {"mid": 42, "name": "UP主", "face": "//i1.hdslb.com/f.jpg"},
            "stat": {"view": 10, "danmaku": 2, "reply": 3, "favorite": 4, "coin": 5, "share": 6, "like": 7},
            "pages": [{"cid": 101, "page": 1, "part": "P1", "duration": 90}]
        }
    })
}

fn playurl_dash_json() -> Value {
    json!({
        "code": 0, "message": "0",
        "data": {
            "timelength": 90000, "last_play_time": 12345, "last_play_cid": 100,
            "quality": 64,
            "dash": {
                "video": [
                    {"id": 120, "codecs": "avc1.640033", "bandwidth": 12600000, "baseUrl": "https://cdn.example/120-avc.m4s"},
                    {"id": 80, "codecs": "avc1.640032", "bandwidth": 2670000, "baseUrl": "https://cdn.example/80-avc.m4s"},
                    {"id": 80, "codecs": "hev1.2.4.L120", "bandwidth": 1340000, "baseUrl": "https://cdn.example/80-hevc.m4s", "backupUrl": ["https://b.example/80-hevc.m4s"]},
                    {"id": 64, "codecs": "avc1.4D401F", "bandwidth": 1000000, "baseUrl": "https://cdn.example/64-avc.m4s"}
                ],
                "audio": [
                    {"id": 30280, "bandwidth": 320000, "baseUrl": "https://cdn.example/a192.m4s"},
                    {"id": 30216, "bandwidth": 64000, "baseUrl": "https://cdn.example/a64.m4s"}
                ],
                "flac": {"display": true, "audio": {"id": 30251, "bandwidth": 900000, "baseUrl": "https://cdn.example/flac.m4s"}},
                "dolby": {"audio": [{"id": 30250, "bandwidth": 400000, "baseUrl": "https://cdn.example/dolby.m4s"}]}
            }
        }
    })
}

fn playurl_durl_json() -> Value {
    json!({
        "code": 0, "message": "0",
        "data": {
            "timelength": 30000, "quality": 32, "accept_quality": [64, 32, 16],
            "durl": [
                {"order": 1, "length": 30000, "url": "https://cdn.example/durl-1.mp4", "backup_url": ["https://backup.example/durl-1.mp4"]},
                {"order": 2, "length": 1000, "url": "https://cdn.example/durl-2.mp4"}
            ]
        }
    })
}

// ---------------------------------------------------------------- tests

#[test]
fn view_parses_payload_and_sends_browser_headers() {
    let server = MockServer::start(vec![MockResponse::json(view_json())]);
    let client = client_for(&server, false);
    let info = client.view("BV1xx411c7mD").unwrap();
    assert_eq!(info.title, "测试视频");
    assert_eq!(info.cid, 100);
    assert_eq!(info.owner.name, "UP主");
    assert_eq!(info.pic, "https://i0.hdslb.com/a.jpg");
    assert_eq!(info.stat.like, 7);
    assert_eq!(info.pages[0].cid, 101);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, "/x/web-interface/view");
    assert_eq!(reqs[0].q("bvid"), Some("BV1xx411c7mD"));
    let ua = reqs[0].headers.get("user-agent").unwrap();
    assert!(ua.contains("Chrome/131.0.0.0"));
    assert!(!ua.contains("Edg/"));
    assert_eq!(reqs[0].headers.get("referer").map(String::as_str), Some("https://www.bilibili.com/"));
}

#[test]
fn view_api_error_carries_business_code() {
    let server = MockServer::start(vec![MockResponse::json(json!({"code": -404, "message": "啥都木有"}))]);
    let client = client_for(&server, false);
    let err = client.view("BV1xx411c7mD").unwrap_err();
    assert_eq!(err.code(), -404);
    assert!(err.to_string().contains("啥都木有"));
}

#[test]
fn playurl_signs_request_and_selects_hevc_with_best_audio() {
    let server = MockServer::start(vec![MockResponse::json(playurl_dash_json())]);
    let client = client_for(&server, true);
    client.set_cookie("SESSDATA=abc; bili_jct=xyz");

    let res = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap();
    assert_eq!(res.source, "dash");
    assert_eq!(res.quality, 80);
    assert_eq!(res.video_url, "https://cdn.example/80-hevc.m4s");
    assert_eq!(res.backup_urls, vec!["https://b.example/80-hevc.m4s".to_string()]);
    assert_eq!(res.audio_url.as_deref(), Some("https://cdn.example/flac.m4s"));
    assert_eq!(res.audio_backup_urls.len(), 0);
    assert_eq!(res.qualities, vec![120, 80, 64]);
    assert_eq!(res.duration_ms, 90000);
    assert_eq!(res.last_play_ms, 12345);
    assert_eq!(res.last_play_cid, 100);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 1);
    let req = &reqs[0];
    assert_eq!(req.path, "/x/player/wbi/playurl");
    assert_eq!(req.q("bvid"), Some("BV1xx411c7mD"));
    assert_eq!(req.q("cid"), Some("100"));
    assert_eq!(req.q("qn"), Some("80"));
    assert_eq!(req.q("fnval"), Some("16"));
    assert_eq!(req.q("fnver"), Some("0"));
    assert_eq!(req.q("fourk"), Some("1"));
    assert_eq!(req.q("try_look"), Some("1"));
    assert_eq!(req.headers.get("cookie").map(String::as_str), Some("SESSDATA=abc; bili_jct=xyz"));
    assert_eq!(req.headers.get("referer").map(String::as_str), Some("https://www.bilibili.com/"));
    verify_wbi_signature(req, MIXIN);
}

#[test]
fn playurl_muxed_requests_fnval_1_and_parses_durl() {
    let server = MockServer::start(vec![MockResponse::json(playurl_durl_json())]);
    let client = client_for(&server, true);

    let res = client.playurl_muxed("BV1xx411c7mD", 100, 80).unwrap();
    assert_eq!(res.source, "durl");
    assert_eq!(res.video_url, "https://cdn.example/durl-1.mp4");
    assert_eq!(res.audio_url, None);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, "/x/player/wbi/playurl");
    assert_eq!(reqs[0].q("fnval"), Some("1"));
    verify_wbi_signature(&reqs[0], MIXIN);
}

#[test]
fn playurl_auto_requests_4k_and_falls_back_to_regular_tier() {
    let server = MockServer::start(vec![MockResponse::json(playurl_dash_json())]);
    let client = client_for(&server, true);
    let res = client.playurl("BV1xx411c7mD", 100, 0, true).unwrap();
    assert_eq!(res.quality, 120);
    assert_eq!(res.video_url, "https://cdn.example/120-avc.m4s");
    let req = server.requests().remove(0);
    assert_eq!(req.q("qn"), Some("120"));
    assert_eq!(req.q("fnval"), Some("4048"));
}

#[test]
fn playurl_minus_403_refreshes_wbi_keys_once_then_succeeds() {
    let server = MockServer::start(vec![
        MockResponse::json(nav_json()),
        MockResponse::json(json!({"code": -403, "message": "访问权限不足"})),
        MockResponse::json(nav_json()),
        MockResponse::json(playurl_dash_json()),
    ]);
    let client = client_for(&server, false);
    let res = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap();
    assert_eq!(res.quality, 80);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 4);
    assert_eq!(reqs[0].path, "/x/web-interface/nav");
    assert_eq!(reqs[1].path, "/x/player/wbi/playurl");
    assert_eq!(reqs[2].path, "/x/web-interface/nav");
    assert_eq!(reqs[3].path, "/x/player/wbi/playurl");
    verify_wbi_signature(&reqs[1], MIXIN);
    verify_wbi_signature(&reqs[3], MIXIN);
}

#[test]
fn playurl_minus_403_does_not_loop_forever() {
    let server = MockServer::start(vec![
        MockResponse::json(json!({"code": -403, "message": "签名失败"})),
        MockResponse::json(nav_json()),
        MockResponse::json(json!({"code": -403, "message": "签名失败"})),
    ]);
    let client = client_for(&server, true);
    let err = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap_err();
    assert_eq!(err.code(), -403);
    let reqs = server.requests();
    assert_eq!(reqs.len(), 3, "initial + refresh nav + one retry");
    assert_eq!(reqs[0].path, "/x/player/wbi/playurl");
    assert_eq!(reqs[1].path, "/x/web-interface/nav");
    assert_eq!(reqs[2].path, "/x/player/wbi/playurl");
}

#[test]
fn playurl_minus_412_retries_then_returns_localized_message() {
    let server = MockServer::start(vec![
        MockResponse::json(json!({"code": -412, "message": "request was banned"})),
        MockResponse::json(json!({"code": -412, "message": "request was banned"})),
        MockResponse::json(json!({"code": -412, "message": "request was banned"})),
    ]);
    let client = client_for(&server, true);
    let err = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap_err();
    assert_eq!(err.code(), -412);
    assert_eq!(err.to_string(), "当前网络请求过于频繁(B站限流), 请稍候再试 (code -412)");
    assert_eq!(server.requests().len(), 3); // initial + 2 retries
}

#[test]
fn playurl_minus_412_recovers_on_retry() {
    let server = MockServer::start(vec![
        MockResponse::json(json!({"code": -412, "message": "request was banned"})),
        MockResponse::json(playurl_dash_json()),
    ]);
    let client = client_for(&server, true);
    let res = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap();
    assert_eq!(res.quality, 80);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn non_json_response_is_parse_error_code_minus_2() {
    let server = MockServer::start(vec![MockResponse::bytes(
        200,
        &[("Content-Type", "text/html")],
        b"<html><body>risk control page</body></html>".to_vec(),
    )]);
    let client = client_for(&server, false);
    let err = client.view("BV1xx411c7mD").unwrap_err();
    assert_eq!(err.code(), -2);
    assert!(err.to_string().contains("响应解析失败"));
    assert!(err.to_string().contains("risk control page"));
}

#[test]
fn playurl_uses_durl_when_dash_is_absent() {
    let server = MockServer::start(vec![MockResponse::json(playurl_durl_json())]);
    let client = client_for(&server, true);
    let res = client.playurl("BV1xx411c7mD", 100, 64, false).unwrap();
    assert_eq!(res.source, "durl");
    assert_eq!(res.quality, 32);
    assert_eq!(res.qualities, vec![64, 32, 16]);
    assert_eq!(res.video_url, "https://cdn.example/durl-1.mp4");
    assert_eq!(res.backup_urls, vec!["https://backup.example/durl-1.mp4".to_string()]);
    assert!(res.audio_url.is_none());
}

#[test]
fn playurl_without_any_url_is_parse_error() {
    let server = MockServer::start(vec![MockResponse::json(json!({"code": 0, "data": {"timelength": 1}}))]);
    let client = client_for(&server, true);
    let err = client.playurl("BV1xx411c7mD", 100, 80, false).unwrap_err();
    assert_eq!(err.code(), -2);
    assert!(err.to_string().contains("没有可用的播放地址"));
}

#[test]
fn view_fetches_unsigned_but_search_signs() {
    let server = MockServer::start(vec![MockResponse::json(json!({
        "code": 0,
        "data": {"result": [
            {"bvid": "BV1xx411c7mD", "title": "<em class=\"keyword\">Rust</em> 教程", "author": "A", "mid": 1, "play": 100, "duration": "10:00", "pic": "//i0.hdslb.com/p.jpg", "description": "d"},
            {"title": "no bvid"}
        ]}
    }))]);
    let client = client_for(&server, true);
    let items = client.search("Rust 教程", 1).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Rust 教程");
    assert_eq!(items[0].cover, "https://i0.hdslb.com/p.jpg");

    let req = server.requests().remove(0);
    assert_eq!(req.path, "/x/web-interface/wbi/search/type");
    assert_eq!(req.q("search_type"), Some("video"));
    assert_eq!(req.q("keyword"), Some("Rust 教程"));
    assert_eq!(req.q("page"), Some("1"));
    verify_wbi_signature(&req, MIXIN);
}

#[test]
fn danmaku_segment_handles_304_json_error_and_protobuf() {
    // 304 is a normal "no danmaku in this window" response.
    let server = MockServer::start(vec![
        MockResponse::bytes(304, &[("Bili-Status-Code", "-304")], Vec::new()),
        MockResponse::json(json!({"code": -412, "message": "request was banned"})),
        MockResponse::bytes(200, &[], protobuf_reply()),
    ]);
    let client = client_for(&server, false);

    assert!(client.danmaku_segment(100, 1).unwrap().is_empty());
    let err = client.danmaku_segment(100, 2).unwrap_err();
    assert_eq!(err.code(), -412);
    let seg = client.danmaku_segment(100, 3).unwrap();
    assert_eq!(seg.len(), 2);
    assert_eq!(seg[0].text, "前方高能");
    assert_eq!(seg[0].mode, 1);

    let reqs = server.requests();
    assert_eq!(reqs[0].q("oid"), Some("100"));
    assert_eq!(reqs[0].q("segment_index"), Some("1"));
    assert_eq!(reqs[0].path, "/x/v2/dm/web/seg.so");
}

fn put_varint(mut v: u64, out: &mut Vec<u8>) {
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

fn put_field_varint(field: u32, v: u64, out: &mut Vec<u8>) {
    put_varint(((field << 3) | 0) as u64, out);
    put_varint(v, out);
}

fn put_field_bytes(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
    put_varint(((field << 3) | 2) as u64, out);
    put_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn elem(progress_ms: u64, mode: u64, color: u64, content: &str) -> Vec<u8> {
    let mut e = Vec::new();
    put_field_varint(2, progress_ms, &mut e);
    put_field_varint(3, mode, &mut e);
    put_field_varint(5, color, &mut e);
    put_field_bytes(7, content.as_bytes(), &mut e);
    e
}

fn protobuf_reply() -> Vec<u8> {
    let mut r = Vec::new();
    put_field_bytes(1, &elem(1500, 1, 0xFFFFFF, "前方高能"), &mut r);
    put_field_bytes(1, &elem(2500, 5, 0xFF0000, "顶部"), &mut r);
    r
}

#[test]
fn danmaku_merges_segments_and_applies_quota() {
    // duration 900s → ceil(900/360) = 3 segments; 2 non-empty, max=2 → 1 per segment.
    let seg1 = {
        let mut r = Vec::new();
        put_field_bytes(1, &elem(100, 1, 0xFFFFFF, "a1"), &mut r);
        put_field_bytes(1, &elem(200, 1, 0xFFFFFF, "a2"), &mut r);
        r
    };
    let seg2 = {
        let mut r = Vec::new();
        put_field_bytes(1, &elem(500, 1, 0xFFFFFF, "b1"), &mut r);
        put_field_bytes(1, &elem(600, 1, 0xFFFFFF, "b2"), &mut r);
        r
    };
    let server = MockServer::start(vec![
        MockResponse::bytes(200, &[], seg1),
        MockResponse::bytes(200, &[], seg2),
        MockResponse::bytes(304, &[("Bili-Status-Code", "-304")], Vec::new()),
    ]);
    let client = client_for(&server, false);
    let list = client.danmaku(100, 900, 2);
    assert_eq!(list.len(), 2);
    assert!(list[0].time < list[1].time);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn subtitles_wbi_endpoint_parses_tracks() {
    let server = MockServer::start(vec![MockResponse::json(json!({
        "code": 0,
        "data": {
            "need_login_subtitle": false,
            "subtitle": {"subtitles": [
                {"id_str": "1", "lan": "zh-Hans", "lan_doc": "中文(简体)", "subtitle_url": "//aisubtitle.hdslb.com/bfs/cc/1.json"},
                {"id_str": "2", "lan": "ai-zh", "lan_doc": "中文(自动生成)", "subtitle_url_v2": "//subtitle.bilibili.com/%01%1B%5Cjunk"},
                {"id_str": "3", "lan": "en", "lan_doc": "English", "subtitle_url": "/"}
            ]}
        }
    }))]);
    let client = client_for(&server, true);
    let info = client.player_info("BV1xx411c7mD", 100).unwrap();
    assert!(!info.need_login);
    assert_eq!(info.tracks.len(), 2);
    assert_eq!(info.tracks[0].url, "https://aisubtitle.hdslb.com/bfs/cc/1.json");
    let req = server.requests().remove(0);
    assert_eq!(req.path, "/x/player/wbi/v2");
    assert_eq!(req.q("bvid"), Some("BV1xx411c7mD"));
    assert_eq!(req.q("cid"), Some("100"));
    verify_wbi_signature(&req, MIXIN);
}

#[test]
fn subtitles_fall_back_to_legacy_endpoint_on_minus_403() {
    let legacy = json!({
        "code": 0,
        "data": {"subtitle": {"subtitles": [
            {"id_str": "9", "lan": "zh-Hans", "lan_doc": "中文", "subtitle_url": "//aisubtitle.hdslb.com/bfs/cc/9.json"}
        ]}}
    });
    let server = MockServer::start(vec![
        MockResponse::json(json!({"code": -403, "message": "访问权限不足"})),
        MockResponse::json(nav_json()),
        MockResponse::json(json!({"code": -403, "message": "访问权限不足"})),
        MockResponse::json(legacy),
    ]);
    let client = client_for(&server, true);
    let info = client.player_info("BV1xx411c7mD", 100).unwrap();
    assert_eq!(info.tracks.len(), 1);
    assert_eq!(info.tracks[0].id, "9");
    let reqs = server.requests();
    assert_eq!(reqs.len(), 4);
    assert_eq!(reqs[0].path, "/x/player/wbi/v2");
    assert_eq!(reqs[1].path, "/x/web-interface/nav");
    assert_eq!(reqs[2].path, "/x/player/wbi/v2");
    assert_eq!(reqs[3].path, "/x/player/v2");
    assert_eq!(reqs[3].q("bvid"), Some("BV1xx411c7mD"));
    assert_eq!(reqs[3].q("cid"), Some("100"));
}

#[test]
fn subtitle_body_download_parses_cues() {
    let server = MockServer::start(vec![MockResponse::json(json!({
        "body": [
            {"from": 0.0, "to": 1.5, "content": " 第一句 "},
            {"from": 2.0, "to": 1.0, "content": "坏数据"},
            {"from": 2.5, "to": 3.0, "content": "第二句"}
        ]
    }))]);
    let client = client_for(&server, false);
    let cues = client.fetch_subtitle(&format!("{}/subtitle.json", server.base)).unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!(cues[0].content, "第一句");
    assert_eq!(cues[0].to_ms, 1500);
    assert_eq!(cues[1].from_ms, 2500);
}

#[test]
fn qr_login_generate_and_poll_states() {
    let server = MockServer::start(vec![
        MockResponse::json(json!({
            "code": 0,
            "data": {"url": "https://www.bilibili.com/h5/login?oauthKey=abc", "qrcode_key": "abc123"}
        })),
        MockResponse::json(json!({"code": 0, "data": {"code": 86101, "message": "未扫码"}})),
        MockResponse::json(json!({"code": 0, "data": {"code": 86090, "message": "已扫码未确认"}})),
        MockResponse::bytes(
            200,
            &[
                ("Content-Type", "application/json"),
                ("Set-Cookie", "DedeUserID=12345; Path=/; HttpOnly"),
            ],
            serde_json::to_vec(&json!({
                "code": 0,
                "data": {
                    "code": 0,
                    "message": "",
                    "url": "https://passport.biligame.com/crossDomain?DedeUserID=12345&SESSDATA=abc%2Cdef&bili_jct=jct&gourl=https%3A%2F%2Fwww.bilibili.com"
                }
            }))
            .unwrap(),
        ),
        MockResponse::json(json!({"code": 0, "data": {"code": 86038, "message": "二维码已失效"}})),
    ]);
    let client = client_for(&server, false);

    let qr = client.qr_login_generate().unwrap();
    assert_eq!(qr.qrcode_key, "abc123");
    assert!(qr.url.contains("oauthKey=abc"));

    assert_eq!(client.qr_login_poll("abc123").state, QrLoginState::Waiting);
    assert_eq!(client.qr_login_poll("abc123").state, QrLoginState::Scanned);

    let ok = client.qr_login_poll("abc123");
    assert_eq!(ok.state, QrLoginState::Success);
    let cookie = ok.cookie.unwrap();
    assert!(cookie.contains("DedeUserID=12345"));
    assert!(cookie.contains("SESSDATA=abc,def"));
    assert!(cookie.contains("bili_jct=jct"));
    assert!(!cookie.contains("gourl"));

    assert_eq!(client.qr_login_poll("abc123").state, QrLoginState::Expired);

    let reqs = server.requests();
    assert_eq!(reqs[0].path, "/x/passport-login/web/qrcode/generate");
    assert_eq!(reqs[1].path, "/x/passport-login/web/qrcode/poll");
    assert_eq!(reqs[1].q("qrcode_key"), Some("abc123"));
}

#[test]
fn qr_login_top_level_error_is_failed() {
    let server = MockServer::start(vec![MockResponse::json(json!({"code": -400, "message": "请求错误"}))]);
    let client = client_for(&server, false);
    let err = client.qr_login_generate().unwrap_err();
    assert_eq!(err.code(), -400);
}

fn bangumi_recommend_json() -> Value {
    json!({
        "code": 0, "message": "0",
        "data": {
            "has_next": 1,
            "list": [
                {"season_id": 28747, "title": "凡人修仙传", "cover": "//i0.hdslb.com/a.jpg",
                 "score": "9.7", "ep_size": 204, "badge": "出品", "season_type": 4,
                 "index_show": "更新至第204话"},
                {"title": "no id"}
            ]
        }
    })
}

fn bangumi_detail_json() -> Value {
    json!({
        "code": 0, "message": "success",
        "result": {
            "season_id": 28747, "title": "凡人修仙传", "cover": "//i0.hdslb.com/c.jpg",
            "season_type_name": "国创", "rating": {"score": "9.7"}, "stat": {"follow": 456},
            "episodes": [
                {"ep_id": 733316, "bvid": "BV1vT411d7QE", "cid": 1022370693,
                 "title": "1", "duration": 1203160, "status": 2},
                {"ep_id": 733400, "bvid": "", "title": "预告", "duration": 1000, "status": 0}
            ]
        }
    })
}

#[test]
fn bangumi_recommend_uses_pgc_endpoint_without_wbi() {
    let server = MockServer::start(vec![MockResponse::json(bangumi_recommend_json())]);
    let client = client_for(&server, true); // WBI keys present, but this endpoint must NOT sign
    let page = client.bangumi_recommend(1, 0, 2, 25).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].season_id, 28747);
    assert_eq!(page.items[0].score, "9.7");
    assert!(page.has_next);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 1); // no extra nav fetch => unsigned
    assert_eq!(reqs[0].path, "/pgc/season/index/result");
    assert_eq!(reqs[0].q("season_type"), Some("1"));
    assert_eq!(reqs[0].q("type"), Some("0"));
    assert_eq!(reqs[0].q("page"), Some("2"));
    assert_eq!(reqs[0].q("ps"), Some("25"));
    assert!(reqs[0].q("w_rid").is_none(), "pgc index is unsigned");
}

#[test]
fn bangumi_detail_reads_root_result_and_keeps_playable_episodes() {
    let server = MockServer::start(vec![MockResponse::json(bangumi_detail_json())]);
    let client = client_for(&server, true);
    let d = client.bangumi_detail(28747, 0).unwrap();
    assert_eq!(d.season_id, 28747);
    assert_eq!(d.score, "9.7");
    assert_eq!(d.follow_count, 456);
    assert_eq!(d.episodes.len(), 1); // trailer without bvid dropped
    assert_eq!(d.episodes[0].bvid, "BV1vT411d7QE");
    assert_eq!(d.episodes[0].duration_sec, 1203);

    let reqs = server.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, "/pgc/view/web/season");
    assert_eq!(reqs[0].q("season_id"), Some("28747"));
    assert!(reqs[0].q("ep_id").is_none());
    assert!(reqs[0].q("w_rid").is_none(), "pgc detail is unsigned");
}

#[test]
fn bangumi_detail_accepts_ep_id_and_reports_api_error() {
    let server = MockServer::start(vec![
        MockResponse::json(bangumi_detail_json()),
        MockResponse::json(json!({"code": -404, "message": "啥都没有"})),
    ]);
    let client = client_for(&server, false);
    let d = client.bangumi_detail(0, 733316).unwrap();
    assert_eq!(d.season_id, 28747);
    let reqs = server.requests();
    assert_eq!(reqs[0].q("ep_id"), Some("733316"));
    assert!(reqs[0].q("season_id").is_none());

    let err = client.bangumi_detail(99999, 0).unwrap_err();
    assert_eq!(err.code(), -404);
}

#[test]
fn course_extracts_ugc_season_from_view_response() {
    let mut body = view_json();
    body["data"]["ugc_season"] = json!({
        "id": 8439808, "title": "RUST GO", "cover": "//i0.hdslb.com/c.jpg",
        "mid": 61214429, "intro": "从入门到精通", "ep_count": 2,
        "sections": [{"id": 1, "title": "Rust", "episodes": [
            {"bvid": "BV1", "aid": 11, "cid": 101, "title": "P1",
             "arc": {"pic": "http://i0.hdslb.com/a.jpg", "duration": 60, "stat": {"view": 9}}},
            {"bvid": "BV2", "aid": 12, "cid": 102, "title": "P2", "arc": {"duration": 70}}
        ]}]
    });
    let server = MockServer::start(vec![MockResponse::json(body)]);
    let client = client_for(&server, false);
    let course = client.course("BV1xx411c7mD").unwrap().unwrap();
    assert_eq!(course.season_id, 8439808);
    assert_eq!(course.title, "RUST GO");
    assert_eq!(course.episodes.len(), 2);
    assert_eq!(course.episodes[0].number, 1);
    assert_eq!(course.episodes[1].number, 2);
    assert_eq!(course.episodes[0].view_count, 9);

    let reqs = server.requests();
    assert_eq!(reqs[0].path, "/x/web-interface/view");
    assert_eq!(reqs[0].q("bvid"), Some("BV1xx411c7mD"));
}

#[test]
fn course_returns_none_when_video_has_no_series() {
    let server = MockServer::start(vec![MockResponse::json(view_json())]);
    let client = client_for(&server, false);
    assert!(client.course("BV1xx411c7mD").unwrap().is_none());
}
