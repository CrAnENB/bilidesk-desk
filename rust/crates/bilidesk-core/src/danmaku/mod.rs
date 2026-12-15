//! Danmaku (bullet comments): XML + protobuf parsing, live WebSocket protocol,
//! send/reconnect/rotation policies. Ported from `Helpers/Danmaku*.cs`,
//! `Helpers/LiveDanmaku*.cs` and `Helpers/LiveUrlRotation.cs`.

pub mod live;
pub mod quota;
pub mod reconnect;
pub mod rotation;
pub mod seg;
pub mod send;
pub mod xml;

use serde::{Deserialize, Serialize};

/// One danmaku item; shared by the XML/protobuf parsers and the renderer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawDanmaku {
    /// Appearance time in seconds.
    pub time: f64,
    pub text: String,
    /// 1/2/3 scrolling, 4 bottom, 5 top, 6 reverse (normalized to 1), 7 advanced, ...
    pub mode: i32,
    /// 0xRRGGBB colour; white = 0xFFFFFF.
    pub color: u32,
}

impl RawDanmaku {
    pub fn new(time: f64, text: impl Into<String>, mode: i32, color: u32) -> Self {
        Self {
            time,
            text: text.into(),
            mode,
            color,
        }
    }
}
