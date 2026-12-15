//! Blocking HTTP client for the Bilibili web API.

use super::bangumi::{parse_bangumi_detail, parse_bangumi_page, BangumiDetail, BangumiPage};
use super::course::{parse_course_info, CourseInfo};
use super::models::{
    parse_qr_cookie_pairs, parse_search_item, parse_video_info, PlayUrlResult, PlayerInfo,
    QrCodeInfo, SearchItem, VideoInfo,
};
use crate::danmaku::seg::parse_seg_reply;
use crate::danmaku::{quota, RawDanmaku};
use crate::download::{pick_audio, DownloadAudioOption};
use crate::error::{Error, Result};
use crate::quality::{
    self, muxed_honors_request, playable_qualities, select_dash_video, DashVideoTrack,
};
use crate::subtitle::{parse_body, parse_tracks, SubtitleCue};
use crate::wbi;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Shared browser User-Agent. Must stay a plain Chrome UA (no `Edg/` suffix):
/// Bilibili risk control returns `-352` for non-browser-looking sessions.
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const DEFAULT_API_BASE: &str = "https://api.bilibili.com";
const DEFAULT_PASSPORT_BASE: &str = "https://passport.bilibili.com";
const DEFAULT_REFERER: &str = "https://www.bilibili.com/";

/// Client configuration. All fields have production defaults; tests override the
/// bases / WBI keys / backoff.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    pub api_base: String,
    pub passport_base: String,
    pub user_agent: String,
    pub cookie: String,
    pub timeout: Duration,
    pub risk_retry_max: u32,
    pub risk_backoff: Duration,
    /// Pre-seeded WBI key names (`img`, `sub`); when `None` they are fetched from `nav`.
    pub wbi_keys: Option<(String, String)>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            api_base: DEFAULT_API_BASE.into(),
            passport_base: DEFAULT_PASSPORT_BASE.into(),
            user_agent: USER_AGENT.into(),
            cookie: String::new(),
            timeout: Duration::from_secs(15),
            risk_retry_max: 2,
            risk_backoff: Duration::from_millis(1500),
            wbi_keys: None,
        }
    }
}

impl ClientConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn api_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn passport_base(mut self, base: impl Into<String>) -> Self {
        self.passport_base = base.into().trim_end_matches('/').to_string();
        self
    }

    pub fn cookie(mut self, cookie: impl Into<String>) -> Self {
        self.cookie = cookie.into();
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn risk_policy(mut self, max_retries: u32, backoff: Duration) -> Self {
        self.risk_retry_max = max_retries;
        self.risk_backoff = backoff;
        self
    }

    pub fn wbi_keys(mut self, img: impl Into<String>, sub: impl Into<String>) -> Self {
        self.wbi_keys = Some((img.into(), sub.into()));
        self
    }
}

/// Login state while polling a QR code, matching `PassportService.PollQrAsync`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QrLoginState {
    Success,
    Scanned,
    Expired,
    Waiting,
    Failed,
}

/// Result of one QR poll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrPollResult {
    pub state: QrLoginState,
    pub message: Option<String>,
    /// `name=value; ...` header built from collected credential cookies on success.
    pub cookie: Option<String>,
    pub cookies: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
struct HttpResponse {
    status: u16,
    bili_status_code: Option<String>,
    set_cookies: Vec<String>,
    body: Vec<u8>,
}

#[derive(Debug, Clone)]
struct ApiResponse {
    code: i32,
    message: Option<String>,
    data: Option<Value>,
}

/// Bilibili API client. Cheap to share behind `&self`; cookie and WBI keys are
/// synchronized internally.
pub struct BiliClient {
    agent: ureq::Agent,
    config: ClientConfig,
    cookie: Mutex<String>,
    wbi_keys: Mutex<Option<(String, String)>>,
}

