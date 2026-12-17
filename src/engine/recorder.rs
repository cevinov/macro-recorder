use crate::model::keycode::HotkeyBinding;
use crate::model::{EventKind, MacroEvent, MacroFile, MouseButton, ScreenBounds};
use crate::platform::RawInputEvent;
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecorderOptions {
    pub record_mouse_moves: bool,
    pub move_throttle_ms: u64,
    pub move_min_delta_px: f64,
}

impl Default for RecorderOptions {
    fn default() -> Self {
        Self {
            record_mouse_moves: true,
            move_throttle_ms: 16,
            move_min_delta_px: 2.0,
        }
    }
}

/// Captures raw OS events with smart mouse throttling, drag preservation,
/// and stop-hotkey tail hygiene.
#[derive(Debug)]
pub struct Recorder {
    options: RecorderOptions,
    started_at: Instant,
    last_event_at: Option<Instant>,
    events: Vec<MacroEvent>,

    last_emitted_abs: Option<(Instant, f64, f64)>,
    pending_abs: Option<(Instant, f64, f64)>,

    last_emitted_rel_at: Option<Instant>,
    pending_rel: Option<(Instant, i32, i32)>,

    held_buttons: HashSet<MouseButton>,
}

impl Recorder {
    pub fn new(options: RecorderOptions, started_at: Instant) -> Self {
        Self {
            options,
            started_at,
            last_event_at: None,
            events: Vec::new(),
            last_emitted_abs: None,
            pending_abs: None,
            last_emitted_rel_at: None,
            pending_rel: None,
            held_buttons: HashSet::new(),
        }
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }

    pub fn push(&mut self, raw: RawInputEvent) {
        match raw.kind {
            EventKind::MouseMoveAbs { x, y } => {
                self.pending_abs = Some((raw.timestamp, x, y));

                // Emit intermediate cursor travel when enabled OR while dragging a held mouse button.
                let should_track_path =
                    self.options.record_mouse_moves || !self.held_buttons.is_empty();
                if should_track_path && self.should_emit_abs(raw.timestamp, x, y) {
                    self.emit_event(raw.timestamp, EventKind::MouseMoveAbs { x, y });
                    self.last_emitted_abs = Some((raw.timestamp, x, y));
                    self.pending_abs = None;
                }
            }
            EventKind::MouseMoveRel { dx, dy } => {
                let (acc_dx, acc_dy) = match self.pending_rel {
                    Some((_, px, py)) => (px.saturating_add(dx), py.saturating_add(dy)),
                    None => (dx, dy),
                };
                self.pending_rel = Some((raw.timestamp, acc_dx, acc_dy));

                let should_track_path =
                    self.options.record_mouse_moves || !self.held_buttons.is_empty();
                if should_track_path && self.should_emit_rel(raw.timestamp, acc_dx, acc_dy) {
                    self.flush_pending_rel();
                }
            }
            EventKind::MouseDown { button } => {
                self.flush_pending_abs();
                self.flush_pending_rel();
                self.held_buttons.insert(button);
                self.emit_event(raw.timestamp, EventKind::MouseDown { button });
            }
            EventKind::MouseUp { button } => {
                self.flush_pending_abs();
                self.flush_pending_rel();
                self.held_buttons.remove(&button);
                self.emit_event(raw.timestamp, EventKind::MouseUp { button });
            }
            EventKind::MouseScroll { dx, dy } => {
                self.flush_pending_abs();
                self.flush_pending_rel();
                self.emit_event(raw.timestamp, EventKind::MouseScroll { dx, dy });
            }
            EventKind::KeyDown { key } => {
                self.flush_pending_rel();
                self.emit_event(raw.timestamp, EventKind::KeyDown { key });
            }
            EventKind::KeyUp { key } => {
                self.flush_pending_rel();
                self.emit_event(raw.timestamp, EventKind::KeyUp { key });
            }
        }
    }

