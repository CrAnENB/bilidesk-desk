//! Live danmaku reconnect budget and live stream URL rotation, ported from
//! `Helpers/LiveDanmakuReconnectPolicy.cs` and `Helpers/LiveUrlRotation.cs`.

pub const MAX_RECONNECT: i32 = 3;
pub const BACKOFF_MS: [u64; 3] = [2_000, 5_000, 10_000];
pub const STABLE_RESET_MS: u64 = 60_000;

/// Whether the reconnect budget for the current window is exhausted.
pub fn should_give_up(attempt: i32) -> bool {
    attempt >= MAX_RECONNECT
}

/// A connection that stayed alive this long refills the reconnect budget.
pub fn should_reset_budget(connected_ms: u64) -> bool {
    connected_ms >= STABLE_RESET_MS
}

/// Backoff before reconnect attempt `attempt` (0-based; out-of-range clamps to last).
pub fn backoff_for(attempt: i32) -> u64 {
    if attempt <= 0 {
        BACKOFF_MS[0]
    } else {
        let idx = (attempt as usize).min(BACKOFF_MS.len() - 1);
        BACKOFF_MS[idx]
    }
}

/// Host part of a URL, or empty when absent / unparsable.
pub fn host_of(url: &str) -> String {
    if !url.to_ascii_lowercase().starts_with("http") {
        return String::new();
    }
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

/// Whether two URLs share a host; unknown hosts are treated as different.
pub fn same_host(a: &str, b: &str) -> bool {
    let (ha, hb) = (host_of(a), host_of(b));
    if ha.is_empty() || hb.is_empty() {
        return false;
    }
    ha.eq_ignore_ascii_case(&hb)
}

/// Next index in a rotating candidate list.
pub fn next_index(current: i32, count: i32) -> i32 {
    if count <= 0 {
        return 0;
    }
    let next = (current + 1).rem_euclid(count);
    next
}

/// Find the first candidate (starting at `start_index`, wrapping) whose host differs
/// from `current_url`. Returns `None` when all candidates share the same host.
pub fn find_alternate_index(candidates: &[String], current_url: &str, start_index: i32) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }
    let count = candidates.len() as i32;
    for i in 0..count {
        let idx = ((start_index + i).rem_euclid(count)) as usize;
        if !same_host(&candidates[idx], current_url) {
            return Some(idx);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_budget() {
        assert!(!should_give_up(0));
        assert!(!should_give_up(2));
        assert!(should_give_up(3));
        assert!(should_give_up(4));
        assert!(!should_reset_budget(59_999));
        assert!(should_reset_budget(60_000));
        assert_eq!(backoff_for(-1), 2_000);
        assert_eq!(backoff_for(0), 2_000);
        assert_eq!(backoff_for(1), 5_000);
        assert_eq!(backoff_for(2), 10_000);
        assert_eq!(backoff_for(99), 10_000);
    }

    #[test]
    fn host_and_rotation() {
        assert_eq!(host_of("https://a.example/x"), "a.example");
        assert_eq!(host_of(""), "");
        assert_eq!(host_of("C:\\file.mp4"), "");
        assert!(same_host("https://A.example/x", "http://a.example/y"));
        assert!(!same_host("https://a.example/x", "https://b.example/x"));
        assert!(!same_host("", ""));
        assert_eq!(next_index(0, 3), 1);
        assert_eq!(next_index(2, 3), 0);
        assert_eq!(next_index(0, 0), 0);

        let c = vec![
            "https://a.example/1".to_string(),
            "https://b.example/1".to_string(),
            "https://a.example/2".to_string(),
        ];
        assert_eq!(find_alternate_index(&c, "https://a.example/0", 0), Some(1));
        assert_eq!(find_alternate_index(&c, "https://b.example/0", 0), Some(0));
        assert_eq!(find_alternate_index(&c, "https://b.example/0", 1), Some(2));
        assert_eq!(find_alternate_index(&c, "https://a.example/0", 1), Some(1));
        assert_eq!(find_alternate_index(&c[..1], "https://a.example/0", 0), None);
        assert_eq!(find_alternate_index(&[], "https://a.example/0", 0), None);
    }
}
