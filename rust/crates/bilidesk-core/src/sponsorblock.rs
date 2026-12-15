//! SponsorBlock segments, ported from `Services/SponsorBlockService.cs` and
//! `Models/MiscModels.cs` (`SponsorSegment`, `SponsorCategories`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A raw segment returned by the SponsorBlock-compatible API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SponsorSegment {
    pub cid: i64,
    pub category: String,
    pub action_type: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub uuid: String,
    pub votes: i32,
}

impl SponsorSegment {
    pub fn start_ms(&self) -> i64 {
        (self.start_sec * 1000.0) as i64
    }

    pub fn end_ms(&self) -> i64 {
        (self.end_sec * 1000.0) as i64
    }

    /// Chinese label for the category; unknown ids are returned unchanged.
    pub fn label(&self) -> &str {
        SponsorCategories::label_of(&self.category)
    }
}

/// Categories that can be skipped (`actionType=skip`) and actually occur on Bilibili.
pub struct SponsorCategories;

impl SponsorCategories {
    pub const ALL: [(&'static str, &'static str); 9] = [
        ("sponsor", "赞助广告"),
        ("selfpromo", "自我推广"),
        ("interaction", "三连提醒"),
        ("intro", "开场动画"),
        ("outro", "结尾动画"),
        ("preview", "预告 / 回顾"),
        ("filler", "离题片段"),
        ("music_offtopic", "非音乐部分"),
        ("padding", "填充内容"),
    ];

    pub fn label_of(id: &str) -> &str {
        Self::ALL
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, label)| *label)
            .unwrap_or(id)
    }

    pub fn is_known(id: &str) -> bool {
        Self::ALL.iter().any(|(i, _)| *i == id)
    }
}

fn value_str(e: &Value, name: &str) -> String {
    match e.get(name) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// Parse the bare JSON array returned by `/api/skipSegments`.
///
/// Returns `None` for malformed responses (non-array / invalid JSON), which callers
/// must treat as a failed query rather than "no segments" so it is not cached.
pub fn parse_segments(json: &str) -> Option<Vec<SponsorSegment>> {
    let root: Value = serde_json::from_str(json).ok()?;
    let arr = root.as_array()?;
    let mut result = Vec::new();
    for e in arr {
        let Some(obj) = e.as_object() else { continue };
        let Some(seg) = obj.get("segment").and_then(Value::as_array) else {
            continue;
        };
        if seg.len() < 2 {
            continue;
        }
        let (Some(start), Some(end)) = (seg[0].as_f64(), seg[1].as_f64()) else {
            continue;
        };
        let cid = value_str(e, "cid").parse::<i64>().unwrap_or(0);
        result.push(SponsorSegment {
            cid,
            category: value_str(e, "category"),
            action_type: value_str(e, "actionType"),
            start_sec: start,
            end_sec: end,
            uuid: value_str(e, "UUID"),
            votes: e
                .get("votes")
                .and_then(Value::as_i64)
                .map(|v| v as i32)
                .unwrap_or(0),
        });
    }
    Some(result)
}

/// Split a comma-separated category list into a set (trimmed, empty items dropped).
pub fn split_csv(csv: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in csv.split(',') {
        let t = part.trim();
        if !t.is_empty() && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

/// Select the segments to actually skip for part `cid` with enabled categories:
/// 1. cid must match (0 = untagged accepted); 2. only `actionType == "skip"`;
/// 3. votes must be >= 0; 4. category must be enabled; 5. end > start.
/// Result sorted by start time.
pub fn select_segments(raw: &[SponsorSegment], cid: i64, categories_csv: &str) -> Vec<SponsorSegment> {
    if raw.is_empty() {
        return Vec::new();
    }
    let wanted = split_csv(categories_csv);
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut list: Vec<SponsorSegment> = raw
        .iter()
        .filter(|s| {
            !(s.cid > 0 && s.cid != cid)
                && s.action_type.eq_ignore_ascii_case("skip")
                && s.votes >= 0
                && wanted.iter().any(|w| w == &s.category)
                && s.end_ms() > s.start_ms()
        })
        .cloned()
        .collect();
    list.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"cid":"564881041","category":"sponsor","actionType":"skip","segment":[18.913,32.876],"UUID":"u1","videoDuration":679,"locked":0,"votes":27,"description":""},
      {"cid":564881041,"category":"selfpromo","actionType":"skip","segment":[40,45],"UUID":"u2","votes":3},
      {"cid":"564881041","category":"intro","actionType":"full","segment":[0,0],"UUID":"u3","votes":10},
      {"cid":"564881041","category":"sponsor","actionType":"skip","segment":[50,60],"UUID":"u4","votes":-1},
      {"cid":"999","category":"sponsor","actionType":"skip","segment":[70,80],"UUID":"u5","votes":5},
      {"cid":"564881041","category":"filler","actionType":"skip","segment":[100,100],"UUID":"u6","votes":5},
      {"category":"sponsor","actionType":"skip","segment":[5,9],"UUID":"u7","votes":1},
      "bad"
    ]"#;

    #[test]
    fn parse_segments_accepts_bare_array_and_mixed_cid_types() {
        let list = parse_segments(SAMPLE).unwrap();
        assert_eq!(list.len(), 7);
        assert_eq!(list[0].cid, 564881041);
        assert_eq!(list[0].uuid, "u1");
        assert_eq!(list[0].votes, 27);
        assert_eq!(list[0].start_ms(), 18913);
        assert_eq!(list[0].end_ms(), 32876);
        assert_eq!(list[1].cid, 564881041);
    }

    #[test]
    fn parse_segments_malformed_returns_none() {
        assert!(parse_segments("not json").is_none());
        assert!(parse_segments("{}").is_none());
        assert!(parse_segments("null").is_none());
        assert_eq!(parse_segments("[]").unwrap().len(), 0);
    }

    #[test]
    fn select_filters_by_cid_action_votes_category_and_length() {
        let raw = parse_segments(SAMPLE).unwrap();
        let picked = select_segments(&raw, 564881041, "sponsor,selfpromo,filler");
        assert_eq!(picked.len(), 3);
        assert_eq!(picked[0].uuid, "u7");
        assert_eq!(picked[1].uuid, "u1");
        assert_eq!(picked[2].uuid, "u2");

        let only_sponsor = select_segments(&raw, 564881041, " sponsor , ");
        assert_eq!(only_sponsor.iter().map(|s| s.uuid.as_str()).collect::<Vec<_>>(), vec!["u7", "u1"]);

        assert!(select_segments(&raw, 564881041, "").is_empty());
        assert!(select_segments(&raw, 564881041, ",, ").is_empty());
        assert!(select_segments(&raw, 123, "filler").is_empty());
        // cid 0 segments apply to any cid.
        let any = select_segments(&raw, 777, "sponsor");
        assert_eq!(any.iter().map(|s| s.uuid.as_str()).collect::<Vec<_>>(), vec!["u7"]);
    }

    #[test]
    fn categories_and_csv() {
        assert_eq!(SponsorCategories::label_of("sponsor"), "赞助广告");
        assert_eq!(SponsorCategories::label_of("unknown"), "unknown");
        assert!(SponsorCategories::is_known("music_offtopic"));
        assert!(!SponsorCategories::is_known("jumpscare"));
        assert_eq!(split_csv(" a, b ,,a,c "), vec!["a", "b", "c"]);
        let s = SponsorSegment {
            cid: 1, category: "intro".into(), action_type: "skip".into(),
            start_sec: 1.0, end_sec: 2.0, uuid: "x".into(), votes: 1,
        };
        assert_eq!(s.label(), "开场动画");
    }
}
