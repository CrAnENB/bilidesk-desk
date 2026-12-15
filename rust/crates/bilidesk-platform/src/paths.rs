//! Application data / cache / download directories for every OS.
//!
//! Windows keeps the upstream layout exactly (`%LOCALAPPDATA%\BiliDesk`, with
//! `imgcache`, `vcache`, `pcache`, `fonts`, `accounts`, `session.json`, `errors.txt`
//! directly under it). macOS and Linux follow their platform conventions while
//! keeping the same subdirectory names.

use crate::{home_dir, Platform};
use std::path::{Path, PathBuf};

/// Application directory name used on every platform.
pub const APP_NAME: &str = "BiliDesk";

/// Resolved directories for one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub platform: Platform,
    /// Primary data directory (session, settings, caches, logs).
    pub data_dir: PathBuf,
    /// Root of regenerateable caches. Upstream keeps it equal to `data_dir`.
    pub cache_root: PathBuf,
    /// User-visible download directory.
    pub download_dir: PathBuf,
    /// Config directory (roaming on Windows, Preferences on macOS, XDG on Linux).
    pub config_dir: PathBuf,
}

impl AppPaths {
    /// Resolve paths for the current process environment.
    pub fn for_current() -> Self {
        Self::resolve(Platform::current(), |k| std::env::var(k).ok(), home_dir())
    }

