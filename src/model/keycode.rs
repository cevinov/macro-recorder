use serde::{Deserialize, Serialize};
use std::fmt;

/// Canonical cross-platform physical key identifier (modeled on USB HID / W3C KeyboardEvent.code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    // Letters
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,

    // Top-row digits
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,

    // Function keys
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,

    // Control & whitespace
    Escape,
    Tab,
    CapsLock,
    Space,
    Enter,
    Backspace,

    // Modifiers
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    MetaLeft,
    MetaRight,

    // Punctuation & symbols
    Backquote,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,

    // Navigation
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,

    // Numpad
    NumLock,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadDecimal,
    NumpadEnter,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,

    // Misc
    PrintScreen,
    ScrollLock,
    Pause,

    /// Fallback for unmapped OS-specific hardware keycodes.
    Unknown(u32),
}

impl KeyCode {
    pub fn is_modifier(self) -> bool {
        matches!(
            self,
            KeyCode::ShiftLeft
                | KeyCode::ShiftRight
                | KeyCode::ControlLeft
                | KeyCode::ControlRight
                | KeyCode::AltLeft
                | KeyCode::AltRight
                | KeyCode::MetaLeft
                | KeyCode::MetaRight
        )
    }

    /// Convert macOS virtual keycode (Carbon/HIToolbox `kVK_*`) to canonical `KeyCode`.
    #[allow(dead_code)]
    pub fn from_macos_keycode(code: u16) -> Self {
        match code {
            0x00 => Self::KeyA,
            0x0B => Self::KeyB,
            0x08 => Self::KeyC,
            0x02 => Self::KeyD,
            0x0E => Self::KeyE,
            0x03 => Self::KeyF,
            0x05 => Self::KeyG,
            0x04 => Self::KeyH,
            0x22 => Self::KeyI,
            0x26 => Self::KeyJ,
            0x28 => Self::KeyK,
            0x25 => Self::KeyL,
            0x2E => Self::KeyM,
            0x2D => Self::KeyN,
            0x1F => Self::KeyO,
            0x23 => Self::KeyP,
            0x0C => Self::KeyQ,
            0x0F => Self::KeyR,
            0x01 => Self::KeyS,
            0x11 => Self::KeyT,
            0x20 => Self::KeyU,
            0x09 => Self::KeyV,
            0x0D => Self::KeyW,
            0x07 => Self::KeyX,
            0x10 => Self::KeyY,
            0x06 => Self::KeyZ,

            0x1D => Self::Digit0,
            0x12 => Self::Digit1,
            0x13 => Self::Digit2,
            0x14 => Self::Digit3,
            0x15 => Self::Digit4,
            0x17 => Self::Digit5,
            0x16 => Self::Digit6,
            0x1A => Self::Digit7,
            0x1C => Self::Digit8,
            0x19 => Self::Digit9,

            0x7A => Self::F1,
            0x78 => Self::F2,
            0x63 => Self::F3,
            0x76 => Self::F4,
            0x60 => Self::F5,
            0x61 => Self::F6,
            0x62 => Self::F7,
            0x64 => Self::F8,
            0x65 => Self::F9,
            0x6D => Self::F10,
            0x67 => Self::F11,
            0x6F => Self::F12,

            0x35 => Self::Escape,
            0x30 => Self::Tab,
            0x39 => Self::CapsLock,
            0x31 => Self::Space,
            0x24 => Self::Enter,
            0x33 => Self::Backspace,

            0x38 => Self::ShiftLeft,
            0x3C => Self::ShiftRight,
            0x3B => Self::ControlLeft,
            0x3E => Self::ControlRight,
            0x3A => Self::AltLeft,
            0x3D => Self::AltRight,
            0x37 => Self::MetaLeft,
            0x36 => Self::MetaRight,

            0x32 => Self::Backquote,
            0x1B => Self::Minus,
            0x18 => Self::Equal,
            0x21 => Self::BracketLeft,
            0x1E => Self::BracketRight,
            0x2A => Self::Backslash,
            0x29 => Self::Semicolon,
            0x27 => Self::Quote,
            0x2B => Self::Comma,
            0x2F => Self::Period,
            0x2C => Self::Slash,

            0x72 => Self::Insert,
            0x75 => Self::Delete,
            0x73 => Self::Home,
            0x77 => Self::End,
            0x74 => Self::PageUp,
            0x79 => Self::PageDown,
            0x7E => Self::ArrowUp,
            0x7D => Self::ArrowDown,
            0x7B => Self::ArrowLeft,
            0x7C => Self::ArrowRight,

            0x47 => Self::NumLock,
            0x52 => Self::Numpad0,
            0x53 => Self::Numpad1,
            0x54 => Self::Numpad2,
            0x55 => Self::Numpad3,
            0x56 => Self::Numpad4,
            0x57 => Self::Numpad5,
            0x58 => Self::Numpad6,
            0x59 => Self::Numpad7,
            0x5B => Self::Numpad8,
            0x5C => Self::Numpad9,
            0x41 => Self::NumpadDecimal,
            0x4C => Self::NumpadEnter,
            0x45 => Self::NumpadAdd,
            0x4E => Self::NumpadSubtract,
            0x43 => Self::NumpadMultiply,
            0x4B => Self::NumpadDivide,

            0x69 => Self::PrintScreen,
            0x6B => Self::ScrollLock,
            0x71 => Self::Pause,

            other => Self::Unknown(other as u32),
        }
    }

