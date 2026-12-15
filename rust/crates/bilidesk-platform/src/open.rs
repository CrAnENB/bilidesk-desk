//! Open a URL in the OS default browser.

use crate::Platform;
use std::process::Command;

/// Build the platform-specific launcher command (program, args).
pub fn open_command(platform: Platform, url: &str) -> (String, Vec<String>) {
    match platform {
        Platform::Windows => (
            "cmd".to_string(),
            vec!["/C".into(), "start".into(), "".into(), url.to_string()],
        ),
        Platform::MacOs => ("open".to_string(), vec![url.to_string()]),
        Platform::Linux => ("xdg-open".to_string(), vec![url.to_string()]),
        Platform::Other => ("xdg-open".to_string(), vec![url.to_string()]),
    }
}

/// Launch the default browser for `url` (spawns and returns immediately).
pub fn open_url(url: &str) -> std::io::Result<()> {
    let (program, args) = open_command(Platform::current(), url);
    Command::new(program).args(args).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_command_per_platform() {
        assert_eq!(open_command(Platform::Windows, "https://a"), ("cmd".into(), vec!["/C", "start", "", "https://a"].into_iter().map(String::from).collect()));
        assert_eq!(open_command(Platform::MacOs, "https://a"), ("open".into(), vec!["https://a".into()]));
        assert_eq!(open_command(Platform::Linux, "https://a"), ("xdg-open".into(), vec!["https://a".into()]));
        assert_eq!(open_command(Platform::Other, "https://a"), ("xdg-open".into(), vec!["https://a".into()]));
    }
}
