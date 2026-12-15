//! PGC bangumi (anime / teleplay) models and pure parsers.
//!
//! Mirrors `Services/ApiClient.Download.cs` (`GetBangumiRecommendAsync`,
//! `GetBangumiDetailAsync`, `ParseBangumiItem`, `ParseBangumiEpisode`).
//! Two upstream quirks are preserved:
//! - `/pgc/season/index/result` returns items under `data.list`.
//! - `/pgc/view/web/season` puts content under the ROOT `result` key (not `data`),
//!   and the playable episode list is the TOP-LEVEL `episodes` (not `section[]`).

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::{get_i64, get_str, normalize_url, strip_em_tags};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BangumiItem {
    pub season_id: i64,
    pub media_id: i64,
    pub title: String,
    pub cover: String,
    pub subtitle: String,
    pub season_type: i32,
    pub season_type_name: String,
    pub badge: String,
    pub score: String,
    pub index_show: String,
    pub total_count: i32,
    pub is_finish: bool,
    pub url: String,
}

/// Parse one item from `/pgc/season/index/result` `data.list[]`.
/// `season_id <= 0` is dropped (an entry with no id cannot be opened).
pub fn parse_bangumi_item(v: &Value) -> Option<BangumiItem> {
    let season_id = get_i64(v, "season_id");
    if season_id <= 0 {
        return None;
    }
    let mut subtitle = strip_em_tags(&get_str(v, "subtitle"));
    if subtitle.trim().is_empty() {
        subtitle = strip_em_tags(&get_str(v, "subTitle"));
    }
    let mut score = get_str(v, "score").trim().to_string();
    if score == "0" || score == "0.0" {
        score.clear();
    }
    let mut total = get_i64(v, "total_count") as i32;
    if total <= 0 {
        total = get_i64(v, "formal_ep_count") as i32;
    }
    if total <= 0 {
        total = get_i64(v, "ep_size") as i32;
    }
    let mut index_show = strip_em_tags(&get_str(v, "index_show"));
    if index_show.trim().is_empty() {
        if let Some(nep) = v.get("new_ep") {
            index_show = strip_em_tags(&get_str(nep, "index_show"));
        }
    }
    if index_show.trim().is_empty() && total > 0 {
        index_show = format!("全{total}话");
    }
    let url = {
        let raw = get_str(v, "url");
        if raw.is_empty() {
            format!("https://www.bilibili.com/bangumi/play/ss{season_id}")
        } else {
            raw
        }
    };
    Some(BangumiItem {
        season_id,
        media_id: get_i64(v, "media_id"),
        title: strip_em_tags(&get_str(v, "title")),
        cover: normalize_url(&get_str(v, "cover")),
        subtitle,
        season_type: get_i64(v, "season_type") as i32,
        season_type_name: strip_em_tags(&get_str(v, "season_type_name")),
        badge: strip_em_tags(&get_str(v, "badge")),
        score,
        index_show,
        total_count: total,
        is_finish: get_i64(v, "is_finish") == 1,
        url,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BangumiEpisode {
    pub ep_id: i64,
    pub aid: i64,
    pub cid: i64,
    pub bvid: String,
    pub title: String,
    pub long_title: String,
    pub cover: String,
    /// Seconds (converted from the API's milliseconds).
    pub duration_sec: i64,
    pub pub_time: i64,
    /// status 2/13 = aired; 0 = trailer.
    pub is_aired: bool,
}

/// Parse one episode. `duration` is milliseconds. Episodes without a positive
/// `ep_id` are dropped; callers additionally drop those without `bvid` (no play key).
pub fn parse_bangumi_episode(v: &Value) -> Option<BangumiEpisode> {
    let mut ep_id = get_i64(v, "ep_id");
    if ep_id <= 0 {
        ep_id = get_i64(v, "id");
    }
    if ep_id <= 0 {
        return None;
    }
    let duration_ms = get_i64(v, "duration");
    let status = get_i64(v, "status") as i32;
    Some(BangumiEpisode {
        ep_id,
        aid: get_i64(v, "aid"),
        cid: get_i64(v, "cid"),
        bvid: get_str(v, "bvid"),
        title: strip_em_tags(&get_str(v, "title")),
        long_title: strip_em_tags(&get_str(v, "long_title")),
        cover: normalize_url(&get_str(v, "cover")),
        duration_sec: (duration_ms as f64 / 1000.0).round() as i64,
        pub_time: get_i64(v, "pub_time"),
        is_aired: status == 2 || status == 13,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BangumiDetail {
    pub season_id: i64,
    pub title: String,
    pub subtitle: String,
    pub cover: String,
    pub evaluate: String,
    pub season_type_name: String,
    pub season_type: i32,
    pub score: String,
    pub follow_count: i64,
    pub area: String,
    pub styles: String,
    pub renewal: String,
    pub episodes: Vec<BangumiEpisode>,
}

fn names_of(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|e| e.get("name").and_then(Value::as_str))
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .unwrap_or_default()
}

/// Parse the ROOT `result` object of `/pgc/view/web/season`.
pub fn parse_bangumi_detail(res: &Value) -> Result<BangumiDetail> {
    let season_id = get_i64(res, "season_id");
    if season_id <= 0 {
        return Err(Error::Parse("番剧详情缺少 season_id".into()));
    }
    let mut season_type = get_i64(res, "type") as i32;
    if season_type <= 0 {
        season_type = get_i64(res, "show_season_type") as i32;
    }
    let mut type_name = strip_em_tags(&get_str(res, "season_type_name"));
    if type_name.trim().is_empty() {
        if let Some(st) = res.get("show_season_type") {
            type_name = strip_em_tags(&get_str(st, "name"));
        }
    }

    let score = res
        .get("rating")
        .map(|r| get_str(r, "score"))
        .unwrap_or_default();
    let follow_count = res
        .get("stat")
        .map(|s| get_i64(s, "follow"))
        .unwrap_or(0);
    let renewal = get_str(res, "renewal_time");

    let mut episodes = Vec::new();
    if let Some(arr) = res.get("episodes").and_then(Value::as_array) {
        for ep in arr {
            if let Some(parsed) = parse_bangumi_episode(ep) {
                // Trailers (no bvid) cannot be played — drop them like upstream.
                if !parsed.bvid.is_empty() {
                    episodes.push(parsed);
                }
            }
        }
    }

    Ok(BangumiDetail {
        season_id,
        title: strip_em_tags(&get_str(res, "title")),
        subtitle: strip_em_tags(&get_str(res, "subtitle")),
        cover: normalize_url(&get_str(res, "cover")),
        evaluate: strip_em_tags(&get_str(res, "evaluate")),
        season_type_name: type_name,
        season_type,
        score,
        follow_count,
        area: names_of(res, "areas"),
        styles: names_of(res, "styles"),
        renewal,
        episodes,
    })
}

/// One page of bangumi recommendations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BangumiPage {
    pub items: Vec<BangumiItem>,
    pub has_next: bool,
}

/// Parse `/pgc/season/index/result` payload. `ps` is the requested page size,
/// used only as a fallback when the server omits `has_next`.
pub fn parse_bangumi_page(data: &Value, ps: i32) -> BangumiPage {
    let mut items = Vec::new();
    if let Some(arr) = data.get("list").and_then(Value::as_array) {
        for el in arr {
            if let Some(item) = parse_bangumi_item(el) {
                items.push(item);
            }
        }
    }
    let has_next = data
        .get("has_next")
        .and_then(Value::as_i64)
        .map(|n| n == 1)
        .unwrap_or_else(|| items.len() >= ps.max(1) as usize);
    BangumiPage { items, has_next }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_bangumi_item_falls_back_across_shapes() {
        let v = json!({
            "season_id": 28747, "media_id": 9, "title": "<em class=\"keyword\">凡人</em>修仙传",
            "cover": "//i0.hdslb.com/a.jpg", "subTitle": "第5季", "score": "9.7",
            "ep_size": 204, "badge": "出品", "is_finish": 0,
            "new_ep": {"index_show": "更新至第204话"}
        });
        let item = parse_bangumi_item(&v).unwrap();
        assert_eq!(item.season_id, 28747);
        assert_eq!(item.title, "凡人修仙传");
        assert_eq!(item.cover, "https://i0.hdslb.com/a.jpg");
        assert_eq!(item.subtitle, "第5季");
        assert_eq!(item.score, "9.7");
        assert_eq!(item.total_count, 204);
        assert_eq!(item.index_show, "更新至第204话");
        assert_eq!(item.url, "https://www.bilibili.com/bangumi/play/ss28747");
        assert!(!item.is_finish);

        // Score 0 is treated as "no score"; index_show falls back to ep count.
        let v2 = json!({"season_id": 1, "score": "0.0", "ep_size": 8, "title": "T"});
        let item2 = parse_bangumi_item(&v2).unwrap();
        assert_eq!(item2.score, "");
        assert_eq!(item2.index_show, "全8话");

        // No season id -> dropped.
        assert!(parse_bangumi_item(&json!({"title": "x"})).is_none());
    }

    #[test]
    fn parse_bangumi_episode_converts_ms_and_filters_by_status() {
        let v = json!({
            "ep_id": 733316, "aid": 2, "cid": 1022370693, "bvid": "BV1",
            "title": "1", "long_title": "第一话", "cover": "http://i0.hdslb.com/e.jpg",
            "duration": 1203160, "status": 2, "pub_time": 1700000000
        });
        let ep = parse_bangumi_episode(&v).unwrap();
        assert_eq!(ep.ep_id, 733316);
        assert_eq!(ep.duration_sec, 1203);
        assert_eq!(ep.cover, "https://i0.hdslb.com/e.jpg");
        assert!(ep.is_aired);

        let trailer = json!({"id": 9, "bvid": "BV2", "duration": 1000, "status": 0});
        let ep2 = parse_bangumi_episode(&trailer).unwrap();
        assert_eq!(ep2.ep_id, 9); // `id` fallback
        assert!(!ep2.is_aired);
        assert!(parse_bangumi_episode(&json!({})).is_none());
    }

    #[test]
    fn parse_bangumi_detail_uses_top_level_episodes() {
        let res = json!({
            "season_id": 28747, "title": "凡人修仙传", "subtitle": "年番",
            "cover": "//i0.hdslb.com/c.jpg", "evaluate": "EP",
            "type": 4, "season_type_name": "国创",
            "rating": {"score": "9.7", "count": 123},
            "stat": {"follow": 456},
            "areas": [{"name": "中国大陆"}], "styles": [{"name": "战斗"}, {"name": "修仙"}],
            "renewal_time": "每周六",
            "episodes": [
                {"ep_id": 1, "bvid": "BV1", "cid": 10, "duration": 1000, "status": 2, "title": "1"},
                {"ep_id": 2, "bvid": "", "cid": 11, "duration": 1000, "status": 0, "title": "预告"},
                {"ep_id": 3, "bvid": "BV3", "cid": 12, "duration": 2000, "status": 13, "title": "3"}
            ],
            "section": [{"episodes": [{"ep_id": 99, "bvid": "BV9", "duration": 1000}]}]
        });
        let d = parse_bangumi_detail(&res).unwrap();
        assert_eq!(d.season_id, 28747);
        assert_eq!(d.score, "9.7");
        assert_eq!(d.follow_count, 456);
        assert_eq!(d.area, "中国大陆");
        assert_eq!(d.styles, "战斗 / 修仙");
        assert_eq!(d.season_type_name, "国创");
        assert_eq!(d.renewal, "每周六");
        // Only the two top-level playable episodes; trailer and section[] ignored.
        assert_eq!(d.episodes.len(), 2);
        assert_eq!(d.episodes[0].ep_id, 1);
        assert_eq!(d.episodes[1].ep_id, 3);
        assert!(parse_bangumi_detail(&json!({})).is_err());
    }

    #[test]
    fn parse_bangumi_page_has_next_fallback() {
        let data = json!({
            "list": [
                {"season_id": 1, "title": "A"},
                {"title": "no id"},
                {"season_id": 2, "title": "B"}
            ]
        });
        let page = parse_bangumi_page(&data, 2);
        assert_eq!(page.items.len(), 2);
        assert!(page.has_next); // 2 items >= ps 2

        let data2 = json!({"list": [{"season_id": 1}], "has_next": 0});
        let page2 = parse_bangumi_page(&data2, 25);
        assert!(!page2.has_next); // explicit has_next wins
    }
}
