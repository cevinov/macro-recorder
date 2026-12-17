# Maintenance & Feature Development Guide

This document captures the core invariants, OS-specific gotchas, and extension patterns for maintaining and adding features to **Macro Recorder**.

---

## 1. Architecture & Layer Boundaries

Keep strict separation between the four layers so core logic remains fast, deterministic, and testable without OS hooks:

```text
src/
├── model/          Pure data & serialization (NO OS imports, NO UI imports)
├── config.rs       User preferences persistence (serde_json + OS config dir)
├── engine/         State machine, hotkey matching, throttling, playback timing
│                   (talks ONLY to PlatformBackend traits)
├── platform/       Thin OS bindings (macOS, Windows, Linux X11, Linux Wayland)
│                   + MockPlatformBackend for tests
└── ui/ + main.rs   egui presentation layer + clap CLI subcommands
```

**Rule of thumb:** Never import `eframe`/`egui` inside `model/`, `engine/`, or `platform/`, and never call raw OS APIs inside `engine/` or `ui/`.

---

## 2. Critical Invariants (Do Not Break)

### A. Self-Event Filtering (Anti-Feedback Loop)
The global OS input listener stays active during playback (so `Esc` and `Play/Pause`/`Stop` hotkeys work immediately). Every backend **must** prevent our own injected playback events from looping back into the listener:
- **macOS ([macos.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/macos.rs)):** Stamps `kCGEventSourceUserData = INJECTED_EVENT_MAGIC` (`0x4D41_4352`) on every posted `CGEvent` and drops matching events in `event_tap_callback`.
- **Windows ([windows.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/windows.rs)):** Stamps `dwExtraInfo = INJECTED_EVENT_MAGIC` on `MOUSEINPUT` / `KEYBDINPUT` and ignores matching events in `WH_MOUSE_LL` / `WH_KEYBOARD_LL`.
- **Linux X11 ([linux_x11.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/linux_x11.rs)):** `XTest` has no custom metadata tag, so `LinuxX11Backend` tracks recently injected `(keycode, is_down)` pairs in a short 150ms queue and suppresses matching echoes in `XRecord` while still allowing physical user `Esc`/hotkeys.
- **Linux Wayland ([linux_wayland.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/linux_wayland.rs)):** Names the virtual uinput device `"macro-recorder-virtual"` and skips it when enumerating `/dev/input/event*`.