    /// Convert canonical `KeyCode` to macOS virtual keycode (`kVK_*`).
    #[allow(dead_code)]
    pub fn to_macos_keycode(self) -> Option<u16> {
        let code = match self {
            Self::KeyA => 0x00,
            Self::KeyB => 0x0B,
            Self::KeyC => 0x08,
            Self::KeyD => 0x02,
            Self::KeyE => 0x0E,
            Self::KeyF => 0x03,
            Self::KeyG => 0x05,
            Self::KeyH => 0x04,
            Self::KeyI => 0x22,
            Self::KeyJ => 0x26,
            Self::KeyK => 0x28,
            Self::KeyL => 0x25,
            Self::KeyM => 0x2E,
            Self::KeyN => 0x2D,
            Self::KeyO => 0x1F,
            Self::KeyP => 0x23,
            Self::KeyQ => 0x0C,
            Self::KeyR => 0x0F,
            Self::KeyS => 0x01,
            Self::KeyT => 0x11,
            Self::KeyU => 0x20,
            Self::KeyV => 0x09,
            Self::KeyW => 0x0D,
            Self::KeyX => 0x07,
            Self::KeyY => 0x10,
            Self::KeyZ => 0x06,

            Self::Digit0 => 0x1D,
            Self::Digit1 => 0x12,
            Self::Digit2 => 0x13,
            Self::Digit3 => 0x14,
            Self::Digit4 => 0x15,
            Self::Digit5 => 0x17,
            Self::Digit6 => 0x16,
            Self::Digit7 => 0x1A,
            Self::Digit8 => 0x1C,
            Self::Digit9 => 0x19,

            Self::F1 => 0x7A,
            Self::F2 => 0x78,
            Self::F3 => 0x63,
            Self::F4 => 0x76,
            Self::F5 => 0x60,
            Self::F6 => 0x61,
            Self::F7 => 0x62,
            Self::F8 => 0x64,
            Self::F9 => 0x65,
            Self::F10 => 0x6D,
            Self::F11 => 0x67,
            Self::F12 => 0x6F,

            Self::Escape => 0x35,
            Self::Tab => 0x30,
            Self::CapsLock => 0x39,
            Self::Space => 0x31,
            Self::Enter => 0x24,
            Self::Backspace => 0x33,

            Self::ShiftLeft => 0x38,
            Self::ShiftRight => 0x3C,
            Self::ControlLeft => 0x3B,
            Self::ControlRight => 0x3E,
            Self::AltLeft => 0x3A,
            Self::AltRight => 0x3D,
            Self::MetaLeft => 0x37,
            Self::MetaRight => 0x36,

            Self::Backquote => 0x32,
            Self::Minus => 0x1B,
            Self::Equal => 0x18,
            Self::BracketLeft => 0x21,
            Self::BracketRight => 0x1E,
            Self::Backslash => 0x2A,
            Self::Semicolon => 0x29,
            Self::Quote => 0x27,
            Self::Comma => 0x2B,
            Self::Period => 0x2F,
            Self::Slash => 0x2C,

            Self::Insert => 0x72,
            Self::Delete => 0x75,
            Self::Home => 0x73,
            Self::End => 0x77,
            Self::PageUp => 0x74,
            Self::PageDown => 0x79,
            Self::ArrowUp => 0x7E,
            Self::ArrowDown => 0x7D,
            Self::ArrowLeft => 0x7B,
            Self::ArrowRight => 0x7C,

            Self::NumLock => 0x47,
            Self::Numpad0 => 0x52,
            Self::Numpad1 => 0x53,
            Self::Numpad2 => 0x54,
            Self::Numpad3 => 0x55,
            Self::Numpad4 => 0x56,
            Self::Numpad5 => 0x57,
            Self::Numpad6 => 0x58,
            Self::Numpad7 => 0x59,
            Self::Numpad8 => 0x5B,
            Self::Numpad9 => 0x5C,
            Self::NumpadDecimal => 0x41,
            Self::NumpadEnter => 0x4C,
            Self::NumpadAdd => 0x45,
            Self::NumpadSubtract => 0x4E,
            Self::NumpadMultiply => 0x43,
            Self::NumpadDivide => 0x4B,

            Self::PrintScreen => 0x69,
            Self::ScrollLock => 0x6B,
            Self::Pause => 0x71,

            Self::Unknown(raw) => u16::try_from(raw).ok()?,
        };
        Some(code)
    }

