use crate::config::AppConfig;
use crate::engine::hotkey::{HotkeyAction, HotkeyConfig, HotkeyMatcher};
use crate::engine::player::{run_playback, PlaybackControl, PlaybackSignal};
use crate::engine::recorder::{Recorder, RecorderOptions};
use crate::engine::{AppMode, PlaybackOptions, PlaybackProgress};
use crate::model::keycode::{HotkeyBinding, KeyCode};
use crate::model::{EventKind, MacroFile};
use crate::platform::{InputListenerHandle, PermissionStatus, PlatformBackend, RawInputEvent};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ControllerSnapshot {
    pub mode: AppMode,
    pub recording_event_count: usize,
    pub recording_elapsed_ms: u64,
    pub playback_progress: PlaybackProgress,
    pub last_error: Option<String>,
    pub macro_revision: u64,
}

struct ControllerState {
    mode: AppMode,
    macro_file: MacroFile,
    macro_revision: u64,
    recorder: Option<Recorder>,
    ignored_initial_keyups: HashSet<KeyCode>,
    playback_control: Option<Arc<PlaybackControl>>,
    playback_thread: Option<JoinHandle<()>>,
    countdown_cancel: Option<Arc<AtomicBool>>,
    hotkey_matcher: HotkeyMatcher,
    hotkey_config: HotkeyConfig,
    recorder_options: RecorderOptions,
    playback_options: PlaybackOptions,
    countdown_secs: u64,
    last_error: Option<String>,
    capturing_rebind: bool,
    captured_rebind: Option<Result<HotkeyBinding, String>>,
    repaint_cb: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// Thread-safe application controller coordinating OS input hooks, recording,
/// countdowns, global hotkeys, and playback worker threads.
pub struct MacroController {
    backend: Arc<dyn PlatformBackend>,
    state: Arc<Mutex<ControllerState>>,
    listener_handle: Mutex<Option<Box<dyn InputListenerHandle>>>,
}

impl MacroController {
    pub fn new(backend: Arc<dyn PlatformBackend>, config: &AppConfig) -> Arc<Self> {
        let state = Arc::new(Mutex::new(ControllerState {
            mode: AppMode::Idle,
            macro_file: MacroFile::default(),
            macro_revision: 0,
            recorder: None,
            ignored_initial_keyups: HashSet::new(),
            playback_control: None,
            playback_thread: None,
            countdown_cancel: None,
            hotkey_matcher: HotkeyMatcher::new(),
            hotkey_config: HotkeyConfig {
                record_toggle: config.hotkey_record,
                play_pause: config.hotkey_play_pause,
                stop: config.hotkey_stop,
            },
            recorder_options: RecorderOptions {
                record_mouse_moves: config.record_mouse_moves,
                move_throttle_ms: config.move_throttle_ms,
                move_min_delta_px: config.move_min_delta_px,
            },
            playback_options: PlaybackOptions {
                speed: config.speed,
                loop_mode: config.loop_mode,
                loop_delay_ms: config.loop_delay_ms,
            },
            countdown_secs: config.countdown_secs,
            last_error: None,
            capturing_rebind: false,
            captured_rebind: None,
            repaint_cb: None,
        }));

        let ctrl = Arc::new(Self {
            backend,
            state,
            listener_handle: Mutex::new(None),
        });
        ctrl.ensure_listener_started();
        ctrl
    }

    pub fn set_repaint_callback(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.state.lock().unwrap().repaint_cb = Some(cb);
    }

    pub fn backend(&self) -> &Arc<dyn PlatformBackend> {
        &self.backend
    }

    pub fn check_permissions(&self) -> PermissionStatus {
        self.backend.check_permissions()
    }

    /// Start the unified OS global input listener if not already running.
    pub fn ensure_listener_started(self: &Arc<Self>) -> bool {
        let mut slot = self.listener_handle.lock().unwrap();
        if slot.is_some() {
            return true;
        }
        self.start_listener_into(&mut slot)
    }

