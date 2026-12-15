//! Download-quality / audio-tier selection, ported from `Models/DownloadModels.cs`,
//! `Models/AudioPreference.cs` and the audio ranking in `Models/AudioPreference.cs`.

use serde::{Deserialize, Serialize};

/// Audio quality tiers; discriminants equal the real Bilibili audio track ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioTier {
    Auto,
    #[serde(rename = "30251")]
    HiRes,
    #[serde(rename = "30250")]
    Dolby,
    #[serde(rename = "30280")]
    Aac192,
    #[serde(rename = "30232")]
    Aac132,
    #[serde(rename = "30216")]
    Aac64,
}

impl AudioTier {
    pub const ALL: [AudioTier; 6] = [
        AudioTier::Auto,
        AudioTier::HiRes,
        AudioTier::Dolby,
        AudioTier::Aac192,
        AudioTier::Aac132,
        AudioTier::Aac64,
    ];

    /// Bilibili audio track id (0 for Auto).
    pub fn id(self) -> i32 {
        match self {
            AudioTier::Auto => 0,
            AudioTier::HiRes => 30251,
            AudioTier::Dolby => 30250,
            AudioTier::Aac192 => 30280,
            AudioTier::Aac132 => 30232,
            AudioTier::Aac64 => 30216,
        }
    }

    /// Audio track id → tier (unknown → Auto).
    pub fn tier_of_id(id: i32) -> AudioTier {
        match id {
            30251 => AudioTier::HiRes,
            30250 => AudioTier::Dolby,
            30280 => AudioTier::Aac192,
            30232 => AudioTier::Aac132,
            30216 => AudioTier::Aac64,
            _ => AudioTier::Auto,
        }
    }

    /// Stored value → legal tier (unknown → Auto).
    pub fn normalize(self) -> AudioTier {
        if Self::ALL.contains(&self) {
            self
        } else {
            AudioTier::Auto
        }
    }

    /// Quality "height" used for degradation ordering (higher = better).
    pub fn level_of_id(id: i32) -> i32 {
        Self::tier_of_id(id).level()
    }

    pub fn level(self) -> i32 {
        match self {
            AudioTier::HiRes => 5,
            AudioTier::Dolby => 4,
            AudioTier::Aac192 => 3,
            AudioTier::Aac132 => 2,
            AudioTier::Aac64 => 1,
            AudioTier::Auto => 0,
        }
    }

    pub fn label_of(self) -> &'static str {
        match self {
            AudioTier::HiRes => "Hi-Res 无损",
            AudioTier::Dolby => "杜比全景声",
            AudioTier::Aac192 => "192K 高码率",
            AudioTier::Aac132 => "132K 标准",
            AudioTier::Aac64 => "64K 省流",
            AudioTier::Auto => "自动 (最高音质)",
        }
    }

    pub fn short_label_of(self) -> &'static str {
        match self {
            AudioTier::HiRes => "无损",
            AudioTier::Dolby => "杜比",
            AudioTier::Aac192 => "192K",
            AudioTier::Aac132 => "132K",
            AudioTier::Aac64 => "64K",
            AudioTier::Auto => "自动",
        }
    }
}

/// A downloadable quality option (one row in the download dialog).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadQualityOption {
    pub qn: i32,
    pub label: String,
    #[serde(default)]
    pub video_urls: Vec<String>,
}

/// One downloadable video track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadVideoTrack {
    pub qn: i32,
    pub label: String,
    pub codecs: String,
    pub codec_label: String,
    pub bandwidth: i64,
    #[serde(default)]
    pub urls: Vec<String>,
}

/// One downloadable audio option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadAudioOption {
    pub tier: AudioTier,
    pub bandwidth: i64,
    #[serde(default)]
    pub urls: Vec<String>,
}

/// Default quality: exact match → highest below preferred → overall highest.
pub fn pick_default(options: &[DownloadQualityOption], preferred_qn: i32) -> Option<&DownloadQualityOption> {
    if options.is_empty() {
        return None;
    }
    let mut exact: Option<&DownloadQualityOption> = None;
    let mut below: Option<&DownloadQualityOption> = None;
    let mut highest: Option<&DownloadQualityOption> = None;
    for o in options {
        if highest.is_none_or(|h| o.qn > h.qn) {
            highest = Some(o);
        }
        if o.qn == preferred_qn {
            exact = Some(o);
        }
        if preferred_qn > 0 && o.qn <= preferred_qn && below.is_none_or(|b| o.qn > b.qn) {
            below = Some(o);
        }
    }
    exact.or(below).or(highest)
}

