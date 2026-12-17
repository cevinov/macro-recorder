use crate::config::LoopMode;
use crate::engine::{PlaybackOptions, PlaybackProgress};
use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MacroFile, MouseButton};
use crate::platform::{InputPlayer, PlatformError};
use std::collections::HashSet;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackSignal {
    Running,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackOutcome {
    Completed,
    Stopped,
}

/// Thread-safe control handle for pausing, resuming, and immediately stopping playback.
pub struct PlaybackControl {
    signal: Mutex<PlaybackSignal>,
    cvar: Condvar,
    progress: Mutex<PlaybackProgress>,
}

impl PlaybackControl {
    pub fn new(total_events: usize, loop_mode: LoopMode) -> Self {
        let total_loops = match loop_mode {
            LoopMode::Count(n) => Some(n),
            LoopMode::Infinite => None,
        };
        Self {
            signal: Mutex::new(PlaybackSignal::Running),
            cvar: Condvar::new(),
            progress: Mutex::new(PlaybackProgress {
                current_loop: 1,
                total_loops,
                current_event_index: None,
                total_events,
            }),
        }
    }

    pub fn signal(&self) -> PlaybackSignal {
        *self.signal.lock().unwrap()
    }

    pub fn toggle_pause(&self) -> PlaybackSignal {
        let mut sig = self.signal.lock().unwrap();
        match *sig {
            PlaybackSignal::Running => {
                *sig = PlaybackSignal::Paused;
                self.cvar.notify_all();
            }
            PlaybackSignal::Paused => {
                *sig = PlaybackSignal::Running;
                self.cvar.notify_all();
            }
            PlaybackSignal::Stopped => {}
        }
        *sig
    }

    pub fn stop(&self) {
        let mut sig = self.signal.lock().unwrap();
        *sig = PlaybackSignal::Stopped;
        self.cvar.notify_all();
    }

    pub fn progress(&self) -> PlaybackProgress {
        self.progress.lock().unwrap().clone()
    }

    fn update_progress(&self, current_loop: u32, event_index: Option<usize>) {
        let mut p = self.progress.lock().unwrap();
        p.current_loop = current_loop;
        p.current_event_index = event_index;
    }

    /// Wait for `duration` while respecting Pause (freezes countdown) and Stop (wakes immediately).
    /// Returns `true` if wait completed, `false` if playback was stopped.
    pub fn wait_interruptible(&self, duration: Duration) -> bool {
        let mut remaining = duration;
        let mut sig = self.signal.lock().unwrap();

        loop {
            match *sig {
                PlaybackSignal::Stopped => return false,
                PlaybackSignal::Paused => {
                    sig = self.cvar.wait(sig).unwrap();
                }
                PlaybackSignal::Running => {
                    if remaining.is_zero() {
                        return true;
                    }
                    let before = Instant::now();
                    let (new_sig, wait_res) = self.cvar.wait_timeout(sig, remaining).unwrap();
                    sig = new_sig;
                    if *sig == PlaybackSignal::Stopped {
                        return false;
                    }
                    let elapsed = before.elapsed();
                    remaining = remaining.saturating_sub(elapsed);
                    if wait_res.timed_out() && *sig == PlaybackSignal::Running {
                        return true;
                    }
                }
            }
        }
    }
}

/// RAII guard that tracks every held key and mouse button during playback and
/// automatically releases all of them on drop (normal finish, abort, error, or panic).
pub struct ActiveInputGuard<'a> {
    player: &'a mut dyn InputPlayer,
    pressed_keys: HashSet<KeyCode>,
    pressed_buttons: HashSet<MouseButton>,
}

impl<'a> ActiveInputGuard<'a> {
    pub fn new(player: &'a mut dyn InputPlayer) -> Self {
        Self {
            player,
            pressed_keys: HashSet::new(),
            pressed_buttons: HashSet::new(),
        }
    }

    pub fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
        match *event {
            EventKind::KeyDown { key } => {
                self.pressed_keys.insert(key);
            }
            EventKind::KeyUp { key } => {
                self.pressed_keys.remove(&key);
            }
            EventKind::MouseDown { button } => {
                self.pressed_buttons.insert(button);
            }
            EventKind::MouseUp { button } => {
                self.pressed_buttons.remove(&button);
            }
            _ => {}
        }
        self.player.inject(event)
    }

    pub fn release_all(&mut self) {
        let keys: Vec<KeyCode> = self.pressed_keys.drain().collect();
        for key in keys {
            let _ = self.player.inject(&EventKind::KeyUp { key });
        }
        let buttons: Vec<MouseButton> = self.pressed_buttons.drain().collect();
        for button in buttons {
            let _ = self.player.inject(&EventKind::MouseUp { button });
        }
    }
}

impl Drop for ActiveInputGuard<'_> {
    fn drop(&mut self) {
        self.release_all();
    }
}