    /// Stop and recreate the OS global input listener (e.g. after permissions are granted).
    pub fn restart_listener(self: &Arc<Self>) -> bool {
        let mut slot = self.listener_handle.lock().unwrap();
        if let Some(prev) = slot.take() {
            prev.stop();
        }
        self.start_listener_into(&mut slot)
    }

    fn start_listener_into(
        self: &Arc<Self>,
        slot: &mut Option<Box<dyn InputListenerHandle>>,
    ) -> bool {
        let weak = Arc::downgrade(self);
        let cb: Box<dyn Fn(RawInputEvent) + Send + 'static> = Box::new(move |raw| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.on_raw_input(raw);
            }
        });
        match self.backend.start_listener(cb) {
            Ok(handle) => {
                *slot = Some(handle);
                self.state.lock().unwrap().last_error = None;
                true
            }
            Err(err) => {
                self.state.lock().unwrap().last_error = Some(err.to_string());
                false
            }
        }
    }

    pub fn sync_config(&self, config: &AppConfig) {
        let mut st = self.state.lock().unwrap();
        st.hotkey_config = HotkeyConfig {
            record_toggle: config.hotkey_record,
            play_pause: config.hotkey_play_pause,
            stop: config.hotkey_stop,
        };
        st.recorder_options = RecorderOptions {
            record_mouse_moves: config.record_mouse_moves,
            move_throttle_ms: config.move_throttle_ms,
            move_min_delta_px: config.move_min_delta_px,
        };
        st.playback_options = PlaybackOptions {
            speed: config.speed,
            loop_mode: config.loop_mode,
            loop_delay_ms: config.loop_delay_ms,
        };
        st.countdown_secs = config.countdown_secs;
    }

    pub fn set_capturing_rebind(&self, active: bool) {
        let mut st = self.state.lock().unwrap();
        st.capturing_rebind = active;
        if active {
            st.captured_rebind = None;
            st.hotkey_matcher.clear();
        }
    }

    pub fn take_captured_rebind(&self) -> Option<Result<HotkeyBinding, String>> {
        self.state.lock().unwrap().captured_rebind.take()
    }

    pub fn snapshot(&self) -> ControllerSnapshot {
        let st = self.state.lock().unwrap();
        let (rec_count, rec_ms) = match &st.recorder {
            Some(r) => (r.event_count(), r.elapsed().as_millis() as u64),
            None => (0, 0),
        };
        let playback_progress = st
            .playback_control
            .as_ref()
            .map(|c| c.progress())
            .unwrap_or_default();
        ControllerSnapshot {
            mode: st.mode,
            recording_event_count: rec_count,
            recording_elapsed_ms: rec_ms,
            playback_progress,
            last_error: st.last_error.clone(),
            macro_revision: st.macro_revision,
        }
    }

    pub fn macro_clone(&self) -> MacroFile {
        self.state.lock().unwrap().macro_file.clone()
    }

    pub fn set_macro(&self, macro_file: MacroFile) {
        let mut st = self.state.lock().unwrap();
        st.macro_file = macro_file;
        st.macro_revision = st.macro_revision.wrapping_add(1);
        Self::notify_repaint(&st);
    }

    pub fn with_macro_mut<R>(&self, f: impl FnOnce(&mut MacroFile) -> R) -> R {
        let mut st = self.state.lock().unwrap();
        let res = f(&mut st.macro_file);
        st.macro_revision = st.macro_revision.wrapping_add(1);
        Self::notify_repaint(&st);
        res
    }

    pub fn clear_error(&self) {
        self.state.lock().unwrap().last_error = None;
    }

    pub fn toggle_record(self: &Arc<Self>) {
        let mode = self.state.lock().unwrap().mode;
        match mode {
            AppMode::Idle => self.start_record_with_countdown(),
            AppMode::CountdownRecord { .. } => self.stop_all(),
            AppMode::Recording => self.finish_recording(false),
            AppMode::Playing | AppMode::Paused | AppMode::CountdownPlay { .. } => {}
        }
    }

    pub fn toggle_play_pause(self: &Arc<Self>) {
        let mode = self.state.lock().unwrap().mode;
        match mode {
            AppMode::Idle => self.start_play_with_countdown(),
            AppMode::CountdownPlay { .. } => self.stop_all(),
            AppMode::Playing | AppMode::Paused => {
                let mut st = self.state.lock().unwrap();
                if let Some(ctrl) = &st.playback_control {
                    let sig = ctrl.toggle_pause();
                    st.mode = match sig {
                        PlaybackSignal::Paused => AppMode::Paused,
                        PlaybackSignal::Running => AppMode::Playing,
                        PlaybackSignal::Stopped => AppMode::Idle,
                    };
                    Self::notify_repaint(&st);
                }
            }
            AppMode::Recording | AppMode::CountdownRecord { .. } => {}
        }
    }

    pub fn stop_all(&self) {
        let (mode, pb_ctrl, cd_cancel) = {
            let mut st = self.state.lock().unwrap();
            (
                st.mode,
                st.playback_control.clone(),
                st.countdown_cancel.take(),
            )
        };

        if let Some(cancel) = cd_cancel {
            cancel.store(true, Ordering::SeqCst);
        }

        match mode {
            AppMode::Recording => {
                self.finish_recording(false);
            }
            AppMode::Playing | AppMode::Paused => {
                if let Some(ctrl) = pb_ctrl {
                    ctrl.stop();
                }
            }
            AppMode::CountdownRecord { .. } | AppMode::CountdownPlay { .. } => {
                let mut st = self.state.lock().unwrap();
                st.mode = AppMode::Idle;
                Self::notify_repaint(&st);
            }
            AppMode::Idle => {}
        }
    }

    pub fn shutdown(&self) {
        self.stop_all();
        let pb_handle = self.state.lock().unwrap().playback_thread.take();
        if let Some(h) = pb_handle {
            let _ = h.join();
        }
        if let Some(listener) = self.listener_handle.lock().unwrap().take() {
            listener.stop();
        }
    }

    fn start_record_with_countdown(self: &Arc<Self>) {
        if !self.ensure_listener_started() {
            return;
        }
        let secs = self.state.lock().unwrap().countdown_secs;
        if secs == 0 {
            self.begin_recording_now();
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut st = self.state.lock().unwrap();
            st.mode = AppMode::CountdownRecord {
                remaining_secs: secs,
            };
            st.countdown_cancel = Some(cancel.clone());
            Self::notify_repaint(&st);
        }

        let this = Arc::clone(self);
        thread::spawn(move || {
            for rem in (1..=secs).rev() {
                {
                    let mut st = this.state.lock().unwrap();
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    st.mode = AppMode::CountdownRecord {
                        remaining_secs: rem,
                    };
                    Self::notify_repaint(&st);
                }
                for _ in 0..10 {
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            if !cancel.load(Ordering::SeqCst) {
                this.begin_recording_now();
            }
        });
    }

    fn begin_recording_now(&self) {
        let mut st = self.state.lock().unwrap();
        let opts = st.recorder_options;
        st.ignored_initial_keyups = st.hotkey_matcher.pressed_keys_snapshot();
        st.recorder = Some(Recorder::new(opts, Instant::now()));
        st.mode = AppMode::Recording;
        st.last_error = None;
        Self::notify_repaint(&st);
    }

    fn finish_recording(&self, triggered_by_hotkey: bool) {
        let screen = self.backend.virtual_screen_bounds();
        let mut st = self.state.lock().unwrap();
        let stop_hk = if triggered_by_hotkey {
            Some(st.hotkey_config.record_toggle)
        } else {
            None
        };
        if let Some(rec) = st.recorder.take() {
            let macro_file = rec.finish(screen, stop_hk.as_ref());
            st.macro_file = macro_file;
            st.macro_revision = st.macro_revision.wrapping_add(1);
        }
        st.mode = AppMode::Idle;
        Self::notify_repaint(&st);
    }

    fn start_play_with_countdown(self: &Arc<Self>) {
        {
            let mut st = self.state.lock().unwrap();
            if st.macro_file.events.is_empty() {
                st.last_error = Some("No macro events to play.".to_string());
                Self::notify_repaint(&st);
                return;
            }
        }

        let secs = self.state.lock().unwrap().countdown_secs;
        if secs == 0 {
            self.begin_playback_now();
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut st = self.state.lock().unwrap();
            st.mode = AppMode::CountdownPlay {
                remaining_secs: secs,
            };
            st.countdown_cancel = Some(cancel.clone());
            Self::notify_repaint(&st);
        }

        let this = Arc::clone(self);
        thread::spawn(move || {
            for rem in (1..=secs).rev() {
                {
                    let mut st = this.state.lock().unwrap();
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    st.mode = AppMode::CountdownPlay {
                        remaining_secs: rem,
                    };
                    Self::notify_repaint(&st);
                }
                for _ in 0..10 {
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            if !cancel.load(Ordering::SeqCst) {
                this.begin_playback_now();
            }
        });
    }

    fn begin_playback_now(self: &Arc<Self>) {
        // Ensure any previous finished worker handle is cleaned up.
        let prev = self.state.lock().unwrap().playback_thread.take();
        if let Some(h) = prev {
            let _ = h.join();
        }

        let (macro_file, opts, repaint_cb) = {
            let mut st = self.state.lock().unwrap();
            if st.macro_file.events.is_empty() {
                st.mode = AppMode::Idle;
                return;
            }
            let control = Arc::new(PlaybackControl::new(
                st.macro_file.events.len(),
                st.playback_options.loop_mode,
            ));
            st.playback_control = Some(control.clone());
            st.mode = AppMode::Playing;
            st.last_error = None;
            Self::notify_repaint(&st);
            (
                st.macro_file.clone(),
                st.playback_options,
                st.repaint_cb.clone(),
            )
        };

        let control = self
            .state
            .lock()
            .unwrap()
            .playback_control
            .clone()
            .expect("playback control initialized");
        let backend = Arc::clone(&self.backend);
        let state = Arc::clone(&self.state);

        let handle = thread::spawn(move || {
            let result = backend.create_player().and_then(|mut player| {
                run_playback(&macro_file, opts, player.as_mut(), &control, || {
                    if let Some(cb) = &repaint_cb {
                        cb();
                    }
                })
            });

            let mut st = state.lock().unwrap();
            if let Err(err) = result {
                st.last_error = Some(err.to_string());
            }
            st.mode = AppMode::Idle;
            st.playback_control = None;
            Self::notify_repaint(&st);
        });

        self.state.lock().unwrap().playback_thread = Some(handle);
    }

    fn on_raw_input(self: &Arc<Self>, raw: RawInputEvent) {
        enum DeferredAction {
            None,
            StartRecord,
            StopRecordByHotkey,
            TogglePlayPause,
            StopAll,
        }

        let deferred = {
            let mut st = self.state.lock().unwrap();

            // Settings hotkey rebind capture mode intercepts keyboard input.
            if st.capturing_rebind {
                if let Some(res) = st.hotkey_matcher.capture_rebind(&raw.kind) {
                    st.captured_rebind = Some(res.map_err(|s| s.to_string()));
                    st.capturing_rebind = false;
                    Self::notify_repaint(&st);
                }
                return;
            }

            let hk_cfg = st.hotkey_config;
            let action = st.hotkey_matcher.process_event(&raw.kind, &hk_cfg);

            match action {
                Some(HotkeyAction::EmergencyStop) => {
                    if st.mode.is_active() {
                        DeferredAction::StopAll
                    } else {
                        DeferredAction::None
                    }
                }
                Some(HotkeyAction::Stop) => {
                    if st.mode.is_active() {
                        DeferredAction::StopAll
                    } else {
                        DeferredAction::None
                    }
                }
                Some(HotkeyAction::ToggleRecord) => match st.mode {
                    AppMode::Idle => DeferredAction::StartRecord,
                    AppMode::Recording => DeferredAction::StopRecordByHotkey,
                    AppMode::CountdownRecord { .. } => DeferredAction::StopAll,
                    _ => DeferredAction::None,
                },
                Some(HotkeyAction::TogglePlayPause) => match st.mode {
                    AppMode::Idle
                    | AppMode::Playing
                    | AppMode::Paused
                    | AppMode::CountdownPlay { .. } => DeferredAction::TogglePlayPause,
                    _ => DeferredAction::None,
                },
                None => {
                    if st.mode == AppMode::Recording {
                        if let EventKind::KeyUp { key } = raw.kind {
                            if st.ignored_initial_keyups.remove(&key) {
                                return;
                            }
                        }
                        if let Some(rec) = st.recorder.as_mut() {
                            rec.push(raw);
                        }
                    }
                    DeferredAction::None
                }
            }
        };

        match deferred {
            DeferredAction::None => {}
            DeferredAction::StartRecord => self.start_record_with_countdown(),
            DeferredAction::StopRecordByHotkey => self.finish_recording(true),
            DeferredAction::TogglePlayPause => self.toggle_play_pause(),
            DeferredAction::StopAll => self.stop_all(),
        }
    }

    fn notify_repaint(st: &ControllerState) {
        if let Some(cb) = &st.repaint_cb {
            cb();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::keycode::KeyCode;
    use crate::model::{EventKind, MouseButton};
    use crate::platform::mock::MockPlatformBackend;

    #[test]
    fn controller_records_and_replays_via_mock_backend() {
        let backend = Arc::new(MockPlatformBackend::new());
        let cfg = AppConfig::default();
        let ctrl = MacroController::new(backend.clone(), &cfg);

        // Start recording via hotkey F9
        ctrl.on_raw_input(RawInputEvent {
            timestamp: Instant::now(),
            kind: EventKind::KeyDown { key: KeyCode::F9 },
        });
        ctrl.on_raw_input(RawInputEvent {
            timestamp: Instant::now(),
            kind: EventKind::KeyUp { key: KeyCode::F9 },
        });
        assert_eq!(ctrl.snapshot().mode, AppMode::Recording);

        // Record a click + key press
        let t = Instant::now();
        ctrl.on_raw_input(RawInputEvent {
            timestamp: t,
            kind: EventKind::MouseMoveAbs { x: 100.0, y: 200.0 },
        });
        ctrl.on_raw_input(RawInputEvent {
            timestamp: t + Duration::from_millis(5),
            kind: EventKind::MouseDown {
                button: MouseButton::Left,
            },
        });
        ctrl.on_raw_input(RawInputEvent {
            timestamp: t + Duration::from_millis(10),
            kind: EventKind::MouseUp {
                button: MouseButton::Left,
            },
        });

        // Stop recording via hotkey F9 (should strip F9 from macro)
        ctrl.on_raw_input(RawInputEvent {
            timestamp: t + Duration::from_millis(20),
            kind: EventKind::KeyDown { key: KeyCode::F9 },
        });
        assert_eq!(ctrl.snapshot().mode, AppMode::Idle);

        let recorded = ctrl.macro_clone();
        assert_eq!(recorded.events.len(), 3);

        // Replay macro and wait for completion
        ctrl.toggle_play_pause();
        for _ in 0..50 {
            if ctrl.snapshot().mode == AppMode::Idle {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ctrl.snapshot().mode, AppMode::Idle);

        let injected = backend.injected.lock().unwrap().clone();
        assert_eq!(injected.len(), 3);
        assert_eq!(injected[0], EventKind::MouseMoveAbs { x: 100.0, y: 200.0 });

        ctrl.shutdown();
    }
}
