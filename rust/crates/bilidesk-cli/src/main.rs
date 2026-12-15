//! Reference CLI front-end for `bilidesk-core` / `bilidesk-platform`.
//!
//! Every Desk shell (WPF, SwiftUI, GTK/Qt) can shell out to this binary or mirror
//! the same calls through `bilidesk-ffi`.

use bilidesk_core::api::{BiliClient, ClientConfig};
use bilidesk_core::error::{Error, Result};
use bilidesk_core::{
    danmaku, download, filename, quality, sponsorblock, subtitle, url as link, wbi, VERSION,
};
use bilidesk_platform::AppPaths;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::ExitCode;
use std::time::Duration;

struct Args {
    positionals: Vec<String>,
    values: HashMap<String, String>,
    flags: Vec<String>,
}

impl Args {
    fn parse(raw: Vec<String>) -> Self {
        const VALUE_OPTS: &[&str] = &[
            "--cookie",
            "--api-base",
            "--passport-base",
            "--wbi-img",
            "--wbi-sub",
            "--timeout-ms",
            "--cid",
            "--qn",
            "--page",
            "--max",
            "--lan",
            "--categories",
            "--wts",
            "--interval-ms",
            "--audio-tier",
            "--season-type",
            "--order",
            "--ps",
            "--sid",
            "--epid",
        ];
        let mut positionals = Vec::new();
        let mut values = HashMap::new();
        let mut flags = Vec::new();
        let mut it = raw.into_iter();
        while let Some(arg) = it.next() {
            if arg.starts_with("--") {
                if VALUE_OPTS.contains(&arg.as_str()) {
                    let v = it
                        .next()
                        .ok_or_else(|| format!("选项 {arg} 缺少取值"))
                        .unwrap_or_default();
                    values.insert(arg, v);
                } else {
                    flags.push(arg);
                }
            } else {
                positionals.push(arg);
            }
        }
        Self {
            positionals,
            values,
            flags,
        }
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }

    fn number(&self, key: &str) -> Result<Option<i64>> {
        match self.value(key) {
            Some(v) => v
                .parse::<i64>()
                .map(Some)
                .map_err(|_| Error::InvalidInput(format!("{key} 必须是数字: {v}"))),
            None => Ok(None),
        }
    }
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(|e| Error::Parse(e.to_string()))?;
    println!("{text}");
    Ok(())
}

fn build_client(args: &Args) -> Result<BiliClient> {
    let mut cfg = ClientConfig::new();
    if let Some(base) = args.value("--api-base") {
        cfg = cfg.api_base(base);
    }
    if let Some(base) = args.value("--passport-base") {
        cfg = cfg.passport_base(base);
    }
    if let Some(cookie) = args.value("--cookie") {
        cfg = cfg.cookie(cookie);
    }
    if let Some(ms) = args.number("--timeout-ms")? {
        if ms > 0 {
            cfg = cfg.timeout(Duration::from_millis(ms as u64));
        }
    }
    if let (Some(img), Some(sub)) = (args.value("--wbi-img"), args.value("--wbi-sub")) {
        cfg = cfg.wbi_keys(img, sub);
    }
    Ok(BiliClient::new(cfg))
}

fn need<'a>(args: &'a Args, key: &str) -> Result<&'a str> {
    args.value(key)
        .ok_or_else(|| Error::InvalidInput(format!("缺少选项 {key}")))
}

fn positional(args: &Args, index: usize, what: &str) -> Result<String> {
    args.positionals
        .get(index)
        .cloned()
        .ok_or_else(|| Error::InvalidInput(format!("缺少参数: {what}")))
}

/// Resolve `cid` (and video duration when needed) from `view` when `--cid` is absent.
fn resolve_video(client: &BiliClient, args: &Args) -> Result<(bilidesk_core::api::VideoInfo, i64)> {
    let bvid = positional(args, 1, "bvid")?;
    let info = client.view(&bvid)?;
    let cid = match args.number("--cid")? {
        Some(c) if c > 0 => c,
        _ => info.cid,
    };
    Ok((info, cid))
}

