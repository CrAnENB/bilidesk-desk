//! Video quality preference and DASH/durl selection rules.
//!
//! Ported from `Models/QualityPreference.cs`, `Helpers/MuxedQualityPolicy.cs` and the
//! selection core of `Services/ApiClient.Playurl.cs`.

use serde::{Deserialize, Serialize};

/// Sentinel for "auto (highest playable)".
pub const AUTO_QN: i32 = 0;
/// Highest qn requested for auto (4K). DV/HDR/8K are excluded from auto on purpose:
/// LibVLC 3 cannot tone-map them.
pub const HIGHEST_QN: i32 = 120;
/// Default quality before the user changes it: 1080P.
pub const DEFAULT_QN: i32 = 80;

/// One selectable quality in the settings dropdown (order = display order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QnChoice {
    pub qn: i32,
    pub label: &'static str,
}

/// All selectable qualities, high → low.
pub const ALL: [QnChoice; 9] = [
    QnChoice { qn: AUTO_QN, label: "自动 (最高可用)" },
    QnChoice { qn: 120, label: "4K" },
    QnChoice { qn: 116, label: "1080P 60帧" },
    QnChoice { qn: 112, label: "1080P 高码率" },
    QnChoice { qn: 80, label: "1080P" },
    QnChoice { qn: 74, label: "720P 60帧" },
    QnChoice { qn: 64, label: "720P" },
    QnChoice { qn: 32, label: "480P" },
    QnChoice { qn: 16, label: "360P" },
];

/// Tiers the renderer cannot handle yet: Dolby Vision (126), HDR (125), 8K (127).
pub fn is_unsupported_tier(qn: i32) -> bool {
    matches!(qn, 125 | 126 | 127)
}

/// Whether `qn` is in the selectable table.
pub fn is_known(qn: i32) -> bool {
    ALL.iter().any(|c| c.qn == qn)
}

/// Map any stored value to a legal table entry (unknown → default 1080P).
pub fn normalize(qn: i32) -> i32 {
    if is_known(qn) {
        qn
    } else {
        DEFAULT_QN
    }
}

/// Stored/display qn → qn actually sent to `playurl` (Auto → 120).
pub fn request_qn(qn: i32) -> i32 {
    let n = normalize(qn);
    if n == AUTO_QN {
        HIGHEST_QN
    } else {
        n
    }
}

/// Full label shown in the settings dropdown.
pub fn label_of(qn: i32) -> &'static str {
    let n = normalize(qn);
    ALL.iter().find(|c| c.qn == n).map(|c| c.label).unwrap_or("1080P")
}

/// Short label used on the player control bar.
pub fn short_label_of(qn: i32) -> &'static str {
    if normalize(qn) == AUTO_QN {
        "自动"
    } else {
        label_of(qn)
    }
}

/// Reverse lookup from label text; unknown → default.
pub fn qn_of_label(label: &str) -> i32 {
    ALL.iter()
        .find(|c| c.label == label)
        .map(|c| c.qn)
        .unwrap_or(DEFAULT_QN)
}

/// Display name for any quality id returned by the API (includes tiers not offered
/// in the dropdown, e.g. Dolby Vision / HDR / 8K / smart-repair).
pub fn qn_to_label(qn: i32) -> String {
    match qn {
        127 => "8K".to_string(),
        126 => "杜比视界".to_string(),
        125 => "HDR".to_string(),
        120 => "4K".to_string(),
        116 => "1080P60".to_string(),
        112 => "1080P+".to_string(),
        100 => "智能修复".to_string(),
        80 => "1080P".to_string(),
        74 => "720P60".to_string(),
        64 => "720P".to_string(),
        32 => "480P".to_string(),
        16 => "360P".to_string(),
        other => format!("{other}P"),
    }
}

/// Codec priority within the same quality: HEVC > AVC > AV1 (3 / 2 / 1 / 0).
/// HEVC uses roughly half the bitrate at the same quality.
pub fn video_codec_rank(codec: &str) -> i32 {
    let lower = codec.to_ascii_lowercase();
    if lower.starts_with("hev") || lower.starts_with("hvc") {
        3
    } else if lower.starts_with("avc") {
        2
    } else if lower.starts_with("av01") {
        1
    } else {
        0
    }
}