/// Codec priority for downloads: HEVC (3) > AV1 (2) > AVC (1) > unknown (0).
pub fn download_codec_rank(codecs: &str) -> i32 {
    let lower = codecs.to_ascii_lowercase();
    if lower.starts_with("hev") || lower.starts_with("hvc") {
        3
    } else if lower.starts_with("av01") {
        2
    } else if lower.starts_with("avc") {
        1
    } else {
        0
    }
}

fn track_rank(t: &DownloadVideoTrack) -> i32 {
    let bw = (t.bandwidth / 1000).clamp(0, (i32::MAX / 2000) as i64) as i32;
    download_codec_rank(&t.codecs) * 1000 + bw
}

/// Pick the default download track: first choose the quality via [`pick_default`],
/// then within that quality prefer higher codec rank, then higher bandwidth.
pub fn pick_default_track(tracks: &[DownloadVideoTrack], preferred_qn: i32) -> Option<&DownloadVideoTrack> {
    if tracks.is_empty() {
        return None;
    }
    let mut qualities: Vec<DownloadQualityOption> = Vec::new();
    for t in tracks {
        if !qualities.iter().any(|q| q.qn == t.qn) {
            qualities.push(DownloadQualityOption {
                qn: t.qn,
                label: String::new(),
                video_urls: Vec::new(),
            });
        }
    }
    let qn = pick_default(&qualities, preferred_qn)?.qn;
    let mut best: Option<&DownloadVideoTrack> = None;
    for t in tracks {
        if t.qn != qn {
            continue;
        }
        if best.is_none() || track_rank(t) > track_rank(best.unwrap()) {
            best = Some(t);
        }
    }
    best
}

fn audio_rank(tier: AudioTier) -> i32 {
    match tier {
        AudioTier::HiRes => 500,
        AudioTier::Dolby => 400,
        AudioTier::Aac192 => 300,
        AudioTier::Aac132 => 200,
        AudioTier::Aac64 => 100,
        AudioTier::Auto => 0,
    }
}

/// Pick the audio track: Auto → highest; otherwise exact tier, falling back to the
/// highest available tier (never an error when some audio exists).
pub fn pick_audio(options: &[DownloadAudioOption], preferred: AudioTier) -> Option<&DownloadAudioOption> {
    if options.is_empty() {
        return None;
    }
    let mut ordered: Vec<&DownloadAudioOption> = options.iter().collect();
    ordered.sort_by(|a, b| audio_rank(b.tier).cmp(&audio_rank(a.tier)));
    if preferred == AudioTier::Auto {
        return ordered.first().copied();
    }
    if let Some(exact) = ordered.iter().find(|o| o.tier == preferred) {
        return Some(*exact);
    }
    ordered.first().copied()
}

