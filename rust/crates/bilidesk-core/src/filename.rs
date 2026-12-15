//! User-facing download file naming, ported from `Helpers/FileNameUtil.cs`.
//! The invalid-character table is the Windows one, which is also enforced on every
//! other OS so names stay portable across the Desk shells.

use std::path::{Path, PathBuf};

const MAX_BASE_NAME_LEN: usize = 80;
const UNIQUE_SUFFIX_LIMIT: usize = 999;

fn is_invalid_file_char(c: char) -> bool {
    (c as u32) < 0x20 || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

/// Replace illegal characters with `_`, trim, truncate to 80 chars, and fall back to
/// `fallback` when nothing is left.
pub fn sanitize(name: &str, fallback: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| if is_invalid_file_char(c) { '_' } else { c })
        .collect();
    let trimmed = replaced.trim();
    let truncated: String = trimmed.chars().take(MAX_BASE_NAME_LEN).collect();
    if truncated.is_empty() {
        fallback.to_string()
    } else {
        truncated
    }
}

/// Generate a non-colliding path in `dir`: existing files get ` (1)`, ` (2)`, ...
/// The caller is responsible for ensuring `dir` exists.
pub fn unique_path(dir: &Path, base_name: &str, extension: &str, fallback: &str) -> PathBuf {
    let safe = sanitize(base_name, fallback);
    let mut candidate = dir.join(format!("{safe}{extension}"));
    let mut i = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{safe} ({i}){extension}"));
        i += 1;
        if i > UNIQUE_SUFFIX_LIMIT {
            break;
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_replaces_invalid_chars() {
        assert_eq!(sanitize("a/b\\c", "fb"), "a_b_c");
        assert_eq!(sanitize("test:*?1", "fb"), "test___1");
        assert_eq!(sanitize("a<b>c|d\"e", "fb"), "a_b_c_d_e");
        assert_eq!(sanitize("a\tb\nc", "fb"), "a_b_c");
    }

    #[test]
    fn sanitize_trims_and_truncates() {
        assert_eq!(sanitize("  标题  ", "fb"), "标题");
        let long = "x".repeat(200);
        assert_eq!(sanitize(&long, "fb").chars().count(), 80);
    }

    #[test]
    fn sanitize_all_invalid_replaced_not_deleted() {
        assert_eq!(sanitize("???", "兜底"), "___");
        assert_eq!(sanitize("|/\\", "兜底"), "___");
        assert_eq!(sanitize("   ", "兜底"), "兜底");
        assert_eq!(sanitize("", "兜底"), "兜底");
    }

    #[test]
    fn sanitize_keeps_cjk_and_emoji() {
        assert_eq!(sanitize("【4K】混剪🎉", "fb"), "【4K】混剪🎉");
    }

    #[test]
    fn unique_path_adds_suffix_on_collision() {
        let dir = tempfile::tempdir().unwrap();
        let first = unique_path(dir.path(), "视频", ".mp4", "fb");
        assert_eq!(first.file_name().unwrap(), "视频.mp4");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_path(dir.path(), "视频", ".mp4", "fb");
        assert_eq!(second.file_name().unwrap(), "视频 (1).mp4");
        std::fs::write(&second, b"x").unwrap();
        let third = unique_path(dir.path(), "视频", ".mp4", "fb");
        assert_eq!(third.file_name().unwrap(), "视频 (2).mp4");
    }

    #[test]
    fn unique_path_sanitizes_base_name() {
        let dir = tempfile::tempdir().unwrap();
        let p = unique_path(dir.path(), "a/b:c", ".mp4", "fb");
        assert_eq!(p.file_name().unwrap(), "a_b_c.mp4");
        let p = unique_path(Path::new("Z:/不存在的目录"), "视频", ".mp4", "fb");
        assert!(p.to_string_lossy().ends_with("视频.mp4"));
    }
}