    /// Convert Linux evdev key code (`KEY_*` from `<linux/input-event-codes.h>`) to canonical `KeyCode`.
    #[allow(dead_code)]
    pub fn from_evdev_code(code: u16) -> Self {
        match code {
            1 => Self::Escape,
            2 => Self::Digit1,
            3 => Self::Digit2,
            4 => Self::Digit3,
            5 => Self::Digit4,
            6 => Self::Digit5,
            7 => Self::Digit6,
            8 => Self::Digit7,
            9 => Self::Digit8,
            10 => Self::Digit9,
            11 => Self::Digit0,
            12 => Self::Minus,
            13 => Self::Equal,
            14 => Self::Backspace,
            15 => Self::Tab,
            16 => Self::KeyQ,
            17 => Self::KeyW,
            18 => Self::KeyE,
            19 => Self::KeyR,
            20 => Self::KeyT,
            21 => Self::KeyY,
            22 => Self::KeyU,
            23 => Self::KeyI,
            24 => Self::KeyO,
            25 => Self::KeyP,
            26 => Self::BracketLeft,
            27 => Self::BracketRight,
            28 => Self::Enter,
            29 => Self::ControlLeft,
            30 => Self::KeyA,
            31 => Self::KeyS,
            32 => Self::KeyD,
            33 => Self::KeyF,
            34 => Self::KeyG,
            35 => Self::KeyH,
            36 => Self::KeyJ,
            37 => Self::KeyK,
            38 => Self::KeyL,
            39 => Self::Semicolon,
            40 => Self::Quote,
            41 => Self::Backquote,
            42 => Self::ShiftLeft,
            43 => Self::Backslash,
            44 => Self::KeyZ,
            45 => Self::KeyX,
            46 => Self::KeyC,
            47 => Self::KeyV,
            48 => Self::KeyB,
            49 => Self::KeyN,
            50 => Self::KeyM,
            51 => Self::Comma,
            52 => Self::Period,
            53 => Self::Slash,
            54 => Self::ShiftRight,
            55 => Self::NumpadMultiply,
            56 => Self::AltLeft,
            57 => Self::Space,
            58 => Self::CapsLock,
            59 => Self::F1,
            60 => Self::F2,
            61 => Self::F3,
            62 => Self::F4,
            63 => Self::F5,
            64 => Self::F6,
            65 => Self::F7,
            66 => Self::F8,
            67 => Self::F9,
            68 => Self::F10,
            69 => Self::NumLock,
            70 => Self::ScrollLock,
            71 => Self::Numpad7,
            72 => Self::Numpad8,
            73 => Self::Numpad9,
            74 => Self::NumpadSubtract,
            75 => Self::Numpad4,
            76 => Self::Numpad5,
            77 => Self::Numpad6,
            78 => Self::NumpadAdd,
            79 => Self::Numpad1,
            80 => Self::Numpad2,
            81 => Self::Numpad3,
            82 => Self::Numpad0,
            83 => Self::NumpadDecimal,
            87 => Self::F11,
            88 => Self::F12,
            96 => Self::NumpadEnter,
            97 => Self::ControlRight,
            98 => Self::NumpadDivide,
            99 => Self::PrintScreen,
            100 => Self::AltRight,
            102 => Self::Home,
            103 => Self::ArrowUp,
            104 => Self::PageUp,
            105 => Self::ArrowLeft,
            106 => Self::ArrowRight,
            107 => Self::End,
            108 => Self::ArrowDown,
            109 => Self::PageDown,
            110 => Self::Insert,
            111 => Self::Delete,
            119 => Self::Pause,
            125 => Self::MetaLeft,
            126 => Self::MetaRight,
            other => Self::Unknown(other as u32),
        }
    }