### B. Stuck-Key Protection (`ActiveInputGuard`)
All playback injection **must** go through `ActiveInputGuard` in [src/engine/player.rs](file:///Users/ccvn03/Repo/macro-recorder/src/engine/player.rs). It tracks every pressed `KeyCode` and `MouseButton` and synthesizes `KeyUp` / `MouseUp` in `Drop` (and at the end of every loop iteration), guaranteeing that aborting via `Esc`, `Ctrl+C`, errors, or panics never leaves a modifier or mouse button stuck down.

### C. Non-Blocking OS Hook Callbacks
Both macOS (`CGEventTap`) and Windows (`SetWindowsHookEx` low-level hooks) enforce strict OS watchdogs—if a hook callback blocks on a contended mutex or I/O, the OS silently disables or unhooks it.
- Keep OS callbacks O(1) and lock-free: push `RawInputEvent` into an `mpsc::Sender` and dispatch on a worker thread (see `TapContext` in [macos.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/macos.rs)).
- Always handle `kCGEventTapDisabledByTimeout` and `kCGEventTapDisabledByUserInput` by re-enabling the tap.

### D. Start & Stop Hotkey Hygiene
- **Start hotkey release:** `MacroController::begin_recording_now()` snapshots `hotkey_matcher.pressed_keys_snapshot()` into `ignored_initial_keyups` so releasing the start hotkey (e.g. `KeyUp { F9 }`) right after starting isn't recorded as event #0.
- **Stop hotkey press:** `Recorder::finish()` runs `strip_trailing_hotkey()` to trim trailing stop-hotkey keystrokes within a 500ms tail window.

### E. Interruptible Playback Sleeps
Never use raw `thread::sleep(dt)` inside the playback loop. Always wait via `PlaybackControl::wait_interruptible()` (`Mutex + Condvar`), which wakes in <1ms on Pause, Resume, or Emergency Stop and freezes remaining wait time while paused.

---

## 3. Platform-Specific Gotchas

### macOS ([src/platform/macos.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/macos.rs))
- **Tap location & event source:** Always create the playback source with `kCGEventSourceStateCombinedSessionState` (`0`) and post with `kCGHIDEventTap` (`0`). Using `kCGEventSourceStatePrivate` (`-1`) or `kCGSessionEventTap` (`1`) causes modern macOS versions to move the cursor while dropping clicks and shortcuts.
- **Modifier playback (`Cmd+C`, `Cmd+V`, etc.):**
  - Modifier keys (`Shift`, `Ctrl`, `Alt`, `Cmd`, `CapsLock`) **must** have their event type switched to `kCGEventFlagsChanged` via `CGEventSetType`.
  - Include **both** high-level (`kCGEventFlagMaskCommand`) and left/right device bits (`NX_DEVICELCMDKEYMASK`) in `CGEventSetFlags`.
  - **Never zero all event flags** (`CGEventSetFlags(ev, 0)` strips internal flags like `NX_NONCOALESCEDMASK = 0x100` and breaks clicks). Always mask *only* `ALL_MODIFIER_FLAGS_MASK`: `(existing & !ALL_MODIFIER_FLAGS_MASK) | self.current_flags()`.
- **Modifier recording:** Check device-specific left/right bits when present, and fall back to high-level modifier masks when device bits are absent (remapped/external keyboards). Keep `kCGEventFlagsChanged` handling **stateless** (trust the live `CGEventGetFlags` on each event instead of caching `held_modifiers`), otherwise macOS Secure Input (password fields) swallowing a `KeyUp` would permanently desync future modifier presses.
- **Initial cursor position:** Initialize `MacPlayer.cursor` from the live pointer (`CGEventCreate(null)` + `CGEventGetLocation`) in `create_player()` so a macro starting with a click never clicks at `(0, 0)`.
- **Multi-click selection:** `kCGMouseEventClickState` (`1..3`) must be set on `MouseDown` and `MouseUp` so double-click word selection and triple-click line selection work during playback.
- **TCC permissions:**
  - Recording global keyboard events requires **Input Monitoring** (`CGPreflightListenEventAccess`), and playback requires **Accessibility** (`AXIsProcessTrusted`). Never combine them with `||` in `can_record`—hiding the banner when Input Monitoring is missing causes `ListenOnly` taps to silently drop keyboard events while mouse moves still fire.
  - Prefer `kCGEventTapOptionDefault` when Accessibility is granted (falling back to `kCGEventTapOptionListenOnly`).
  - Rebuilding the binary can invalidate cached macOS TCC grants; ad-hoc sign release builds (`codesign -s - --force`) or toggle the checkbox off/on in System Settings.
  - Clicking **Re-check** must call `controller.restart_listener()` (not just `ensure_listener_started()`), because an earlier partial tap created without permissions must be torn down and recreated.

### Windows ([src/platform/windows.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/windows.rs))
- Offload `WH_KEYBOARD_LL` / `WH_MOUSE_LL` callbacks via `try_lock()` + `mpsc::Sender` to a dispatcher thread so hook callbacks never block or trip Windows' `LowLevelHooksTimeout` (~300ms) watchdog.
- Call `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` on backend init before querying `SM_*VIRTUALSCREEN` so multi-monitor HiDPI coordinates align.
- Virtual desktop coordinates can be negative (monitors left/above primary); normalize against `(bounds.x, bounds.y, bounds.width, bounds.height)` into `0..=65535` with `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`.
- Send hardware scan codes (`KEYEVENTF_SCANCODE` + `KEYEVENTF_EXTENDEDKEY`) rather than virtual keys alone.
- **UIPI:** Non-elevated processes cannot inject input into Administrator windows; document/display this rather than forcing UAC elevation.

### Linux X11 ([src/platform/linux_x11.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/linux_x11.rs))
- `XRecord` requires **two** separate `x11rb` connections (control + data). To unblock the data thread cleanly on shutdown, call `record_disable_context` + `record_free_context` + `flush` on the control connection.
- Mouse scroll events map to X11 buttons `4` (up), `5` (down), `6` (left), `7` (right).

### Linux Wayland ([src/platform/linux_wayland.rs](file:///Users/ccvn03/Repo/macro-recorder/src/platform/linux_wayland.rs))
- Wayland blocks display-server global input sniffing/injection by design; kernel `evdev` + `uinput` works across compositors once the user has `input` group + `/dev/uinput` udev permissions.
- Wait ~150ms after `VirtualDeviceBuilder::build()` in `create_player()` so `udev`/`libinput`/compositor finish attaching `"macro-recorder-virtual"` before the first event is injected.
- Physical mice emit relative deltas (`REL_X`/`REL_Y`). When replaying cross-OS `MouseMoveAbs` macros on Wayland, `WaylandPlayer` tracks the previous absolute position and converts moves into relative deltas.
- Always set `/dev/input/event*` file descriptors to `O_NONBLOCK` and poll with a short timeout (e.g., 50ms) so shutdown joins cleanly.

---

## 4. Recipes for Adding New Features

### Adding a New Macro Action (`EventKind`)
Examples: `Wait`, `TypeText`, `LaunchApp`, `ClipboardSet`, `PixelWait`.
1. **Model ([src/model/mod.rs](file:///Users/ccvn03/Repo/macro-recorder/src/model/mod.rs)):**
   - Add a variant to `EventKind` (keep `#[serde(tag = "type")]` so older v1 JSON files remain compatible).
   - Only bump `CURRENT_SCHEMA_VERSION` if breaking existing JSON fields; additive `EventKind` variants or `#[serde(default)]` metadata fields are backwards-compatible.
   - Update `EventKind::category()` and `EventKind::summary()`.
2. **Engine ([src/engine/player.rs](file:///Users/ccvn03/Repo/macro-recorder/src/engine/player.rs)):**
   - Handle non-OS actions (like `Wait` or `RunCommand`) inside `run_playback` directly rather than pushing them into `InputPlayer`, OR add a method on `InputPlayer` if OS-specific.
3. **UI ([src/ui/event_list.rs](file:///Users/ccvn03/Repo/macro-recorder/src/ui/event_list.rs)):**
   - Add a badge color and inline editor controls if needed. Keep `ScrollArea::show_rows` virtualized so 10,000+ event macros stay at 60 FPS.
4. **Tests:** Add the new variant to `json_round_trip_preserves_all_event_variants` and a playback test using `MockPlayer`.

### Adding a New Key to `KeyCode`
1. Add the variant to `KeyCode` in [src/model/keycode.rs](file:///Users/ccvn03/Repo/macro-recorder/src/model/keycode.rs).
2. Add bidirectional mappings in all four tables: `from/to_macos_keycode`, `from/to_evdev_code`, `from/to_x11_keycode`, `from/to_windows_scancode` (keep `#[allow(dead_code)]` on these cross-OS converters so single-OS CI builds pass `cargo clippy --all-targets -- -D warnings`).
3. Add it to `KeyCode::all_known()` (so `uinput` registers it and `keycode_roundtrips_all_platforms` automatically tests all 4 platforms) and `egui_key_to_keycode()` in [src/ui/settings.rs](file:///Users/ccvn03/Repo/macro-recorder/src/ui/settings.rs).

### Adding a New Setting or Global Hotkey
1. Add the field to `AppConfig` in [src/config.rs](file:///Users/ccvn03/Repo/macro-recorder/src/config.rs) with a sensible default in `Default::default()` (`#[serde(default)]` ensures existing users' `config.json` upgrades without breaking).
2. Wire hotkeys through `HotkeyConfig` → `HotkeyMatcher::process_event` → `MacroController::on_raw_input`.
3. For rebinding UI in [src/ui/settings.rs](file:///Users/ccvn03/Repo/macro-recorder/src/ui/settings.rs), always keep **both** `capture_rebind_from_egui(ctx)` (works inside the focused window even before OS capture permissions exist) and `controller.take_captured_rebind()` (catches OS-level keys). Never allow rebinding `Escape` (reserved for Emergency Stop).

### Adding a New UI Feature
- Keep `ControllerSnapshot` small and cheap to clone per frame.
- Avoid cloning `MacroFile` every frame—only refresh `cached_macro` when `snap.macro_revision != self.cached_revision`.
- Always invoke `Self::notify_repaint(&st)` in `MacroController` whenever background threads change state so `egui` repaints immediately even while the window isn't hovered.

---

## 5. Verification & Release Checklist

Before merging changes or cutting a release:

```bash
# 1. Format & check formatting
cargo fmt --all -- --check

# 2. Strict Clippy (matches CI; keep zero warnings on all targets)
cargo clippy --all-targets -- -D warnings

# 3. Unit & controller integration tests (uses MockPlatformBackend)
cargo test

# 4. Build release binary and sanity-check CLI
cargo build --release
./target/release/macro-recorder check-permissions
```

### Manual Smoke Test (After Any `platform/` or `engine/` Change)
1. Rebind a hotkey in **Settings** (`⚙`) and verify it triggers globally while another app is focused.
2. Record a sequence with **mouse move + double-click + `Cmd/Ctrl+C` + click + `Cmd/Ctrl+V` + typing**.
3. Open **▸ Events** and verify:
   - No stray `KeyUp` from the start hotkey at row #1.
   - No trailing stop-hotkey events at the end.
   - Inline delay edit and row deletion work and survive **Save → Load**.
4. Replay at `2.0x` with `2` loops, test **Pause/Resume**, and abort mid-drag / mid-modifier with **`Esc`**—confirm no key or mouse button remains stuck.
5. Push a version tag (`git tag v0.1.0 && git push --tags`) to trigger [.github/workflows/ci.yml](file:///Users/ccvn03/Repo/macro-recorder/.github/workflows/ci.yml) for macOS, Linux, and Windows release binaries.
