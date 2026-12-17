use crate::model::keycode::{HotkeyBinding, KeyCode, Modifiers};
use crate::model::EventKind;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyConfig {
    pub record_toggle: HotkeyBinding,
    pub play_pause: HotkeyBinding,
    pub stop: HotkeyBinding,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            record_toggle: HotkeyBinding::simple(KeyCode::F9),
            play_pause: HotkeyBinding::simple(KeyCode::F10),
            stop: HotkeyBinding::simple(KeyCode::F11),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleRecord,
    TogglePlayPause,
    Stop,
    EmergencyStop,
}

/// Tracks physical modifier state and matches customizable global hotkey bindings
/// plus the always-on `Escape` emergency kill switch.
#[derive(Debug, Default)]
pub struct HotkeyMatcher {
    pressed_keys: HashSet<KeyCode>,
}

impl HotkeyMatcher {
    pub fn new() -> Self {
        Self {
            pressed_keys: HashSet::new(),
        }
    }

    pub fn clear(&mut self) {
        self.pressed_keys.clear();
    }

    pub fn pressed_keys_snapshot(&self) -> HashSet<KeyCode> {
        self.pressed_keys.clone()
    }

    pub fn current_modifiers(&self) -> Modifiers {
        Modifiers {
            ctrl: self.pressed_keys.contains(&KeyCode::ControlLeft)
                || self.pressed_keys.contains(&KeyCode::ControlRight),
            shift: self.pressed_keys.contains(&KeyCode::ShiftLeft)
                || self.pressed_keys.contains(&KeyCode::ShiftRight),
            alt: self.pressed_keys.contains(&KeyCode::AltLeft)
                || self.pressed_keys.contains(&KeyCode::AltRight),
            meta: self.pressed_keys.contains(&KeyCode::MetaLeft)
                || self.pressed_keys.contains(&KeyCode::MetaRight),
        }
    }

    /// Process a raw event and return a triggered `HotkeyAction` on key-down edges (ignoring OS key repeat).
    pub fn process_event(
        &mut self,
        event: &EventKind,
        config: &HotkeyConfig,
    ) -> Option<HotkeyAction> {
        match *event {
            EventKind::KeyDown { key } => {
                // Ignore OS key auto-repeat while key is already held.
                if !self.pressed_keys.insert(key) {
                    return None;
                }

                // Always-on emergency stop key.
                if key == KeyCode::Escape {
                    return Some(HotkeyAction::EmergencyStop);
                }

                let mods = self.modifiers_excluding(key);

                if Self::matches(config.stop, mods, key) {
                    return Some(HotkeyAction::Stop);
                }
                if Self::matches(config.record_toggle, mods, key) {
                    return Some(HotkeyAction::ToggleRecord);
                }
                if Self::matches(config.play_pause, mods, key) {
                    return Some(HotkeyAction::TogglePlayPause);
                }
                None
            }
            EventKind::KeyUp { key } => {
                self.pressed_keys.remove(&key);
                None
            }
            _ => None,
        }
    }

    /// Capture a user-chosen hotkey combo when rebinding in Settings.
    /// Rejects bare modifier keys (waits for a non-modifier trigger key) and rejects `Escape`.
    pub fn capture_rebind(
        &mut self,
        event: &EventKind,
    ) -> Option<Result<HotkeyBinding, &'static str>> {
        match *event {
            EventKind::KeyDown { key } => {
                if !self.pressed_keys.insert(key) {
                    return None;
                }
                if key == KeyCode::Escape {
                    return Some(Err("Escape is reserved for Emergency Stop"));
                }
                if key.is_modifier() {
                    return None;
                }
                let mods = self.modifiers_excluding(key);
                Some(Ok(HotkeyBinding::new(mods, key)))
            }
            EventKind::KeyUp { key } => {
                self.pressed_keys.remove(&key);
                None
            }
            _ => None,
        }
    }

    fn modifiers_excluding(&self, key: KeyCode) -> Modifiers {
        let mut mods = self.current_modifiers();
        match key {
            KeyCode::ControlLeft | KeyCode::ControlRight => mods.ctrl = false,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => mods.shift = false,
            KeyCode::AltLeft | KeyCode::AltRight => mods.alt = false,
            KeyCode::MetaLeft | KeyCode::MetaRight => mods.meta = false,
            _ => {}
        }
        mods
    }

    fn matches(binding: HotkeyBinding, active_mods: Modifiers, key: KeyCode) -> bool {
        binding.key == key && binding.modifiers == active_mods
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_combo_and_suppresses_key_repeat() {
        let mut matcher = HotkeyMatcher::new();
        let cfg = HotkeyConfig {
            record_toggle: HotkeyBinding::new(
                Modifiers {
                    ctrl: true,
                    shift: true,
                    alt: false,
                    meta: false,
                },
                KeyCode::KeyR,
            ),
            ..Default::default()
        };

        assert_eq!(
            matcher.process_event(
                &EventKind::KeyDown {
                    key: KeyCode::ControlLeft
                },
                &cfg
            ),
            None
        );
        assert_eq!(
            matcher.process_event(
                &EventKind::KeyDown {
                    key: KeyCode::ShiftLeft
                },
                &cfg
            ),
            None
        );
        // First trigger fires
        assert_eq!(
            matcher.process_event(&EventKind::KeyDown { key: KeyCode::KeyR }, &cfg),
            Some(HotkeyAction::ToggleRecord)
        );
        // Key repeat while held does NOT re-fire
        assert_eq!(
            matcher.process_event(&EventKind::KeyDown { key: KeyCode::KeyR }, &cfg),
            None
        );
        // Release & press again fires again
        assert_eq!(
            matcher.process_event(&EventKind::KeyUp { key: KeyCode::KeyR }, &cfg),
            None
        );
        assert_eq!(
            matcher.process_event(&EventKind::KeyDown { key: KeyCode::KeyR }, &cfg),
            Some(HotkeyAction::ToggleRecord)
        );
    }

    #[test]
    fn escape_always_triggers_emergency_stop() {
        let mut matcher = HotkeyMatcher::new();
        let cfg = HotkeyConfig::default();

        assert_eq!(
            matcher.process_event(
                &EventKind::KeyDown {
                    key: KeyCode::ShiftLeft
                },
                &cfg
            ),
            None
        );
        assert_eq!(
            matcher.process_event(
                &EventKind::KeyDown {
                    key: KeyCode::Escape
                },
                &cfg
            ),
            Some(HotkeyAction::EmergencyStop)
        );
    }
}