fn run(args: &Args) -> Result<()> {
    let command = args
        .positionals
        .first()
        .map(String::as_str)
        .ok_or_else(|| {
            Error::InvalidInput(
                "用法: bilidesk [--cookie C] [--api-base URL] <command> [args]\n\
                 命令: version av2bv bv2av parse quality sign-query view playurl search \
                 bangumi-list bangumi-detail course danmaku subtitle qr-generate qr-poll \
                 sponsor sanitize paths download-name"
                    .into(),
            )
        })?;

    match command {
        "version" => println!("bilidesk {VERSION}"),
        "av2bv" => {
            let aid = positional(args, 1, "aid")?
                .parse::<i64>()
                .map_err(|_| Error::InvalidInput("aid 必须是数字".into()))?;
            if aid <= 0 {
                return Err(Error::InvalidInput("aid 必须为正数".into()));
            }
            println!("{}", link::av_to_bv(aid));
        }
        "bv2av" => {
            let bvid = positional(args, 1, "bvid")?;
            let av = link::bv_to_av(&bvid);
            if av <= 0 {
                return Err(Error::InvalidInput(format!("无效 BV 号: {bvid}")));
            }
            println!("{av}");
        }
        "parse" => {
            let text = positional(args, 1, "text-or-url")?;
            print_json(&json!({
                "bvid": link::extract_bvid(&text),
                "uid": link::extract_uid(&text),
                "article": link::extract_article_id(&text),
                "keyword": link::extract_keyword(&text),
                "url": link::try_get_url(&text),
            }))?;
        }
        "quality" => {
            let qn = positional(args, 1, "qn")?
                .parse::<i32>()
                .map_err(|_| Error::InvalidInput("qn 必须是数字".into()))?;
            print_json(&json!({
                "qn": qn,
                "label": quality::label_of(qn),
                "short": quality::short_label_of(qn),
                "unsupported": quality::is_unsupported_tier(qn),
            }))?;
        }
        "sign-query" => {
            let raw = positional(args, 1, "query-json")?;
            let mut map: std::collections::BTreeMap<String, String> =
                serde_json::from_str(&raw).map_err(|e| Error::Parse(format!("JSON 解析失败: {e}")))?;
            let img = need(args, "--wbi-img")?;
            let sub = need(args, "--wbi-sub")?;
            let mixin = wbi::mixin_key(img, sub);
            let wts = match args.number("--wts")? {
                Some(v) if v > 0 => v,
                _ => std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
            };
            wbi::sign_params(&mut map, &mixin, wts);
            println!(
                "{}",
                map.iter()
                    .map(|(k, v)| format!("{k}={}", wbi::encode_param(v)))
                    .collect::<Vec<_>>()
                    .join("&")
            );
        }
        "view" => {
            let client = build_client(args)?;
            let bvid = positional(args, 1, "bvid")?;
            print_json(&client.view(&bvid)?)?;
        }
        "playurl" => {
            let client = build_client(args)?;
            let (info, cid) = resolve_video(&client, args)?;
            let qn = args.number("--qn")?.unwrap_or(80) as i32;
            let res = if args.has("--muxed") {
                client.playurl_muxed(&info.bvid, cid, qn)?
            } else {
                client.playurl(&info.bvid, cid, qn, args.has("--hq-audio"))?
            };
            print_json(&res)?;
        }
        "search" => {
            let client = build_client(args)?;
            let keyword = positional(args, 1, "keyword")?;
            let page = args.number("--page")?.unwrap_or(1).max(1) as u32;
            print_json(&client.search(&keyword, page)?)?;
        }
        "bangumi-list" => {
            let client = build_client(args)?;
            let season_type = args.number("--season-type")?.unwrap_or(1) as i32;
            let order = args.number("--order")?.unwrap_or(0) as i32;
            let page = args.number("--page")?.unwrap_or(1).max(1) as u32;
            let ps = args.number("--ps")?.unwrap_or(25) as i32;
            print_json(&client.bangumi_recommend(season_type, order, page, ps)?)?;
        }
        "bangumi-detail" => {
            let client = build_client(args)?;
            let season_id = args.number("--sid")?.unwrap_or(0);
            let ep_id = args.number("--epid")?.unwrap_or(0);
            print_json(&client.bangumi_detail(season_id, ep_id)?)?;
        }
        "course" => {
            let client = build_client(args)?;
            let bvid = positional(args, 1, "bvid")?;
            match client.course(&bvid)? {
                Some(course) => print_json(&course)?,
                None => println!("null"),
            }
        }
        "danmaku" => {
            let client = build_client(args)?;
            let (info, cid) = resolve_video(&client, args)?;
            let max = match args.number("--max")? {
                Some(m) => m.max(0) as i32,
                None => danmaku::quota::max_for_duration(info.duration.max(0) as i32),
            };
            let list = client.danmaku(cid, info.duration.max(0) as i32, max);
            if args.has("--xml") {
                print!("{}", danmaku::xml::write(list.iter()));
            } else {
                print_json(&list)?;
            }
        }
        "subtitle" => {
            let client = build_client(args)?;
            let (info, cid) = resolve_video(&client, args)?;
            let player = client.player_info(&info.bvid, cid)?;
            let preferred_lan = args.value("--lan").unwrap_or("zh-Hans");
            let track = subtitle::pick_preferred(&player.tracks, preferred_lan)
                .or_else(|| player.tracks.first())
                .ok_or_else(|| {
                    if player.need_login {
                        Error::InvalidInput("该视频字幕需要登录后查看".into())
                    } else {
                        Error::InvalidInput("该视频没有字幕".into())
                    }
                })?;
            let cues = client.fetch_subtitle(&track.url)?;
            if args.has("--srt") {
                print!("{}", subtitle::to_srt(&cues));
            } else {
                print_json(&json!({
                    "track": track,
                    "display_name": track.display_name(),
                    "cues": cues,
                }))?;
            }
        }
        "qr-generate" => {
            let client = build_client(args)?;
            print_json(&client.qr_login_generate()?)?;
        }
        "qr-poll" => {
            let client = build_client(args)?;
            let key = positional(args, 1, "qrcode_key")?;
            print_json(&client.qr_login_poll(&key))?;
        }
        "sponsor" => {
            let path = positional(args, 1, "segments.json")?;
            let raw = std::fs::read_to_string(&path)?;
            let segments = sponsorblock::parse_segments(&raw)
                .ok_or_else(|| Error::Parse("SponsorBlock JSON 格式错误".into()))?;
            let cid = args.number("--cid")?.unwrap_or_default();
            let cats = args.value("--categories").unwrap_or("");
            print_json(&sponsorblock::select_segments(&segments, cid, cats))?;
        }
        "sanitize" | "download-name" => {
            let name = positional(args, 1, "name")?;
            println!("{}", filename::sanitize(&name, "video"));
        }
        "paths" => {
            let p = AppPaths::for_current();
            print_json(&json!({
                "platform": p.platform.as_str(),
                "data_dir": p.data_dir,
                "cache_root": p.cache_root,
                "download_dir": p.download_dir,
                "config_dir": p.config_dir,
                "img_cache_dir": p.img_cache_dir(),
                "video_cache_dir": p.video_cache_dir(),
                "play_cache_dir": p.play_cache_dir(),
                "session_file": p.session_file(),
                "settings_file": p.settings_file(),
                "log_file": p.log_file(),
            }))?;
        }
        "audio-options" => {
            let json_text = positional(args, 1, "audios.json")?;
            let options: Vec<download::DownloadAudioOption> =
                serde_json::from_str(&json_text).map_err(|e| Error::Parse(e.to_string()))?;
            let wanted = match args.value("--audio-tier") {
                Some(v) => serde_json::from_value::<download::AudioTier>(Value::String(v.into()))
                    .map_err(|e| Error::Parse(e.to_string()))?,
                None => download::AudioTier::Auto,
            };
            let picked = download::pick_audio(&options, wanted)
                .ok_or_else(|| Error::InvalidInput("没有可用音轨".into()))?;
            print_json(picked)?;
        }
        other => return Err(Error::InvalidInput(format!("未知命令: {other}"))),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = Args::parse(std::env::args().skip(1).collect());
    if args.has("--help") || args.has("-h") {
        println!(
            "bilidesk {VERSION}\n\
             用法: bilidesk [全局选项] <command> [参数]\n\
             全局选项: --cookie --api-base --passport-base --wbi-img --wbi-sub --timeout-ms\n\
             命令: version av2bv bv2av parse quality sign-query view playurl search danmaku \
             subtitle qr-generate qr-poll sponsor sanitize paths audio-options"
        );
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("错误[{}]: {e}", e.code());
            ExitCode::FAILURE
        }
    }
}
