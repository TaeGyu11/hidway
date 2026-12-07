//! User settings, stored as JSON in the per-user config folder
//! (`%APPDATA%\HIDway\settings.json` on Windows, `~/.config/hidway/settings.json` elsewhere).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Tablet address: a Tailscale IP or a LAN IP.
    pub host: String,
    pub port: u16,
    pub minimize_to_tray: bool,
    pub auto_reconnect: bool,
    pub theme: Theme,
    /// Full path to `usbip.exe` when it is not in the default location or PATH.
    pub usbip_path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 3240,
            minimize_to_tray: true,
            auto_reconnect: true,
            theme: Theme::System,
            usbip_path: String::new(),
        }
    }
}

impl Settings {
    /// Checks user input before it is saved or used.
    pub fn validate(&self) -> Result<(), String> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err("태블릿 IP를 입력하세요".into());
        }
        if host.contains(char::is_whitespace) || host.contains('/') {
            return Err(format!("IP 형식이 올바르지 않습니다: {host}"));
        }
        if self.port == 0 {
            return Err("포트는 1~65535 사이여야 합니다".into());
        }
        Ok(())
    }
}

pub fn config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("HIDway");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("hidway");
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    PathBuf::from(home).join(".config").join("hidway")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

/// Loads settings; a missing or broken file gives the defaults.
pub fn load() -> Settings {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("설정 폴더를 만들 수 없습니다: {e}"))?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(settings_path(), json).map_err(|e| format!("설정을 저장할 수 없습니다: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        let mut s = Settings::default();
        assert!(s.validate().is_err());
        s.host = "100.101.24.7".into();
        assert!(s.validate().is_ok());
        s.host = "100.101 .24.7".into();
        assert!(s.validate().is_err());
        s.host = "tablet".into();
        s.port = 0;
        assert!(s.validate().is_err());
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{"host":"1.2.3.4","theme":"dark"}"#).unwrap();
        assert_eq!(s.port, 3240);
        assert_eq!(s.theme, Theme::Dark);
        assert!(s.minimize_to_tray);
    }
}
