pub mod event_list;
pub mod settings;

use crate::config::{AppConfig, LoopMode};
use crate::engine::controller::MacroController;
use crate::engine::AppMode;
use crate::model::MacroFile;
use crate::platform::PermissionStatus;
use crate::ui::event_list::show_event_list;
use crate::ui::settings::{show_settings_window, SettingsState};
use eframe::egui::{self, Color32, RichText, ViewportCommand, WindowLevel};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct MacroRecorderApp {
    controller: Arc<MacroController>,
    config: AppConfig,
    permissions: PermissionStatus,
    settings_state: SettingsState,
    current_file: Option<PathBuf>,
    ui_notice: Option<String>,
    last_mode: AppMode,
    last_always_on_top: bool,
    last_window_title: String,
    cached_macro: MacroFile,
    cached_revision: u64,
}

impl MacroRecorderApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        controller: Arc<MacroController>,
        config: AppConfig,
    ) -> Self {
        let egui_ctx = cc.egui_ctx.clone();
        controller.set_repaint_callback(Arc::new(move || {
            egui_ctx.request_repaint();
        }));

        if config.always_on_top {
            cc.egui_ctx
                .send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }

        let permissions = controller.check_permissions();
        let cached_macro = controller.macro_clone();
        let snap = controller.snapshot();

        Self {
            controller,
            config: config.clone(),
            permissions,
            settings_state: SettingsState::default(),
            current_file: None,
            ui_notice: None,
            last_mode: AppMode::Idle,
            last_always_on_top: config.always_on_top,
            last_window_title: "Macro Recorder".to_string(),
            cached_macro,
            cached_revision: snap.macro_revision,
        }
    }

    fn persist_config(&self) {
        self.controller.sync_config(&self.config);
        let _ = self.config.save();
    }

    fn handle_save(&mut self) {
        let macro_file = self.controller.macro_clone();
        if macro_file.events.is_empty() {
            self.ui_notice = Some("Nothing to save — record or load a macro first.".to_string());
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Macro JSON", &["json"])
            .set_file_name("macro.json");
        if let Some(prev) = &self.current_file {
            if let Some(parent) = prev.parent() {
                dialog = dialog.set_directory(parent);
            }
        }
        if let Some(path) = dialog.save_file() {
            match macro_file.save_to_path(&path) {
                Ok(()) => {
                    self.current_file = Some(path.clone());
                    self.config.add_recent_file(path.clone());
                    self.persist_config();
                    self.ui_notice = Some(format!(
                        "Saved {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("macro.json")
                    ));
                }
                Err(err) => {
                    self.ui_notice = Some(format!("Save failed: {err}"));
                }
            }
        }
    }

    fn handle_load(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter("Macro JSON", &["json"]);
        if let Some(prev) = &self.current_file {
            if let Some(parent) = prev.parent() {
                dialog = dialog.set_directory(parent);
            }
        }
        if let Some(path) = dialog.pick_file() {
            self.load_path(path);
        }
    }

    fn load_path(&mut self, path: PathBuf) {
        match MacroFile::load_from_path(&path) {
            Ok(mf) => {
                let count = mf.events.len();
                self.controller.set_macro(mf);
                self.current_file = Some(path.clone());
                self.config.add_recent_file(path.clone());
                self.persist_config();
                self.ui_notice = Some(format!(
                    "Loaded {} ({count} events)",
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("macro.json")
                ));
            }
            Err(err) => {
                self.ui_notice = Some(format!("Load failed: {err}"));
            }
        }
    }

    fn update_viewport_state(&mut self, ctx: &egui::Context, snap_mode: AppMode, title: String) {
        if title != self.last_window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_window_title = title;
        }

        if self.config.always_on_top != self.last_always_on_top {
            let level = if self.config.always_on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            };
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
            self.last_always_on_top = self.config.always_on_top;
        }

        if self.config.auto_minimize && snap_mode != self.last_mode {
            let entered_active = matches!(snap_mode, AppMode::Recording | AppMode::Playing)
                && !matches!(self.last_mode, AppMode::Recording | AppMode::Playing);
            let returned_idle = snap_mode == AppMode::Idle && self.last_mode != AppMode::Idle;
            if entered_active {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            } else if returned_idle {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            }
        }
        self.last_mode = snap_mode;
    }
}

