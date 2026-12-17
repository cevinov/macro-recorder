use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MouseButton, ScreenBounds};
use crate::platform::{
    InputListenerHandle, InputPlayer, PermissionStatus, PlatformBackend, PlatformError,
    RawInputEvent,
};
use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::record::{self, ConnectionExt as RecordExt};
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as XTestExt;
use x11rb::rust_connection::RustConnection;

const SELF_INJECT_WINDOW: Duration = Duration::from_millis(150);

type RecentInjectedKeys = Arc<Mutex<VecDeque<(Instant, u8, bool)>>>;

pub struct LinuxX11Backend {
    recent_injected: RecentInjectedKeys,
}

impl LinuxX11Backend {
    pub fn new() -> Self {
        Self {
            recent_injected: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

fn record_injected_key(queue: &RecentInjectedKeys, keycode: u8, is_down: bool) {
    let now = Instant::now();
    let mut q = queue.lock().unwrap();
    while let Some(&(ts, _, _)) = q.front() {
        if now.saturating_duration_since(ts) > SELF_INJECT_WINDOW {
            q.pop_front();
        } else {
            break;
        }
    }
    q.push_back((now, keycode, is_down));
}

fn consume_injected_key(queue: &RecentInjectedKeys, keycode: u8, is_down: bool) -> bool {
    let now = Instant::now();
    let mut q = queue.lock().unwrap();
    while let Some(&(ts, _, _)) = q.front() {
        if now.saturating_duration_since(ts) > SELF_INJECT_WINDOW {
            q.pop_front();
        } else {
            break;
        }
    }
    if let Some(pos) = q
        .iter()
        .position(|&(_, kc, down)| kc == keycode && down == is_down)
    {
        q.remove(pos);
        true
    } else {
        false
    }
}

impl PlatformBackend for LinuxX11Backend {
    fn name(&self) -> &'static str {
        "Linux X11 (XRecord + XTest)"
    }

    fn check_permissions(&self) -> PermissionStatus {
        let can_connect = RustConnection::connect(None).is_ok();
        PermissionStatus {
            can_record: can_connect,
            can_play: can_connect,
            backend_name: self.name(),
            guidance: Vec::new(),
        }
    }

    fn open_permission_settings(&self) -> Result<(), PlatformError> {
        Ok(())
    }

    fn virtual_screen_bounds(&self) -> ScreenBounds {
        if let Ok((conn, screen_num)) = RustConnection::connect(None) {
            if let Some(screen) = conn.setup().roots.get(screen_num) {
                return ScreenBounds {
                    x: 0,
                    y: 0,
                    width: screen.width_in_pixels as u32,
                    height: screen.height_in_pixels as u32,
                };
            }
        }
        ScreenBounds::default()
    }

    fn start_listener(
        &self,
        callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
    ) -> Result<Box<dyn InputListenerHandle>, PlatformError> {
        let (ctrl_conn, _) = RustConnection::connect(None)
            .map_err(|e| PlatformError::InitFailed(format!("X11 control connect failed: {e}")))?;
        let (data_conn, _) = RustConnection::connect(None)
            .map_err(|e| PlatformError::InitFailed(format!("X11 data connect failed: {e}")))?;

        let ctx = ctrl_conn
            .generate_id()
            .map_err(|e| PlatformError::InitFailed(format!("X11 id gen failed: {e}")))?;

        let range = record::Range {
            core_requests: record::Range8 { first: 0, last: 0 },
            core_replies: record::Range8 { first: 0, last: 0 },
            ext_requests: record::ExtRange {
                major: record::Range8 { first: 0, last: 0 },
                minor: record::Range16 { first: 0, last: 0 },
            },
            ext_replies: record::ExtRange {
                major: record::Range8 { first: 0, last: 0 },
                minor: record::Range16 { first: 0, last: 0 },
            },
            delivered_events: record::Range8 { first: 0, last: 0 },
            device_events: record::Range8 {
                first: KEY_PRESS_EVENT,
                last: MOTION_NOTIFY_EVENT,
            },
            errors: record::Range8 { first: 0, last: 0 },
            client_started: false,
            client_died: false,
        };

        ctrl_conn
            .record_create_context(ctx, 0, &[record::CS::ALL_CLIENTS.into()], &[range])
            .map_err(|e| {
                PlatformError::InitFailed(format!("XRecord create_context failed: {e}"))
            })?;
        ctrl_conn
            .flush()
            .map_err(|e| PlatformError::InitFailed(format!("X11 flush failed: {e}")))?;

        let recent_injected = Arc::clone(&self.recent_injected);
        let (tx, rx) = mpsc::channel::<Result<(), PlatformError>>();
        let join = thread::spawn(move || {
            let cookie = match data_conn.record_enable_context(ctx) {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(PlatformError::InitFailed(format!(
                        "XRecord enable_context failed: {e}"
                    ))));
                    return;
                }
            };
            let _ = tx.send(Ok(()));

            for reply_res in cookie {
                let Ok(reply) = reply_res else { break };
                if reply.category != 0 {
                    // Category 0 = FromServer; 5 = EndOfData
                    if reply.category == 5 {
                        break;
                    }
                    continue;
                }
                let data = &reply.data;
                let mut offset = 0;
                while offset + 32 <= data.len() {
                    let chunk = &data[offset..offset + 32];
                    offset += 32;
                    let ev_type = chunk[0] & 0x7F;
                    let detail = chunk[1];
                    let root_x = i16::from_ne_bytes([chunk[20], chunk[21]]) as f64;
                    let root_y = i16::from_ne_bytes([chunk[22], chunk[23]]) as f64;
                    let now = Instant::now();

                    match ev_type {
                        KEY_PRESS_EVENT => {
                            if !consume_injected_key(&recent_injected, detail, true) {
                                callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::KeyDown {
                                        key: KeyCode::from_x11_keycode(detail),
                                    },
                                });
                            }
                        }
                        KEY_RELEASE_EVENT => {
                            if !consume_injected_key(&recent_injected, detail, false) {
                                callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::KeyUp {
                                        key: KeyCode::from_x11_keycode(detail),
                                    },
                                });
                            }
                        }
                        MOTION_NOTIFY_EVENT => callback(RawInputEvent {
                            timestamp: now,
                            kind: EventKind::MouseMoveAbs {
                                x: root_x,
                                y: root_y,
                            },
                        }),
                        BUTTON_PRESS_EVENT => {
                            callback(RawInputEvent {
                                timestamp: now,
                                kind: EventKind::MouseMoveAbs {
                                    x: root_x,
                                    y: root_y,
                                },
                            });
                            match detail {
                                1 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseDown {
                                        button: MouseButton::Left,
                                    },
                                }),
                                2 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseDown {
                                        button: MouseButton::Middle,
                                    },
                                }),
                                3 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseDown {
                                        button: MouseButton::Right,
                                    },
                                }),
                                4 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseScroll { dx: 0, dy: 1 },
                                }),
                                5 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseScroll { dx: 0, dy: -1 },
                                }),
                                6 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseScroll { dx: -1, dy: 0 },
                                }),
                                7 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseScroll { dx: 1, dy: 0 },
                                }),
                                8 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseDown {
                                        button: MouseButton::Back,
                                    },
                                }),
                                9 => callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseDown {
                                        button: MouseButton::Forward,
                                    },
                                }),
                                _ => {}
                            }
                        }
                        BUTTON_RELEASE_EVENT => {
                            let button = match detail {
                                1 => Some(MouseButton::Left),
                                2 => Some(MouseButton::Middle),
                                3 => Some(MouseButton::Right),
                                8 => Some(MouseButton::Back),
                                9 => Some(MouseButton::Forward),
                                _ => None,
                            };
                            if let Some(button) = button {
                                callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseMoveAbs {
                                        x: root_x,
                                        y: root_y,
                                    },
                                });
                                callback(RawInputEvent {
                                    timestamp: now,
                                    kind: EventKind::MouseUp { button },
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        });

        rx.recv().map_err(|_| {
            PlatformError::InitFailed("XRecord thread exited unexpectedly".to_string())
        })??;

        Ok(Box::new(X11ListenerHandle {
            ctrl_conn,
            ctx,
            join: Some(join),
        }))
    }

    fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| PlatformError::InitFailed(format!("X11 connect failed: {e}")))?;
        let root = conn.setup().roots[screen_num].root;
        Ok(Box::new(X11Player {
            conn,
            root,
            recent_injected: Arc::clone(&self.recent_injected),
        }))
    }
}

