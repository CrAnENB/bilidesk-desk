//! Live danmaku send-text normalization and error-code copy, ported from
//! `Helpers/LiveDanmakuSendPolicy.cs` and `Helpers/LiveDanmakuReconnectPolicy.cs`.

pub const MAX_TEXT_LENGTH: usize = 20;

/// Normalize input into a single-line live danmaku:
/// trim, fold `\r`/`\n`/`\t` runs into one space, truncate to 20 chars.
pub fn normalize_text(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.trim().chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        out.push(ch);
    }
    let trimmed = out.trim_end();
    trimmed.chars().take(MAX_TEXT_LENGTH).collect()
}

/// Turn the live send API's business code into user-facing text.
pub fn describe_error(code: i32, message: Option<&str>) -> String {
    match code {
        -101 => "请先登录后再发送弹幕".into(),
        -111 => "登录状态已失效, 请重新登录".into(),
        -400 => "弹幕内容不合法, 请修改后再试".into(),
        -403 => "当前账号无权在该直播间发送弹幕".into(),
        -412 => "当前网络请求过于频繁, 请稍后再试".into(),
        10030 => "发送频率过快或账号存在风险, 请稍后再试".into(),
        10031 => "发送频率过快, 请稍后再试".into(),
        10032 => "弹幕功能已被冻结".into(),
        1003212 => "弹幕内容超出长度限制".into(),
        10065 => "你已被房间管理员禁言".into(),
        10066 => "你已被系统管理员禁言".into(),
        _ => match message.map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => format!("发送失败 (code {code})"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_and_collapses_newlines() {
        assert_eq!(normalize_text("  hello  "), "hello");
        assert_eq!(normalize_text("a\r\n\r\nb"), "a b");
        assert_eq!(normalize_text("a\n\tb"), "a b");
        assert_eq!(normalize_text("\r\n"), "");
        assert_eq!(normalize_text("   "), "");
        assert_eq!(normalize_text(""), "");
    }

    #[test]
    fn normalize_truncates_to_20_chars() {
        let s = "一二三四五六七八九十".repeat(3);
        let out = normalize_text(&s);
        assert_eq!(out.chars().count(), 20);
        let s = "a".repeat(19) + "😀";
        let out = normalize_text(&s);
        assert_eq!(out.chars().count(), 20);
        assert!(out.ends_with('😀'));
    }

    #[test]
    fn describe_error_known_codes() {
        assert_eq!(describe_error(-101, None), "请先登录后再发送弹幕");
        assert_eq!(describe_error(-111, None), "登录状态已失效, 请重新登录");
        assert_eq!(describe_error(10031, None), "发送频率过快, 请稍后再试");
        assert_eq!(describe_error(10032, None), "弹幕功能已被冻结");
        assert_eq!(describe_error(1003212, None), "弹幕内容超出长度限制");
        assert_eq!(describe_error(10065, None), "你已被房间管理员禁言");
    }

    #[test]
    fn describe_error_falls_back_to_message_then_code() {
        assert_eq!(describe_error(9999, Some("服务端原话")), "服务端原话");
        assert_eq!(describe_error(9999, Some("   ")), "发送失败 (code 9999)");
        assert_eq!(describe_error(9999, None), "发送失败 (code 9999)");
    }
}
