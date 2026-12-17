pub mod keycode;

use chrono::{DateTime, Utc};
use keycode::KeyCode;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid macro JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unsupported macro file version {0} (max supported: {CURRENT_SCHEMA_VERSION})")]
    UnsupportedVersion(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl fmt::Display for MouseButton {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Left => write!(f, "Left"),
            Self::Right => write!(f, "Right"),
            Self::Middle => write!(f, "Middle"),
            Self::Back => write!(f, "Back"),
            Self::Forward => write!(f, "Forward"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Default for ScreenBounds {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroMetadata {
    pub created_at: DateTime<Utc>,
    pub source_os: String,
    pub screen_bounds: ScreenBounds,
}

impl Default for MacroMetadata {
    fn default() -> Self {
        Self {
            created_at: Utc::now(),
            source_os: std::env::consts::OS.to_string(),
            screen_bounds: ScreenBounds::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EventKind {
    MouseMoveAbs { x: f64, y: f64 },
    MouseMoveRel { dx: i32, dy: i32 },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    MouseScroll { dx: i32, dy: i32 },
    KeyDown { key: KeyCode },
    KeyUp { key: KeyCode },
}

impl EventKind {
    pub fn category(&self) -> &'static str {
        match self {
            Self::MouseMoveAbs { .. } | Self::MouseMoveRel { .. } => "Move",
            Self::MouseDown { .. } | Self::MouseUp { .. } => "Click",
            Self::MouseScroll { .. } => "Scroll",
            Self::KeyDown { .. } | Self::KeyUp { .. } => "Key",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::MouseMoveAbs { x, y } => format!("Move to ({x:.0}, {y:.0})"),
            Self::MouseMoveRel { dx, dy } => format!("Move rel ({dx:+}, {dy:+})"),
            Self::MouseDown { button } => format!("Mouse Down: {button}"),
            Self::MouseUp { button } => format!("Mouse Up: {button}"),
            Self::MouseScroll { dx, dy } => format!("Scroll (dx={dx}, dy={dy})"),
            Self::KeyDown { key } => format!("Key Down: {key}"),
            Self::KeyUp { key } => format!("Key Up: {key}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroEvent {
    /// Delay in milliseconds BEFORE executing this event.
    pub dt_ms: u64,
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroFile {
    pub version: u32,
    pub metadata: MacroMetadata,
    pub events: Vec<MacroEvent>,
}

impl Default for MacroFile {
    fn default() -> Self {
        Self {
            version: CURRENT_SCHEMA_VERSION,
            metadata: MacroMetadata::default(),
            events: Vec::new(),
        }
    }
}

impl MacroFile {
    pub fn new(screen_bounds: ScreenBounds, events: Vec<MacroEvent>) -> Self {
        Self {
            version: CURRENT_SCHEMA_VERSION,
            metadata: MacroMetadata {
                created_at: Utc::now(),
                source_os: std::env::consts::OS.to_string(),
                screen_bounds,
            },
            events,
        }
    }

    pub fn total_duration_ms(&self) -> u64 {
        self.events.iter().map(|e| e.dt_ms).sum()
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ModelError> {
        let raw = fs::read_to_string(path)?;
        let parsed: Self = serde_json::from_str(&raw)?;
        if parsed.version == 0 || parsed.version > CURRENT_SCHEMA_VERSION {
            return Err(ModelError::UnsupportedVersion(parsed.version));
        }
        Ok(parsed)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ModelError> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Zero out the delay on the first event so playback starts immediately.
    pub fn trim_leading_delay(&mut self) {
        if let Some(first) = self.events.first_mut() {
            first.dt_ms = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip_preserves_all_event_variants() {
        let macro_file = MacroFile::new(
            ScreenBounds {
                x: -1920,
                y: 0,
                width: 3840,
                height: 1080,
            },
            vec![
                MacroEvent {
                    dt_ms: 0,
                    kind: EventKind::MouseMoveAbs { x: 420.5, y: 310.0 },
                },
                MacroEvent {
                    dt_ms: 16,
                    kind: EventKind::MouseMoveRel { dx: -5, dy: 12 },
                },
                MacroEvent {
                    dt_ms: 20,
                    kind: EventKind::MouseDown {
                        button: MouseButton::Left,
                    },
                },
                MacroEvent {
                    dt_ms: 45,
                    kind: EventKind::MouseUp {
                        button: MouseButton::Left,
                    },
                },
                MacroEvent {
                    dt_ms: 30,
                    kind: EventKind::MouseScroll { dx: 0, dy: -3 },
                },
                MacroEvent {
                    dt_ms: 50,
                    kind: EventKind::KeyDown { key: KeyCode::KeyA },
                },
                MacroEvent {
                    dt_ms: 40,
                    kind: EventKind::KeyUp { key: KeyCode::KeyA },
                },
            ],
        );

        let json = serde_json::to_string_pretty(&macro_file).unwrap();
        let decoded: MacroFile = serde_json::from_str(&json).unwrap();
        assert_eq!(macro_file, decoded);
        assert_eq!(decoded.total_duration_ms(), 201);
    }

    #[test]
    fn rejects_unsupported_future_version() {
        let dir = std::env::temp_dir();
        let path = dir.join("macro_recorder_test_future_ver.json");
        let payload = r#"{
            "version": 99,
            "metadata": {
                "created_at": "2026-12-17T00:00:00Z",
                "source_os": "macos",
                "screen_bounds": {"x":0,"y":0,"width":1920,"height":1080}
            },
            "events": []
        }"#;
        fs::write(&path, payload).unwrap();
        let err = MacroFile::load_from_path(&path).unwrap_err();
        let _ = fs::remove_file(&path);
        assert!(matches!(err, ModelError::UnsupportedVersion(99)));
    }
}