impl Drop for MacroRecorderApp {
    fn drop(&mut self) {
        self.controller.shutdown();
    }
}

impl eframe::App for MacroRecorderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = self.controller.snapshot();
        if snap.macro_revision != self.cached_revision {
            self.cached_macro = self.controller.macro_clone();
            self.cached_revision = snap.macro_revision;
        }

        if snap.mode.is_active() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        let title = match snap.mode {
            AppMode::Idle => "Macro Recorder".to_string(),
            AppMode::CountdownRecord { remaining_secs } => {
                format!("REC in {remaining_secs}s — Macro Recorder")
            }
            AppMode::CountdownPlay { remaining_secs } => {
                format!("PLAY in {remaining_secs}s — Macro Recorder")
            }
            AppMode::Recording => format!(
                "● REC {} — Macro Recorder",
                format_mm_ss(snap.recording_elapsed_ms)
            ),
            AppMode::Playing => {
                let lp = match snap.playback_progress.total_loops {
                    Some(total) => format!("{}/{total}", snap.playback_progress.current_loop),
                    None => format!("{}/∞", snap.playback_progress.current_loop),
                };
                format!("▶ PLAY ({lp}) — Macro Recorder")
            }
            AppMode::Paused => "⏸ PAUSED — Macro Recorder".to_string(),
        };
        self.update_viewport_state(ctx, snap.mode, title);

        let mut config_dirty = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            // --- Permission Alert Banner ---
            if !self.permissions.all_ok() {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(78, 38, 34))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("⚠ OS permissions needed for global capture/playback")
                                    .color(Color32::from_rgb(255, 210, 175))
                                    .strong()
                                    .small(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Re-check").clicked() {
                                        self.permissions = self.controller.check_permissions();
                                        if self.permissions.can_record || self.permissions.can_play
                                        {
                                            self.controller.restart_listener();
                                        }
                                    }
                                    if ui.small_button("Fix...").clicked() {
                                        #[cfg(target_os = "macos")]
                                        {
                                            let _ = self
                                                .controller
                                                .backend()
                                                .open_permission_settings();
                                        }
                                        self.settings_state.open = true;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(6.0);
            }

            // --- Primary Jitbit-Style Toolbar ---
            ui.horizontal(|ui| {
                let rec_label = match snap.mode {
                    AppMode::Recording => format!("⏹ Stop Rec ({})", self.config.hotkey_record),
                    AppMode::CountdownRecord { remaining_secs } => {
                        format!("Cancel ({remaining_secs}s)")
                    }
                    _ => format!("● Record ({})", self.config.hotkey_record),
                };
                let rec_fill = if matches!(snap.mode, AppMode::Recording) {
                    Color32::from_rgb(185, 45, 45)
                } else {
                    Color32::from_rgb(135, 38, 38)
                };
                let rec_enabled = matches!(
                    snap.mode,
                    AppMode::Idle | AppMode::Recording | AppMode::CountdownRecord { .. }
                );
                if ui
                    .add_enabled(
                        rec_enabled,
                        egui::Button::new(RichText::new(rec_label).color(Color32::WHITE).strong())
                            .fill(rec_fill)
                            .min_size(egui::vec2(118.0, 32.0)),
                    )
                    .clicked()
                {
                    self.controller.toggle_record();
                }

                let play_label = match snap.mode {
                    AppMode::Playing => format!("⏸ Pause ({})", self.config.hotkey_play_pause),
                    AppMode::Paused => format!("▶ Resume ({})", self.config.hotkey_play_pause),
                    AppMode::CountdownPlay { remaining_secs } => {
                        format!("Cancel ({remaining_secs}s)")
                    }
                    _ => format!("▶ Play ({})", self.config.hotkey_play_pause),
                };
                let play_fill = if matches!(snap.mode, AppMode::Playing | AppMode::Paused) {
                    Color32::from_rgb(38, 128, 72)
                } else {
                    Color32::from_rgb(36, 108, 66)
                };
                let play_enabled = matches!(
                    snap.mode,
                    AppMode::Idle
                        | AppMode::Playing
                        | AppMode::Paused
                        | AppMode::CountdownPlay { .. }
                ) && !self.cached_macro.events.is_empty();
                if ui
                    .add_enabled(
                        play_enabled,
                        egui::Button::new(RichText::new(play_label).color(Color32::WHITE).strong())
                            .fill(play_fill)
                            .min_size(egui::vec2(110.0, 32.0)),
                    )
                    .clicked()
                {
                    self.controller.toggle_play_pause();
                }

                if ui
                    .add_enabled(
                        snap.mode.is_active(),
                        egui::Button::new(format!("⏹ Stop ({})", self.config.hotkey_stop))
                            .min_size(egui::vec2(78.0, 32.0)),
                    )
                    .on_hover_text("Also stops anytime with Esc (Emergency Stop)")
                    .clicked()
                {
                    self.controller.stop_all();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("⚙").min_size(egui::vec2(30.0, 32.0)))
                        .on_hover_text("Settings & Hotkeys")
                        .clicked()
                    {
                        self.settings_state.open = !self.settings_state.open;
                    }
                    if ui
                        .add_enabled(
                            snap.mode == AppMode::Idle,
                            egui::Button::new("Load").min_size(egui::vec2(48.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.handle_load();
                    }
                    if ui
                        .add_enabled(
                            snap.mode == AppMode::Idle && !self.cached_macro.events.is_empty(),
                            egui::Button::new("Save").min_size(egui::vec2(48.0, 32.0)),
                        )
                        .clicked()
                    {
                        self.handle_save();
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            // --- Playback & Recording Controls ---
            let controls_enabled = snap.mode == AppMode::Idle;
            ui.add_enabled_ui(controls_enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Speed:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.speed)
                                .range(0.25..=10.0)
                                .speed(0.05)
                                .fixed_decimals(2)
                                .suffix("x"),
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }

                    ui.separator();

                    ui.label("Loops:");
                    let mut is_infinite = matches!(self.config.loop_mode, LoopMode::Infinite);
                    if !is_infinite {
                        let mut count = self.config.loop_count_value.max(1);
                        if ui
                            .add(egui::DragValue::new(&mut count).range(1..=9999))
                            .changed()
                        {
                            self.config.loop_count_value = count;
                            self.config.loop_mode = LoopMode::Count(count);
                            config_dirty = true;
                        }
                    }
                    if ui.checkbox(&mut is_infinite, "∞").changed() {
                        self.config.loop_mode = if is_infinite {
                            LoopMode::Infinite
                        } else {
                            LoopMode::Count(self.config.loop_count_value.max(1))
                        };
                        config_dirty = true;
                    }

                    ui.separator();

                    ui.label("Loop delay:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.loop_delay_ms)
                                .range(0..=60_000)
                                .speed(50.0)
                                .suffix(" ms"),
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }
                });

                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    if ui
                        .checkbox(
                            &mut self.config.record_mouse_moves,
                            "Record mouse movements",
                        )
                        .on_hover_text(
                            "ON: smooth throttled cursor path (~60Hz). OFF: clicks, drags, and scrolls only.",
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }

                    ui.separator();

                    ui.label("Countdown:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.countdown_secs)
                                .range(0..=15)
                                .suffix(" s"),
                        )
                        .changed()
                    {
                        config_dirty = true;
                    }

                    ui.separator();

                    if ui
                        .checkbox(&mut self.config.always_on_top, "Pin on top")
                        .changed()
                    {
                        config_dirty = true;
                    }
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            // --- Live Status Bar ---
            ui.horizontal(|ui| {
                let (dot_color, status_text) = match snap.mode {
                    AppMode::Idle => (
                        Color32::from_rgb(130, 140, 150),
                        format!(
                            "Idle · {} events ({:.2}s)",
                            self.cached_macro.events.len(),
                            self.cached_macro.total_duration_ms() as f64 / 1000.0
                        ),
                    ),
                    AppMode::CountdownRecord { remaining_secs } => (
                        Color32::from_rgb(235, 175, 65),
                        format!("Recording starts in {remaining_secs}s..."),
                    ),
                    AppMode::CountdownPlay { remaining_secs } => (
                        Color32::from_rgb(235, 175, 65),
                        format!("Playback starts in {remaining_secs}s..."),
                    ),
                    AppMode::Recording => (
                        Color32::from_rgb(235, 70, 70),
                        format!(
                            "Recording · {} events · {} (Esc or {} to stop)",
                            snap.recording_event_count,
                            format_mm_ss(snap.recording_elapsed_ms),
                            self.config.hotkey_record
                        ),
                    ),
                    AppMode::Playing => {
                        let lp = match snap.playback_progress.total_loops {
                            Some(t) => format!("{}/{t}", snap.playback_progress.current_loop),
                            None => format!("{}/∞", snap.playback_progress.current_loop),
                        };
                        (
                            Color32::from_rgb(75, 200, 115),
                            format!("Playing · Loop {lp} · Esc to abort"),
                        )
                    }
                    AppMode::Paused => (
                        Color32::from_rgb(235, 185, 65),
                        format!("Paused · {} to resume · Esc to stop", self.config.hotkey_play_pause),
                    ),
                };

                ui.label(RichText::new("●").color(dot_color));
                ui.label(RichText::new(status_text).small());

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle_label = if self.config.show_event_list {
                        format!("▾ Events ({})", self.cached_macro.events.len())
                    } else {
                        format!("▸ Events ({})", self.cached_macro.events.len())
                    };
                    if ui.small_button(toggle_label).clicked() {
                        self.config.show_event_list = !self.config.show_event_list;
                        config_dirty = true;
                        let target_height = if self.config.show_event_list {
                            520.0
                        } else {
                            220.0
                        };
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(
                            540.0,
                            target_height,
                        )));
                    }
                });
            });

            if matches!(snap.mode, AppMode::Playing | AppMode::Paused) {
                ui.add_space(4.0);
                ui.add(
                    egui::ProgressBar::new(snap.playback_progress.fraction())
                        .desired_height(6.0),
                );
            }

            if let Some(msg) = snap.last_error.clone().or_else(|| self.ui_notice.clone()) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let color = if snap.last_error.is_some() {
                        Color32::from_rgb(235, 115, 115)
                    } else {
                        Color32::from_rgb(155, 195, 235)
                    };
                    ui.label(RichText::new(msg).color(color).small());
                    if ui.small_button("×").clicked() {
                        self.controller.clear_error();
                        self.ui_notice = None;
                    }
                });
            }

            // --- Collapsible Event List / Lightweight Editor ---
            if self.config.show_event_list {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                let active_idx = if matches!(snap.mode, AppMode::Playing | AppMode::Paused) {
                    snap.playback_progress.current_event_index
                } else {
                    None
                };

                let list_action = show_event_list(
                    ui,
                    &self.cached_macro,
                    active_idx,
                    snap.mode == AppMode::Idle,
                );

                if let Some(del_idx) = list_action.deleted_index {
                    self.controller.with_macro_mut(|m| {
                        if del_idx < m.events.len() {
                            m.events.remove(del_idx);
                        }
                    });
                }
                if let Some((edit_idx, new_dt)) = list_action.delay_edited {
                    self.controller.with_macro_mut(|m| {
                        if let Some(ev) = m.events.get_mut(edit_idx) {
                            ev.dt_ms = new_dt;
                        }
                    });
                }
                if list_action.trim_leading_delay {
                    self.controller.with_macro_mut(|m| m.trim_leading_delay());
                }
                if list_action.clear_all {
                    self.controller.set_macro(MacroFile::default());
                    self.current_file = None;
                }
            }
        });

        // --- Settings Modal ---
        if self.settings_state.open {
            let res = show_settings_window(
                ctx,
                &mut self.settings_state,
                &mut self.config,
                &self.controller,
                &self.permissions,
            );
            if res.config_changed {
                config_dirty = true;
            }
            if res.recheck_permissions {
                self.permissions = self.controller.check_permissions();
                if self.permissions.can_record || self.permissions.can_play {
                    self.controller.restart_listener();
                }
            }
            if res.open_os_settings {
                let _ = self.controller.backend().open_permission_settings();
            }
        }

        if config_dirty {
            self.persist_config();
        }
    }
}

fn format_mm_ss(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}