    /// Convert canonical `KeyCode` to Linux evdev key code (`KEY_*`).
    #[allow(dead_code)]
    pub fn to_evdev_code(self) -> Option<u16> {
        let code = match self {
            Self::Escape => 1,
            Self::Digit1 => 2,
            Self::Digit2 => 3,
            Self::Digit3 => 4,
            Self::Digit4 => 5,
            Self::Digit5 => 6,
            Self::Digit6 => 7,
            Self::Digit7 => 8,
            Self::Digit8 => 9,
            Self::Digit9 => 10,
            Self::Digit0 => 11,
            Self::Minus => 12,
            Self::Equal => 13,
            Self::Backspace => 14,
            Self::Tab => 15,
            Self::KeyQ => 16,
            Self::KeyW => 17,
            Self::KeyE => 18,
            Self::KeyR => 19,
            Self::KeyT => 20,
            Self::KeyY => 21,
            Self::KeyU => 22,
            Self::KeyI => 23,
            Self::KeyO => 24,
            Self::KeyP => 25,
            Self::BracketLeft => 26,
            Self::BracketRight => 27,
            Self::Enter => 28,
            Self::ControlLeft => 29,
            Self::KeyA => 30,
            Self::KeyS => 31,
            Self::KeyD => 32,
            Self::KeyF => 33,
            Self::KeyG => 34,
            Self::KeyH => 35,
            Self::KeyJ => 36,
            Self::KeyK => 37,
            Self::KeyL => 38,
            Self::Semicolon => 39,
            Self::Quote => 40,
            Self::Backquote => 41,
            Self::ShiftLeft => 42,
            Self::Backslash => 43,
            Self::KeyZ => 44,
            Self::KeyX => 45,
            Self::KeyC => 46,
            Self::KeyV => 47,
            Self::KeyB => 48,
            Self::KeyN => 49,
            Self::KeyM => 50,
            Self::Comma => 51,
            Self::Period => 52,
            Self::Slash => 53,
            Self::ShiftRight => 54,
            Self::NumpadMultiply => 55,
            Self::AltLeft => 56,
            Self::Space => 57,
            Self::CapsLock => 58,
            Self::F1 => 59,
            Self::F2 => 60,
            Self::F3 => 61,
            Self::F4 => 62,
            Self::F5 => 63,
            Self::F6 => 64,
            Self::F7 => 65,
            Self::F8 => 66,
            Self::F9 => 67,
            Self::F10 => 68,
            Self::NumLock => 69,
            Self::ScrollLock => 70,
            Self::Numpad7 => 71,
            Self::Numpad8 => 72,
            Self::Numpad9 => 73,
            Self::NumpadSubtract => 74,
            Self::Numpad4 => 75,
            Self::Numpad5 => 76,
            Self::Numpad6 => 77,
            Self::NumpadAdd => 78,
            Self::Numpad1 => 79,
            Self::Numpad2 => 80,
            Self::Numpad3 => 81,
            Self::Numpad0 => 82,
            Self::NumpadDecimal => 83,
            Self::F11 => 87,
            Self::F12 => 88,
            Self::NumpadEnter => 96,
            Self::ControlRight => 97,
            Self::NumpadDivide => 98,
            Self::PrintScreen => 99,
            Self::AltRight => 100,
            Self::Home => 102,
            Self::ArrowUp => 103,
            Self::PageUp => 104,
            Self::ArrowLeft => 105,
            Self::ArrowRight => 106,
            Self::End => 107,
            Self::ArrowDown => 108,
            Self::PageDown => 109,
            Self::Insert => 110,
            Self::Delete => 111,
            Self::Pause => 119,
            Self::MetaLeft => 125,
            Self::MetaRight => 126,
            Self::Unknown(raw) => u16::try_from(raw).ok()?,
        };
        Some(code)
    }

    /// Standard X11 evdev-based keycode (`evdev_code + 8`).
    #[allow(dead_code)]
    pub fn from_x11_keycode(code: u8) -> Self {
        if code >= 8 {
            Self::from_evdev_code((code - 8) as u16)
        } else {
            Self::Unknown(code as u32)
        }
    }

