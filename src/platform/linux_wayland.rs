use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MouseButton, ScreenBounds};
use crate::platform::{
    InputListenerHandle, InputPlayer, PermissionHint, PermissionStatus, PlatformBackend,
    PlatformError, RawInputEvent,
};
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, Device, EventType, InputEvent, Key, RelativeAxisType};
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const VIRTUAL_DEVICE_NAME: &str = "macro-recorder-virtual";

pub struct LinuxWaylandBackend;

impl LinuxWaylandBackend {
    pub fn new() -> Self {
        Self
    }

    fn probe_input_devices() -> Vec<Device> {
        evdev::enumerate()
            .map(|(_, dev)| dev)
            .filter(|dev| dev.name() != Some(VIRTUAL_DEVICE_NAME))
            .filter(|dev| dev.supported_keys().is_some() || dev.supported_relative_axes().is_some())
            .collect()
    }

    fn can_open_uinput() -> bool {
        OpenOptions::new()
            .write(true)
            .open(Path::new("/dev/uinput"))
            .is_ok()
    }
}

impl PlatformBackend for LinuxWaylandBackend {
    fn name(&self) -> &'static str {
        "Linux Wayland (evdev + uinput)"
    }

    fn check_permissions(&self) -> PermissionStatus {
        let can_record = !Self::probe_input_devices().is_empty();
        let can_play = Self::can_open_uinput();
        let mut guidance = Vec::new();

        if !can_record {
            guidance.push(PermissionHint {
                title: "Input Device Access Required (/dev/input/event*)".to_string(),
                detail: "Add your user to the `input` group and log out/back in so evdev can read keyboard and mouse events on Wayland.".to_string(),
                command: Some("sudo usermod -aG input $USER".to_string()),
            });
        }
        if !can_play {
            guidance.push(PermissionHint {
                title: "uinput Access Required (/dev/uinput)".to_string(),
                detail: "Create a udev rule granting the `input` group write access to /dev/uinput, then reload udev rules.".to_string(),
                command: Some(
                    "echo 'KERNEL==\"uinput\", GROUP=\"input\", MODE=\"0660\"' | sudo tee /etc/udev/rules.d/99-macro-recorder.rules && sudo udevadm control --reload-rules && sudo udevadm trigger".to_string(),
                ),
            });
        }

        PermissionStatus {
            can_record,
            can_play,
            backend_name: self.name(),
            guidance,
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
        callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
    ) -> Result<Box<dyn InputListenerHandle>, PlatformError> {
        let mut devices = Self::probe_input_devices();
        if devices.is_empty() {
            return Err(PlatformError::PermissionDenied(
                "No readable /dev/input/event* devices found. Add your user to the `input` group."
                    .to_string(),
            ));
        }

        // Set non-blocking mode so poll + fetch_events never stalls shutdown.
        for dev in &devices {
            let fd = dev.as_raw_fd();
            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFL);
                if flags >= 0 {
                    libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
                }
            }
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_flag.clone();

        let join = thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                let mut fds: Vec<libc::pollfd> = devices
                    .iter()
                    .map(|d| libc::pollfd {
                        fd: d.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    })
                    .collect();

                let ret = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 50) };
                if ret <= 0 {
                    continue;
                }

                for (idx, pfd) in fds.iter().enumerate() {
                    if (pfd.revents & libc::POLLIN) == 0 {
                        continue;
                    }
                    let Ok(iter) = devices[idx].fetch_events() else {
                        continue;
                    };
                    let now = Instant::now();
                    for ev in iter {
                        match ev.event_type() {
                            EventType::KEY => {
                                let code = ev.code();
                                let val = ev.value();
                                // Ignore key auto-repeat (val == 2)
                                if val != 0 && val != 1 {
                                    continue;
                                }
                                let is_down = val == 1;
                                if let Some(button) = evdev_code_to_button(code) {
                                    let kind = if is_down {
                                        EventKind::MouseDown { button }
                                    } else {
                                        EventKind::MouseUp { button }
                                    };
                                    callback(RawInputEvent {
                                        timestamp: now,
                                        kind,
                                    });
                                } else {
                                    let key = KeyCode::from_evdev_code(code);
                                    let kind = if is_down {
                                        EventKind::KeyDown { key }
                                    } else {
                                        EventKind::KeyUp { key }
                                    };
                                    callback(RawInputEvent {
                                        timestamp: now,
                                        kind,
                                    });
                                }
                            }
                            EventType::RELATIVE => {
                                let val = ev.value();
                                match RelativeAxisType(ev.code()) {
                                    RelativeAxisType::REL_X => callback(RawInputEvent {
                                        timestamp: now,
                                        kind: EventKind::MouseMoveRel { dx: val, dy: 0 },
                                    }),
                                    RelativeAxisType::REL_Y => callback(RawInputEvent {
                                        timestamp: now,
                                        kind: EventKind::MouseMoveRel { dx: 0, dy: val },
                                    }),
                                    RelativeAxisType::REL_WHEEL => callback(RawInputEvent {
                                        timestamp: now,
                                        kind: EventKind::MouseScroll { dx: 0, dy: val },
                                    }),
                                    RelativeAxisType::REL_HWHEEL => callback(RawInputEvent {
                                        timestamp: now,
                                        kind: EventKind::MouseScroll { dx: val, dy: 0 },
                                    }),
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        Ok(Box::new(WaylandListenerHandle {
            stop_flag,
            join: Some(join),
        }))
    }

    fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError> {
        let mut keys = AttributeSet::<Key>::new();
        for &k in KeyCode::all_known() {
            if let Some(code) = k.to_evdev_code() {
                keys.insert(Key::new(code));
            }
        }
        keys.insert(Key::BTN_LEFT);
        keys.insert(Key::BTN_RIGHT);
        keys.insert(Key::BTN_MIDDLE);
        keys.insert(Key::BTN_SIDE);
        keys.insert(Key::BTN_EXTRA);

        let mut rel_axes = AttributeSet::<RelativeAxisType>::new();
        rel_axes.insert(RelativeAxisType::REL_X);
        rel_axes.insert(RelativeAxisType::REL_Y);
        rel_axes.insert(RelativeAxisType::REL_WHEEL);
        rel_axes.insert(RelativeAxisType::REL_HWHEEL);

        let device = VirtualDeviceBuilder::new()
            .map_err(|e| {
                PlatformError::PermissionDenied(format!("Failed to open /dev/uinput: {e}"))
            })?
            .name(VIRTUAL_DEVICE_NAME)
            .with_keys(&keys)
            .map_err(|e| PlatformError::InitFailed(format!("uinput with_keys failed: {e}")))?
            .with_relative_axes(&rel_axes)
            .map_err(|e| PlatformError::InitFailed(format!("uinput with_rel_axes failed: {e}")))?
            .build()
            .map_err(|e| PlatformError::InitFailed(format!("uinput build failed: {e}")))?;

        // Give udev / libinput / Wayland compositor time to attach to the new virtual device
        // so the initial events of a macro are not dropped.
        thread::sleep(Duration::from_millis(150));

        Ok(Box::new(WaylandPlayer {
            device,
            last_abs: None,
        }))
    }
}

fn evdev_code_to_button(code: u16) -> Option<MouseButton> {
    match Key::new(code) {
        Key::BTN_LEFT => Some(MouseButton::Left),
        Key::BTN_RIGHT => Some(MouseButton::Right),
        Key::BTN_MIDDLE => Some(MouseButton::Middle),
        Key::BTN_SIDE => Some(MouseButton::Back),
        Key::BTN_EXTRA => Some(MouseButton::Forward),
        _ => None,
    }
}

fn button_to_evdev_key(button: MouseButton) -> Key {
    match button {
        MouseButton::Left => Key::BTN_LEFT,
        MouseButton::Right => Key::BTN_RIGHT,
        MouseButton::Middle => Key::BTN_MIDDLE,
        MouseButton::Back => Key::BTN_SIDE,
        MouseButton::Forward => Key::BTN_EXTRA,
    }
}

struct WaylandListenerHandle {
    stop_flag: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl InputListenerHandle for WaylandListenerHandle {
    fn stop(mut self: Box<Self>) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct WaylandPlayer {
    device: VirtualDevice,
    last_abs: Option<(f64, f64)>,
}

impl WaylandPlayer {
    fn emit_events(&mut self, events: &[InputEvent]) -> Result<(), PlatformError> {
        self.device
            .emit(events)
            .map_err(|e| PlatformError::InjectFailed(format!("uinput emit failed: {e}")))
    }
}

impl InputPlayer for WaylandPlayer {
    fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
        match *event {
            EventKind::MouseMoveRel { dx, dy } => {
                let mut batch = Vec::with_capacity(2);
                if dx != 0 {
                    batch.push(InputEvent::new(
                        EventType::RELATIVE,
                        RelativeAxisType::REL_X.0,
                        dx,
                    ));
                }
                if dy != 0 {
                    batch.push(InputEvent::new(
                        EventType::RELATIVE,
                        RelativeAxisType::REL_Y.0,
                        dy,
                    ));
                }
                if !batch.is_empty() {
                    self.emit_events(&batch)?;
                }
                Ok(())
            }
            EventKind::MouseMoveAbs { x, y } => {
                // Convert cross-OS absolute moves to relative deltas on Wayland uinput.
                if let Some((lx, ly)) = self.last_abs {
                    let dx = (x - lx).round() as i32;
                    let dy = (y - ly).round() as i32;
                    self.last_abs = Some((x, y));
                    return self.inject(&EventKind::MouseMoveRel { dx, dy });
                }
                self.last_abs = Some((x, y));
                Ok(())
            }
            EventKind::MouseDown { button } => {
                let key = button_to_evdev_key(button);
                self.emit_events(&[InputEvent::new(EventType::KEY, key.code(), 1)])
            }
            EventKind::MouseUp { button } => {
                let key = button_to_evdev_key(button);
                self.emit_events(&[InputEvent::new(EventType::KEY, key.code(), 0)])
            }
            EventKind::MouseScroll { dx, dy } => {
                let mut batch = Vec::with_capacity(2);
                if dy != 0 {
                    batch.push(InputEvent::new(
                        EventType::RELATIVE,
                        RelativeAxisType::REL_WHEEL.0,
                        dy,
                    ));
                }
                if dx != 0 {
                    batch.push(InputEvent::new(
                        EventType::RELATIVE,
                        RelativeAxisType::REL_HWHEEL.0,
                        dx,
                    ));
                }
                if !batch.is_empty() {
                    self.emit_events(&batch)?;
                }
                Ok(())
            }
            EventKind::KeyDown { key } => {
                if let Some(code) = key.to_evdev_code() {
                    self.emit_events(&[InputEvent::new(EventType::KEY, code, 1)])?;
                }
                Ok(())
            }
            EventKind::KeyUp { key } => {
                if let Some(code) = key.to_evdev_code() {
                    self.emit_events(&[InputEvent::new(EventType::KEY, code, 0)])?;
                }
                Ok(())
            }
        }
    }
}
