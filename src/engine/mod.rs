pub mod controller;
pub mod hotkey;
pub mod player;
pub mod recorder;

use crate::config::LoopMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Idle,
    CountdownRecord { remaining_secs: u64 },
    CountdownPlay { remaining_secs: u64 },
    Recording,
    Playing,
    Paused,
}

impl AppMode {
    pub fn is_active(self) -> bool {
        !matches!(self, Self::Idle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackOptions {
    pub speed: f64,
    pub loop_mode: LoopMode,
    pub loop_delay_ms: u64,
}

impl Default for PlaybackOptions {
    fn default() -> Self {
        Self {
            speed: 1.0,
            loop_mode: LoopMode::Count(1),
            loop_delay_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackProgress {
    pub current_loop: u32,
    pub total_loops: Option<u32>,
    pub current_event_index: Option<usize>,
    pub total_events: usize,
}

impl PlaybackProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_events == 0 {
            return 0.0;
        }
        let idx = self.current_event_index.unwrap_or(0) + 1;
        (idx as f32 / self.total_events as f32).clamp(0.0, 1.0)
    }
}
