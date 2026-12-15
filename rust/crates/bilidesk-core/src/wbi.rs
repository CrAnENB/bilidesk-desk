//! WBI signing, ported 1:1 from `BiliDesk/Helpers/Wbi.cs` and
//! `ApiClient.Core.cs` (`SignParams` / `Enc`).
//!
//! The mixin key must be truncated to 32 chars — that truncation is part of the
//! official algorithm and is strictly validated by live-danmaku endpoints (-352).

use md5::{Digest, Md5};

/// Official `mixinKeyEncTab` from the Bilibili web front-end.
const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

/// Derive the 32-char mixin key from the `img` / `sub` file names returned by `nav`.
///
/// Missing input returns an empty string (caller treats signing as failed).
/// Short names are padded with `'0'` instead of panicking, matching the C# helper.
pub fn mixin_key(img: &str, sub: &str) -> String {
    if img.is_empty() || sub.is_empty() {
        return String::new();
    }
    let raw: Vec<char> = img.chars().chain(sub.chars()).collect();
    let mut permuted = String::with_capacity(64);
    for &index in MIXIN_KEY_ENC_TAB.iter() {
        permuted.push(raw.get(index).copied().unwrap_or('0'));
    }
    permuted.chars().take(32).collect()
}

/// Extract the WBI key name (file stem) from `img_url` / `sub_url`.
pub fn name_only(url: &str) -> String {
    let file = url.rsplit('/').next().unwrap_or(url);
    match file.rfind('.') {
        Some(dot) if dot > 0 => file[..dot].to_string(),
        _ => file.to_string(),
    }
}

/// `Enc` from `ApiClient.Core.cs`: percent-encode everything except RFC 3986
/// unreserved characters, then drop `! ' ( ) *` (which the server strips from
/// signatures). Keeping this byte-exact matters for `w_rid`.
pub fn encode_param(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len() * 2);
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if matches!(b, b'!' | b'\'' | b'(' | b')' | b'*') {
            // Dropped by the C# implementation after unescaping.
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// MD5 lowercase hex.
pub fn md5_hex(input: &str) -> String {
    let digest = Md5::digest(input.as_bytes());
    let mut s = String::with_capacity(32);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Insert `wts` and `w_rid` into `params`, matching `SignParams`.
///
/// The query for `w_rid` is built from `params` sorted ordinally by key, using
/// [`encode_param`]; `w_rid = md5(query + mixin)`.
pub fn sign_params(params: &mut std::collections::BTreeMap<String, String>, mixin: &str, wts: i64) {
    params.insert("wts".into(), wts.to_string());
    let query = params
        .iter()
        .map(|(k, v)| format!("{k}={}", encode_param(v)))
        .collect::<Vec<_>>()
        .join("&");
    params.insert("w_rid".into(), md5_hex(&(query + mixin)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const IMG: &str = "7cd084941338484aae1ad9425b84077c";
    const SUB: &str = "4932caff0ff746eab6f01bf08b70ac45";

    #[test]
    fn mixin_key_official_vector_is_32_chars() {
        let actual = mixin_key(IMG, SUB);
        assert_eq!(actual, "ea1db124af3c7062474693fa704f4ff8");
        assert_eq!(actual.len(), 32);
    }

    #[test]
    fn mixin_key_missing_input_returns_empty() {
        assert_eq!(mixin_key("", SUB), "");
        assert_eq!(mixin_key(IMG, ""), "");
        assert_eq!(mixin_key("", ""), "");
    }

    #[test]
    fn mixin_key_short_names_do_not_panic() {
        assert_eq!(mixin_key("abc", "def").len(), 32);
    }

    #[test]
    fn name_only_strips_directory_and_extension() {
        assert_eq!(name_only("https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png"), "7cd084941338484aae1ad9425b84077c");
        assert_eq!(name_only("4932caff0ff746eab6f01bf08b70ac45"), "4932caff0ff746eab6f01bf08b70ac45");
    }

    #[test]
    fn encode_param_matches_csharp_escaping() {
        assert_eq!(encode_param("hello world"), "hello%20world");
        assert_eq!(encode_param("a/b?c=1&d=2"), "a%2Fb%3Fc%3D1%26d%3D2");
        // !'()* are dropped entirely.
        assert_eq!(encode_param("x!y'z(1)*"), "xyz1");
        assert_eq!(encode_param("中文"), "%E4%B8%AD%E6%96%87");
        assert_eq!(encode_param("a~-_.b"), "a~-_.b");
    }

    #[test]
    fn sign_params_produces_sorted_query_signature() {
        let mut p = BTreeMap::new();
        p.insert("foo".to_string(), "114".to_string());
        p.insert("bar".to_string(), "514".to_string());
        p.insert("zab".to_string(), "1919810".to_string());
        let mixin = mixin_key(IMG, SUB);
        sign_params(&mut p, &mixin, 1702204169);
        assert_eq!(p.get("wts").map(String::as_str), Some("1702204169"));
        let expected_query = format!(
            "bar=514&foo=114&wts=1702204169&zab=1919810{}",
            mixin
        );
        assert_eq!(p.get("w_rid").map(String::as_str), Some(md5_hex(&expected_query).as_str()));
        assert_eq!(p["w_rid"].len(), 32);
    }
}