    /// Standard X11 evdev-based keycode (`evdev_code + 8`).
    #[allow(dead_code)]
    pub fn to_x11_keycode(self) -> Option<u8> {
        let evdev = self.to_evdev_code()?;
        u8::try_from(evdev + 8).ok()
    }

    /// Convert Windows hardware scan code (+ extended flag) to canonical `KeyCode`.
    #[allow(dead_code)]
    pub fn from_windows_scancode(scan: u16, extended: bool) -> Self {
        match (scan, extended) {
            (0x01, false) => Self::Escape,
            (0x02, false) => Self::Digit1,
            (0x03, false) => Self::Digit2,
            (0x04, false) => Self::Digit3,
            (0x05, false) => Self::Digit4,
            (0x06, false) => Self::Digit5,
            (0x07, false) => Self::Digit6,
            (0x08, false) => Self::Digit7,
            (0x09, false) => Self::Digit8,
            (0x0A, false) => Self::Digit9,
            (0x0B, false) => Self::Digit0,
            (0x0C, false) => Self::Minus,
            (0x0D, false) => Self::Equal,
            (0x0E, false) => Self::Backspace,
            (0x0F, false) => Self::Tab,
            (0x10, false) => Self::KeyQ,
            (0x11, false) => Self::KeyW,
            (0x12, false) => Self::KeyE,
            (0x13, false) => Self::KeyR,
            (0x14, false) => Self::KeyT,
            (0x15, false) => Self::KeyY,
            (0x16, false) => Self::KeyU,
            (0x17, false) => Self::KeyI,
            (0x18, false) => Self::KeyO,
            (0x19, false) => Self::KeyP,
            (0x1A, false) => Self::BracketLeft,
            (0x1B, false) => Self::BracketRight,
            (0x1C, false) => Self::Enter,
            (0x1C, true) => Self::NumpadEnter,
            (0x1D, false) => Self::ControlLeft,
            (0x1D, true) => Self::ControlRight,
            (0x1E, false) => Self::KeyA,
            (0x1F, false) => Self::KeyS,
            (0x20, false) => Self::KeyD,
            (0x21, false) => Self::KeyF,
            (0x22, false) => Self::KeyG,
            (0x23, false) => Self::KeyH,
            (0x24, false) => Self::KeyJ,
            (0x25, false) => Self::KeyK,
            (0x26, false) => Self::KeyL,
            (0x27, false) => Self::Semicolon,
            (0x28, false) => Self::Quote,
            (0x29, false) => Self::Backquote,
            (0x2A, false) => Self::ShiftLeft,
            (0x2B, false) => Self::Backslash,
            (0x2C, false) => Self::KeyZ,
            (0x2D, false) => Self::KeyX,
            (0x2E, false) => Self::KeyC,
            (0x2F, false) => Self::KeyV,
            (0x30, false) => Self::KeyB,
            (0x31, false) => Self::KeyN,
            (0x32, false) => Self::KeyM,
            (0x33, false) => Self::Comma,
            (0x34, false) => Self::Period,
            (0x35, false) => Self::Slash,
            (0x35, true) => Self::NumpadDivide,
            (0x36, false) => Self::ShiftRight,
            (0x37, false) => Self::NumpadMultiply,
            (0x37, true) => Self::PrintScreen,
            (0x38, false) => Self::AltLeft,
            (0x38, true) => Self::AltRight,
            (0x39, false) => Self::Space,
            (0x3A, false) => Self::CapsLock,
            (0x3B, false) => Self::F1,
            (0x3C, false) => Self::F2,
            (0x3D, false) => Self::F3,
            (0x3E, false) => Self::F4,
            (0x3F, false) => Self::F5,
            (0x40, false) => Self::F6,
            (0x41, false) => Self::F7,
            (0x42, false) => Self::F8,
            (0x43, false) => Self::F9,
            (0x44, false) => Self::F10,
            (0x45, true) => Self::NumLock,
            (0x45, false) => Self::Pause,
            (0x46, false) => Self::ScrollLock,
            (0x47, false) => Self::Numpad7,
            (0x47, true) => Self::Home,
            (0x48, false) => Self::Numpad8,
            (0x48, true) => Self::ArrowUp,
            (0x49, false) => Self::Numpad9,
            (0x49, true) => Self::PageUp,
            (0x4A, false) => Self::NumpadSubtract,
            (0x4B, false) => Self::Numpad4,
            (0x4B, true) => Self::ArrowLeft,
            (0x4C, false) => Self::Numpad5,
            (0x4D, false) => Self::Numpad6,
            (0x4D, true) => Self::ArrowRight,
            (0x4E, false) => Self::NumpadAdd,
            (0x4F, false) => Self::Numpad1,
            (0x4F, true) => Self::End,
            (0x50, false) => Self::Numpad2,
            (0x50, true) => Self::ArrowDown,
            (0x51, false) => Self::Numpad3,
            (0x51, true) => Self::PageDown,
            (0x52, false) => Self::Numpad0,
            (0x52, true) => Self::Insert,
            (0x53, false) => Self::NumpadDecimal,
            (0x53, true) => Self::Delete,
            (0x57, false) => Self::F11,
            (0x58, false) => Self::F12,
            (0x5B, true) => Self::MetaLeft,
            (0x5C, true) => Self::MetaRight,
            (other, _) => Self::Unknown(other as u32),
        }
    }