struct X11ListenerHandle {
    ctrl_conn: RustConnection,
    ctx: record::Context,
    join: Option<JoinHandle<()>>,
}

impl InputListenerHandle for X11ListenerHandle {
    fn stop(mut self: Box<Self>) {
        let _ = self.ctrl_conn.record_disable_context(self.ctx);
        let _ = self.ctrl_conn.record_free_context(self.ctx);
        let _ = self.ctrl_conn.flush();
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

struct X11Player {
    conn: RustConnection,
    root: u32,
    recent_injected: RecentInjectedKeys,
}

impl X11Player {
    fn fake(&self, ev_type: u8, detail: u8, x: i16, y: i16) -> Result<(), PlatformError> {
        self.conn
            .xtest_fake_input(ev_type, detail, 0, self.root, x, y, 0)
            .map_err(|e| PlatformError::InjectFailed(format!("XTest fake_input failed: {e}")))?;
        self.conn
            .flush()
            .map_err(|e| PlatformError::InjectFailed(format!("X11 flush failed: {e}")))
    }

    fn button_code(button: MouseButton) -> u8 {
        match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
            MouseButton::Back => 8,
            MouseButton::Forward => 9,
        }
    }
}

impl InputPlayer for X11Player {
    fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
        match *event {
            EventKind::MouseMoveAbs { x, y } => {
                self.fake(MOTION_NOTIFY_EVENT, 0, x.round() as i16, y.round() as i16)
            }
            EventKind::MouseMoveRel { dx, dy } => {
                self.fake(MOTION_NOTIFY_EVENT, 1, dx as i16, dy as i16)
            }
            EventKind::MouseDown { button } => {
                self.fake(BUTTON_PRESS_EVENT, Self::button_code(button), 0, 0)
            }
            EventKind::MouseUp { button } => {
                self.fake(BUTTON_RELEASE_EVENT, Self::button_code(button), 0, 0)
            }
            EventKind::MouseScroll { dx, dy } => {
                let v_btn = if dy > 0 { 4 } else { 5 };
                for _ in 0..dy.unsigned_abs() {
                    self.fake(BUTTON_PRESS_EVENT, v_btn, 0, 0)?;
                    self.fake(BUTTON_RELEASE_EVENT, v_btn, 0, 0)?;
                }
                let h_btn = if dx > 0 { 7 } else { 6 };
                for _ in 0..dx.unsigned_abs() {
                    self.fake(BUTTON_PRESS_EVENT, h_btn, 0, 0)?;
                    self.fake(BUTTON_RELEASE_EVENT, h_btn, 0, 0)?;
                }
                Ok(())
            }
            EventKind::KeyDown { key } => {
                if let Some(kc) = key.to_x11_keycode() {
                    record_injected_key(&self.recent_injected, kc, true);
                    self.fake(KEY_PRESS_EVENT, kc, 0, 0)?;
                }
                Ok(())
            }
            EventKind::KeyUp { key } => {
                if let Some(kc) = key.to_x11_keycode() {
                    record_injected_key(&self.recent_injected, kc, false);
                    self.fake(KEY_RELEASE_EVENT, kc, 0, 0)?;
                }
                Ok(())
            }
        }
    }
}
