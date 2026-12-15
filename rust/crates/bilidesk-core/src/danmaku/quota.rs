//! Quota sampling for long-video danmaku, ported from `Helpers/DanmakuQuota.cs`.
//! Guarantees the full timeline keeps danmaku when the total exceeds the cap instead
//! of filling the budget from the beginning and starving later segments.

use super::RawDanmaku;

/// Cap for short/normal videos (matches historical behaviour).
pub const DEFAULT_MAX: i32 = 6_000;
/// Absolute cap after relaxing for long videos.
pub const HARD_MAX: i32 = 20_000;
/// Videos longer than this (seconds) get a relaxed cap.
pub const LONG_VIDEO_SECONDS: i32 = 30 * 60;

/// 6000 up to 30 min, then +500 per started 6-min segment, capped at 20000.
pub fn max_for_duration(duration_sec: i32) -> i32 {
    if duration_sec <= LONG_VIDEO_SECONDS {
        return DEFAULT_MAX;
    }
    let extra_segments = ((duration_sec - LONG_VIDEO_SECONDS) / 360) as i64;
    let max = DEFAULT_MAX as i64 + extra_segments * 500;
    if max > HARD_MAX as i64 {
        HARD_MAX
    } else {
        max as i32
    }
}

/// Per-segment quota: total cap divided evenly, at least 1; ≤1 segment → no sampling.
pub fn per_segment_quota(max: i32, segment_count: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    if segment_count <= 1 {
        return max;
    }
    (max / segment_count).max(1)
}

/// Append up to `keep` evenly spaced items from a time-sorted segment into `output`.
/// Covers both first and last item; singleton uses the middle item; blank text skipped.
pub fn sample_into(segment: &[RawDanmaku], keep: i32, output: &mut Vec<RawDanmaku>) {
    if keep <= 0 || segment.is_empty() {
        return;
    }
    let keep = keep as usize;
    if segment.len() <= keep {
        for d in segment {
            if !d.text.trim().is_empty() {
                output.push(d.clone());
            }
        }
        return;
    }
    for i in 0..keep {
        let idx = if keep == 1 {
            segment.len() / 2
        } else {
            (i * (segment.len() - 1) / (keep - 1)).min(segment.len() - 1)
        };
        let d = &segment[idx];
        if !d.text.trim().is_empty() {
            output.push(d.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(count: usize, start: f64) -> Vec<RawDanmaku> {
        (0..count)
            .map(|i| RawDanmaku::new(start + i as f64, format!("d{i}"), 1, 0xFFFFFF))
            .collect()
    }

    #[test]
    fn short_video_keeps_default_cap() {
        assert_eq!(max_for_duration(0), 6000);
        assert_eq!(max_for_duration(60), 6000);
        assert_eq!(max_for_duration(LONG_VIDEO_SECONDS), 6000);
    }

    #[test]
    fn long_video_relaxes_and_caps() {
        assert_eq!(max_for_duration(LONG_VIDEO_SECONDS + 360), 6500);
        assert_eq!(max_for_duration(12 * 3600), HARD_MAX);
        assert_eq!(max_for_duration(i32::MAX), HARD_MAX);
    }

    #[test]
    fn quota_even_split_and_minimum_one() {
        assert_eq!(per_segment_quota(6000, 1), 6000);
        assert_eq!(per_segment_quota(6000, 0), 6000);
        assert_eq!(per_segment_quota(1000, 10), 100);
        assert_eq!(per_segment_quota(5, 100), 1);
        assert_eq!(per_segment_quota(0, 10), 0);
        assert_eq!(per_segment_quota(-5, 10), 0);
    }

    #[test]
    fn sample_keeps_all_when_under_quota() {
        let mut out = Vec::new();
        sample_into(&segment(50, 0.0), 100, &mut out);
        assert_eq!(out.len(), 50);
    }

    #[test]
    fn sample_evenly_covers_head_and_tail() {
        let mut out = Vec::new();
        sample_into(&segment(1000, 0.0), 10, &mut out);
        assert_eq!(out.len(), 10);
        assert_eq!(out[0].text, "d0");
        assert_eq!(out[9].text, "d999");
        for w in out.windows(2) {
            assert!(w[1].time > w[0].time);
        }

        let mut one = Vec::new();
        sample_into(&segment(101, 0.0), 1, &mut one);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].text, "d50");
    }

    #[test]
    fn sample_skips_blank_text() {
        let seg = vec![
            RawDanmaku::new(1.0, "a", 1, 0xFFFFFF),
            RawDanmaku::new(2.0, "   ", 1, 0xFFFFFF),
            RawDanmaku::new(3.0, "", 1, 0xFFFFFF),
            RawDanmaku::new(4.0, "b", 1, 0xFFFFFF),
        ];
        let mut out = Vec::new();
        sample_into(&seg, 10, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].text, "a");
        assert_eq!(out[1].text, "b");

        let mut none = Vec::new();
        sample_into(&seg, 0, &mut none);
        assert!(none.is_empty());
    }
}
