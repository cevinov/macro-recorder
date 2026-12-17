#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod linux_wayland;
#[cfg(target_os = "linux")]
pub mod linux_x11;

use crate::model::{EventKind, ScreenBounds};
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

/// Magic identifier stamped onto synthetic playback events so the OS hook
/// ignores our own injected events and never enters a feedback loop.
pub const INJECTED_EVENT_MAGIC: i64 = 0x4D41_4352; // "MACR"

#[derive(Debug, Clone)]
pub struct RawInputEvent {
    pub timestamp: Instant,
    pub kind: EventKind,
}

#[derive(Debug, Clone)]
pub struct PermissionHint {
    pub title: String,
    pub detail: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PermissionStatus {
    pub can_record: bool,
    pub can_play: bool,
    pub backend_name: &'static str,
    pub guidance: Vec<PermissionHint>,
}

impl PermissionStatus {
    pub fn all_ok(&self) -> bool {
        self.can_record && self.can_play
    }
}

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("Missing OS permission: {0}")]
    PermissionDenied(String),
    #[error("Platform initialization failed: {0}")]
    InitFailed(String),
    #[error("Input injection failed: {0}")]
    InjectFailed(String),
}

pub trait InputListenerHandle: Send {
    fn stop(self: Box<Self>);
}

pub trait InputPlayer: Send {
    fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError>;
}

pub trait PlatformBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn check_permissions(&self) -> PermissionStatus;
    fn open_permission_settings(&self) -> Result<(), PlatformError>;
    fn virtual_screen_bounds(&self) -> ScreenBounds;
    fn start_listener(
        &self,
        callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
    ) -> Result<Box<dyn InputListenerHandle>, PlatformError>;
    fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError>;
}

/// Construct the appropriate backend for the current OS / display server.
pub fn create_platform_backend() -> Arc<dyn PlatformBackend> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::MacOsBackend::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(windows::WindowsBackend::new())
    }
    #[cfg(target_os = "linux")]
    {
        linux::create_linux_backend()
    }
}

#[cfg(test)]
pub mod mock {
    use super::*;
    use std::sync::Mutex;

    pub struct MockPlayer {
        log: Arc<Mutex<Vec<EventKind>>>,
    }

    impl MockPlayer {
        pub fn new() -> Self {
            Self {
                log: Arc::new(Mutex::new(Vec::new())),
            }
        }

        pub fn with_shared_log(log: Arc<Mutex<Vec<EventKind>>>) -> Self {
            Self { log }
        }

        pub fn events(&self) -> Vec<EventKind> {
            self.log.lock().unwrap().clone()
        }
    }

    impl InputPlayer for MockPlayer {
        fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
            self.log.lock().unwrap().push(event.clone());
            Ok(())
        }
    }

    pub struct MockListenerHandle;
    impl InputListenerHandle for MockListenerHandle {
        fn stop(self: Box<Self>) {}
    }

    pub struct MockPlatformBackend {
        pub injected: Arc<Mutex<Vec<EventKind>>>,
    }

    impl MockPlatformBackend {
        pub fn new() -> Self {
            Self {
                injected: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    impl PlatformBackend for MockPlatformBackend {
        fn name(&self) -> &'static str {
            "Mock"
        }

        fn check_permissions(&self) -> PermissionStatus {
            PermissionStatus {
                can_record: true,
                can_play: true,
                backend_name: "Mock",
                guidance: Vec::new(),
            }
        }

        fn open_permission_settings(&self) -> Result<(), PlatformError> {
            Ok(())
        }

        fn virtual_screen_bounds(&self) -> ScreenBounds {
            ScreenBounds::default()
        }

        fn start_listener(
            &self,
            _callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
        ) -> Result<Box<dyn InputListenerHandle>, PlatformError> {
            Ok(Box::new(MockListenerHandle))
        }

        fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError> {
            Ok(Box::new(MockPlayer::with_shared_log(self.injected.clone())))
        }
    }
}
