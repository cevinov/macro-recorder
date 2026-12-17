use crate::config::AppConfig;
use crate::engine::controller::MacroController;
use crate::model::keycode::{HotkeyBinding, KeyCode, Modifiers};
use crate::platform::PermissionStatus;
use eframe::egui::{self, Color32, RichText};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebindTarget {
    Record,
    PlayPause,
    Stop,
}

#[derive(Default)]
pub struct SettingsState {
    pub open: bool,
    pub rebinding: Option<RebindTarget>,
    pub rebind_error: Option<String>,
}

pub struct SettingsResult {
    pub config_changed: bool,
    pub recheck_permissions: bool,
    pub open_os_settings: bool,
}

pub fn show_settings_window(
    ctx: &egui::Context,
    state: &mut SettingsState,
    config: &mut AppConfig,
    controller: &Arc<MacroController>,
    permissions: &PermissionStatus,
) -> SettingsResult {
    let mut result = SettingsResult {
        config_changed: false,
        recheck_permissions: false,
        open_os_settings: false,
    };

    // Capture hotkey rebind directly from egui's focused window input FIRST (works
    // reliably even before OS global capture permissions are granted), with the global
    // listener as a fallback for keys not forwarded by egui.
    if let Some(target) = state.rebinding {
        let captured = capture_rebind_from_egui(ctx).or_else(|| controller.take_captured_rebind());
        if let Some(captured) = captured {
            controller.set_capturing_rebind(false);
            match captured {
                Ok(binding) => {
                    match target {
                        RebindTarget::Record => config.hotkey_record = binding,
                        RebindTarget::PlayPause => config.hotkey_play_pause = binding,
                        RebindTarget::Stop => config.hotkey_stop = binding,
                    }
                    state.rebinding = None;
                    state.rebind_error = None;
                    result.config_changed = true;
                }
                Err(msg) => {
                    state.rebinding = None;
                    state.rebind_error = Some(msg);
                }
            }
        }
    }

    let mut is_open = state.open;
    egui::Window::new("Settings")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .default_width(400.0)
        .show(ctx, |ui| {
            // --- Global Hotkeys ---
            ui.heading("Global Hotkeys");
            ui.label(
                RichText::new("Escape is always reserved as the Emergency Stop kill switch.")
                    .weak()
                    .small(),
            );
            ui.add_space(6.0);

            egui::Grid::new("hotkeys_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    hotkey_row(
                        ui,
                        "Record / Stop:",
                        config.hotkey_record,
                        RebindTarget::Record,
                        state,
                        controller,
                    );
                    hotkey_row(
                        ui,
                        "Play / Pause:",
                        config.hotkey_play_pause,
                        RebindTarget::PlayPause,
                        state,
                        controller,
                    );
                    hotkey_row(
                        ui,
                        "Stop:",
                        config.hotkey_stop,
                        RebindTarget::Stop,
                        state,
                        controller,
                    );
                });

            if let Some(err) = &state.rebind_error {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(err)
                        .color(Color32::from_rgb(235, 110, 110))
                        .small(),
                );
            }

            ui.add_space(4.0);
            if ui
                .small_button("Reset Default Hotkeys (F9 / F10 / F11)")
                .clicked()
            {
                config.hotkey_record = HotkeyBinding::simple(KeyCode::F9);
                config.hotkey_play_pause = HotkeyBinding::simple(KeyCode::F10);
                config.hotkey_stop = HotkeyBinding::simple(KeyCode::F11);
                state.rebinding = None;
                controller.set_capturing_rebind(false);
                result.config_changed = true;
            }

            ui.separator();

            // --- Recording Throttling ---
            ui.heading("Mouse Movement Throttling");
            egui::Grid::new("throttle_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Min interval:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut config.move_throttle_ms)
                                .range(1..=250)
                                .suffix(" ms"),
                        )
                        .changed()
                    {
                        result.config_changed = true;
                    }
                    ui.end_row();

                    ui.label("Min move delta:");
                    if ui
                        .add(
                            egui::DragValue::new(&mut config.move_min_delta_px)
                                .range(0.0..=50.0)
                                .speed(0.5)
                                .suffix(" px"),
                        )
                        .changed()
                    {
                        result.config_changed = true;
                    }
                    ui.end_row();
                });

            ui.separator();

            // --- Window Behavior ---
            ui.heading("Window Behavior");
            if ui
                .checkbox(&mut config.always_on_top, "Always on top")
                .changed()
            {
                result.config_changed = true;
            }
            if ui
                .checkbox(
                    &mut config.auto_minimize,
                    "Auto-minimize while recording or playing",
                )
                .changed()
            {
                result.config_changed = true;
            }

            ui.separator();

            // --- Platform & Permissions ---
            ui.heading("Backend & Permissions");
            ui.label(
                RichText::new(format!("Active backend: {}", permissions.backend_name)).small(),
            );
            ui.horizontal(|ui| {
                let rec_col = if permissions.can_record {
                    Color32::from_rgb(90, 200, 120)
                } else {
                    Color32::from_rgb(235, 100, 100)
                };
                let play_col = if permissions.can_play {
                    Color32::from_rgb(90, 200, 120)
                } else {
                    Color32::from_rgb(235, 100, 100)
                };
                ui.label(
                    RichText::new(if permissions.can_record {
                        "● Capture: Ready"
                    } else {
                        "● Capture: Missing permission"
                    })
                    .color(rec_col)
                    .small(),
                );
                ui.label(
                    RichText::new(if permissions.can_play {
                        "● Playback: Ready"
                    } else {
                        "● Playback: Missing permission"
                    })
                    .color(play_col)
                    .small(),
                );
            });

            for hint in &permissions.guidance {
                ui.add_space(4.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(&hint.title).strong().small());
                    ui.label(RichText::new(&hint.detail).small());
                    if let Some(cmd) = &hint.command {
                        ui.horizontal(|ui| {
                            ui.code(cmd);
                            if ui.small_button("Copy").clicked() {
                                ui.ctx().copy_text(cmd.clone());
                            }
                        });
                    }
                });
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Re-check Permissions").clicked() {
                    result.recheck_permissions = true;
                }
                #[cfg(target_os = "macos")]
                if !permissions.all_ok() && ui.button("Open System Settings").clicked() {
                    result.open_os_settings = true;
                }
            });
        });

    if !is_open && state.rebinding.is_some() {
        state.rebinding = None;
        controller.set_capturing_rebind(false);
    }
    state.open = is_open;

    result
}

