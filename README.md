# Macro Recorder

A lightweight, cross-platform mouse and keyboard macro recorder for **macOS, Windows, and Linux (X11 & Wayland)** built in pure **Rust + `egui` (`eframe`)**.

## Features
- **Minimal Jitbit-style GUI** with Record/Stop, Play/Pause, Stop, speed multiplier (`0.25x`–`10x`), loop count (`1..N` or `∞`), inter-loop delay, countdown timer, and Save/Load JSON macros.
- **Smart mouse recording:** Toggleable cursor path recording (~60Hz / min-delta throttling) ON by default; turn OFF for clicks, drags, and scrolls only.
- **Collapsible event editor:** Virtualized event list to inspect recorded steps, delete unwanted actions, trim leading wait, and edit individual delays inline.
- **Global hotkeys & safety:** Customizable hotkeys (`F9` Record/Stop, `F10` Play/Pause, `F11` Stop), always-on `Escape` Emergency Stop kill switch, and automatic stuck-key/button release (`ActiveInputGuard`) on stop or abort.
- **Headless CLI mode:** Replay saved macros directly from scripts or cron using the same binary.

## Quick Start

```bash
# Launch the desktop GUI
cargo run --release

# Check backend & OS permissions
cargo run --release -- check-permissions

# Inspect a saved macro JSON file
cargo run --release -- info my_macro.json

# Headless playback (Esc or Ctrl+C aborts safely)
cargo run --release -- play my_macro.json --speed 2.0 --loops 5 --loop-delay-ms 500
```

## OS Permissions

### macOS
Global recording requires **Input Monitoring** and playback requires **Accessibility** in **System Settings → Privacy & Security**.
- When running via `cargo run`, macOS checks permissions for your terminal app.
- For standalone binaries, sign with an ad-hoc certificate so macOS remembers TCC grants across launches:
  ```bash
  codesign -s - --force target/release/macro-recorder
  ```

### Linux
- **X11:** Works out of the box using `XRecord` + `XTest` (install `libgtk-3-dev libx11-dev libxtst-dev` to build).
- **Wayland:** Uses `evdev` + `uinput`. Grant your user access once:
  ```bash
  sudo usermod -aG input $USER
  echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' | sudo tee /etc/udev/rules.d/99-macro-recorder.rules
  sudo udevadm control --reload-rules && sudo udevadm trigger
  ```
  Log out and back in for the `input` group membership to take effect.
- Override auto-detection if needed via `MACRO_RECORDER_BACKEND=x11` or `MACRO_RECORDER_BACKEND=wayland`.

### Windows
Works out of the box with per-monitor DPI awareness. To automate windows running as Administrator (UIPI), run `macro-recorder.exe` as Administrator.

## Documentation
- [DESIGN.md](DESIGN.md) — Architecture and product design specification.
- [DEVELOPMENT.md](DEVELOPMENT.md) — Maintainer guide, core invariants, OS-specific pitfalls, and feature recipes.
