//! `%APPDATA%\GolfDisk\settings.toml` read/write. A broken file never fails: defaults are used.

use crate::i18n::Lang;
use crate::units::UnitMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 800.0,
            x: None,
            y: None,
            maximized: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    pub follow_junctions: bool,
    pub skip_system_dirs: bool,
    pub include_hidden: bool,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            follow_junctions: false,
            skip_system_dirs: false,
            include_hidden: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeleteSettings {
    /// Ask for confirmation before any delete/move (recommended; kept true by default).
    pub confirm: bool,
}

impl Default for DeleteSettings {
    fn default() -> Self {
        Self { confirm: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub theme: Theme,
    pub unit: UnitMode,
    pub window: WindowState,
    pub scan: ScanSettings,
    pub delete: DeleteSettings,
    pub last_path: String,
}

/// `%APPDATA%\GolfDisk` (falls back to `.\GolfDisk` when APPDATA is unset).
pub fn app_data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("GolfDisk")
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.toml")
}

/// `%APPDATA%\GolfDisk\logs`
pub fn logs_dir() -> PathBuf {
    app_data_dir().join("logs")
}

impl Settings {
    /// Load from the default location; missing/broken file gives defaults.
    pub fn load() -> Settings {
        Self::load_from(&settings_path())
    }

    pub fn load_from(path: &Path) -> Settings {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&settings_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        // Write to a temp file then rename so a crash never leaves a half file.
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("settings.toml");
        let s = Settings {
            lang: Lang::En,
            theme: Theme::Dark,
            unit: UnitMode::Gb,
            window: WindowState {
                width: 1500.0,
                x: Some(10.0),
                ..Default::default()
            },
            scan: ScanSettings {
                follow_junctions: true,
                ..Default::default()
            },
            last_path: r"D:\Photo-IT".into(),
            ..Default::default()
        };
        s.save_to(&p).unwrap();
        assert_eq!(Settings::load_from(&p), s);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load_from(&dir.path().join("none.toml")),
            Settings::default()
        );
    }

    #[test]
    fn broken_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.toml");
        std::fs::write(&p, "lang = [[[ not toml").unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
        std::fs::write(&p, "lang = \"klingon\"\n").unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
        std::fs::write(&p, [0xff, 0xfe, 0x00, 0x81]).unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.toml");
        std::fs::write(&p, "theme = \"dark\"\n[window]\nwidth = 900.0\n").unwrap();
        let s = Settings::load_from(&p);
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.window.width, 900.0);
        assert_eq!(s.window.height, WindowState::default().height);
        assert_eq!(s.lang, Lang::Th);
    }
}