    /// Convert canonical `KeyCode` to Windows hardware `(scan_code, extended)`.
    #[allow(dead_code)]
    pub fn to_windows_scancode(self) -> Option<(u16, bool)> {
        let pair = match self {
            Self::Escape => (0x01, false),
            Self::Digit1 => (0x02, false),
            Self::Digit2 => (0x03, false),
            Self::Digit3 => (0x04, false),
            Self::Digit4 => (0x05, false),
            Self::Digit5 => (0x06, false),
            Self::Digit6 => (0x07, false),
            Self::Digit7 => (0x08, false),
            Self::Digit8 => (0x09, false),
            Self::Digit9 => (0x0A, false),
            Self::Digit0 => (0x0B, false),
            Self::Minus => (0x0C, false),
            Self::Equal => (0x0D, false),
            Self::Backspace => (0x0E, false),
            Self::Tab => (0x0F, false),
            Self::KeyQ => (0x10, false),
            Self::KeyW => (0x11, false),
            Self::KeyE => (0x12, false),
            Self::KeyR => (0x13, false),
            Self::KeyT => (0x14, false),
            Self::KeyY => (0x15, false),
            Self::KeyU => (0x16, false),
            Self::KeyI => (0x17, false),
            Self::KeyO => (0x18, false),
            Self::KeyP => (0x19, false),
            Self::BracketLeft => (0x1A, false),
            Self::BracketRight => (0x1B, false),
            Self::Enter => (0x1C, false),
            Self::NumpadEnter => (0x1C, true),
            Self::ControlLeft => (0x1D, false),
            Self::ControlRight => (0x1D, true),
            Self::KeyA => (0x1E, false),
            Self::KeyS => (0x1F, false),
            Self::KeyD => (0x20, false),
            Self::KeyF => (0x21, false),
            Self::KeyG => (0x22, false),
            Self::KeyH => (0x23, false),
            Self::KeyJ => (0x24, false),
            Self::KeyK => (0x25, false),
            Self::KeyL => (0x26, false),
            Self::Semicolon => (0x27, false),
            Self::Quote => (0x28, false),
            Self::Backquote => (0x29, false),
            Self::ShiftLeft => (0x2A, false),
            Self::Backslash => (0x2B, false),
            Self::KeyZ => (0x2C, false),
            Self::KeyX => (0x2D, false),
            Self::KeyC => (0x2E, false),
            Self::KeyV => (0x2F, false),
            Self::KeyB => (0x30, false),
            Self::KeyN => (0x31, false),
            Self::KeyM => (0x32, false),
            Self::Comma => (0x33, false),
            Self::Period => (0x34, false),
            Self::Slash => (0x35, false),
            Self::NumpadDivide => (0x35, true),
            Self::ShiftRight => (0x36, false),
            Self::NumpadMultiply => (0x37, false),
            Self::PrintScreen => (0x37, true),
            Self::AltLeft => (0x38, false),
            Self::AltRight => (0x38, true),
            Self::Space => (0x39, false),
            Self::CapsLock => (0x3A, false),
            Self::F1 => (0x3B, false),
            Self::F2 => (0x3C, false),
            Self::F3 => (0x3D, false),
            Self::F4 => (0x3E, false),
            Self::F5 => (0x3F, false),
            Self::F6 => (0x40, false),
            Self::F7 => (0x41, false),
            Self::F8 => (0x42, false),
            Self::F9 => (0x43, false),
            Self::F10 => (0x44, false),
            Self::NumLock => (0x45, true),
            Self::Pause => (0x45, false),
            Self::ScrollLock => (0x46, false),
            Self::Numpad7 => (0x47, false),
            Self::Home => (0x47, true),
            Self::Numpad8 => (0x48, false),
            Self::ArrowUp => (0x48, true),
            Self::Numpad9 => (0x49, false),
            Self::PageUp => (0x49, true),
            Self::NumpadSubtract => (0x4A, false),
            Self::Numpad4 => (0x4B, false),
            Self::ArrowLeft => (0x4B, true),
            Self::Numpad5 => (0x4C, false),
            Self::Numpad6 => (0x4D, false),
            Self::ArrowRight => (0x4D, true),
            Self::NumpadAdd => (0x4E, false),
            Self::Numpad1 => (0x4F, false),
            Self::End => (0x4F, true),
            Self::Numpad2 => (0x50, false),
            Self::ArrowDown => (0x50, true),
            Self::Numpad3 => (0x51, false),
            Self::PageDown => (0x51, true),
            Self::Numpad0 => (0x52, false),
            Self::Insert => (0x52, true),
            Self::NumpadDecimal => (0x53, false),
            Self::Delete => (0x53, true),
            Self::F11 => (0x57, false),
            Self::F12 => (0x58, false),
            Self::MetaLeft => (0x5B, true),
            Self::MetaRight => (0x5C, true),
            Self::Unknown(raw) => (u16::try_from(raw).ok()?, false),
        };
        Some(pair)
    }

