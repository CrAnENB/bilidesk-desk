//! UGC course/series models and pure parsers.
//!
//! A "course" here is a creator series (`ugc_season`) attached to a video,
//! mirroring `Services/ApiClient.Season.cs` (`ParseSeason`, `ParseSeasonEpisode`).
//! The series comes for free inside `/x/web-interface/view` under `ugc_season`,
//! so listing it costs no extra request in the normal case.
//!
//! Upstream quirks preserved:
//! - Episode order is `sections[]` flattened in place (official order, NOT sorted
//!   by publish time).
//! - `arc.duration` is seconds (unlike PGC, which reports milliseconds).
//! - An episode without `bvid` cannot be played and is dropped.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::{get_i64, get_str, normalize_url, strip_em_tags};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseEpisode {
    pub bvid: String,
    pub aid: i64,
    pub cid: i64,
    pub title: String,
    pub cover: String,
    pub duration_sec: i64,
    pub pubdate: i64,
    pub view_count: i64,
    /// 1-based index within the flattened official order.
    pub number: i32,
    pub section_title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseSection {
    pub id: i64,
    pub title: String,
    pub episodes: Vec<CourseEpisode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseInfo {
    pub season_id: i64,
    pub mid: i64,
    pub title: String,
    pub cover: String,
    pub intro: String,
    /// Total episode count reported by the server. When larger than
    /// `episodes.len()`, callers can page `seasons_archives_list` to fill the gap.
    pub ep_count: i32,
    pub sections: Vec<CourseSection>,
    pub episodes: Vec<CourseEpisode>,
}

fn parse_episode(v: &Value, section_title: &str) -> Option<CourseEpisode> {
    let bvid = get_str(v, "bvid");
    if bvid.is_empty() {
        return None;
    }
    let mut aid = get_i64(v, "aid");
    let mut cid = get_i64(v, "cid");
    let mut title = strip_em_tags(&get_str(v, "title"));
    let mut cover = String::new();
    let mut duration_sec = 0i64;
    let mut pubdate = 0i64;
    let mut view_count = 0i64;

    let arc = v.get("arc");
    if let Some(a) = arc {
        cover = normalize_url(&get_str(a, "pic"));
        duration_sec = get_i64(a, "duration");
        pubdate = get_i64(a, "pubdate");
        if title.trim().is_empty() {
            title = strip_em_tags(&get_str(a, "title"));
        }
        if aid <= 0 {
            aid = get_i64(a, "aid");
        }
        if let Some(st) = a.get("stat") {
            view_count = get_i64(st, "view");
        }
    }
    if let Some(page) = v.get("page") {
        if cid <= 0 {
            cid = get_i64(page, "cid");
        }
        if duration_sec <= 0 {
            duration_sec = get_i64(page, "duration");
        }
    }
    Some(CourseEpisode {
        bvid,
        aid,
        cid,
        title,
        cover,
        duration_sec,
        pubdate,
        view_count,
        number: 0,
        section_title: section_title.to_string(),
    })
}

/// Parse the `ugc_season` object from a `/x/web-interface/view` response.
pub fn parse_course_info(v: &Value) -> Option<CourseInfo> {
    let season_id = get_i64(v, "id");
    if season_id <= 0 {
        return None;
    }
    let mut sections = Vec::new();
    let mut episodes = Vec::new();
    if let Some(arr) = v.get("sections").and_then(Value::as_array) {
        for sec in arr {
            let sec_id = get_i64(sec, "id");
            let sec_title = strip_em_tags(&get_str(sec, "title"));
            let mut sec_eps = Vec::new();
            if let Some(eps) = sec.get("episodes").and_then(Value::as_array) {
                for ep in eps {
                    if let Some(parsed) = parse_episode(ep, &sec_title) {
                        sec_eps.push(parsed);
                    }
                }
            }
            if !sec_eps.is_empty() {
                sections.push(CourseSection {
                    id: sec_id,
                    title: sec_title,
                    episodes: sec_eps,
                });
            }
        }
    }
    // Flatten in official order, then renumber 1..n across all sections.
    for section in &mut sections {
        for ep in &mut section.episodes {
            ep.number = episodes.len() as i32 + 1;
            episodes.push(ep.clone());
        }
    }
    Some(CourseInfo {
        season_id,
        mid: get_i64(v, "mid"),
        title: strip_em_tags(&get_str(v, "title")),
        cover: normalize_url(&get_str(v, "cover")),
        intro: strip_em_tags(&get_str(v, "intro")),
        ep_count: get_i64(v, "ep_count") as i32,
        sections,
        episodes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "id": 8439808, "title": "RUST GO", "cover": "//i0.hdslb.com/c.jpg",
            "mid": 61214429, "intro": "从入门到精通", "ep_count": 4,
            "sections": [
                {"id": 1, "title": "Rust", "episodes": [
                    {"bvid": "BV1", "aid": 11, "cid": 101, "title": "P1",
                     "arc": {"pic": "http://i0.hdslb.com/a.jpg", "duration": 60, "pubdate": 100,
                             "stat": {"view": 9}}},
                    {"bvid": "BV2", "aid": 12, "cid": 0, "title": "", "page": {"cid": 102, "duration": 70},
                     "arc": {"title": "P2", "aid": 120}}
                ]},
                {"id": 2, "title": "进阶", "episodes": [
                    {"bvid": "BV3", "aid": 13, "cid": 103, "title": "P3", "duration_ms": 0}
                ]}
            ]
        })
    }

    #[test]
    fn parse_course_flattens_in_order_and_numbers() {
        let info = parse_course_info(&sample()).unwrap();
        assert_eq!(info.season_id, 8439808);
        assert_eq!(info.title, "RUST GO");
        assert_eq!(info.cover, "https://i0.hdslb.com/c.jpg");
        assert_eq!(info.ep_count, 4);
        assert_eq!(info.sections.len(), 2);
        assert_eq!(info.episodes.len(), 3);
        assert_eq!(info.episodes[0].number, 1);
        assert_eq!(info.episodes[0].duration_sec, 60); // arc seconds
        assert_eq!(info.episodes[0].view_count, 9);
        assert_eq!(info.episodes[1].cid, 102); // page fallback
        assert_eq!(info.episodes[1].title, "P2"); // arc title fallback
        assert_eq!(info.episodes[1].aid, 12);
        assert_eq!(info.episodes[2].number, 3);
        assert_eq!(info.episodes[2].section_title, "进阶");
        assert_eq!(info.episodes[2].cover, ""); // no arc -> empty cover
    }

    #[test]
    fn parse_course_drops_unplayable_entries_and_empty_sections() {
        let v = json!({
            "id": 5, "sections": [
                {"id": 1, "title": "S1", "episodes": [
                    {"bvid": "", "cid": 1, "title": "no bvid"},
                    {"bvid": "BV9", "cid": 2, "title": "ok"}
                ]},
                {"id": 2, "title": "empty", "episodes": [{"title": "no bvid"}]}
            ]
        });
        let info = parse_course_info(&v).unwrap();
        assert_eq!(info.episodes.len(), 1);
        assert_eq!(info.episodes[0].bvid, "BV9");
        assert_eq!(info.sections.len(), 1); // empty section dropped
        assert_eq!(info.ep_count, 0);

        assert!(parse_course_info(&json!({"sections": []})).is_none());
    }
}