    /// Finalize recording, stripping any trailing key events belonging to the stop hotkey.
    pub fn finish(
        mut self,
        screen_bounds: ScreenBounds,
        stop_hotkey: Option<&HotkeyBinding>,
    ) -> MacroFile {
        if let Some(hotkey) = stop_hotkey {
            strip_trailing_hotkey(&mut self.events, hotkey);
        }
        MacroFile::new(screen_bounds, self.events)
    }

    fn should_emit_abs(&self, ts: Instant, x: f64, y: f64) -> bool {
        match self.last_emitted_abs {
            None => true,
            Some((last_ts, lx, ly)) => {
                let dt_ms = ts.saturating_duration_since(last_ts).as_millis() as u64;
                let dist = ((x - lx).powi(2) + (y - ly).powi(2)).sqrt();
                dt_ms >= self.options.move_throttle_ms && dist >= self.options.move_min_delta_px
            }
        }
    }

    fn should_emit_rel(&self, ts: Instant, acc_dx: i32, acc_dy: i32) -> bool {
        if acc_dx == 0 && acc_dy == 0 {
            return false;
        }
        match self.last_emitted_rel_at {
            None => true,
            Some(last_ts) => {
                let dt_ms = ts.saturating_duration_since(last_ts).as_millis() as u64;
                let dist = ((acc_dx as f64).powi(2) + (acc_dy as f64).powi(2)).sqrt();
                dt_ms >= self.options.move_throttle_ms && dist >= self.options.move_min_delta_px
            }
        }
    }

    fn flush_pending_abs(&mut self) {
        if let Some((ts, x, y)) = self.pending_abs.take() {
            let same_as_last = self
                .last_emitted_abs
                .map(|(_, lx, ly)| (x - lx).abs() < 0.5 && (y - ly).abs() < 0.5)
                .unwrap_or(false);
            if !same_as_last {
                self.emit_event(ts, EventKind::MouseMoveAbs { x, y });
                self.last_emitted_abs = Some((ts, x, y));
            }
        }
    }

    fn flush_pending_rel(&mut self) {
        if let Some((ts, dx, dy)) = self.pending_rel.take() {
            if dx != 0 || dy != 0 {
                self.emit_event(ts, EventKind::MouseMoveRel { dx, dy });
                self.last_emitted_rel_at = Some(ts);
            }
        }
    }

    fn emit_event(&mut self, ts: Instant, kind: EventKind) {
        let base = self.last_event_at.unwrap_or(self.started_at);
        let dt_ms = ts.saturating_duration_since(base).as_millis() as u64;
        self.last_event_at = Some(ts);
        self.events.push(MacroEvent { dt_ms, kind });
    }
}