    /// Pure resolver: injectable platform, env lookup and home directory for tests.
    pub fn resolve(
        platform: Platform,
        env: impl Fn(&str) -> Option<String>,
        home: Option<PathBuf>,
    ) -> Self {
        let home = home.unwrap_or_default();
        let non_empty = |k: &str| env(k).filter(|v| !v.trim().is_empty());

        let (data_dir, config_dir) = match platform {
            Platform::Windows => {
                let local = non_empty("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join("AppData").join("Local"));
                let roaming = non_empty("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join("AppData").join("Roaming"));
                (local.join(APP_NAME), roaming.join(APP_NAME))
            }
            Platform::MacOs => (
                home.join("Library").join("Application Support").join(APP_NAME),
                home.join("Library").join("Preferences").join(APP_NAME),
            ),
            Platform::Linux | Platform::Other => {
                let data_root = non_empty("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".local").join("share"));
                let config_root = non_empty("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".config"));
                (data_root.join(APP_NAME), config_root.join(APP_NAME))
            }
        };

        let downloads = home.join("Downloads");
        let download_dir = if downloads.is_dir() {
            downloads
        } else {
            data_dir.join("downloads")
        };

        Self {
            platform,
            cache_root: data_dir.clone(),
            data_dir,
            download_dir,
            config_dir,
        }
    }

    pub fn img_cache_dir(&self) -> PathBuf {
        self.cache_root.join("imgcache")
    }

    pub fn video_cache_dir(&self) -> PathBuf {
        self.cache_root.join("vcache")
    }

    /// Session-scoped playback cache (`pcache`), pruned on startup.
    pub fn play_cache_dir(&self) -> PathBuf {
        self.cache_root.join("pcache")
    }

    pub fn font_dir(&self) -> PathBuf {
        self.data_dir.join("fonts")
    }

    pub fn accounts_dir(&self) -> PathBuf {
        self.data_dir.join("accounts")
    }

    pub fn session_file(&self) -> PathBuf {
        self.data_dir.join("session.json")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join("errors.txt")
    }

    /// Rotated previous log (`errors.txt.old`), kept in one place so exporters agree.
    pub fn rotated_log_file(&self) -> PathBuf {
        self.data_dir.join("errors.txt.old")
    }

    pub fn single_instance_lock(&self) -> PathBuf {
        self.data_dir.join("bilidesk.lock")
    }

    /// Create the data/cache/download directories that must exist before writing.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for dir in [
            &self.data_dir,
            &self.cache_root,
            &self.download_dir,
            &self.font_dir(),
            &self.accounts_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

/// Ensure a directory exists (helper used by stores and the CLI).
pub fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn resolve(platform: Platform, env: &[(&str, &str)], home: Option<PathBuf>) -> AppPaths {
        let map: HashMap<String, String> = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        AppPaths::resolve(platform, |k| map.get(k).cloned(), home)
    }

    #[test]
    fn windows_matches_upstream_layout() {
        let home = tempfile::tempdir().unwrap();
        let base = home.path().to_path_buf();
        let p = resolve(
            Platform::Windows,
            &[("LOCALAPPDATA", "C:/Users/u/AppData/Local"), ("APPDATA", "C:/Users/u/AppData/Roaming")],
            Some(base.clone()),
        );
        assert_eq!(p.data_dir, PathBuf::from("C:/Users/u/AppData/Local/BiliDesk"));
        assert_eq!(p.cache_root, p.data_dir);
        assert_eq!(p.config_dir, PathBuf::from("C:/Users/u/AppData/Roaming/BiliDesk"));
        assert_eq!(p.img_cache_dir(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/imgcache"));
        assert_eq!(p.video_cache_dir(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/vcache"));
        assert_eq!(p.play_cache_dir(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/pcache"));
        assert_eq!(p.font_dir(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/fonts"));
        assert_eq!(p.accounts_dir(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/accounts"));
        assert_eq!(p.session_file(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/session.json"));
        assert_eq!(p.log_file(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/errors.txt"));
        assert_eq!(p.rotated_log_file(), PathBuf::from("C:/Users/u/AppData/Local/BiliDesk/errors.txt.old"));
        // No Downloads dir in the temp home → falls back under data_dir.
        assert_eq!(p.download_dir, p.data_dir.join("downloads"));
    }

    #[test]
    fn windows_falls_back_to_home_when_env_missing() {
        let p = resolve(Platform::Windows, &[], Some(PathBuf::from("C:/Users/u")));
        assert_eq!(p.data_dir, PathBuf::from("C:/Users/u/AppData/Local/BiliDesk"));
        assert_eq!(p.config_dir, PathBuf::from("C:/Users/u/AppData/Roaming/BiliDesk"));
    }

    #[test]
    fn macos_uses_application_support_and_preferences() {
        let home = tempfile::tempdir().unwrap();
        let downloads = home.path().join("Downloads");
        std::fs::create_dir(&downloads).unwrap();
        let p = resolve(Platform::MacOs, &[("HOME", "/should/not/be/used")], Some(home.path().to_path_buf()));
        assert_eq!(p.data_dir, home.path().join("Library/Application Support/BiliDesk"));
        assert_eq!(p.config_dir, home.path().join("Library/Preferences/BiliDesk"));
        assert_eq!(p.download_dir, downloads);
    }

    #[test]
    fn linux_respects_xdg_and_downloads_fallback() {
        let home = tempfile::tempdir().unwrap();
        let p = resolve(
            Platform::Linux,
            &[("XDG_DATA_HOME", "/xdg/data"), ("XDG_CONFIG_HOME", "/xdg/config")],
            Some(home.path().to_path_buf()),
        );
        assert_eq!(p.data_dir, PathBuf::from("/xdg/data/BiliDesk"));
        assert_eq!(p.config_dir, PathBuf::from("/xdg/config/BiliDesk"));
        assert_eq!(p.download_dir, p.data_dir.join("downloads"));

        let p = resolve(Platform::Linux, &[], Some(PathBuf::from("/home/u")));
        assert_eq!(p.data_dir, PathBuf::from("/home/u/.local/share/BiliDesk"));
        assert_eq!(p.config_dir, PathBuf::from("/home/u/.config/BiliDesk"));
    }

    #[test]
    fn ensure_dirs_creates_expected_tree() {
        let home = tempfile::tempdir().unwrap();
        let p = resolve(Platform::Linux, &[], Some(home.path().to_path_buf()));
        p.ensure_dirs().unwrap();
        assert!(p.data_dir.is_dir());
        assert!(p.font_dir().is_dir());
        assert!(p.accounts_dir().is_dir());
        assert!(p.download_dir.is_dir());
    }
}