fn capture_rebind_from_egui(ctx: &egui::Context) -> Option<Result<HotkeyBinding, String>> {
    ctx.input(|input| {
        for ev in &input.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = ev
            {
                if *key == egui::Key::Escape {
                    return Some(Err("Escape is reserved for Emergency Stop".to_string()));
                }
                if let Some(code) = egui_key_to_keycode(*key) {
                    let mods = Modifiers {
                        ctrl: modifiers.ctrl,
                        shift: modifiers.shift,
                        alt: modifiers.alt,
                        meta: modifiers.mac_cmd,
                    };
                    return Some(Ok(HotkeyBinding::new(mods, code)));
                }
            }
        }
        None
    })
}

fn egui_key_to_keycode(key: egui::Key) -> Option<KeyCode> {
    use egui::Key as K;
    let code = match key {
        K::A => KeyCode::KeyA,
        K::B => KeyCode::KeyB,
        K::C => KeyCode::KeyC,
        K::D => KeyCode::KeyD,
        K::E => KeyCode::KeyE,
        K::F => KeyCode::KeyF,
        K::G => KeyCode::KeyG,
        K::H => KeyCode::KeyH,
        K::I => KeyCode::KeyI,
        K::J => KeyCode::KeyJ,
        K::K => KeyCode::KeyK,
        K::L => KeyCode::KeyL,
        K::M => KeyCode::KeyM,
        K::N => KeyCode::KeyN,
        K::O => KeyCode::KeyO,
        K::P => KeyCode::KeyP,
        K::Q => KeyCode::KeyQ,
        K::R => KeyCode::KeyR,
        K::S => KeyCode::KeyS,
        K::T => KeyCode::KeyT,
        K::U => KeyCode::KeyU,
        K::V => KeyCode::KeyV,
        K::W => KeyCode::KeyW,
        K::X => KeyCode::KeyX,
        K::Y => KeyCode::KeyY,
        K::Z => KeyCode::KeyZ,
        K::Num0 => KeyCode::Digit0,
        K::Num1 => KeyCode::Digit1,
        K::Num2 => KeyCode::Digit2,
        K::Num3 => KeyCode::Digit3,
        K::Num4 => KeyCode::Digit4,
        K::Num5 => KeyCode::Digit5,
        K::Num6 => KeyCode::Digit6,
        K::Num7 => KeyCode::Digit7,
        K::Num8 => KeyCode::Digit8,
        K::Num9 => KeyCode::Digit9,
        K::F1 => KeyCode::F1,
        K::F2 => KeyCode::F2,
        K::F3 => KeyCode::F3,
        K::F4 => KeyCode::F4,
        K::F5 => KeyCode::F5,
        K::F6 => KeyCode::F6,
        K::F7 => KeyCode::F7,
        K::F8 => KeyCode::F8,
        K::F9 => KeyCode::F9,
        K::F10 => KeyCode::F10,
        K::F11 => KeyCode::F11,
        K::F12 => KeyCode::F12,
        K::Tab => KeyCode::Tab,
        K::Space => KeyCode::Space,
        K::Enter => KeyCode::Enter,
        K::Backspace => KeyCode::Backspace,
        K::Insert => KeyCode::Insert,
        K::Delete => KeyCode::Delete,
        K::Home => KeyCode::Home,
        K::End => KeyCode::End,
        K::PageUp => KeyCode::PageUp,
        K::PageDown => KeyCode::PageDown,
        K::ArrowUp => KeyCode::ArrowUp,
        K::ArrowDown => KeyCode::ArrowDown,
        K::ArrowLeft => KeyCode::ArrowLeft,
        K::ArrowRight => KeyCode::ArrowRight,
        K::Backtick => KeyCode::Backquote,
        K::Minus => KeyCode::Minus,
        K::Equals => KeyCode::Equal,
        K::OpenBracket => KeyCode::BracketLeft,
        K::CloseBracket => KeyCode::BracketRight,
        K::Backslash => KeyCode::Backslash,
        K::Semicolon => KeyCode::Semicolon,
        K::Quote => KeyCode::Quote,
        K::Comma => KeyCode::Comma,
        K::Period => KeyCode::Period,
        K::Slash => KeyCode::Slash,
        _ => return None,
    };
    Some(code)
}

fn hotkey_row(
    ui: &mut egui::Ui,
    label: &str,
    current: HotkeyBinding,
    target: RebindTarget,
    state: &mut SettingsState,
    controller: &Arc<MacroController>,
) {
    ui.label(label);
    let is_listening = state.rebinding == Some(target);
    let text = if is_listening {
        "Press key combo... (Click to cancel)".to_string()
    } else {
        current.to_string()
    };
    if ui.button(text).clicked() {
        if is_listening {
            state.rebinding = None;
            controller.set_capturing_rebind(false);
        } else {
            state.rebinding = Some(target);
            state.rebind_error = None;
            controller.set_capturing_rebind(true);
        }
    }
    ui.end_row();
}