/// Remove trailing `KeyDown`/`KeyUp` events that belong to the stop-recording hotkey
/// within a 500ms lookback window from the tail of the recording.
fn strip_trailing_hotkey(events: &mut Vec<MacroEvent>, hotkey: &HotkeyBinding) {
    const TAIL_WINDOW_MS: u64 = 500;
    let mut accumulated_ms = 0u64;

    while let Some(last) = events.last() {
        let is_hotkey_key = match last.kind {
            EventKind::KeyDown { key } | EventKind::KeyUp { key } => hotkey.involves_key(key),
            _ => false,
        };
        if !is_hotkey_key || accumulated_ms > TAIL_WINDOW_MS {
            break;
        }
        accumulated_ms = accumulated_ms.saturating_add(last.dt_ms);
        events.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::keycode::{KeyCode, Modifiers};

    #[test]
    fn throttles_high_frequency_mouse_moves_and_flushes_before_click() {
        let t0 = Instant::now();
        let mut rec = Recorder::new(
            RecorderOptions {
                record_mouse_moves: true,
                move_throttle_ms: 16,
                move_min_delta_px: 2.0,
            },
            t0,
        );

        // Simulate 100ms of 1000Hz mouse moves (100 events)
        for i in 0..100u64 {
            rec.push(RawInputEvent {
                timestamp: t0 + Duration::from_millis(i),
                kind: EventKind::MouseMoveAbs {
                    x: i as f64 * 2.0,
                    y: 50.0,
                },
            });
        }
        // Final click at (199, 50) 1ms after last move
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(100),
            kind: EventKind::MouseDown {
                button: MouseButton::Left,
            },
        });

        let macro_file = rec.finish(ScreenBounds::default(), None);
        // Should be dramatically fewer than 101 events (~7 moves + final flush + click)
        assert!(
            macro_file.events.len() <= 12,
            "got {} events",
            macro_file.events.len()
        );
        // Last two events must be the exact click endpoint move followed by MouseDown
        let len = macro_file.events.len();
        assert_eq!(
            macro_file.events[len - 2].kind,
            EventKind::MouseMoveAbs { x: 198.0, y: 50.0 }
        );
        assert_eq!(
            macro_file.events[len - 1].kind,
            EventKind::MouseDown {
                button: MouseButton::Left
            }
        );
    }

    #[test]
    fn clicks_only_mode_skips_free_moves_but_preserves_drags() {
        let t0 = Instant::now();
        let mut rec = Recorder::new(
            RecorderOptions {
                record_mouse_moves: false,
                move_throttle_ms: 16,
                move_min_delta_px: 2.0,
            },
            t0,
        );

        // Free hover movement — should collapse to just the click point
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(10),
            kind: EventKind::MouseMoveAbs { x: 10.0, y: 10.0 },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(40),
            kind: EventKind::MouseMoveAbs { x: 100.0, y: 100.0 },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(50),
            kind: EventKind::MouseDown {
                button: MouseButton::Left,
            },
        });
        // Drag while button held — should be recorded!
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(80),
            kind: EventKind::MouseMoveAbs { x: 150.0, y: 120.0 },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(110),
            kind: EventKind::MouseMoveAbs { x: 200.0, y: 140.0 },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(120),
            kind: EventKind::MouseUp {
                button: MouseButton::Left,
            },
        });

        let macro_file = rec.finish(ScreenBounds::default(), None);
        let kinds: Vec<_> = macro_file.events.iter().map(|e| e.kind.clone()).collect();
        assert_eq!(
            kinds,
            vec![
                EventKind::MouseMoveAbs { x: 100.0, y: 100.0 },
                EventKind::MouseDown {
                    button: MouseButton::Left
                },
                EventKind::MouseMoveAbs { x: 150.0, y: 120.0 },
                EventKind::MouseMoveAbs { x: 200.0, y: 140.0 },
                EventKind::MouseUp {
                    button: MouseButton::Left
                },
            ]
        );
    }

    #[test]
    fn strips_trailing_stop_hotkey_combo() {
        let t0 = Instant::now();
        let mut rec = Recorder::new(RecorderOptions::default(), t0);

        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(10),
            kind: EventKind::KeyDown { key: KeyCode::KeyA },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(50),
            kind: EventKind::KeyUp { key: KeyCode::KeyA },
        });
        // User presses Ctrl+F9 to stop recording
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(120),
            kind: EventKind::KeyDown {
                key: KeyCode::ControlLeft,
            },
        });
        rec.push(RawInputEvent {
            timestamp: t0 + Duration::from_millis(150),
            kind: EventKind::KeyDown { key: KeyCode::F9 },
        });

        let stop_hk = HotkeyBinding::new(
            Modifiers {
                ctrl: true,
                shift: false,
                alt: false,
                meta: false,
            },
            KeyCode::F9,
        );
        let macro_file = rec.finish(ScreenBounds::default(), Some(&stop_hk));
        assert_eq!(macro_file.events.len(), 2);
        assert_eq!(
            macro_file.events[0].kind,
            EventKind::KeyDown { key: KeyCode::KeyA }
        );
        assert_eq!(
            macro_file.events[1].kind,
            EventKind::KeyUp { key: KeyCode::KeyA }
        );
    }
}