impl BiliClient {
    pub fn new(config: ClientConfig) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(config.timeout)
            .user_agent(&config.user_agent)
            .build();
        let cookie = config.cookie.clone();
        let wbi_keys = config.wbi_keys.clone();
        Self {
            agent,
            config,
            cookie: Mutex::new(cookie),
            wbi_keys: Mutex::new(wbi_keys),
        }
    }

    /// Client with production defaults.
    pub fn default_client() -> Self {
        Self::new(ClientConfig::default())
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    pub fn cookie(&self) -> String {
        self.cookie.lock().unwrap().clone()
    }

    pub fn set_cookie(&self, cookie: impl Into<String>) {
        *self.cookie.lock().unwrap() = cookie.into();
    }

    /// Seed WBI key names without querying `nav`.
    pub fn set_wbi_keys(&self, img: impl Into<String>, sub: impl Into<String>) {
        *self.wbi_keys.lock().unwrap() = Some((img.into(), sub.into()));
    }

    // ------------------------------------------------------------ raw HTTP

    fn http_get(&self, url: &str, cookie_override: Option<&str>, referer: &str) -> Result<HttpResponse> {
        let cookie = match cookie_override {
            Some(c) => c.to_string(),
            None => self.cookie(),
        };
        let mut req = self
            .agent
            .get(url)
            .set("Accept", "application/json, text/plain, */*")
            .set("Accept-Language", "zh-CN,zh;q=0.9")
            .set("Referer", referer);
        if !cookie.is_empty() {
            req = req.set("Cookie", &cookie);
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(Error::Network(e.to_string())),
        };
        let status = resp.status();
        let bili_status_code = resp.header("Bili-Status-Code").map(str::to_string);
        let set_cookies: Vec<String> = resp.all("Set-Cookie").into_iter().map(str::to_string).collect();
        let mut body = Vec::new();
        resp.into_reader()
            .read_to_end(&mut body)
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(HttpResponse {
            status,
            bili_status_code,
            set_cookies,
            body,
        })
    }

    fn join_query(params: &[(String, String)], sign: bool, mixin: Option<&str>) -> String {
        if sign {
            let mut map: BTreeMap<String, String> = BTreeMap::new();
            for (k, v) in params {
                map.insert(k.clone(), v.clone());
            }
            let wts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            wbi::sign_params(&mut map, mixin.unwrap_or(""), wts);
            map.iter()
                .map(|(k, v)| format!("{k}={}", wbi::encode_param(v)))
                .collect::<Vec<_>>()
                .join("&")
        } else {
            params
                .iter()
                .map(|(k, v)| format!("{k}={}", wbi::encode_param(v)))
                .collect::<Vec<_>>()
                .join("&")
        }
    }

    fn mixin_key(&self) -> Result<String> {
        {
            let guard = self.wbi_keys.lock().unwrap();
            if let Some((img, sub)) = guard.as_ref() {
                return Ok(wbi::mixin_key(img, sub));
            }
        }
        let (img, sub) = self.refresh_wbi_keys()?;
        *self.wbi_keys.lock().unwrap() = Some((img, sub));
        let guard = self.wbi_keys.lock().unwrap();
        let (img, sub) = guard.as_ref().unwrap();
        Ok(wbi::mixin_key(img, sub))
    }

    fn refresh_wbi_keys(&self) -> Result<(String, String)> {
        let url = format!("{}/x/web-interface/nav", self.config.api_base);
        // nav returns -101 when logged out but still carries the WBI keys in `data`.
        let resp = self.get_json_url(&url, &[], false, true, self.config.risk_retry_max, "data", None)?;
        let data = resp.data.ok_or(Error::WbiKeyUnavailable)?;
        let img_url = data
            .get("wbi_img")
            .and_then(|w| w.get("img_url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let sub_url = data
            .get("wbi_img")
            .and_then(|w| w.get("sub_url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let img = wbi::name_only(img_url);
        let sub = wbi::name_only(sub_url);
        if img.is_empty() || sub.is_empty() {
            return Err(Error::WbiKeyUnavailable);
        }
        Ok((img, sub))
    }

    #[allow(clippy::too_many_arguments)]
    fn get_json_url(
        &self,
        base_url: &str,
        params: &[(String, String)],
        sign: bool,
        allow_retry: bool,
        risk_retries: u32,
        payload_key: &str,
        cookie_override: Option<&str>,
    ) -> Result<ApiResponse> {
        let mixin = if sign {
            let m = self.mixin_key()?;
            if m.is_empty() {
                return Err(Error::WbiKeyUnavailable);
            }
            Some(m)
        } else {
            None
        };
        let query = Self::join_query(params, sign, mixin.as_deref());
        let full_url = if query.is_empty() {
            base_url.to_string()
        } else if base_url.contains('?') {
            format!("{base_url}&{query}")
        } else {
            format!("{base_url}?{query}")
        };

        let resp = self.http_get(&full_url, cookie_override, DEFAULT_REFERER)?;
        let body = resp.body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&resp.body);
        let root: Value = serde_json::from_slice(body).map_err(|_| {
            let head: String = String::from_utf8_lossy(&body[..body.len().min(200)]).into_owned();
            Error::Parse(format!("响应不是 JSON (HTTP {}): {}", resp.status, head))
        })?;
        let Some(obj) = root.as_object() else {
            return Err(Error::Parse("响应不是 JSON 对象".into()));
        };

        let code = obj.get("code").and_then(Value::as_i64).unwrap_or(-999) as i32;
        let mut message = obj.get("message").and_then(Value::as_str).map(str::to_string);
        let data = obj
            .get(payload_key)
            .filter(|v| !v.is_null())
            .cloned();

        // Expired WBI signature: refresh keys and retry once.
        if sign && allow_retry && code == -403 {
            self.wbi_keys.lock().unwrap().take();
            return self.get_json_url(base_url, params, true, false, risk_retries, payload_key, cookie_override);
        }

        // IP-level rate limit: back off and retry with a decreasing budget.
        if risk_retries > 0 && code == -412 {
            let wait = self.config.risk_backoff * risk_retries;
            std::thread::sleep(wait);
            return self.get_json_url(
                base_url,
                params,
                sign,
                allow_retry,
                risk_retries - 1,
                payload_key,
                cookie_override,
            );
        }
        if code == -412 {
            message = Some("当前网络请求过于频繁(B站限流), 请稍候再试".into());
        }

        Ok(ApiResponse {
            code,
            message,
            data,
        })
    }

    fn api_json(
        &self,
        path: &str,
        params: &[(String, String)],
        sign: bool,
        payload_key: &str,
    ) -> Result<ApiResponse> {
        let url = format!("{}{}", self.config.api_base, path);
        self.get_json_url(
            &url,
            params,
            sign,
            true,
            self.config.risk_retry_max,
            payload_key,
            None,
        )
    }

    fn require_ok(resp: ApiResponse, default_message: &str) -> Result<Value> {
        if resp.code != 0 {
            return Err(Error::Api {
                code: resp.code,
                message: resp
                    .message
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| default_message.to_string()),
            });
        }
        resp.data
            .ok_or_else(|| Error::Parse(format!("{default_message}: 缺少 data")))
    }

    // ------------------------------------------------------------ public API

    /// Raw `nav` data (account info + `wbi_img`).
    pub fn nav(&self) -> Result<Value> {
        let resp = self.api_json("/x/web-interface/nav", &[], false, "data")?;
        resp.data.ok_or_else(|| Error::Api {
            code: resp.code,
            message: resp.message.unwrap_or_else(|| "获取账号信息失败".into()),
        })
    }

    /// Video detail (`/x/web-interface/view`).
    pub fn view(&self, bvid: &str) -> Result<VideoInfo> {
        let params = vec![("bvid".to_string(), bvid.to_string())];
        let resp = self.api_json("/x/web-interface/view", &params, false, "data")?;
        let data = Self::require_ok(resp, "获取视频信息失败")?;
        parse_video_info(&data)
    }

    /// Resolve play URLs. `qn_preference` uses the settings table (0 = auto → 120).
    /// `high_quality_audio` sends `fnval=4048` (Hi-Res/Dolby audio available).
    pub fn playurl(
        &self,
        bvid: &str,
        cid: i64,
        qn_preference: i32,
        high_quality_audio: bool,
    ) -> Result<PlayUrlResult> {
        let requested = quality::request_qn(qn_preference);
        let params = vec![
            ("bvid".to_string(), bvid.to_string()),
            ("cid".to_string(), cid.to_string()),
            ("qn".to_string(), requested.to_string()),
            ("fnval".to_string(), if high_quality_audio { "4048".into() } else { "16".into() }),
            ("fnver".to_string(), "0".into()),
            ("fourk".to_string(), "1".into()),
            ("try_look".to_string(), "1".into()),
        ];
        let resp = self.api_json("/x/player/wbi/playurl", &params, true, "data")?;
        let data = Self::require_ok(resp, "取流失败")?;
        Self::parse_playurl(bvid, cid, requested, &data)
            .ok_or_else(|| Error::Parse("没有可用的播放地址".into()))
    }

    /// Resolve a single muxed MP4 (durl, `fnval=1`) so one URL carries both video
    /// and audio — used by in-app AVPlayer/ExoPlayer playback. `qn_preference`
    /// uses the settings table (0 = auto → 120); the server may return a lower tier.
    pub fn playurl_muxed(&self, bvid: &str, cid: i64, qn_preference: i32) -> Result<PlayUrlResult> {
        let requested = quality::request_qn(qn_preference);
        let params = vec![
            ("bvid".to_string(), bvid.to_string()),
            ("cid".to_string(), cid.to_string()),
            ("qn".to_string(), requested.to_string()),
            ("fnval".to_string(), "1".into()),
            ("fnver".to_string(), "0".into()),
            ("fourk".to_string(), "1".into()),
            ("try_look".to_string(), "1".into()),
        ];
        let resp = self.api_json("/x/player/wbi/playurl", &params, true, "data")?;
        let data = Self::require_ok(resp, "取流失败")?;
        Self::parse_playurl(bvid, cid, requested, &data)
            .ok_or_else(|| Error::Parse("没有可用的播放地址".into()))
    }

    fn parse_playurl(bvid: &str, cid: i64, requested: i32, data: &Value) -> Option<PlayUrlResult> {
        let duration_ms = data.get("timelength").and_then(Value::as_i64).unwrap_or(0);
        let last_play_ms = data.get("last_play_time").and_then(Value::as_i64).unwrap_or(0);
        let last_play_cid = data.get("last_play_cid").and_then(Value::as_i64).unwrap_or(0);

        // ---- DASH ----
        if let Some(dash) = data.get("dash").filter(|d| d.is_object()) {
            let mut videos = Vec::new();
            for v in dash.get("video").and_then(Value::as_array).into_iter().flatten() {
                let base = v
                    .get("baseUrl")
                    .or_else(|| v.get("base_url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let backup_urls = v
                    .get("backupUrl")
                    .or_else(|| v.get("backup_url"))
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default();
                videos.push(DashVideoTrack {
                    id: v.get("id").and_then(Value::as_i64).unwrap_or(0) as i32,
                    codecs: v.get("codecs").and_then(Value::as_str).unwrap_or("").to_string(),
                    bandwidth: v.get("bandwidth").and_then(Value::as_i64).unwrap_or(0),
                    base_url: base,
                    backup_urls,
                });
            }
            if let Some(chosen) = select_dash_video(&videos, requested) {
                let urls = chosen.urls();
                if let Some((video_url, backups)) = urls.split_first() {
                    let qualities = playable_qualities(&videos);
                    let (audio_url, audio_backups) = Self::pick_audio_urls(dash);
                    return Some(PlayUrlResult {
                        bvid: bvid.to_string(),
                        cid,
                        quality: chosen.id,
                        qualities,
                        video_url: video_url.clone(),
                        backup_urls: backups.to_vec(),
                        audio_url,
                        audio_backup_urls: audio_backups,
                        source: "dash".into(),
                        duration_ms,
                        last_play_ms,
                        last_play_cid,
                    });
                }
            }
        }

        // ---- durl fallback (muxed single stream) ----
        let mut actual_qn = data.get("quality").and_then(Value::as_i64).unwrap_or(0) as i32;
        let mut accepted: Vec<i32> = data
            .get("accept_quality")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).map(|v| v as i32).collect())
            .unwrap_or_default();
        if accepted.is_empty() && actual_qn > 0 {
            accepted.push(actual_qn);
        }
        let honored = muxed_honors_request(requested, actual_qn, &accepted);
        let _ = honored; // durl is the last resort regardless; actual qn is reported honestly.

        let segs = data.get("durl").and_then(Value::as_array)?;
        let first = segs.iter().find(|s| {
            s.get("url").and_then(Value::as_str).is_some_and(|u| !u.is_empty())
        })?;
        let video_url = first.get("url")?.as_str()?.to_string();
        let backup_urls = first
            .get("backup_url")
            .or_else(|| first.get("backupUrl"))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        if actual_qn <= 0 {
            actual_qn = accepted.iter().copied().max().unwrap_or(0);
        }
        let mut qualities: Vec<i32> = accepted
            .into_iter()
            .filter(|q| *q > 0 && !quality::is_unsupported_tier(*q))
            .collect();
        qualities.sort_unstable_by(|a, b| b.cmp(a));
        qualities.dedup();
        Some(PlayUrlResult {
            bvid: bvid.to_string(),
            cid,
            quality: actual_qn,
            qualities,
            video_url,
            backup_urls,
            audio_url: None,
            audio_backup_urls: Vec::new(),
            source: "durl".into(),
            duration_ms,
            last_play_ms,
            last_play_cid,
        })
    }

    /// Collect audio track candidates from `dash.audio` / `dash.dolby.audio` /
    /// `dash.flac.audio`. `flac.audio` is an object, `audio`/`dolby.audio` are
    /// arrays; both shapes are accepted. A `flac`/`dolby` node also raises the
    /// tier floor when the server sends an unexpected id.
    fn audio_options_from(
        node: &Value,
        from_flac: bool,
        from_dolby: bool,
        out: &mut Vec<DownloadAudioOption>,
    ) {
        let items: Vec<&Value> = match node {
            Value::Array(arr) => arr.iter().collect(),
            Value::Object(_) => vec![node],
            _ => return,
        };
        for a in items {
            let base = a
                .get("baseUrl")
                .or_else(|| a.get("base_url"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut urls = Vec::new();
            if !base.is_empty() {
                urls.push(base.to_string());
            }
            let backup = a
                .get("backupUrl")
                .filter(|v| v.is_array())
                .or_else(|| a.get("backup_url"))
                .and_then(Value::as_array);
            for b in backup.into_iter().flatten().filter_map(Value::as_str) {
                if !b.is_empty() && !urls.iter().any(|x| x == b) {
                    urls.push(b.to_string());
                }
            }
            if urls.is_empty() {
                continue;
            }
            let id = a.get("id").and_then(Value::as_i64).unwrap_or(0) as i32;
            let mut tier = crate::download::AudioTier::tier_of_id(id);
            if from_flac && tier.level() < crate::download::AudioTier::HiRes.level() {
                tier = crate::download::AudioTier::HiRes;
            } else if from_dolby && tier.level() < crate::download::AudioTier::Dolby.level() {
                tier = crate::download::AudioTier::Dolby;
            }
            out.push(DownloadAudioOption {
                tier,
                bandwidth: a.get("bandwidth").and_then(Value::as_i64).unwrap_or(0),
                urls,
            });
        }
    }

    fn pick_audio_urls(dash: &Value) -> (Option<String>, Vec<String>) {
        let mut options = Vec::new();
        if let Some(audio) = dash.get("audio") {
            Self::audio_options_from(audio, false, false, &mut options);
        }
        if let Some(dolby_audio) = dash
            .get("dolby")
            .filter(|d| d.is_object())
            .and_then(|d| d.get("audio"))
        {
            Self::audio_options_from(dolby_audio, false, true, &mut options);
        }
        if let Some(flac) = dash.get("flac").filter(|f| f.is_object()) {
            let display_off = flac.get("display").and_then(Value::as_bool) == Some(false);
            if !display_off {
                if let Some(audio) = flac.get("audio") {
                    Self::audio_options_from(audio, true, false, &mut options);
                }
            }
        }
        let Some(best) = pick_audio(&options, crate::download::AudioTier::Auto) else {
            return (None, Vec::new());
        };
        let mut urls = best.urls.clone();
        if urls.is_empty() {
            return (None, Vec::new());
        }
        let primary = urls.remove(0);
        (Some(primary), urls)
    }

    /// Video search (`wbi/search/type`, videos only).
    pub fn search(&self, keyword: &str, page: u32) -> Result<Vec<SearchItem>> {
        let params = vec![
            ("search_type".to_string(), "video".to_string()),
            ("keyword".to_string(), keyword.to_string()),
            ("page".to_string(), page.max(1).to_string()),
            ("page_size".to_string(), "20".to_string()),
        ];
        let resp = self.api_json("/x/web-interface/wbi/search/type", &params, true, "data")?;
        let data = Self::require_ok(resp, "搜索失败")?;
        let items = data
            .get("result")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(parse_search_item).collect())
            .unwrap_or_default();
        Ok(items)
    }

    // ------------------------------------------------------------ bangumi / course

    /// PGC bangumi recommendations (`/pgc/season/index/result`).
    /// `season_type`: 1 bangumi / 2 movie / 3 documentary / 5 teleplay / 7 variety.
    /// `order`: 0 recently updated / 1 danmaku / 2 plays / 3 follows / 4 score / 5 air date.
    /// No login and no WBI signature needed; Referer stays `www.bilibili.com`.
    pub fn bangumi_recommend(
        &self,
        season_type: i32,
        order: i32,
        page: u32,
        ps: i32,
    ) -> Result<BangumiPage> {
        let page = page.max(1);
        let ps = ps.clamp(1, 50);
        let params = vec![
            ("season_type".to_string(), season_type.to_string()),
            ("type".to_string(), "0".to_string()),
            ("order".to_string(), order.to_string()),
            ("page".to_string(), page.to_string()),
            ("ps".to_string(), ps.to_string()),
        ];
        // sign=false: upstream confirms this PGC index endpoint needs no WBI.
        let resp = self.api_json("/pgc/season/index/result", &params, false, "data")?;
        let data = Self::require_ok(resp, "加载番剧列表失败")?;
        Ok(parse_bangumi_page(&data, ps))
    }

    /// PGC bangumi detail + top-level episode list (`/pgc/view/web/season`).
    /// Pass either `season_id` or `ep_id` (the other = 0). Both return the full season.
    /// Upstream quirk: the payload lives under root `result`, not `data`.
    pub fn bangumi_detail(&self, season_id: i64, ep_id: i64) -> Result<BangumiDetail> {
        if season_id <= 0 && ep_id <= 0 {
            return Err(Error::InvalidInput("season_id / ep_id 至少要有一个".into()));
        }
        let params = if ep_id > 0 {
            vec![("ep_id".to_string(), ep_id.to_string())]
        } else {
            vec![("season_id".to_string(), season_id.to_string())]
        };
        let resp = self.api_json("/pgc/view/web/season", &params, false, "result")?;
        let data = Self::require_ok(resp, "加载番剧详情失败")?;
        parse_bangumi_detail(&data)
    }

    /// Creator series / "course" (`ugc_season`) attached to a video.
    /// `view` already carries it, so no extra request in the normal case.
    /// Returns `None` when the video is not part of a series.
    pub fn course(&self, bvid: &str) -> Result<Option<CourseInfo>> {
        let params = vec![("bvid".to_string(), bvid.to_string())];
        let resp = self.api_json("/x/web-interface/view", &params, false, "data")?;
        let data = Self::require_ok(resp, "获取视频信息失败")?;
        Ok(data.get("ugc_season").and_then(parse_course_info))
    }

    /// One danmaku protobuf segment (6 minutes per segment, 1-based index).
    pub fn danmaku_segment(&self, cid: i64, segment_index: i32) -> Result<Vec<RawDanmaku>> {
        let url = format!(
            "{}/x/v2/dm/web/seg.so?type=1&oid={cid}&segment_index={}",
            self.config.api_base,
            segment_index.max(1)
        );
        let resp = self.http_get(&url, None, DEFAULT_REFERER)?;
        // Empty 6-minute window: HTTP 304 or Bili-Status-Code: -304 (normal, not an error).
        if resp.status == 304
            || resp
                .bili_status_code
                .as_deref()
                .is_some_and(|c| c.contains("-304"))
        {
            return Ok(Vec::new());
        }
        if !(200..300).contains(&resp.status) {
            return Err(Error::Parse(format!("弹幕接口返回 HTTP {}", resp.status)));
        }
        if resp.body.is_empty() {
            return Ok(Vec::new());
        }
        // A JSON body means a business error (risk control etc.), not protobuf.
        if resp.body.first() == Some(&b'{') {
            if let Ok(v) = serde_json::from_slice::<Value>(&resp.body) {
                let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1) as i32;
                if code != 0 {
                    return Err(Error::Api {
                        code,
                        message: v
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("弹幕加载失败")
                            .to_string(),
                    });
                }
            }
        }
        Ok(parse_seg_reply(&resp.body, usize::MAX))
    }

    /// Fetch video danmaku across all segments (best-effort per segment), apply the
    /// long-video quota sampling, and return items sorted by time.
    pub fn danmaku(&self, cid: i64, duration_sec: i32, max: i32) -> Vec<RawDanmaku> {
        const SEG_LEN: i32 = 360;
        const MAX_SEGMENTS: i32 = 120;
        let max = max.max(0);
        if max == 0 || cid <= 0 {
            return Vec::new();
        }
        let seg_count = if duration_sec > 0 {
            ((duration_sec as f64) / SEG_LEN as f64).ceil().max(1.0) as i32
        } else {
            20
        }
        .min(MAX_SEGMENTS);

        let mut segments: Vec<Vec<RawDanmaku>> = Vec::with_capacity(seg_count as usize);
        for i in 1..=seg_count {
            let mut seg = self.danmaku_segment(cid, i).unwrap_or_default();
            seg.sort_by(|a, b| a.time.total_cmp(&b.time));
            segments.push(seg);
        }
        let non_empty = segments.iter().filter(|s| !s.is_empty()).count() as i32;
        if non_empty == 0 {
            return Vec::new();
        }
        let quota = quota::per_segment_quota(max, non_empty);
        let mut merged = Vec::new();
        for seg in &segments {
            quota::sample_into(seg, quota, &mut merged);
        }
        merged.sort_by(|a, b| a.time.total_cmp(&b.time));
        merged.truncate(max as usize);
        merged
    }

    /// Convenience: fetch danmaku using the duration-based cap (`DanmakuQuota.MaxForDuration`).
    pub fn danmaku_for(&self, cid: i64, duration_sec: i32) -> Vec<RawDanmaku> {
        self.danmaku(cid, duration_sec, quota::max_for_duration(duration_sec.max(0)))
    }

    /// Subtitle tracks for a video part. Falls back to the legacy unsigned
    /// `/x/player/v2` when the WBI endpoint returns `-403` / `-400`.
    pub fn player_info(&self, bvid: &str, cid: i64) -> Result<PlayerInfo> {
        let params = vec![
            ("bvid".to_string(), bvid.to_string()),
            ("cid".to_string(), cid.to_string()),
        ];
        let mut resp = self.api_json("/x/player/wbi/v2", &params, true, "data")?;
        if resp.code == -403 || resp.code == -400 {
            let legacy_url = format!("{}/x/player/v2", self.config.api_base);
            if let Ok(legacy) = self.get_json_url(
                &legacy_url,
                &params,
                false,
                true,
                self.config.risk_retry_max,
                "data",
                None,
            ) {
                if legacy.code == 0 {
                    resp = legacy;
                }
            }
        }
        let data = Self::require_ok(resp, "获取字幕列表失败")?;
        let mut need_login = false;
        let tracks = parse_tracks(&data, &mut need_login);
        Ok(PlayerInfo { tracks, need_login })
    }

    /// Download and parse a subtitle body JSON from its `aisubtitle.hdslb.com` URL.
    pub fn fetch_subtitle(&self, url: &str) -> Result<Vec<SubtitleCue>> {
        let resp = self.http_get(url, None, DEFAULT_REFERER)?;
        if !(200..300).contains(&resp.status) {
            return Err(Error::Parse(format!("字幕下载失败 (HTTP {})", resp.status)));
        }
        let body = resp.body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&resp.body);
        let root: Value = serde_json::from_slice(body)
            .map_err(|_| Error::Parse("字幕内容不是 JSON".into()))?;
        Ok(parse_body(&root))
    }

    // ------------------------------------------------------------ QR login

    /// Request a login QR code; returns the content URL and polling key.
    pub fn qr_login_generate(&self) -> Result<QrCodeInfo> {
        let url = format!(
            "{}/x/passport-login/web/qrcode/generate",
            self.config.passport_base
        );
        let resp = self.http_get(&url, None, "https://passport.bilibili.com/login")?;
        let body = resp.body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&resp.body);
        let root: Value = serde_json::from_slice(body)
            .map_err(|_| Error::Parse("二维码接口返回非 JSON".into()))?;
        let code = root.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 {
            return Err(Error::Api {
                code: code as i32,
                message: root
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("二维码获取失败")
                    .to_string(),
            });
        }
        let data = root.get("data").cloned().unwrap_or(Value::Null);
        let url = data.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        let key = data.get("qrcode_key").and_then(Value::as_str).unwrap_or("").to_string();
        if url.is_empty() || key.is_empty() {
            return Err(Error::Parse("二维码获取失败: 缺少 url / qrcode_key".into()));
        }
        Ok(QrCodeInfo { url, qrcode_key: key })
    }

    /// Poll QR login state once. Network failures report `Waiting` so a transient
    /// hiccup does not invalidate an already displayed QR code.
    pub fn qr_login_poll(&self, qrcode_key: &str) -> QrPollResult {
        let url = format!(
            "{}/x/passport-login/web/qrcode/poll?qrcode_key={}",
            self.config.passport_base,
            wbi::encode_param(qrcode_key)
        );
        let resp = match self.http_get(&url, None, "https://passport.bilibili.com/login") {
            Ok(r) => r,
            Err(e) => {
                return QrPollResult {
                    state: QrLoginState::Waiting,
                    message: Some(e.to_string()),
                    cookie: None,
                    cookies: Vec::new(),
                }
            }
        };
        let body = resp.body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&resp.body);
        let Ok(root) = serde_json::from_slice::<Value>(body) else {
            return QrPollResult {
                state: QrLoginState::Waiting,
                message: Some("轮询响应解析失败".into()),
                cookie: None,
                cookies: Vec::new(),
            };
        };
        let top_code = root.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if top_code != 0 {
            return QrPollResult {
                state: QrLoginState::Failed,
                message: Some(
                    root.get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("登录失败")
                        .to_string(),
                ),
                cookie: None,
                cookies: Vec::new(),
            };
        }
        let data = root.get("data").cloned().unwrap_or(Value::Null);
        let inner = data.get("code").and_then(Value::as_i64).unwrap_or(-1);
        match inner {
            0 => {
                let mut cookies: Vec<(String, String)> = Vec::new();
                for raw in &resp.set_cookies {
                    let pair = raw.split(';').next().unwrap_or("").trim();
                    if let Some(eq) = pair.find('=') {
                        if eq > 0 {
                            let name = pair[..eq].trim().to_string();
                            let value = pair[eq + 1..].trim().to_string();
                            if !name.is_empty() {
                                upsert_cookie(&mut cookies, name, value);
                            }
                        }
                    }
                }
                // data.url query is the fallback when Set-Cookie is stripped by a proxy.
                // Only credential cookie names are collected; `gourl` is a redirect URL.
                if let Some(url) = data.get("url").and_then(Value::as_str) {
                    for (name, value) in parse_qr_cookie_pairs(url) {
                        if !is_credential_cookie(&name) {
                            continue;
                        }
                        if !cookies.iter().any(|(n, _)| n == &name) {
                            cookies.push((name, value));
                        }
                    }
                }
                let header = cookies
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ");
                QrPollResult {
                    state: QrLoginState::Success,
                    message: None,
                    cookie: if header.is_empty() { None } else { Some(header) },
                    cookies,
                }
            }
            86090 => QrPollResult {
                state: QrLoginState::Scanned,
                message: None,
                cookie: None,
                cookies: Vec::new(),
            },
            86038 => QrPollResult {
                state: QrLoginState::Expired,
                message: None,
                cookie: None,
                cookies: Vec::new(),
            },
            86101 => QrPollResult {
                state: QrLoginState::Waiting,
                message: None,
                cookie: None,
                cookies: Vec::new(),
            },
            other => QrPollResult {
                state: QrLoginState::Failed,
                message: Some(
                    data.get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("未知状态({other})")),
                ),
                cookie: None,
                cookies: Vec::new(),
            },
        }
    }
}

fn is_credential_cookie(name: &str) -> bool {
    matches!(
        name,
        "DedeUserID"
            | "DedeUserID__ckMd5"
            | "SESSDATA"
            | "bili_jct"
            | "sid"
            | "buvid3"
            | "buvid4"
    )
}

fn upsert_cookie(cookies: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some(existing) = cookies.iter_mut().find(|(n, _)| n == &name) {
        existing.1 = value;
    } else {
        cookies.push((name, value));
    }
}
