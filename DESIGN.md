# Macro Recorder — Design Specification

## 1. Product Scope & Goals
- **Type:** Minimal, Jitbit-style mouse & keyboard record-and-replay tool for **macOS, Windows, and Linux**.
- **Stack:** Pure **Rust + `egui` (`eframe`)** compiling to a single lightweight native binary (GUI by default, CLI subcommands for headless playback).

---

## 2. Platform Backend Architecture
All OS-specific logic sits behind a clean platform trait layer (`InputRecorder`, `InputPlayer`, `HotkeyListener`, `PermissionChecker`):

| OS / Session | Capture (Record & Hotkeys) | Playback (Inject) | Notes |
|---|---|---|---|
| **macOS** | CoreGraphics `CGEventTap` | `CGEventPost` | Requires Accessibility + Input Monitoring permissions |
| **Windows** | Win32 `SetWindowsHookEx` (`WH_MOUSE_LL`, `WH_KEYBOARD_LL`) | `SendInput` | DPI-aware (`PerMonitorV2`); note UIPI for elevated windows |
| **Linux (X11)** | `XRecord` | `XTest` | Auto-selected when `DISPLAY` is active and not Wayland |
| **Linux (Wayland)** | `evdev` (`/dev/input/event*`) | `uinput` virtual device | Auto-selected on `WAYLAND_DISPLAY`; requires `input` group + udev rule |

> **Design note:** Using thin native platform modules (rather than blocking wrapper crates such as `rdev::listen`) ensures clean start/stop lifecycles, zero deadlocks with `eframe`'s main loop, and reliable emergency-stop interception.

---

## 3. Event Model & Recording Fidelity
- **Mouse movements:** Toggleable in the UI (**ON** by default).
  - When enabled, applies smart throttling (~60Hz / minimum pixel-delta threshold) to preserve smooth cursor paths and hover interactions while keeping macro files compact.
  - When disabled, records clicks, drags, and scrolls only.
- **Coordinates:**
  - **Absolute virtual-desktop coordinates** (DPI-aware, multi-monitor, supporting negative coordinates) on macOS, Windows, and X11.
  - **Relative delta events** supported as a first-class fallback for Linux Wayland `evdev`.
  - Supports Left/Right/Middle/Side mouse buttons and vertical/horizontal scroll.
- **Keyboard:** Physical `KeyDown` / `KeyUp` events using a **canonical cross-platform key enum** (USB HID / W3C `KeyboardEvent.code`-style, e.g., `KeyA`, `ControlLeft`, `MetaLeft`) to preserve exact key holds, combos, and shortcuts across OSes.
- **Stop-hotkey hygiene:** Triggering the stop-recording hotkey automatically strips that hotkey's trailing press/release events from the recorded macro.

---

## 4. Playback, Hotkeys & Safety
- **Global hotkeys:** Customizable bindings for **Record/Stop**, **Play/Pause**, and **Stop**.
- **Emergency stop:** Always-on kill switch (default `Esc`) that aborts playback immediately.
- **Stuck-key protection:** The playback engine tracks every currently pressed key and mouse button and automatically injects `Up` events for all held inputs on stop, abort, error, or panic.
- **Playback controls:**
  - Speed multiplier (e.g., `0.25x` – `10.0x`, default `1.0x`)
  - Loop count (`1..N` or `Infinite`) + optional inter-loop delay
  - Optional pre-record / pre-play countdown delay

---

## 5. UI & Window Behavior (`egui`)
- **Primary view:** Compact Jitbit-style toolbar (`Record`, `Play/Pause`, `Stop`, `Save`, `Load`, speed slider, loop count/infinite, movement-recording toggle, settings/hotkeys).
- **Collapsible event list:** Expandable panel to inspect recorded events, delete unwanted entries (e.g., stray clicks), and edit individual delays (`dt_ms`).
- **Window behavior:**
  - Optional **Always on top** toggle
  - Optional **Auto-minimize** on Record/Play
  - Live state indicator (recording dot, elapsed time, playback progress & loop counter) in both the UI and window title bar.

---

## 6. Persistence, Config & CLI Mode
- **Macro file format:** Human-readable, versioned **JSON** (`.json`):
  ```json
  {
    "version": 1,
    "metadata": {
      "created_at": "2026-12-17T17:53:39Z",
      "source_os": "macos",
      "screen_bounds": { "x": 0, "y": 0, "width": 2560, "height": 1440 }
    },
    "events": [
      { "dt_ms": 0, "kind": { "type": "MouseMoveAbs", "x": 420.0, "y": 310.0 } },
      { "dt_ms": 18, "kind": { "type": "MouseDown", "button": "Left" } },
      { "dt_ms": 65, "kind": { "type": "MouseUp", "button": "Left" } },
      { "dt_ms": 120, "kind": { "type": "KeyDown", "key": "KeyA" } },
      { "dt_ms": 50, "kind": { "type": "KeyUp", "key": "KeyA" } }
    ]
  }
  ```
- **App settings:** Persisted in the standard OS config directory (hotkeys, throttle settings, window toggles, recent files).
- **CLI mode (same binary):**
  - No arguments → launches GUI.
  - `macro-recorder play <file.json> [--speed 2.0] [--loops 5|inf] [--loop-delay-ms 500]` → headless playback with `Esc` / `Ctrl+C` emergency stop and stuck-key cleanup.

---

## 7. Permissions Onboarding & CI/CD
- **In-app permission checks:**
  - **macOS:** Detects missing Accessibility / Input Monitoring permissions on startup with one-click deep links to System Settings.
  - **Linux (Wayland):** Checks `/dev/input` & `/dev/uinput` read/write access and displays exact `usermod` + `udev` rule instructions if missing.
  - **Windows:** Displays a non-blocking tip regarding elevated/admin windows (UIPI) when needed.
- **Cross-platform builds:** GitHub Actions matrix building release artifacts for `macos-aarch64` / `macos-x86_64`, `linux-x86_64` (X11 + Wayland features enabled), and `windows-x86_64`.

---

## 8. Proposed Workspace Layout
```text
macro-recorder/
├── Cargo.toml
├── .github/workflows/ci.yml        # Cross-platform build + test + release matrix
└── src/
    ├── main.rs                     # CLI vs GUI entrypoint
    ├── model/                      # MacroFile, MacroEvent, KeyCode, MouseButton, serde
    ├── engine/                     # Recorder (throttler, hotkey filter), Player (timing, stuck-key guard), StateMachine
    ├── platform/
    │   ├── mod.rs                  # PlatformBackend traits + runtime selection
    │   ├── macos.rs                # CGEventTap + CGEventPost + permission checks
    │   ├── windows.rs              # SetWindowsHookEx + SendInput + DPI awareness
    │   ├── linux_x11.rs            # XRecord + XTest
    │   └── linux_wayland.rs        # evdev + uinput + permission diagnostics
    ├── config.rs                   # Persistent user settings & custom hotkeys
    └── ui/                         # egui app, toolbar, collapsible event editor, settings & permissions dialogs
```