/// Build the quality label for a download file name (`"1080P HEVC"`).
pub fn build_quality_label(quality: &str, codec: &str) -> String {
    let label = quality.trim();
    let code = codec.trim();
    if code.is_empty() {
        label.to_string()
    } else if label.is_empty() {
        code.to_string()
    } else {
        format!("{label} {code}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(qn: i32) -> DownloadQualityOption {
        DownloadQualityOption { qn, label: qn.to_string(), video_urls: vec![format!("https://example.invalid/{qn}")] }
    }

    fn track(qn: i32, codecs: &str, bandwidth: i64) -> DownloadVideoTrack {
        DownloadVideoTrack {
            qn,
            label: qn.to_string(),
            codecs: codecs.into(),
            codec_label: if codecs.starts_with("hev") {
                "HEVC".into()
            } else if codecs.starts_with("avc") {
                "AVC".into()
            } else {
                "AV1".into()
            },
            bandwidth,
            urls: vec![format!("https://example.invalid/{qn}{codecs}")],
        }
    }

    #[test]
    fn pick_default_exact_and_fallbacks() {
        let list = vec![q(120), q(80), q(64)];
        assert_eq!(pick_default(&list, 80).unwrap().qn, 80);
        assert_eq!(pick_default(&[q(80), q(64)], 112).unwrap().qn, 80);
        assert_eq!(pick_default(&[q(80), q(120)], 16).unwrap().qn, 120);
        assert_eq!(pick_default(&[q(80), q(120), q(64)], 0).unwrap().qn, 120);
        assert!(pick_default(&[], 80).is_none());
    }

    #[test]
    fn default_track_quality_then_codec() {
        let tracks = vec![
            track(80, "avc1.640032", 1_000_000),
            track(80, "hev1.2.4.L150", 900_000),
            track(64, "hev1.2.4.L120", 1_000_000),
        ];
        let picked = pick_default_track(&tracks, 80).unwrap();
        assert_eq!(picked.qn, 80);
        assert_eq!(picked.codec_label, "HEVC");

        let tracks = vec![track(120, "hev1.2.4.L150", 1_000_000), track(64, "avc1.64001F", 1_000_000)];
        assert_eq!(pick_default_track(&tracks, 112).unwrap().qn, 64);
        assert!(pick_default_track(&[], 80).is_none());
    }

    #[test]
    fn codec_rank_order_for_downloads() {
        assert!(download_codec_rank("hev1") > download_codec_rank("av01"));
        assert!(download_codec_rank("av01") > download_codec_rank("avc1"));
        assert_eq!(download_codec_rank(""), 0);
        assert_eq!(download_codec_rank("hvc1"), 3);
        assert_eq!(download_codec_rank("unknown"), 0);
    }

    #[test]
    fn pick_audio_rules() {
        let options = vec![
            DownloadAudioOption { tier: AudioTier::HiRes, bandwidth: 900_000, urls: vec![] },
            DownloadAudioOption { tier: AudioTier::Aac192, bandwidth: 320_000, urls: vec![] },
            DownloadAudioOption { tier: AudioTier::Aac64, bandwidth: 64_000, urls: vec![] },
        ];
        assert_eq!(pick_audio(&options, AudioTier::Aac192).unwrap().tier, AudioTier::Aac192);
        assert_eq!(pick_audio(&options, AudioTier::Auto).unwrap().tier, AudioTier::HiRes);

        let low = vec![
            DownloadAudioOption { tier: AudioTier::Aac132, bandwidth: 132_000, urls: vec![] },
            DownloadAudioOption { tier: AudioTier::Aac64, bandwidth: 64_000, urls: vec![] },
        ];
        assert_eq!(pick_audio(&low, AudioTier::Aac192).unwrap().tier, AudioTier::Aac132);

        let mixed = vec![
            DownloadAudioOption { tier: AudioTier::Aac64, bandwidth: 64_000, urls: vec![] },
            DownloadAudioOption { tier: AudioTier::Dolby, bandwidth: 1_000_000, urls: vec![] },
        ];
        assert_eq!(pick_audio(&mixed, AudioTier::Auto).unwrap().tier, AudioTier::Dolby);
        assert!(pick_audio(&[], AudioTier::Auto).is_none());
    }

    #[test]
    fn audio_tier_mapping_and_labels() {
        assert_eq!(AudioTier::HiRes.id(), 30251);
        assert_eq!(AudioTier::tier_of_id(30280), AudioTier::Aac192);
        assert_eq!(AudioTier::tier_of_id(999), AudioTier::Auto);
        assert_eq!(AudioTier::level_of_id(30251), 5);
        assert_eq!(AudioTier::Auto.level(), 0);
        assert_eq!(AudioTier::normalize(AudioTier::Dolby), AudioTier::Dolby);
        assert_eq!(AudioTier::Dolby.label_of(), "杜比全景声");
        assert_eq!(AudioTier::Dolby.short_label_of(), "杜比");
        assert_eq!(AudioTier::Auto.short_label_of(), "自动");
    }

    #[test]
    fn quality_label_formatting() {
        assert_eq!(build_quality_label("1080P", "HEVC"), "1080P HEVC");
        assert_eq!(build_quality_label("1080P", ""), "1080P");
        assert_eq!(build_quality_label("", "HEVC"), "HEVC");
        assert_eq!(build_quality_label(" ", " "), "");
        assert_eq!(build_quality_label(" 1080P ", " AVC "), "1080P AVC");
    }
}