    /// All well-known canonical keys (used for uinput virtual device registration & tests).
    #[allow(dead_code)]
    pub fn all_known() -> &'static [KeyCode] {
        use KeyCode::*;
        &[
            KeyA,
            KeyB,
            KeyC,
            KeyD,
            KeyE,
            KeyF,
            KeyG,
            KeyH,
            KeyI,
            KeyJ,
            KeyK,
            KeyL,
            KeyM,
            KeyN,
            KeyO,
            KeyP,
            KeyQ,
            KeyR,
            KeyS,
            KeyT,
            KeyU,
            KeyV,
            KeyW,
            KeyX,
            KeyY,
            KeyZ,
            Digit0,
            Digit1,
            Digit2,
            Digit3,
            Digit4,
            Digit5,
            Digit6,
            Digit7,
            Digit8,
            Digit9,
            F1,
            F2,
            F3,
            F4,
            F5,
            F6,
            F7,
            F8,
            F9,
            F10,
            F11,
            F12,
            Escape,
            Tab,
            CapsLock,
            Space,
            Enter,
            Backspace,
            ShiftLeft,
            ShiftRight,
            ControlLeft,
            ControlRight,
            AltLeft,
            AltRight,
            MetaLeft,
            MetaRight,
            Backquote,
            Minus,
            Equal,
            BracketLeft,
            BracketRight,
            Backslash,
            Semicolon,
            Quote,
            Comma,
            Period,
            Slash,
            Insert,
            Delete,
            Home,
            End,
            PageUp,
            PageDown,
            ArrowUp,
            ArrowDown,
            ArrowLeft,
            ArrowRight,
            NumLock,
            Numpad0,
            Numpad1,
            Numpad2,
            Numpad3,
            Numpad4,
            Numpad5,
            Numpad6,
            Numpad7,
            Numpad8,
            Numpad9,
            NumpadDecimal,
            NumpadEnter,
            NumpadAdd,
            NumpadSubtract,
            NumpadMultiply,
            NumpadDivide,
            PrintScreen,
            ScrollLock,
            Pause,
        ]
    }
}