/// `durl` (muxed single stream) honours the requested quality only when the stream's
/// actual qn is ≥ requested; if actual is missing (0), requested must be in `accept_quality`.
pub fn muxed_honors_request(requested_qn: i32, actual_qn: i32, accepted: &[i32]) -> bool {
    if actual_qn > 0 {
        actual_qn >= requested_qn
    } else {
        accepted.contains(&requested_qn)
    }
}

/// One DASH video representation parsed from `data.dash.video[]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashVideoTrack {
    pub id: i32,
    pub codecs: String,
    pub bandwidth: i64,
    pub base_url: String,
    #[serde(default)]
    pub backup_urls: Vec<String>,
}

impl DashVideoTrack {
    /// All CDN candidates (primary first, deduplicated).
    pub fn urls(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.base_url.is_empty() {
            out.push(self.base_url.clone());
        }
        for u in &self.backup_urls {
            if !u.is_empty() && !out.contains(u) {
                out.push(u.clone());
            }
        }
        out
    }
}

/// Distinct playable qualities from `dash.video`, sorted high → low, with
/// unsupported tiers (DV / HDR / 8K) filtered out.
pub fn playable_qualities(videos: &[DashVideoTrack]) -> Vec<i32> {
    let mut ids: Vec<i32> = Vec::new();
    for v in videos {
        if v.id > 0 && !ids.contains(&v.id) {
            ids.push(v.id);
        }
    }
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids.retain(|id| !is_unsupported_tier(*id));
    ids
}

