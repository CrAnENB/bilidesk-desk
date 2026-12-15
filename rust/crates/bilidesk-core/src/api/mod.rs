//! Bilibili HTTP API client (blocking), ported from `Services/ApiClient.*.cs` and
//! `Services/PassportService.cs`.
//!
//! Preserved external behaviours:
//! - Browser-like User-Agent shared across all requests (no `Edg/` suffix).
//! - WBI signing (`wts` + `w_rid`) with the 32-char mixin key; `-403` refreshes keys once.
//! - `-412` IP rate-limit: back off and retry (default 2 retries × 1500 ms), then a
//!   human-readable message instead of the raw server text.
//! - Non-JSON responses surface as parse errors (code -2) so callers can distinguish
//!   risk-control HTML pages from empty data.

pub mod bangumi;
pub mod client;
pub mod course;
pub mod models;

pub use bangumi::{
    parse_bangumi_detail, parse_bangumi_episode, parse_bangumi_item, parse_bangumi_page,
    BangumiDetail, BangumiEpisode, BangumiItem, BangumiPage,
};
pub use client::{BiliClient, ClientConfig, QrLoginState, QrPollResult, USER_AGENT};
pub use course::{parse_course_info, CourseEpisode, CourseInfo, CourseSection};
pub use models::{
    parse_qr_cookie_pairs, PlayUrlResult, PlayerInfo, QrCodeInfo, SearchItem, VideoInfo, VideoOwner,
    VideoPage, VideoStat,
};