impl fmt::Display for KeyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyA => write!(f, "A"),
            Self::KeyB => write!(f, "B"),
            Self::KeyC => write!(f, "C"),
            Self::KeyD => write!(f, "D"),
            Self::KeyE => write!(f, "E"),
            Self::KeyF => write!(f, "F"),
            Self::KeyG => write!(f, "G"),
            Self::KeyH => write!(f, "H"),
            Self::KeyI => write!(f, "I"),
            Self::KeyJ => write!(f, "J"),
            Self::KeyK => write!(f, "K"),
            Self::KeyL => write!(f, "L"),
            Self::KeyM => write!(f, "M"),
            Self::KeyN => write!(f, "N"),
            Self::KeyO => write!(f, "O"),
            Self::KeyP => write!(f, "P"),
            Self::KeyQ => write!(f, "Q"),
            Self::KeyR => write!(f, "R"),
            Self::KeyS => write!(f, "S"),
            Self::KeyT => write!(f, "T"),
            Self::KeyU => write!(f, "U"),
            Self::KeyV => write!(f, "V"),
            Self::KeyW => write!(f, "W"),
            Self::KeyX => write!(f, "X"),
            Self::KeyY => write!(f, "Y"),
            Self::KeyZ => write!(f, "Z"),
            Self::Digit0 => write!(f, "0"),
            Self::Digit1 => write!(f, "1"),
            Self::Digit2 => write!(f, "2"),
            Self::Digit3 => write!(f, "3"),
            Self::Digit4 => write!(f, "4"),
            Self::Digit5 => write!(f, "5"),
            Self::Digit6 => write!(f, "6"),
            Self::Digit7 => write!(f, "7"),
            Self::Digit8 => write!(f, "8"),
            Self::Digit9 => write!(f, "9"),
            Self::Escape => write!(f, "Esc"),
            Self::ShiftLeft => write!(f, "LShift"),
            Self::ShiftRight => write!(f, "RShift"),
            Self::ControlLeft => write!(f, "LCtrl"),
            Self::ControlRight => write!(f, "RCtrl"),
            Self::AltLeft => write!(f, "LAlt"),
            Self::AltRight => write!(f, "RAlt"),
            Self::MetaLeft => write!(f, "LMeta"),
            Self::MetaRight => write!(f, "RMeta"),
            Self::ArrowUp => write!(f, "Up"),
            Self::ArrowDown => write!(f, "Down"),
            Self::ArrowLeft => write!(f, "Left"),
            Self::ArrowRight => write!(f, "Right"),
            Self::Unknown(c) => write!(f, "Key(0x{c:X})"),
            other => write!(f, "{other:?}"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn matches_key(&self, key: KeyCode) -> bool {
        match key {
            KeyCode::ControlLeft | KeyCode::ControlRight => self.ctrl,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift,
            KeyCode::AltLeft | KeyCode::AltRight => self.alt,
            KeyCode::MetaLeft | KeyCode::MetaRight => self.meta,
            _ => false,
        }
    }
}

/// Customizable global hotkey combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub modifiers: Modifiers,
    pub key: KeyCode,
}

impl HotkeyBinding {
    pub fn simple(key: KeyCode) -> Self {
        Self {
            modifiers: Modifiers::none(),
            key,
        }
    }

    pub fn new(modifiers: Modifiers, key: KeyCode) -> Self {
        Self { modifiers, key }
    }

    /// Returns true if `key` is either the trigger key or one of the binding's required modifiers.
    pub fn involves_key(&self, key: KeyCode) -> bool {
        self.key == key || self.modifiers.matches_key(key)
    }
}

impl fmt::Display for HotkeyBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<&str> = Vec::new();
        if self.modifiers.ctrl {
            parts.push("Ctrl");
        }
        if self.modifiers.shift {
            parts.push("Shift");
        }
        if self.modifiers.alt {
            parts.push("Alt");
        }
        if self.modifiers.meta {
            #[cfg(target_os = "macos")]
            parts.push("Cmd");
            #[cfg(not(target_os = "macos"))]
            parts.push("Meta");
        }
        for p in parts {
            write!(f, "{p}+")?;
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycode_roundtrips_all_platforms() {
        for &key in KeyCode::all_known() {
            let mac = key.to_macos_keycode().expect("macOS keycode");
            assert_eq!(
                KeyCode::from_macos_keycode(mac),
                key,
                "macOS mismatch for {key:?}"
            );

            let ev = key.to_evdev_code().expect("evdev code");
            assert_eq!(
                KeyCode::from_evdev_code(ev),
                key,
                "evdev mismatch for {key:?}"
            );

            let x11 = key.to_x11_keycode().expect("X11 code");
            assert_eq!(
                KeyCode::from_x11_keycode(x11),
                key,
                "X11 mismatch for {key:?}"
            );

            let (scan, ext) = key.to_windows_scancode().expect("Windows scancode");
            assert_eq!(
                KeyCode::from_windows_scancode(scan, ext),
                key,
                "Windows mismatch for {key:?}"
            );
        }
    }

    #[test]
    fn hotkey_display_formats_cleanly() {
        let hk = HotkeyBinding::new(
            Modifiers {
                ctrl: true,
                shift: true,
                alt: false,
                meta: false,
            },
            KeyCode::F9,
        );
        assert_eq!(hk.to_string(), "Ctrl+Shift+F9");
        assert_eq!(HotkeyBinding::simple(KeyCode::F10).to_string(), "F10");
    }
}