/// Pick the DASH video track: highest id ≤ requested; within the same id the highest
/// codec rank wins. If nothing qualifies, pick the highest regular (non-DV/HDR/8K)
/// tier; only when the video has nothing else fall back to the absolute highest.
pub fn select_dash_video(tracks: &[DashVideoTrack], requested_qn: i32) -> Option<&DashVideoTrack> {
    let mut best: Option<&DashVideoTrack> = None;
    for t in tracks {
        if t.id <= 0 || t.id > requested_qn {
            continue;
        }
        let better = match best {
            None => true,
            Some(b) => {
                t.id > b.id
                    || (t.id == b.id && video_codec_rank(&t.codecs) > video_codec_rank(&b.codecs))
            }
        };
        if better {
            best = Some(t);
        }
    }
    if best.is_some() {
        return best;
    }

    // Fallback 1: highest regular tier (same tier → higher codec rank).
    let mut regular: Option<&DashVideoTrack> = None;
    for t in tracks {
        if t.id <= 0 || is_unsupported_tier(t.id) {
            continue;
        }
        let better = match regular {
            None => true,
            Some(b) => {
                t.id > b.id
                    || (t.id == b.id && video_codec_rank(&t.codecs) > video_codec_rank(&b.codecs))
            }
        };
        if better {
            regular = Some(t);
        }
    }
    if regular.is_some() {
        return regular;
    }

    // Fallback 2: the video only has DV/HDR/8K streams — play something rather than nothing.
    let mut any: Option<&DashVideoTrack> = None;
    for t in tracks {
        if t.id <= 0 {
            continue;
        }
        let better = match any {
            None => true,
            Some(b) => {
                t.id > b.id
                    || (t.id == b.id && video_codec_rank(&t.codecs) > video_codec_rank(&b.codecs))
            }
        };
        if better {
            any = Some(t);
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_table_and_defaults() {
        assert_eq!(normalize(AUTO_QN), AUTO_QN);
        assert_eq!(normalize(80), 80);
        assert_eq!(normalize(999), DEFAULT_QN);
        assert_eq!(normalize(-5), DEFAULT_QN);
        assert_eq!(request_qn(AUTO_QN), HIGHEST_QN);
        assert_eq!(request_qn(80), 80);
        assert_eq!(request_qn(999), DEFAULT_QN);
        assert_eq!(label_of(AUTO_QN), "自动 (最高可用)");
        assert_eq!(short_label_of(AUTO_QN), "自动");
        assert_eq!(short_label_of(120), "4K");
        assert_eq!(label_of(12345), "1080P");
        assert_eq!(qn_of_label("1080P"), 80);
        assert_eq!(qn_of_label("不存在"), DEFAULT_QN);
        assert_eq!(qn_of_label("自动 (最高可用)"), AUTO_QN);
        assert!(is_known(16) && !is_known(127));
        assert!(is_unsupported_tier(125) && is_unsupported_tier(126) && is_unsupported_tier(127));
        assert!(!is_unsupported_tier(120));
    }

    #[test]
    fn qn_labels_for_api_ids() {
        assert_eq!(qn_to_label(127), "8K");
        assert_eq!(qn_to_label(126), "杜比视界");
        assert_eq!(qn_to_label(125), "HDR");
        assert_eq!(qn_to_label(120), "4K");
        assert_eq!(qn_to_label(116), "1080P60");
        assert_eq!(qn_to_label(112), "1080P+");
        assert_eq!(qn_to_label(100), "智能修复");
        assert_eq!(qn_to_label(80), "1080P");
        assert_eq!(qn_to_label(74), "720P60");
        assert_eq!(qn_to_label(64), "720P");
        assert_eq!(qn_to_label(32), "480P");
        assert_eq!(qn_to_label(16), "360P");
        assert_eq!(qn_to_label(7), "7P");
    }

    #[test]
    fn codec_rank_order() {
        assert_eq!(video_codec_rank("hev1.2.4.L150"), 3);
        assert_eq!(video_codec_rank("hvc1.1.6"), 3);
        assert_eq!(video_codec_rank("HEV1"), 3);
        assert_eq!(video_codec_rank("avc1.640032"), 2);
        assert_eq!(video_codec_rank("AVC1"), 2);
        assert_eq!(video_codec_rank("av01.0.08M"), 1);
        assert_eq!(video_codec_rank("vp09"), 0);
        assert_eq!(video_codec_rank(""), 0);
    }

    #[test]
    fn muxed_quality_policy() {
        assert!(muxed_honors_request(80, 80, &[]));
        assert!(muxed_honors_request(32, 64, &[]));
        assert!(!muxed_honors_request(32, 16, &[64, 16]));
        assert!(muxed_honors_request(32, 0, &[32, 16]));
        assert!(!muxed_honors_request(32, 0, &[64, 16]));
    }

    fn track(id: i32, codecs: &str, bw: i64) -> DashVideoTrack {
        DashVideoTrack {
            id,
            codecs: codecs.into(),
            bandwidth: bw,
            base_url: format!("https://example.invalid/{id}/{codecs}"),
            backup_urls: vec![],
        }
    }

    #[test]
    fn dash_select_prefers_requested_tier_then_hevc() {
        let tracks = vec![
            track(120, "avc1.640033", 12_600_000),
            track(120, "hev1.2.4.L153", 7_030_000),
            track(80, "avc1.640032", 2_670_000),
            track(80, "hev1.2.4.L120", 1_340_000),
            track(80, "av01.0.08M", 1_000_000),
            track(64, "avc1.4D401F", 1_000_000),
        ];
        let picked = select_dash_video(&tracks, 80).unwrap();
        assert_eq!(picked.id, 80);
        assert!(picked.codecs.starts_with("hev"));
        assert_eq!(picked.bandwidth, 1_340_000);

        let picked = select_dash_video(&tracks, 120).unwrap();
        assert_eq!(picked.id, 120);
        assert!(picked.codecs.starts_with("hev"));

        let picked = select_dash_video(&tracks, 100).unwrap();
        assert_eq!(picked.id, 80);
    }

    #[test]
    fn dash_select_skip_unsupported_tiers_in_auto_fallback() {
        let tracks = vec![
            track(126, "dvh1", 5_000_000),
            track(127, "hev1", 10_000_000),
            track(32, "avc1", 500_000),
            track(16, "avc1", 300_000),
        ];
        // Requested 120 → fallback should pick 32 rather than DV/8K.
        assert_eq!(select_dash_video(&tracks, 120).unwrap().id, 32);
        // Explicitly requesting a DV-only stream still returns it.
        let dv_only = vec![track(126, "dvh1", 5_000_000)];
        assert_eq!(select_dash_video(&dv_only, 120).unwrap().id, 126);
        assert!(select_dash_video(&[], 80).is_none());
        let qualities = playable_qualities(&tracks);
        assert_eq!(qualities, vec![32, 16]);
    }

    #[test]
    fn dash_track_urls_dedup() {
        let mut t = track(80, "avc1", 1);
        t.backup_urls = vec![
            t.base_url.clone(),
            "https://b.example/x".into(),
            "".into(),
            "https://b.example/x".into(),
        ];
        assert_eq!(t.urls(), vec![t.base_url.clone(), "https://b.example/x".to_string()]);
    }
}
