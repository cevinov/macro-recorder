use crate::model::keycode::{HotkeyBinding, KeyCode};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopMode {
    Count(u32),
    Infinite,
}

impl Default for LoopMode {
    fn default() -> Self {
        Self::Count(1)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey_record: HotkeyBinding,
    pub hotkey_play_pause: HotkeyBinding,
    pub hotkey_stop: HotkeyBinding,

    pub record_mouse_moves: bool,
    pub move_throttle_ms: u64,
    pub move_min_delta_px: f64,

    pub speed: f64,
    pub loop_mode: LoopMode,
    pub loop_count_value: u32,
    pub loop_delay_ms: u64,
    pub countdown_secs: u64,

    pub always_on_top: bool,
    pub auto_minimize: bool,
    pub show_event_list: bool,

    pub recent_files: Vec<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey_record: HotkeyBinding::simple(KeyCode::F9),
            hotkey_play_pause: HotkeyBinding::simple(KeyCode::F10),
            hotkey_stop: HotkeyBinding::simple(KeyCode::F11),

            record_mouse_moves: true,
            move_throttle_ms: 16,
            move_min_delta_px: 2.0,

            speed: 1.0,
            loop_mode: LoopMode::Count(1),
            loop_count_value: 1,
            loop_delay_ms: 0,
            countdown_secs: 0,

            always_on_top: false,
            auto_minimize: false,
            show_event_list: false,

            recent_files: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "macro-recorder", "macro-recorder")
            .map(|dirs| dirs.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), std::io::Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }

    pub fn add_recent_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_and_corrupt_fallback() {
        let path = std::env::temp_dir().join("macro_recorder_test_config.json");
        let mut cfg = AppConfig {
            speed: 2.5,
            always_on_top: true,
            ..Default::default()
        };
        cfg.add_recent_file(PathBuf::from("/tmp/a.json"));
        cfg.save_to_path(&path).unwrap();

        let loaded = AppConfig::load_from_path(&path);
        assert_eq!(cfg, loaded);

        // Corrupt file gracefully falls back to default
        fs::write(&path, "{not valid json").unwrap();
        let fallback = AppConfig::load_from_path(&path);
        assert_eq!(fallback, AppConfig::default());

        let _ = fs::remove_file(&path);
    }
}