/// Execute a macro synchronously on the calling thread, controlled by `control`.
pub fn run_playback(
    macro_file: &MacroFile,
    opts: PlaybackOptions,
    player: &mut dyn InputPlayer,
    control: &PlaybackControl,
    on_progress: impl Fn(),
) -> Result<PlaybackOutcome, PlatformError> {
    if macro_file.events.is_empty() {
        return Ok(PlaybackOutcome::Completed);
    }

    let speed = opts.speed.clamp(0.1, 100.0);
    let max_loops = match opts.loop_mode {
        LoopMode::Count(n) => Some(n.max(1)),
        LoopMode::Infinite => None,
    };

    let mut guard = ActiveInputGuard::new(player);
    let mut current_loop: u32 = 1;

    loop {
        if control.signal() == PlaybackSignal::Stopped {
            return Ok(PlaybackOutcome::Stopped);
        }

        for (idx, ev) in macro_file.events.iter().enumerate() {
            let scaled_ms = (ev.dt_ms as f64 / speed).round() as u64;
            if !control.wait_interruptible(Duration::from_millis(scaled_ms)) {
                return Ok(PlaybackOutcome::Stopped);
            }

            control.update_progress(current_loop, Some(idx));
            on_progress();
            guard.inject(&ev.kind)?;
        }

        // Release any dangling inputs at the end of each loop iteration.
        guard.release_all();

        if let Some(limit) = max_loops {
            if current_loop >= limit {
                return Ok(PlaybackOutcome::Completed);
            }
        }

        if opts.loop_delay_ms > 0
            && !control.wait_interruptible(Duration::from_millis(opts.loop_delay_ms))
        {
            return Ok(PlaybackOutcome::Stopped);
        }

        current_loop = current_loop.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MacroEvent, ScreenBounds};
    use crate::platform::mock::MockPlayer;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn replays_loops_and_respects_speed() {
        let macro_file = MacroFile::new(
            ScreenBounds::default(),
            vec![
                MacroEvent {
                    dt_ms: 0,
                    kind: EventKind::KeyDown { key: KeyCode::KeyA },
                },
                MacroEvent {
                    dt_ms: 20,
                    kind: EventKind::KeyUp { key: KeyCode::KeyA },
                },
            ],
        );

        let mut player = MockPlayer::new();
        let control = PlaybackControl::new(macro_file.events.len(), LoopMode::Count(2));
        let opts = PlaybackOptions {
            speed: 4.0,
            loop_mode: LoopMode::Count(2),
            loop_delay_ms: 0,
        };

        let outcome = run_playback(&macro_file, opts, &mut player, &control, || {}).unwrap();
        assert_eq!(outcome, PlaybackOutcome::Completed);
        let injected = player.events();
        assert_eq!(injected.len(), 4);
        assert_eq!(injected[0], EventKind::KeyDown { key: KeyCode::KeyA });
        assert_eq!(injected[1], EventKind::KeyUp { key: KeyCode::KeyA });
        assert_eq!(injected[2], EventKind::KeyDown { key: KeyCode::KeyA });
        assert_eq!(injected[3], EventKind::KeyUp { key: KeyCode::KeyA });
    }

    #[test]
    fn abort_releases_all_held_keys_and_buttons_immediately() {
        let macro_file = MacroFile::new(
            ScreenBounds::default(),
            vec![
                MacroEvent {
                    dt_ms: 0,
                    kind: EventKind::KeyDown {
                        key: KeyCode::ShiftLeft,
                    },
                },
                MacroEvent {
                    dt_ms: 0,
                    kind: EventKind::MouseDown {
                        button: MouseButton::Left,
                    },
                },
                // Long wait during which we abort
                MacroEvent {
                    dt_ms: 5_000,
                    kind: EventKind::KeyUp {
                        key: KeyCode::ShiftLeft,
                    },
                },
            ],
        );

        let player_log = Arc::new(Mutex::new(Vec::new()));
        let mut player = MockPlayer::with_shared_log(player_log.clone());
        let control = Arc::new(PlaybackControl::new(
            macro_file.events.len(),
            LoopMode::Count(1),
        ));
        let control_clone = control.clone();

        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            control_clone.stop();
        });

        let started = Instant::now();
        let outcome = run_playback(
            &macro_file,
            PlaybackOptions::default(),
            &mut player,
            &control,
            || {},
        )
        .unwrap();
        stopper.join().unwrap();

        assert_eq!(outcome, PlaybackOutcome::Stopped);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "abort should wake immediately"
        );

        let events = player_log.lock().unwrap().clone();
        assert!(events.contains(&EventKind::KeyUp {
            key: KeyCode::ShiftLeft
        }));
        assert!(events.contains(&EventKind::MouseUp {
            button: MouseButton::Left
        }));
    }
}
