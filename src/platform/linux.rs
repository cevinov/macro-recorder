use crate::platform::linux_wayland::LinuxWaylandBackend;
use crate::platform::linux_x11::LinuxX11Backend;
use crate::platform::PlatformBackend;
use std::env;
use std::sync::Arc;

/// Auto-select Linux backend based on `MACRO_RECORDER_BACKEND`, `WAYLAND_DISPLAY`, and `DISPLAY`.
pub fn create_linux_backend() -> Arc<dyn PlatformBackend> {
    if let Ok(override_val) = env::var("MACRO_RECORDER_BACKEND") {
        match override_val.to_lowercase().as_str() {
            "x11" => return Arc::new(LinuxX11Backend::new()),
            "wayland" | "evdev" => return Arc::new(LinuxWaylandBackend::new()),
            _ => {}
        }
    }

    let has_wayland = env::var_os("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);
    let has_x11 = env::var_os("DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false);

    if has_wayland {
        Arc::new(LinuxWaylandBackend::new())
    } else if has_x11 {
        Arc::new(LinuxX11Backend::new())
    } else {
        Arc::new(LinuxWaylandBackend::new())
    }
}
